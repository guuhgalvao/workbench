//! "Novo projeto" (phase 13): the commands of the screen and the job of the
//! queue ([`workbench_core::projects::newproject`]).

use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::db::{self, CreatePlan, CreateRequest, Engine};
use workbench_core::install::download::Tools;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::Password;
use workbench_core::projects::newproject::{self, CreatedDb, Ctx, Host, Journal, Plan, Request};
use workbench_core::{Layout, appsettings, web};

use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, JobOutcome, Work};
use crate::services::{blocking, err};
use crate::state::AppState;
use crate::tr;

/// The database and the site, for the job, from the tray.
struct AppHost<'a> {
    app: &'a AppHandle,
    layout: &'a Layout,
    /// The superuser password given by the window (else the remembered one).
    password: Option<String>,
}

fn core_err(engine: Engine, message: String) -> workbench_core::Error {
    workbench_core::Error::Service {
        name: engine.label().into(),
        message,
    }
}

impl Host for AppHost<'_> {
    fn create_database(
        &self,
        engine: Engine,
        database: &str,
    ) -> workbench_core::Result<(CreatePlan, Password)> {
        let layout = self.layout;
        let pw = crate::databases::password(layout, engine, self.password.clone())
            .map_err(|m| core_err(engine, m))?;
        let per_database = appsettings::load(layout)
            .map(|s| s.databases.user_per_database)
            .unwrap_or(false);
        crate::databases::with_admin(layout, engine, pw.as_ref(), |admin| {
            let plan = db::plan_create(
                admin,
                layout,
                &CreateRequest {
                    project: None,
                    database: Some(database),
                    user: None,
                    per_database,
                },
            )?;
            if !plan.ready() {
                return Err(core_err(engine, plan.problems.join("; ")));
            }
            let pw = db::apply_create(admin, layout, &plan)?;
            Ok((plan, pw))
        })
        .map_err(|m| core_err(engine, m))
    }

    fn apply_sites(&self) -> workbench_core::Result<()> {
        let sup = self.app.state::<AppState>().supervisor.get().cloned();
        web::apply_and_reload(self.layout, &RealRunner, sup.as_ref())?;
        let _ = self.app.emit(crate::services::SERVICES_CHANGED, ());
        Ok(())
    }

    fn nginx_running(&self) -> bool {
        self.app
            .state::<AppState>()
            .supervisor
            .get()
            .is_some_and(|s| s.is_running("nginx"))
    }
}

/// Runs the job of the queue.
pub fn run_job(
    app: &AppHandle,
    plan: &Plan,
    password: Option<String>,
    progress: &dyn workbench_core::install::download::Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    // "Tentar de novo" of a job that failed: it goes on from its journal.
    let resumed;
    let plan = if newproject::journal(&state.layout, &plan.request.name).is_some() && !plan.resume {
        resumed = newproject::plan_resume(&state.layout, &plan.request.name)?;
        &resumed
    } else {
        plan
    };
    let fetcher = workbench_core::install::download::HttpFetcher::new()?;
    let host = AppHost {
        app,
        layout: &state.layout,
        password,
    };
    let ctx = Ctx {
        layout: &state.layout,
        runner: &RealRunner,
        tools: Tools {
            fetcher: &fetcher,
            trash: &workbench_core::install::download::RecycleBin,
            progress,
        },
        host: &host,
    };
    let o = newproject::run(&ctx, plan)?;
    crate::tray::refresh(app);
    Ok(JobOutcome {
        new_url: Some(o.url),
        new_folder: Some(o.folder.display().to_string()),
        new_check: o.check.map(|c| match (c.status, c.error) {
            (Some(s), None) => tr!(i18n::t().jobs.answered, status = s),
            (_, Some(e)) => e,
            (None, None) => i18n::t().jobs.no_answer.clone(),
        }),
        db_file: o.log.to_str().map(str::to_string),
        db_messages: o
            .database
            .map(|d| {
                vec![tr!(
                    i18n::t().jobs.new_database,
                    engine = d.engine.label(),
                    name = d.database,
                    user = d.user
                )]
            })
            .unwrap_or_default(),
        ..JobOutcome::default()
    })
}

/// What the screen asks: a [`Request`] and, for a Laravel, whether SQLite
/// was chosen (the project is the same as with no database; it is only
/// refused without `pdo_sqlite`).
#[derive(serde::Deserialize)]
pub struct ScreenRequest {
    #[serde(flatten)]
    request: Request,
    #[serde(default)]
    sqlite: bool,
}

fn planned(layout: &Layout, asked: &ScreenRequest) -> workbench_core::Result<Plan> {
    let mut plan = newproject::plan(layout, &asked.request)?;
    if asked.sqlite {
        newproject::require_sqlite(layout, &mut plan)?;
    }
    Ok(plan)
}

/// Plans a new project (nothing is written).
#[tauri::command]
pub async fn plan_new_project(
    state: State<'_, AppState>,
    request: ScreenRequest,
) -> Result<Plan, String> {
    let layout = state.layout.clone();
    blocking(move || planned(&layout, &request).map_err(err)).await
}

fn queue(
    app: &AppHandle,
    state: &AppState,
    plan: Plan,
    password: Option<String>,
) -> Result<Job, String> {
    if !plan.ready() {
        return Err(plan.problems.join("; "));
    }
    let job = state.jobs.push(Work::NewProject {
        plan: Box::new(plan),
        password,
    })?;
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
    Ok(job)
}

/// Queues a new project (planned again now).
#[tauri::command]
pub async fn start_new_project(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ScreenRequest,
    password: Option<String>,
) -> Result<Job, String> {
    let layout = state.layout.clone();
    let plan = blocking(move || planned(&layout, &request).map_err(err)).await?;
    queue(&app, &state, plan, password)
}

/// Queues the resume of a job that failed.
#[tauri::command]
pub async fn resume_new_project(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    password: Option<String>,
) -> Result<Job, String> {
    let layout = state.layout.clone();
    let plan = blocking(move || newproject::plan_resume(&layout, &name).map_err(err)).await?;
    queue(&app, &state, plan, password)
}

/// Gives up a job that failed: its folder to the Recycle Bin; the database
/// it made (returned) stays.
#[tauri::command]
pub async fn discard_new_project(
    state: State<'_, AppState>,
    name: String,
) -> Result<Option<CreatedDb>, String> {
    let layout = state.layout.clone();
    blocking(move || {
        newproject::discard(
            &layout,
            &workbench_core::install::download::RecycleBin,
            &name,
        )
        .map_err(err)
    })
    .await
}

/// The jobs of new projects left in `tmp\staging` (failed, or running).
#[tauri::command]
pub fn get_new_projects(state: State<'_, AppState>) -> Vec<Journal> {
    newproject::journals(&state.layout)
}

//! Export and import of the settings (phase 23): the commands of the window
//! and the job of the queue ([`workbench_core::transfer`]). The plan of an
//! import stays here: the page only chooses the parts and the conflicts.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use workbench_core::install::download::{HttpFetcher, Progress, RecycleBin, Stage, Tools, Trash};
use workbench_core::php::install::RealPhp;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::Password;
use workbench_core::platform::winapi;
use workbench_core::setup::{self, Item};
use workbench_core::shell::ShellEnv;
use workbench_core::transfer::{self, Choices, Document, ImportHost, ImportPlan, LeftOut};
use workbench_core::web::{self, ssl};

use crate::i18n;
use crate::jobs::{Job, JobOutcome, Work};
use crate::picker::{self, Pick};
use crate::services::{blocking, err};
use crate::state::AppState;

/// What the file will have, shown before it is saved.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportView {
    tools: BTreeMap<String, Vec<String>>,
    sites: usize,
    overrides: usize,
    left_out: Vec<LeftOut>,
}

fn document(state: &AppState) -> workbench_core::Result<Document> {
    let layout = &state.layout;
    let env = ShellEnv::for_layout(layout, state.home.as_deref()).ok();
    let integration = transfer::read_integration(layout, &state.user, &state.run, env.as_ref());
    transfer::export(
        layout,
        integration,
        env!("CARGO_PKG_VERSION"),
        &winapi::local_iso(),
    )
}

#[tauri::command]
pub async fn get_export(app: AppHandle) -> Result<ExportView, String> {
    blocking(move || {
        let d = document(&app.state::<AppState>()).map_err(err)?;
        Ok(ExportView {
            sites: d.sites.sites.len(),
            overrides: d.php.overrides.len(),
            left_out: d.left_out,
            tools: d.tools.into_iter().map(|(k, v)| (k, v.versions)).collect(),
        })
    })
    .await
}

fn filters() -> Vec<(String, String)> {
    vec![("JSON".into(), "*.json".into())]
}

/// Asks where and writes a new file; `None` when cancelled.
#[tauri::command]
pub async fn save_export(app: AppHandle) -> Result<Option<String>, String> {
    let owner = picker::owner(&app);
    blocking(move || {
        let name = "workbench-settings.json".to_string();
        let title = i18n::t().pickers.export_settings.clone();
        let Some(path) = picker::pick(owner, title, Pick::Save(name, filters())) else {
            return Ok(None);
        };
        // The native dialog asks to replace; the export never does.
        if path.exists() {
            return Err(i18n::t().errors.export_exists.clone());
        }
        let d = document(&app.state::<AppState>()).map_err(err)?;
        transfer::write_new(&path, &d).map_err(err)?;
        Ok(Some(path.display().to_string()))
    })
    .await
}

#[tauri::command]
pub async fn pick_import_file(app: AppHandle) -> Result<Option<String>, String> {
    let owner = picker::owner(&app);
    blocking(move || {
        let title = i18n::t().pickers.import_settings.clone();
        let mut filters = filters();
        filters.push((i18n::t().pickers.all_files.clone(), "*.*".into()));
        Ok(picker::pick(owner, title, Pick::Open(filters)).map(|p| p.display().to_string()))
    })
    .await
}

/// Why a file is refused, with the code the page translates.
#[derive(Serialize)]
pub struct Refusal {
    code: Option<&'static str>,
    message: String,
}

impl From<workbench_core::Error> for Refusal {
    fn from(e: workbench_core::Error) -> Self {
        match e {
            workbench_core::Error::Import { code, subject } => Refusal {
                code: Some(code),
                message: subject,
            },
            e => Refusal {
                code: None,
                message: e.to_string(),
            },
        }
    }
}

/// The number of each planning: the last one asked is the one kept, and the
/// page applies only the one it shows.
static PLANS: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize)]
pub struct Planned {
    check: u64,
    #[serde(flatten)]
    plan: ImportPlan,
}

/// Reads the file and plans; only the catalogs are read from outside.
#[tauri::command]
pub async fn plan_import(
    app: AppHandle,
    file: String,
    choices: Choices,
) -> Result<Planned, Refusal> {
    let check = PLANS.fetch_add(1, Ordering::SeqCst) + 1;
    let planned = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (doc, notes) = transfer::read_file(&PathBuf::from(file))?;
        let fetcher = HttpFetcher::new()?;
        let here = transfer::read_here(&state.layout, &state.user, &state.run);
        let plan = transfer::plan_import(&state.layout, &doc, notes, &choices, &here, &fetcher)?;
        let mut pending = crate::state::lock(&state.pending_import);
        if pending.as_ref().is_none_or(|(n, _)| *n < check) {
            *pending = Some((check, plan.clone()));
        }
        Ok::<_, workbench_core::Error>(Planned { check, plan })
    })
    .await;
    match planned {
        Ok(r) => r.map_err(Refusal::from),
        Err(e) => Err(Refusal {
            code: None,
            message: e.to_string(),
        }),
    }
}

/// Queues the last plan.
#[tauri::command]
pub fn start_import(
    state: State<'_, AppState>,
    check: u64,
    password: Option<String>,
) -> Result<Job, String> {
    if let Some(p) = &password {
        workbench_core::db::scram::check_password(p).map_err(err)?;
    }
    // It runs on the second thread of the queue: never beside an install.
    let busy = ["import", "setup", "install", "update"];
    if state
        .jobs
        .list()
        .iter()
        .any(|j| busy.contains(&j.kind) && j.active())
    {
        return Err(i18n::t().jobs.busy_queued.clone());
    }
    let plan = {
        let mut pending = crate::state::lock(&state.pending_import);
        // The databases are made only with the password of the databases;
        // the plan stays for the next try.
        if pending
            .as_ref()
            .is_some_and(|(n, p)| *n == check && p.needs_password())
            && password.is_none()
        {
            return Err(i18n::t().errors.import_password.clone());
        }
        pending
            .take_if(|(n, _)| *n == check)
            .map(|(_, plan)| plan)
            .ok_or_else(|| i18n::t().errors.import_expired.clone())?
    };
    state.jobs.push(Work::Import {
        plan: Box::new(plan),
        password,
    })
}

/// [`setup::System`] with the progress and the cancel of the queue.
struct AppHost<'a> {
    system: setup::System<'a>,
    progress: &'a dyn Progress,
}

impl ImportHost for AppHost<'_> {
    fn prepare(&self) -> workbench_core::Result<()> {
        ImportHost::prepare(&self.system)
    }

    fn install(&self, item: Item, name: &str) -> workbench_core::Result<()> {
        self.system.install(item, name)
    }

    fn activate(&self, item: Item, name: &str) -> workbench_core::Result<()> {
        self.system.activate(item, name)
    }

    fn integrate(&self) -> workbench_core::Result<()> {
        self.system.integrate()
    }

    fn autostart(&self) -> workbench_core::Result<()> {
        self.system.autostart()
    }

    fn trash(&self) -> &dyn Trash {
        ImportHost::trash(&self.system)
    }

    fn databases(&self, items: &[Item]) -> workbench_core::Result<()> {
        self.system.databases(items)
    }

    fn progress(&self, step: setup::Step, done: usize, total: usize) {
        let (key, item) = match step {
            setup::Step::Database { item } => ("setup-database", item),
            setup::Step::Install { item } => ("setup-install", item),
            _ => return,
        };
        self.progress.report(Stage::Step {
            what: key.into(),
            key: key.into(),
            done: done as u64,
            total: total as u64,
            line: Some(item.key().to_string()),
            from: (done * 100 / total.max(1)) as u8,
            to: ((done + 1) * 100 / total.max(1)) as u8,
            lines: 0,
        });
    }

    fn cancelled(&self) -> bool {
        self.progress.cancelled()
    }
}

/// Runs the job of the queue.
pub fn run_job(
    app: &AppHandle,
    plan: &ImportPlan,
    password: Option<String>,
    progress: &dyn Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let layout = &state.layout;
    let fetcher = HttpFetcher::new()?;
    let password = password.map(Password::new);
    let exe = layout.workbench_exe();
    // The servers of the databases it makes: the tray owns them.
    let start = |keys: &[&str]| -> workbench_core::Result<()> {
        let Some(sup) = state.supervisor.get() else {
            return Ok(());
        };
        for key in keys {
            web::start_service(sup, layout, key)?;
        }
        Ok(())
    };
    let host = AppHost {
        system: setup::System {
            layout,
            tools: Tools {
                fetcher: &fetcher,
                trash: &RecycleBin,
                progress,
            },
            runner: &RealRunner,
            php: &RealPhp,
            user: &state.user,
            system: &state.system,
            run_key: &state.run,
            exe: &exe,
            trust: &ssl::UserRoot,
            password: password.as_ref(),
            start_services: &start,
        },
        progress,
    };
    let out = transfer::apply_import(layout, plan, &host)?;
    let mut problems: Vec<String> = out
        .failed
        .iter()
        .map(|f| {
            let what = format!("{} {}", f.item.key(), f.version);
            format!("{}: {}", what.trim_end(), f.message)
        })
        .collect();
    if plan.effects.web
        && let Some(sup) = state.supervisor.get()
        && !workbench_core::tools::discover(layout, workbench_core::tools::Tool::Nginx)?
            .installs
            .is_empty()
        && let Err(e) = web::apply_and_reload(layout, &RealRunner, Some(sup))
    {
        problems.push(e.to_string());
    }
    crate::profile::settings_replaced(app);
    if plan.effects.dns {
        crate::dns::reload(app);
    }
    crate::services::web_changed(app);
    crate::tray::refresh(app);
    if out.cancelled {
        return Err(workbench_core::Error::Cancelled);
    }
    Ok(JobOutcome {
        final_problem: (!problems.is_empty()).then(|| problems.join("\n")),
        ..JobOutcome::default()
    })
}

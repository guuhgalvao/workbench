//! "Começar do zero" (phase 23): the commands of the assistant and the job
//! of the queue ([`workbench_core::setup`]).

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use workbench_core::install::download::{HttpFetcher, Progress, RecycleBin, Stage, Tools};
use workbench_core::php::install::RealPhp;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::Password;
use workbench_core::setup::{
    self, Added, Detected, Download, Facts, Host, Item, Journal, Pick, Request, Step,
};
use workbench_core::web::{self, ssl};

use crate::i18n;
use crate::jobs::{Job, JobOutcome, Work};
use crate::services::{blocking, err};
use crate::state::AppState;

/// One line of the stack and what it needs.
#[derive(Serialize)]
pub struct ItemView {
    item: Item,
    requires: Option<Item>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupView {
    needed: bool,
    /// A setup is in the queue now: the page only follows it.
    running: bool,
    real_root: bool,
    items: Vec<ItemView>,
    found: Vec<Detected>,
    suggested: Vec<Pick>,
    /// A setup that stopped, to resume or discard.
    stopped: Option<Journal>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupPlan {
    request: Request,
    added: Vec<Added>,
    steps: Vec<Step>,
    downloads: Vec<Download>,
    facts_admin: bool,
    needs_password: bool,
    /// With Node picked: the execution policy of PowerShell that keeps
    /// `npm.ps1` from running (`Restricted`, the default of a new Windows).
    scripts_blocked: Option<String>,
}

#[tauri::command]
pub async fn get_setup(state: State<'_, AppState>) -> Result<SetupView, String> {
    let (layout, user, system) = (
        state.layout.clone(),
        state.user.clone(),
        state.system.clone(),
    );
    let running = running(&state);
    blocking(move || {
        let found = setup::detect(&layout, &user, &system, &RealRunner);
        Ok(SetupView {
            needed: setup::needed(&layout),
            running,
            real_root: layout.is_real(),
            items: Item::ALL
                .into_iter()
                .map(|item| ItemView {
                    item,
                    requires: item.requires(),
                })
                .collect(),
            suggested: setup::suggested(&found),
            found,
            stopped: setup::journal(&layout).filter(|j| !j.finished),
        })
    })
    .await
}

fn running(state: &AppState) -> bool {
    state
        .jobs
        .list()
        .iter()
        .any(|j| j.kind == "setup" && j.active())
}

fn resolved(request: Request) -> (Request, Vec<Added>) {
    let (picks, added) = setup::resolve(&request.picks);
    (Request { picks, ..request }, added)
}

/// Reads the catalogs; nothing is changed.
#[tauri::command]
pub async fn plan_setup(state: State<'_, AppState>, request: Request) -> Result<SetupPlan, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let (request, added) = resolved(request);
        let facts: Facts = setup::facts(&layout);
        let fetcher = HttpFetcher::new().map_err(err)?;
        let (vc, dns) = request.admin(facts);
        Ok(SetupPlan {
            downloads: setup::downloads(&layout, &request.picks, &fetcher),
            steps: request.steps(facts),
            facts_admin: vc || dns,
            needs_password: request.needs_password(),
            scripts_blocked: request
                .picks
                .iter()
                .any(|p| p.item == Item::Node)
                .then(workbench_core::shell::scripts_blocked)
                .flatten(),
            added,
            request,
        })
    })
    .await
}

/// A password for the databases (letters and digits, from the generator of
/// Windows): suggested by the assistant, which may draw another.
#[tauri::command]
pub fn new_setup_password() -> Result<String, String> {
    workbench_core::db::scram::random_password(20).map_err(err)
}

/// Queues the setup. The password of the databases lives only in memory
/// until it is applied and remembered (DPAPI).
#[tauri::command]
pub fn start_setup(
    state: State<'_, AppState>,
    request: Request,
    password: Option<String>,
) -> Result<Job, String> {
    let (request, _) = resolved(request);
    if let Some(p) = &password {
        workbench_core::db::scram::check_password(p).map_err(err)?;
    }
    state.jobs.push(Work::Setup { request, password })
}

/// "Pular" and "Pronto": the assistant does not open again by itself.
#[tauri::command]
pub fn finish_setup(state: State<'_, AppState>) -> Result<(), String> {
    setup::finish(&state.layout).map_err(err)
}

#[tauri::command]
pub fn discard_setup(state: State<'_, AppState>) -> Result<(), String> {
    // The job writes the journal while it runs.
    if running(&state) {
        return Err(i18n::t().jobs.busy_queued.clone());
    }
    setup::discard(&state.layout).map_err(err)
}

struct AppHost<'a> {
    system: setup::System<'a>,
    progress: &'a dyn Progress,
}

impl Host for AppHost<'_> {
    fn step(&self, step: Step, request: &Request) -> workbench_core::Result<()> {
        self.system.step(step, request)
    }

    fn progress(&self, step: Step, done: usize, total: usize) {
        let (key, item) = match step {
            Step::Prepare => ("setup-prepare", None),
            Step::Admin => ("setup-admin", None),
            Step::Install { item } => ("setup-install", Some(item)),
            Step::Integrate => ("setup-integrate", None),
            Step::Autostart => ("setup-autostart", None),
            Step::Https => ("setup-https", None),
            Step::Database { item } => ("setup-database", Some(item)),
            Step::Services => ("setup-services", None),
            Step::MysqlRoot => ("setup-root-password", None),
        };
        self.progress.report(Stage::Step {
            what: key.to_string(),
            key: key.to_string(),
            done: done as u64,
            total: total as u64,
            line: item.map(|i| i.key().to_string()),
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
    request: &Request,
    password: Option<String>,
    progress: &dyn Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let layout = &state.layout;
    let fetcher = HttpFetcher::new()?;
    let password = password.map(Password::new);
    let exe = layout.workbench_exe();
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
    let done = setup::run(layout, request, setup::facts(layout), &host)?;
    crate::services::web_changed(app);
    crate::tray::refresh(app);
    if !done {
        return Err(workbench_core::Error::Cancelled);
    }
    Ok(JobOutcome::default())
}

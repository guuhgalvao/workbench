//! The screen "Projetos" (02/12/2026): every project of www and apps
//! ([`workbench_core::projects`]) and what can be done with one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::db;
use workbench_core::platform::exec::RealRunner;
use workbench_core::projects::delete::{self, DeleteDb, DeleteHost, DeleteOptions, DeletePlan};
use workbench_core::projects::versions::{self, PinPlan, Runtime};
use workbench_core::projects::{self, Project};
use workbench_core::{Layout, web, web::share};

use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, JobOutcome, Work};
use crate::services::{blocking, err};
use crate::state::AppState;
use crate::tr;

#[tauri::command]
pub async fn get_projects(state: State<'_, AppState>) -> Result<Vec<Project>, String> {
    let layout = state.layout.clone();
    blocking(move || projects::list(&layout).map_err(err)).await
}

/// Only a folder of [`projects::list`] is opened.
fn project(state: &AppState, dir: &str) -> Result<Project, String> {
    projects::find(&state.layout, Path::new(dir)).map_err(err)
}

#[tauri::command]
pub fn open_project_folder(state: State<'_, AppState>, dir: String) -> Result<(), String> {
    let p = project(&state, &dir)?;
    crate::actions::open_folder(&p.folder)
}

#[tauri::command]
pub fn open_project_code(state: State<'_, AppState>, dir: String) -> Result<(), String> {
    let p = project(&state, &dir)?;
    crate::actions::open_in_code(&p.folder)
}

/// Writes the `.nvmrc` of a project; returns what it had before.
#[tauri::command]
pub fn set_project_node(
    state: State<'_, AppState>,
    dir: String,
    version: String,
) -> Result<Option<String>, String> {
    projects::set_node(&state.layout, Path::new(&dir), &version).map_err(err)
}

/// "Rodar" (02/12/2026): a terminal in the folder, with the Node of the
/// project (and the PHP of its site), running its dev command. Only the
/// command the core worked out from the project's own files runs, never a
/// text from the screen.
#[tauri::command]
pub fn run_project_dev(state: State<'_, AppState>, dir: String) -> Result<(), String> {
    let p = project(&state, &dir)?;
    if matches!(p.kind.as_str(), "python" | "django")
        && let Some(py) = &p.python
    {
        return run_python(&state, &p, py);
    }
    let cmd = p
        .dev_command
        .clone()
        .ok_or_else(|| i18n::t().errors.no_dev_command.clone())?;
    let node = p
        .node
        .as_ref()
        .and_then(|n| n.installed_dir.clone())
        .unwrap_or_else(|| state.layout.node_current_link());
    let yarn = state.layout.yarn_dir();
    // What the folder asks a version of (phase 22): outside a site, the PHP
    // too; a Bun or a Deno fixed by version, instead of the active one.
    let asked = |runtime| {
        p.versions
            .iter()
            .find(|e| e.runtime == runtime)
            .and_then(|e| e.dir.as_deref())
    };
    let mut dirs: Vec<&Path> = Vec::new();
    let php = match &p.site {
        Some(s) => s.php_dir.as_deref(),
        None => asked(Runtime::Php),
    };
    if let Some(php) = php {
        dirs.push(php);
    }
    // The launchers of Yarn before the Node of the project (Corepack's
    // shims, if any, never win: phase 19).
    if p.package_manager.as_deref() == Some("yarn") && yarn.is_dir() {
        dirs.push(&yarn);
    }
    // Bun and Deno run from their own folders, also before the Node.
    let bun = state.layout.bun_current_link();
    let deno = state.layout.deno_current_link();
    let pm = p.package_manager.as_deref();
    match asked(Runtime::Bun) {
        Some(dir) => dirs.push(dir),
        None if pm == Some("bun") && bun.exists() => dirs.push(&bun),
        None => {}
    }
    match asked(Runtime::Deno) {
        Some(dir) => dirs.push(dir),
        None if pm == Some("deno") && deno.exists() => dirs.push(&deno),
        None => {}
    }
    dirs.push(&node);
    let mut notes = Vec::new();
    if let Some(n) = &p.node {
        notes.push(match &n.installed {
            Some(v) => tr!(
                i18n::t().terminal.wants_node,
                wants = n.wants,
                file = n.file,
                version = v
            ),
            None => tr!(
                i18n::t().terminal.wants_node_missing,
                wants = n.wants,
                file = n.file
            ),
        });
    }
    let title = format!("{} · {cmd}", p.name);
    crate::actions::open_terminal_with(&dirs, &title, &notes, &cmd, &p.folder)
}

/// `docker compose up -d` or `docker compose stop` (phase 25) in a terminal
/// in the folder of a project with a Compose file, so the output shows (a
/// pull can take minutes). Workbench never runs `down`.
#[tauri::command]
pub fn run_project_compose(
    state: State<'_, AppState>,
    dir: String,
    up: bool,
) -> Result<(), String> {
    use workbench_core::clis::{self, detect::DetectEnv, docker::ComposeAction};
    let p = project(&state, &dir)?;
    if p.compose.is_none() {
        return Err(i18n::t().errors.no_compose.clone());
    }
    let de = DetectEnv {
        layout: &state.layout,
        user: &state.user,
        system: &state.system,
        runner: &RealRunner,
        run_versions: false,
    };
    let exe = clis::find("docker")
        .and_then(|c| clis::account_exe(&clis::detect(&de, c)))
        .ok_or_else(|| i18n::t().errors.no_docker.clone())?;
    let bin = exe.parent().unwrap_or(Path::new("."));
    let action = if up {
        ComposeAction::Up
    } else {
        ComposeAction::Stop
    };
    let cmd = action.command_line();
    let title = format!("{} · {cmd}", p.name);
    crate::actions::open_terminal_with(&[bin], &title, &[], &cmd, &p.folder)
}

/// A Python project: a terminal in its folder with the version it asks for
/// (else the active one) and its venv first in the PATH (`VIRTUAL_ENV` set),
/// running its dev command when it has one (Django).
fn run_python(
    state: &AppState,
    p: &workbench_core::projects::Project,
    py: &workbench_core::projects::ProjectPython,
) -> Result<(), String> {
    let found = workbench_core::tools::discover(&state.layout, workbench_core::tools::Tool::Python)
        .map_err(|e| e.to_string())?;
    let install = match &py.installed_name {
        Some(n) => found.installs.iter().find(|i| &i.name == n).cloned(),
        None => workbench_core::tools::active(&state.layout, &found)
            .map_err(|e| e.to_string())?
            .install()
            .cloned(),
    }
    .ok_or_else(|| i18n::t().errors.no_python.clone())?;
    let mut notes = Vec::new();
    if let (Some(w), Some(f)) = (&py.wants, &py.file) {
        notes.push(match &py.installed {
            Some(v) => tr!(
                i18n::t().terminal.wants_python,
                wants = w,
                file = f,
                version = v
            ),
            None => tr!(i18n::t().terminal.wants_python_missing, wants = w, file = f),
        });
    }
    let venv = py.venvs.iter().find(|v| {
        !matches!(
            v.state,
            workbench_core::projects::python_project::Home::Broken
        )
    });
    let mut extra = Vec::new();
    let mut check = String::new();
    if let Some(v) = venv {
        extra.push(v.dir.join("Scripts"));
        check.push_str(&format!(
            "$env:VIRTUAL_ENV = '{}'\r\n",
            v.dir.display().to_string().replace('\'', "''")
        ));
        notes.push(format!("venv: {}", v.dir.display()));
    }
    check.push_str("python -V");
    if let Some(cmd) = &p.dev_command {
        check.push_str("\r\n");
        check.push_str(cmd);
    }
    let scripts = install.dir.join("Scripts");
    let uv = state.layout.uv_current_link();
    let mut dirs: Vec<&Path> = extra.iter().map(PathBuf::as_path).collect();
    dirs.push(&install.dir);
    dirs.push(&scripts);
    if uv.exists() {
        dirs.push(&uv);
    }
    let title = match &p.dev_command {
        Some(cmd) => format!("{} · {cmd}", p.name),
        None => format!("{} · Python {}", p.name, install.version),
    };
    crate::actions::open_terminal_with(&dirs, &title, &notes, &check, &p.folder)
}

// ---------------------------------------------------------------- delete

/// What the tray does for "Excluir projeto".
struct AppDeleteHost<'a> {
    app: &'a AppHandle,
    layout: &'a Layout,
    /// The superuser password given by the window (else the remembered one).
    password: Option<String>,
}

impl DeleteHost for AppDeleteHost<'_> {
    fn stop_share(&self, site: &str) -> workbench_core::Result<()> {
        if let Some(sup) = self.app.state::<AppState>().supervisor.get() {
            share::stop(self.layout, &RealRunner, sup, site)?;
        }
        Ok(())
    }

    fn drop_database(
        &self,
        db: &DeleteDb,
        backup: bool,
        user: bool,
        line: &dyn Fn(&str),
    ) -> workbench_core::Result<Option<PathBuf>> {
        let layout = self.layout;
        let engine = db.engine;
        let fail = |message: String| workbench_core::Error::Service {
            name: engine.label().into(),
            message,
        };
        let pw = crate::databases::password(layout, engine, self.password.clone()).map_err(fail)?;
        crate::databases::with_admin(layout, engine, pw.as_ref(), |admin| {
            let dir = if backup {
                Some(db::backup_one(admin, layout, &db.name, line)?)
            } else {
                None
            };
            db::drop_database(admin, &db.name)?;
            if user && let Some(u) = &db.user {
                db::drop_user(admin, u)?;
            }
            Ok(dir)
        })
        .map_err(fail)
    }

    fn apply_sites(&self) -> workbench_core::Result<()> {
        let sup = self.app.state::<AppState>().supervisor.get().cloned();
        web::apply_and_reload(self.layout, &RealRunner, sup.as_ref())?;
        let _ = self.app.emit(crate::services::SERVICES_CHANGED, ());
        Ok(())
    }
}

/// Whether the server has the database, with `password` (else the
/// remembered one); `None` when it cannot look (stopped, no password).
fn database_exists(layout: &Layout, db: &DeleteDb, password: Option<String>) -> Option<bool> {
    let pw = crate::databases::password(layout, db.engine, password)
        .ok()
        .flatten()?;
    crate::databases::with_admin(layout, db.engine, Some(&pw), db::list)
        .ok()
        .map(|l| l.iter().any(|d| d.name == db.name))
}

/// What deleting a project would do (nothing is written).
#[tauri::command]
pub async fn plan_project_delete(
    state: State<'_, AppState>,
    dir: String,
) -> Result<DeletePlan, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let mut plan = delete::plan(
            &layout,
            Path::new(&dir),
            &workbench_core::install::download::recycle_bin_limit,
        )
        .map_err(err)?;
        if let Some(db) = plan.database.as_mut() {
            db.exists = database_exists(&layout, db, None);
        }
        Ok(plan)
    })
    .await
}

/// Queues the deletion of a project (planned again when it runs).
#[tauri::command]
pub fn start_project_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    dir: String,
    options: DeleteOptions,
    password: Option<String>,
) -> Result<Job, String> {
    let p = project(&state, &dir)?;
    let job = state.jobs.push(Work::DeleteProject {
        folder: p.folder,
        name: p.name,
        options,
        password,
    })?;
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
    Ok(job)
}

/// Runs the deletion in the queue.
pub fn run_delete(
    app: &AppHandle,
    folder: &Path,
    options: DeleteOptions,
    password: Option<String>,
    progress: &dyn workbench_core::install::download::Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let layout = &state.layout;
    let mut plan = delete::plan(
        layout,
        folder,
        &workbench_core::install::download::recycle_bin_limit,
    )?;
    if options.database
        && let Some(db) = plan.database.as_mut()
    {
        // Already gone (dropped by hand): nothing to drop. Not known (the
        // password is asked): the drop says why.
        db.exists = database_exists(layout, db, password.clone());
    }
    let host = AppDeleteHost {
        app,
        layout,
        password,
    };
    let o = delete::apply(
        layout,
        &plan,
        options,
        &host,
        &workbench_core::install::download::RecycleBin,
        progress,
    );
    crate::tray::refresh(app);
    let o = o?;
    let mut messages = Vec::new();
    if o.database_dropped
        && let Some(db) = &plan.database
    {
        messages.push(match (&db.user, o.user_dropped) {
            (Some(u), true) => tr!(
                i18n::t().jobs.db_deleted_user,
                engine = db.engine.label(),
                name = db.name,
                user = u
            ),
            _ => tr!(
                i18n::t().jobs.db_deleted,
                engine = db.engine.label(),
                name = db.name
            ),
        });
    }
    messages.extend(o.notes);
    Ok(JobOutcome {
        new_folder: Some(plan.folder.display().to_string()),
        db_file: o.backup.map(|b| b.display().to_string()),
        db_messages: messages,
        ..JobOutcome::default()
    })
}

/// The change of the `.workbench.json` of a project, with its diff (phase
/// 22). Nothing is written.
#[tauri::command]
pub fn plan_project_pin(
    state: State<'_, AppState>,
    dir: String,
    changes: BTreeMap<Runtime, Option<String>>,
) -> Result<PinPlan, String> {
    let p = project(&state, &dir)?;
    versions::plan_pin(&state.layout, &p.folder, &changes).map_err(err)
}

/// Writes what [`plan_project_pin`] showed: refused when the result would
/// not be the same text.
#[tauri::command]
pub fn apply_project_pin(
    state: State<'_, AppState>,
    dir: String,
    changes: BTreeMap<Runtime, Option<String>>,
    expected: String,
) -> Result<(), String> {
    let p = project(&state, &dir)?;
    let plan = versions::plan_pin(&state.layout, &p.folder, &changes).map_err(err)?;
    if plan.after != expected {
        return Err(i18n::t().errors.pin_changed.clone());
    }
    versions::apply_pin(&state.layout, &plan).map_err(err)?;
    Ok(())
}

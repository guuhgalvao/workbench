//! Commands of the Node and pnpm screens (phase 7): their versions, the
//! catalog, the queue, updates, removal, terminals and the project
//! detection. As everywhere in the app, the page sends version names (and,
//! for a project, the folder the user picked); plans are kept here and the
//! "apply" commands use exactly the plan that was shown.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use workbench_core::appsettings;
use workbench_core::install::download::{DirFetcher, HttpFetcher, RecycleBin};
use workbench_core::integration::{self, Leftovers, java_env};
use workbench_core::php::catalog::Refresh;
use workbench_core::php::install::UpdateOptions;
use workbench_core::php::remove::RemovePlan;
use workbench_core::platform::winapi;
use workbench_core::projects::node_project::{self, Resolution};
use workbench_core::tools::packages::{self, Package};
use workbench_core::tools::{self, Tool, ToolCatalog, ToolEntry, ToolInstall, ToolUpdatePlan};

use crate::actions;
use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, JobStatus, Work};
use crate::profile::SETTINGS_CHANGED;
use crate::state::{AppState, Snapshot, lock, snapshot};
use crate::tr;
use crate::tray;

const CATALOG_MAX_AGE: Duration = Duration::from_secs(12 * 3600);

fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

fn load_catalog(state: &AppState, t: Tool, refresh: Refresh) -> Result<ToolCatalog, String> {
    let fetcher = HttpFetcher::new().map_err(err)?;
    tools::load_catalog(&state.layout, t, &fetcher, refresh).map_err(err)
}

fn cached_catalog(state: &AppState, t: Tool) -> Result<ToolCatalog, String> {
    let none = DirFetcher {
        dir: PathBuf::new(),
    };
    tools::load_catalog(&state.layout, t, &none, Refresh::Never).map_err(err)
}

fn install_by_name(state: &AppState, t: Tool, name: &str) -> Result<ToolInstall, String> {
    tools::discover(&state.layout, t)
        .map_err(err)?
        .installs
        .into_iter()
        .find(|i| i.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| {
            tr!(
                i18n::t().errors.tool_not_in_bin,
                name = name,
                tool = t.key()
            )
        })
}

/// A newer patch for an installed version.
#[derive(Debug, Serialize)]
pub struct ToolUpdateHint {
    pub from: String,
    pub to: String,
    pub version: String,
}

#[derive(Debug, Serialize)]
pub struct ToolCatalogView {
    pub entries: Vec<ToolEntry>,
    pub fetched_at: Option<String>,
    pub error: Option<String>,
    pub updates: Vec<ToolUpdateHint>,
    /// The packages still in `data\downloads`.
    pub packages: Vec<Package>,
}

/// The versions available for download, with their state on this PC.
#[tauri::command]
pub async fn get_tool_catalog(
    state: State<'_, AppState>,
    tool: Tool,
    refresh: bool,
    offline: bool,
) -> Result<ToolCatalogView, String> {
    let policy = if offline {
        Refresh::Never
    } else if refresh {
        Refresh::Always
    } else {
        Refresh::IfOlder(CATALOG_MAX_AGE)
    };
    let (c, error) = match load_catalog(&state, tool, policy) {
        Ok(c) => {
            let e = c.refresh_error.clone();
            (c, e)
        }
        Err(e) => (cached_catalog(&state, tool)?, Some(e)),
    };
    let found = tools::discover(&state.layout, tool).map_err(err)?;
    let active = tools::active(&state.layout, &found)
        .map_err(err)?
        .install()
        .map(|i| i.name.clone());
    let entries = tools::entries(&c, &state.layout, &found, active.as_deref()).map_err(err)?;
    let updates = found
        .installs
        .iter()
        .filter_map(|i| {
            let r = c.latest_patch(&i.version)?;
            let installed = found
                .installs
                .iter()
                .any(|x| x.name.eq_ignore_ascii_case(&r.name));
            (!installed).then(|| ToolUpdateHint {
                from: i.name.clone(),
                to: r.name.clone(),
                version: r.version.to_string(),
            })
        })
        .collect();
    Ok(ToolCatalogView {
        packages: packages::list(&state.layout, tool.key()),
        entries,
        fetched_at: c.fetched_at,
        error,
        updates,
    })
}

/// Points `bin\<tool>\current` at an installed version.
#[tauri::command]
pub fn use_tool_version(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
) -> Result<Snapshot, String> {
    if tool == Tool::Mysql {
        crate::services::refuse_while_mysql_runs(&state)?;
        let to = install_by_name(&state, tool, &name)?;
        if let Some(d) = workbench_core::tools::mysql::data_version(
            &state
                .layout
                .mysql_data_dir(workbench_core::tools::mysql::SERIES),
        ) && to.version < d
        {
            return Err(tr!(
                i18n::t().errors.mysql_older,
                data = d,
                version = to.version
            ));
        }
    }
    tools::use_version(&state.layout, tool, &name).map_err(err)?;
    tray::refresh(&app);
    snapshot(&state).map_err(err)
}

fn changed(app: &AppHandle, state: &AppState) {
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
}

/// Queues the install of a version of the (cached) catalog.
#[tauri::command]
pub fn install_tool_version(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
) -> Result<Job, String> {
    let c = cached_catalog(&state, tool)?;
    let plan = tools::plan_install(&state.layout, &c, &name).map_err(err)?;
    let job = state.jobs.push(Work::ToolInstall(plan))?;
    changed(&app, &state);
    Ok(job)
}

/// Plans the update of an installed version (`None`: up to date).
#[tauri::command]
pub async fn plan_tool_update(
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
) -> Result<Option<ToolUpdatePlan>, String> {
    let from = install_by_name(&state, tool, &name)?;
    let c = cached_catalog(&state, tool)?;
    let plan = tools::plan_update(&state.layout, &c, &from).map_err(err)?;
    *lock(&state.pending_tool_update) = plan.clone();
    Ok(plan)
}

/// Queues the planned update.
#[tauri::command]
pub fn apply_tool_update(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
    use_new: bool,
    remove_old: bool,
) -> Result<Job, String> {
    let plan = lock(&state.pending_tool_update)
        .take()
        .filter(|p| p.tool == tool && p.from.eq_ignore_ascii_case(&name))
        .ok_or_else(|| i18n::t().errors.update_expired.clone())?;
    if remove_old && plan.active && !use_new {
        return Err(i18n::t().errors.old_is_active.clone());
    }
    if tool == Tool::Mysql && use_new {
        crate::services::refuse_while_mysql_runs(&state)?;
    }
    let job = state.jobs.push(Work::ToolUpdate {
        plan,
        opts: UpdateOptions {
            use_new,
            remove_old,
        },
    })?;
    changed(&app, &state);
    Ok(job)
}

/// A removal plan with what goes along with it.
#[derive(Serialize)]
pub struct ToolRemovePlan {
    #[serde(flatten)]
    plan: RemovePlan,
    leftovers: Leftovers,
}

/// Plans moving a version to the Recycle Bin (refuses the active one, unless
/// it is the only version of an optional tool).
#[tauri::command]
pub async fn plan_tool_remove(
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
) -> Result<ToolRemovePlan, String> {
    let plan = tools::plan_remove(&state.layout, tool, &name).map_err(err)?;
    let leftovers =
        integration::plan_leftovers(&state.layout, tool, &plan, &state.user).map_err(err)?;
    *lock(&state.pending_tool_remove) = Some((tool, plan.clone()));
    Ok(ToolRemovePlan { plan, leftovers })
}

/// Moves the planned version to the Recycle Bin (on its own thread, for COM).
#[tauri::command]
pub async fn apply_tool_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
    keep_package: bool,
) -> Result<(), String> {
    let (t, plan) = lock(&state.pending_tool_remove)
        .take()
        .filter(|(t, p)| *t == tool && p.name.eq_ignore_ascii_case(&name))
        .ok_or_else(|| i18n::t().errors.remove_expired.clone())?;
    if state.jobs.list().iter().any(|j| {
        j.from.as_deref() == Some(plan.name.as_str())
            && matches!(j.status, JobStatus::Queued | JobStatus::Running)
    }) {
        return Err(i18n::t().errors.being_updated.clone());
    }
    let layout = state.layout.clone();
    let key = state.user.clone();
    let result = std::thread::spawn(move || {
        let done = integration::remove_version(&layout, t, &plan, &key, &RecycleBin)?;
        if !keep_package {
            packages::delete(&layout, t.key(), &plan.name);
        }
        Ok::<_, workbench_core::Error>(done)
    })
    .join()
    .map_err(|_| i18n::t().errors.remove_failed.clone())?;
    tray::refresh(&app);
    let done = result.map_err(err)?;
    if !done.vars.is_empty() && !state.user.is_test() {
        winapi::broadcast_environment_change().map_err(err)?;
    }
    if done.default_manager {
        let settings = appsettings::load(&state.layout).unwrap_or_default();
        let _ = app.emit(SETTINGS_CHANGED, &settings);
    }
    Ok(())
}

/// Deletes for good the downloaded package of a version (`php` or a tool).
#[tauri::command]
pub async fn delete_package(
    state: State<'_, AppState>,
    key: String,
    name: String,
) -> Result<(), String> {
    packages::delete(&state.layout, &key, &name);
    if packages::size(&state.layout, &key, &name) > 0 {
        return Err(i18n::t().errors.package_in_use.clone());
    }
    Ok(())
}

#[tauri::command]
pub fn open_tool_folder(
    state: State<'_, AppState>,
    tool: Tool,
    name: String,
) -> Result<(), String> {
    actions::open_folder(&install_by_name(&state, tool, &name)?.dir)
}

/// The folders the Node and pnpm screens show (read-only).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPaths {
    pub npm_cache: PathBuf,
    pub pnpm_home: PathBuf,
    pub pnpm_store: PathBuf,
    pub pnpm_cache: PathBuf,
    pub pnpm_state: PathBuf,
    /// Phase 14: `PIP_CACHE_DIR`, `PYTHONUSERBASE` and the folders of uv.
    pub pip_cache: PathBuf,
    pub python_user_base: PathBuf,
    pub uv_cache: PathBuf,
    pub uv_python: PathBuf,
    pub uv_tools: PathBuf,
    pub uv_tool_bin: PathBuf,
    /// Phase 19: Yarn 1 (`cache`, `global`), Yarn 2+ (`berry`), Bun and Deno.
    pub yarn_cache: PathBuf,
    pub yarn_global: PathBuf,
    pub yarn_berry: PathBuf,
    pub yarn_global_bin: PathBuf,
    pub bun_home: PathBuf,
    pub bun_cache: PathBuf,
    pub bun_global_bin: PathBuf,
    pub deno_home: PathBuf,
    pub deno_cache: PathBuf,
    pub deno_global_bin: PathBuf,
}

#[tauri::command]
pub fn get_tool_paths(state: State<'_, AppState>) -> ToolPaths {
    let l = &state.layout;
    ToolPaths {
        npm_cache: l.npm_cache(),
        pnpm_home: l.pnpm_home(),
        pnpm_store: l.pnpm_home().join("store"),
        pnpm_cache: l.pnpm_cache(),
        pnpm_state: l.pnpm_state(),
        pip_cache: l.pip_cache(),
        python_user_base: l.python_user_base(),
        uv_cache: l.uv_cache(),
        uv_python: l.uv_python_dir(),
        uv_tools: l.uv_tool_dir(),
        uv_tool_bin: l.uv_tool_bin(),
        yarn_cache: l.yarn_cache(),
        yarn_global: l.yarn_global(),
        yarn_berry: l.yarn_berry(),
        yarn_global_bin: l.yarn_global_bin(),
        bun_home: l.bun_home(),
        bun_cache: l.bun_cache(),
        bun_global_bin: l.bun_global_bin(),
        deno_home: l.deno_home(),
        deno_cache: l.deno_cache(),
        deno_global_bin: l.deno_global_bin(),
    }
}

/// What the screen Java shows besides the versions (phase 20), read only:
/// `JAVA_HOME`, the Android SDK, the Gradle folder and the running `java.exe`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaView {
    pub env: java_env::JavaEnv,
    pub processes: Vec<java_env::JavaProcess>,
    /// Bytes of `caches`, `wrapper\\dists` and `jdks`, only when asked.
    pub gradle_sizes: Option<[u64; 3]>,
}

#[tauri::command]
pub async fn get_java_env(state: State<'_, AppState>, sizes: bool) -> Result<JavaView, String> {
    let home = java_env::profile_home(&state.layout, state.home.as_deref());
    let env = java_env::read(&state.layout, &state.user, &state.system, &home);
    let processes = java_env::processes(&home);
    let gradle_sizes = sizes.then(|| java_env::gradle_sizes(&env.gradle));
    Ok(JavaView {
        env,
        processes,
        gradle_sizes,
    })
}

fn default_start(state: &AppState) -> PathBuf {
    let apps = state.layout.root.join("apps");
    if apps.is_dir() {
        apps
    } else {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| state.layout.root.clone())
    }
}

fn node_terminal(
    state: &AppState,
    install: &ToolInstall,
    notes: &[String],
    start: &Path,
) -> Result<(), String> {
    let pnpm = state.layout.pnpm_current_link();
    let mut dirs: Vec<&Path> = vec![&install.dir];
    if pnpm.exists() {
        dirs.push(&pnpm);
    }
    actions::open_terminal_with(
        &dirs,
        &format!("Node {}", install.version),
        notes,
        "node -v; npm -v",
        start,
    )
}

/// The venvs of the projects that use this Python version (shown before it
/// goes to the Recycle Bin; nothing refuses).
#[tauri::command]
pub async fn python_venvs_using(
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<workbench_core::projects::python_project::Venv>, String> {
    let i = install_by_name(&state, Tool::Python, &name)?;
    let projects = workbench_core::projects::dirs(&state.layout).map_err(err)?;
    Ok(workbench_core::projects::python_project::venvs_using(
        &state.layout,
        &i.dir,
        &projects,
    ))
}

/// A terminal with this Python version (the folder and its `Scripts`), and
/// the active uv, first in the PATH of that session.
pub fn python_terminal(
    state: &AppState,
    install: &ToolInstall,
    notes: &[String],
    start: &Path,
    extra: &[PathBuf],
) -> Result<(), String> {
    let scripts = install.dir.join("Scripts");
    let uv = state.layout.uv_current_link();
    let mut dirs: Vec<&Path> = extra.iter().map(PathBuf::as_path).collect();
    dirs.push(&install.dir);
    dirs.push(&scripts);
    if uv.exists() {
        dirs.push(&uv);
    }
    actions::open_terminal_with(
        &dirs,
        &format!("Python {}", install.version),
        notes,
        "python -V; pip -V",
        start,
    )
}

/// A terminal with this Node (or, with `tool`, Python) version first in the
/// PATH of that session.
#[tauri::command]
pub fn open_tool_terminal(
    state: State<'_, AppState>,
    name: String,
    tool: Option<Tool>,
) -> Result<(), String> {
    match tool.unwrap_or(Tool::Node) {
        Tool::Python => {
            let i = install_by_name(&state, Tool::Python, &name)?;
            python_terminal(&state, &i, &[], &default_start(&state), &[])
        }
        Tool::Yarn => {
            // The launchers pick the Yarn of each project: the folder of
            // the version is not needed, only bin/yarn and a Node.
            install_by_name(&state, Tool::Yarn, &name)?;
            let node = state.layout.node_current_link();
            let yarn = state.layout.yarn_dir();
            let mut dirs: Vec<&Path> = vec![&yarn];
            if node.exists() {
                dirs.push(&node);
            }
            actions::open_terminal_with(
                &dirs,
                "Yarn",
                &[],
                "yarn --version",
                &default_start(&state),
            )
        }
        t @ (Tool::Bun | Tool::Deno) => {
            let i = install_by_name(&state, t, &name)?;
            let check = format!("{} --version", t.key());
            actions::open_terminal_with(
                &[i.dir.as_path()],
                &format!("{} {}", t.label(), i.version),
                &[],
                &check,
                &default_start(&state),
            )
        }
        Tool::Sqlite => {
            let i = install_by_name(&state, Tool::Sqlite, &name)?;
            actions::open_terminal_with(
                &[i.dir.as_path()],
                &format!("SQLite {}", i.version),
                &[],
                "sqlite3 -version",
                &default_start(&state),
            )
        }
        Tool::Java => {
            // `JAVA_HOME` in the session too: a tray opened before "Integrate
            // this PC" still has the environment of before.
            let i = install_by_name(&state, Tool::Java, &name)?;
            let bin = i.dir.join("bin");
            let home = i.dir.display().to_string().replace('\'', "''");
            actions::open_terminal_with(
                &[bin.as_path()],
                &format!("Java {}", i.version),
                &[],
                &format!("$env:JAVA_HOME = '{home}'\r\njava -version"),
                &default_start(&state),
            )
        }
        _ => {
            let i = install_by_name(&state, Tool::Node, &name)?;
            node_terminal(&state, &i, &[], &default_start(&state))
        }
    }
}

/// Which Yarn the launchers would run in a folder, and why (the screen
/// "Version per project"; the same answer as `wb yarn which --json`).
#[tauri::command]
pub fn yarn_which(state: State<'_, AppState>, dir: String) -> Result<serde_json::Value, String> {
    let dir = PathBuf::from(dir);
    if !dir.is_dir() {
        return Err(tr!(i18n::t().errors.not_a_folder, path = dir.display()));
    }
    Ok(
        match workbench_core::tools::yarn::resolve(&state.layout, &dir) {
            Ok(c) => serde_json::json!({ "folder": dir, "choice": c }),
            Err(e) => serde_json::json!({ "folder": dir, "refusal": e, "message": e.message() }),
        },
    )
}

/// The version a project asks for, as the screen shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub dir: PathBuf,
    /// `None` when no file asks for a version (the active one is used).
    pub resolution: Option<Resolution>,
}

fn project_view(state: &AppState, dir: &Path) -> Result<ProjectView, String> {
    if !dir.is_dir() {
        return Err(tr!(i18n::t().errors.not_a_folder, path = dir.display()));
    }
    let resolution = match node_project::detect(dir) {
        None => None,
        Some(spec) => {
            let found = tools::discover(&state.layout, Tool::Node).map_err(err)?;
            let cat = cached_catalog(state, Tool::Node).ok();
            Some(node_project::resolve(spec, &found, cat.as_ref()))
        }
    };
    Ok(ProjectView {
        dir: dir.to_path_buf(),
        resolution,
    })
}

/// Asks for a project folder and detects its Node version. `None` when the
/// picker was cancelled.
#[tauri::command]
pub async fn pick_project(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ProjectView>, String> {
    let owner = crate::picker::owner(&app);
    match crate::picker::pick(
        owner,
        i18n::t().pickers.project_folder.clone(),
        crate::picker::Pick::Folder,
    ) {
        None => Ok(None),
        Some(dir) => project_view(&state, &dir).map(Some),
    }
}

/// Detects the Node version of a folder again (after an install).
#[tauri::command]
pub fn detect_project(state: State<'_, AppState>, dir: String) -> Result<ProjectView, String> {
    project_view(&state, Path::new(&dir))
}

/// A terminal in the project folder with the detected version (or the one
/// given) first in the PATH of that session.
#[tauri::command]
pub fn open_project_terminal(
    state: State<'_, AppState>,
    dir: String,
    name: Option<String>,
) -> Result<(), String> {
    let view = project_view(&state, Path::new(&dir))?;
    let found = tools::discover(&state.layout, Tool::Node).map_err(err)?;
    let (install, notes) = match (&name, &view.resolution) {
        (Some(n), _) => (install_by_name(&state, Tool::Node, n)?, Vec::new()),
        (None, Some(r)) => match &r.installed {
            Some(i) => (
                i.clone(),
                vec![tr!(
                    i18n::t().terminal.wants_node,
                    wants = r.spec.raw,
                    file = r
                        .spec
                        .file
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    version = i.version
                )],
            ),
            None => {
                return Err(tr!(i18n::t().errors.no_node_for, spec = r.spec.raw));
            }
        },
        (None, None) => {
            let a = tools::active(&state.layout, &found).map_err(err)?;
            let i = a
                .install()
                .cloned()
                .ok_or_else(|| i18n::t().errors.no_active_node.clone())?;
            (i, vec![i18n::t().terminal.no_wants.clone()])
        }
    };
    node_terminal(&state, &install, &notes, &view.dir)
}

/// What the Composer screen shows besides the versions (phase 18): the
/// global packages, the cache and the kinds and hosts of `auth.json`. Reads
/// only; no token ever leaves the core.
#[tauri::command]
pub fn get_composer_info(
    state: State<'_, AppState>,
) -> Result<workbench_core::tools::composer::ComposerInfo, String> {
    workbench_core::tools::composer::info(&state.layout).map_err(err)
}

//! Commands the window calls (`invoke`).

use std::io::Write as _;
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, State};
use workbench_core::doctor::{self, CheckStatus, DoctorEnv, Finding, Fix};
use workbench_core::install::download::{HttpFetcher, NoProgress, RecycleBin, Tools};
use workbench_core::integration::root_repair;
use workbench_core::integration::{self, IntegrateOptions, IntegratePlan, layout_migrate};
use workbench_core::php;
use workbench_core::php::discovery::{self, PhpInstall};
use workbench_core::php::install::RealPhp;
use workbench_core::php::overrides;
use workbench_core::php::profile::{self, BuildReport, PhpModuleProbe};
use workbench_core::platform::autostart::{self, Autostart};
use workbench_core::platform::userpath::{self, PathEdit};
use workbench_core::shell::ShellEnv;
use workbench_core::{platform::vcredist, platform::winapi};

use crate::accent::{self, Accent};
use crate::actions;
use crate::i18n;
use crate::state::{AppState, PendingFix, Snapshot, lock, snapshot};
use crate::tr;
use crate::tray;

fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

/// What the tray menu shows: builds, the active one and the integration.
#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> Result<Snapshot, String> {
    snapshot(&state).map_err(err)
}

/// Switches the active build (folder name or version query), then refreshes
/// the tray menu.
#[tauri::command]
pub fn use_version(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Snapshot, String> {
    php::use_version(&state.layout, &name).map_err(err)?;
    crate::services::web_changed(&app);
    tray::refresh(&app);
    snapshot(&state).map_err(err)
}

/// The `wb doctor` checks, grouped. Runs `php -n -m` per build, so it is async.
#[tauri::command]
pub async fn doctor(state: State<'_, AppState>) -> Result<Vec<CheckStatus>, String> {
    let vc = vcredist::installed_x64().map_err(err)?;
    let git_global = state.git_env().ok().map(|e| e.global);
    let host = doctor::host_for(&state.layout, state.run.clone());
    let areas = state.areas();
    Ok(doctor::report_for(
        &DoctorEnv {
            layout: &state.layout,
            user: state.user.clone(),
            system: state.system.clone(),
            vc,
            probe: &PhpModuleProbe,
            git_global: git_global.as_deref(),
        },
        host.as_ref(),
        &areas,
    ))
}

/// The conflicts of the dashboard (`wb conflicts`): quick, so no PHP, no
/// Nginx and no network.
#[tauri::command]
pub async fn get_conflicts(state: State<'_, AppState>) -> Result<Vec<Finding>, String> {
    let layout = state.layout.clone();
    let user = state.user.clone();
    let system = state.system.clone();
    let host = doctor::host_for(&layout, state.run.clone());
    let areas = state.areas();
    crate::services::blocking(move || {
        Ok(doctor::scan_for(
            &DoctorEnv {
                layout: &layout,
                user,
                system,
                vc: None,
                probe: &PhpModuleProbe,
                git_global: None,
            },
            host.as_ref(),
            &areas,
        ))
    })
    .await
}

/// A build by its exact folder name (never a path from the page).
fn install(state: &AppState, name: &str) -> Result<PhpInstall, String> {
    discovery::discover(&state.layout)
        .map_err(err)?
        .installs
        .into_iter()
        .find(|i| i.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| tr!(i18n::t().errors.php_not_in_bin, name = name))
}

#[derive(Debug, Serialize)]
pub struct BuildDetails {
    pub name: String,
    pub dir: PathBuf,
    pub ini: PathBuf,
    /// Comparison with the profile; `None` when it could not be made.
    pub report: Option<BuildReport>,
    /// Why there is no report (profile missing or invalid, probe failed).
    pub report_error: Option<String>,
}

/// The expanded version card: folder, php.ini and extensions vs the profile.
#[tauri::command]
pub async fn get_build_details(
    state: State<'_, AppState>,
    name: String,
) -> Result<BuildDetails, String> {
    let i = install(&state, &name)?;
    // Against the build's profile + override (its own items are not deviations).
    let report = overrides::load_effective(&state.layout, &i)
        .and_then(|e| profile::build_report(&e.profile, &state.layout, &i, &PhpModuleProbe));
    let (report, report_error) = match report {
        Ok(r) => (Some(r), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Ok(BuildDetails {
        name: i.name.clone(),
        dir: i.dir.clone(),
        ini: i.ini(),
        report,
        report_error,
    })
}

#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, name: String) -> Result<(), String> {
    actions::open_folder(&install(&state, &name)?.dir)
}

#[tauri::command]
pub fn edit_ini(state: State<'_, AppState>, name: String) -> Result<(), String> {
    actions::edit_ini(&install(&state, &name)?)
}

#[tauri::command]
pub fn open_terminal(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let i = install(&state, &name)?;
    let apps = state.layout.root.join("apps");
    let start = if apps.is_dir() {
        apps
    } else {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| state.layout.root.clone())
    };
    actions::open_terminal(&i, &start)
}

// ------------------------------------------------------------------- fixes

/// The plan shown before a fix is applied.
#[derive(Debug, Serialize)]
#[serde(tag = "fix", rename_all = "kebab-case")]
pub enum FixPlan {
    AddCurrentToUserPath {
        plan: PathEdit,
        noop: bool,
        backup_dir: PathBuf,
    },
    Integrate {
        plan: Box<IntegratePlan>,
        noop: bool,
        backup_dir: PathBuf,
        composer_home: PathBuf,
        current_link: PathBuf,
    },
    MigrateNvm {
        plan: workbench_core::tools::nvm::MigratePlan,
        noop: bool,
        backup_dir: PathBuf,
        archive_dir: PathBuf,
        system_script: &'static str,
    },
    MigrateComposer {
        plan: Option<workbench_core::tools::composer::MigratePlan>,
        noop: bool,
        backup_dir: PathBuf,
    },
    /// The settings of Workbench for the Git: `hunks` is the masked diff of
    /// `etcgitgitconfig`; the `[include]` goes in `include_in`.
    RepairGit {
        path: PathBuf,
        hunks: Vec<workbench_core::util::textdiff::Hunk>,
        include_in: Option<PathBuf>,
        noop: bool,
        backup_dir: PathBuf,
    },
    RepairRoot {
        plan: Box<root_repair::RepairPlan>,
        noop: bool,
        backup_dir: PathBuf,
    },
    MigrateLayout {
        plan: Box<layout_migrate::LayoutPlan>,
        noop: bool,
        backup_dir: PathBuf,
    },
}

/// The stand-alone pnpm folder (`%LOCALAPPDATA%\pnpm`).
fn legacy_pnpm() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("pnpm"))
}

/// Plans a fix (read-only) and keeps the plan for [`apply_fix`]. Async:
/// the layout migration runs `php -m` and may fetch PECL zips.
#[tauri::command]
pub async fn plan_fix(state: State<'_, AppState>, fix: Fix) -> Result<FixPlan, String> {
    let backup_dir = state.layout.backup_dir();
    let (pending, view) = match fix {
        Fix::AddCurrentToUserPath => {
            let plan = userpath::plan_ensure_current(&state.layout, &state.user).map_err(err)?;
            let noop = plan.is_noop();
            (
                PendingFix::Path(plan.clone()),
                FixPlan::AddCurrentToUserPath {
                    plan,
                    noop,
                    backup_dir,
                },
            )
        }
        Fix::Integrate => {
            let plan = integration::plan_integrate(&state.layout, &state.user, &state.system)
                .map_err(err)?;
            let noop = plan.is_noop();
            (
                PendingFix::Integrate(Box::new(plan.clone())),
                FixPlan::Integrate {
                    plan: Box::new(plan),
                    noop,
                    backup_dir,
                    composer_home: state.layout.composer_home(),
                    current_link: state.layout.current_link(),
                },
            )
        }
        Fix::MigrateNvm => {
            let plan = workbench_core::tools::nvm::plan(
                &state.layout,
                &state.user,
                &state.system,
                legacy_pnpm().as_deref(),
            )
            .map_err(err)?;
            let noop = plan.is_noop();
            (
                PendingFix::MigrateNvm(plan.clone()),
                FixPlan::MigrateNvm {
                    plan,
                    noop,
                    backup_dir,
                    archive_dir: state.layout.archive_dir(),
                    system_script: workbench_core::tools::nvm::SYSTEM_SCRIPT,
                },
            )
        }
        Fix::MigrateComposer => {
            let fetcher = HttpFetcher::new().map_err(err)?;
            let plan = workbench_core::tools::composer::plan_migrate(
                &state.layout,
                &workbench_core::platform::exec::RealRunner,
                &fetcher,
            )
            .map_err(err)?;
            let Some(plan) = plan else {
                return Ok(FixPlan::MigrateComposer {
                    plan: None,
                    noop: true,
                    backup_dir,
                });
            };
            (
                PendingFix::MigrateComposer(plan.clone()),
                FixPlan::MigrateComposer {
                    plan: Some(plan),
                    noop: false,
                    backup_dir,
                },
            )
        }
        Fix::RepairGit => {
            let plan = workbench_core::tools::git::plan_repair(
                &state.layout,
                workbench_core::tools::git::system::system_git_config().as_deref(),
            )
            .map_err(err)?;
            let noop = plan.is_noop();
            (
                PendingFix::RepairGit(plan.clone()),
                FixPlan::RepairGit {
                    path: plan.system.path.clone(),
                    hunks: plan.system.hunks.clone(),
                    include_in: plan.include_in.clone(),
                    noop,
                    backup_dir,
                },
            )
        }
        Fix::RepairRoot | Fix::IntegrateRootHere => {
            let env = ShellEnv::for_layout(&state.layout, state.home.as_deref()).ok();
            let keys = root_repair::Keys {
                user: &state.user,
                run: &state.run,
                shell: env.as_ref(),
            };
            let plan = match fix {
                Fix::RepairRoot => root_repair::plan_repair(
                    &state.layout,
                    &root_repair::Identity::current(),
                    None,
                    &keys,
                ),
                _ => root_repair::plan_integrate_here(&state.layout, &keys),
            }
            .map_err(err)?;
            let noop = plan.is_noop();
            (
                PendingFix::RepairRoot(Box::new(plan.clone())),
                FixPlan::RepairRoot {
                    plan: Box::new(plan),
                    noop,
                    backup_dir,
                },
            )
        }
        Fix::MigrateLayout => {
            let fetcher = HttpFetcher::new().map_err(err)?;
            let tools = Tools {
                fetcher: &fetcher,
                trash: &RecycleBin,
                progress: &NoProgress,
            };
            // The missing PECL zips are downloaded now, so the plan is exact.
            let plan = layout_migrate::plan(&state.layout, &state.user, &tools, &RealPhp, true)
                .map_err(err)?;
            let noop = plan.is_noop();
            (
                PendingFix::MigrateLayout(Box::new(plan.clone())),
                FixPlan::MigrateLayout {
                    plan: Box::new(plan),
                    noop,
                    backup_dir,
                },
            )
        }
    };
    *lock(&state.pending_fix) = Some(pending);
    Ok(view)
}

#[derive(Debug, Serialize)]
pub struct FixResult {
    /// Backup folder; `None` when nothing was written.
    pub backup: Option<PathBuf>,
}

/// Applies the plan made by [`plan_fix`] (with a backup), broadcasts the
/// change for real keys and refreshes the tray.
#[tauri::command]
pub async fn apply_fix(
    app: AppHandle,
    state: State<'_, AppState>,
    fix: Fix,
    version: Option<String>,
    replace_composer_home: bool,
    replace_others: Option<bool>,
) -> Result<FixResult, String> {
    let pending = lock(&state.pending_fix).take();
    let (backup, key) = match (fix, pending) {
        (Fix::AddCurrentToUserPath, Some(PendingFix::Path(edit))) => (
            userpath::apply(&state.layout, &edit).map_err(err)?,
            edit.key,
        ),
        (Fix::Integrate, Some(PendingFix::Integrate(plan))) => {
            // One checkbox in the window replaces every value that is not ours.
            let replace = if replace_others.unwrap_or(replace_composer_home) {
                plan.vars
                    .iter()
                    .filter(|v| !v.is_ours())
                    .map(|v| v.name.clone())
                    .collect()
            } else {
                Vec::new()
            };
            let out = integration::apply_integrate(
                &state.layout,
                &plan,
                &IntegrateOptions {
                    version,
                    replace_composer_home,
                    replace,
                    ..Default::default()
                },
            )
            .map_err(err)?;
            (out.backup, plan.path.key)
        }
        (Fix::MigrateNvm, Some(PendingFix::MigrateNvm(plan))) => {
            let out = workbench_core::tools::nvm::apply(&state.layout, &plan).map_err(err)?;
            let backup = if out.changed_environment() {
                out.backup
            } else {
                None
            };
            (backup, plan.path.key)
        }
        (Fix::MigrateComposer, Some(PendingFix::MigrateComposer(plan))) => {
            let out = workbench_core::tools::composer::apply_migrate(&state.layout, &plan)
                .map_err(err)?;
            // No registry write: nothing to broadcast.
            return {
                tray::refresh(&app);
                Ok(FixResult {
                    backup: Some(out.backup),
                })
            };
        }
        (Fix::RepairGit, Some(PendingFix::RepairGit(plan))) => {
            workbench_core::tools::git::apply_repair(&state.layout, &plan).map_err(err)?;
            // No registry write: nothing to broadcast.
            return {
                tray::refresh(&app);
                Ok(FixResult { backup: None })
            };
        }
        (Fix::RepairRoot | Fix::IntegrateRootHere, Some(PendingFix::RepairRoot(plan))) => {
            let env = ShellEnv::for_layout(&state.layout, state.home.as_deref()).ok();
            let keys = root_repair::Keys {
                user: &state.user,
                run: &state.run,
                shell: env.as_ref(),
            };
            let out = root_repair::apply(
                &state.layout,
                &plan,
                &keys,
                &workbench_core::platform::exec::RealRunner,
                &root_repair::Identity::current(),
            )
            .map_err(err)?;
            if out.changed_environment && !state.user.is_test() {
                winapi::broadcast_environment_change().map_err(err)?;
            }
            tray::refresh(&app);
            return Ok(FixResult { backup: out.backup });
        }
        (Fix::MigrateLayout, Some(PendingFix::MigrateLayout(plan))) => {
            let fetcher = HttpFetcher::new().map_err(err)?;
            let tools = Tools {
                fetcher: &fetcher,
                trash: &RecycleBin,
                progress: &NoProgress,
            };
            let out = layout_migrate::apply(&state.layout, &tools, &RealPhp, &plan).map_err(err)?;
            if out.apply_all.is_some() {
                let builds = discovery::discover(&state.layout)
                    .map(|f| f.installs.into_iter().map(|i| i.name).collect())
                    .unwrap_or_default();
                crate::services::php_ini_changed(&app, builds);
            }
            (Some(out.backup), plan.pending.key)
        }
        _ => return Err(i18n::t().errors.fix_expired.clone()),
    };
    if backup.is_some() && !key.is_test() {
        winapi::broadcast_environment_change().map_err(err)?;
    }
    tray::refresh(&app);
    Ok(FixResult { backup })
}

// --------------------------------------------------------------- settings

#[derive(Debug, Serialize)]
pub struct AutostartView {
    #[serde(flatten)]
    pub state: Autostart,
    /// The exe that "Iniciar com o Windows" starts.
    pub exe: PathBuf,
    /// The key (shown in the settings card).
    pub key: String,
}

fn autostart_view(state: &AppState) -> Result<AutostartView, String> {
    let exe = state.layout.workbench_exe();
    Ok(AutostartView {
        state: autostart::status(&state.run, &exe).map_err(err)?,
        exe,
        key: state.run.to_string(),
    })
}

#[tauri::command]
pub fn get_autostart(state: State<'_, AppState>) -> Result<AutostartView, String> {
    autostart_view(&state)
}

/// Turns "Iniciar com o Windows" on or off. A value that starts another
/// path is changed only with `replace` (confirmed in the window).
#[tauri::command]
pub fn set_autostart(
    state: State<'_, AppState>,
    on: bool,
    replace: bool,
) -> Result<AutostartView, String> {
    let exe = state.layout.workbench_exe();
    if on {
        autostart::enable(&state.run, &exe, replace).map_err(err)?;
    } else {
        autostart::disable(&state.run, &exe, replace).map_err(err)?;
    }
    autostart_view(&state)
}

#[derive(Debug, Serialize)]
pub struct AppInfo {
    pub version: &'static str,
    pub root: PathBuf,
    pub test: bool,
    pub last_open_ms: Option<u64>,
    /// The language in use (phase 17), and the one of Windows.
    pub language: &'static str,
    pub system_language: &'static str,
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        root: state.layout.root.clone(),
        test: state.is_test(),
        last_open_ms: *lock(&state.last_open_ms),
        language: crate::i18n::current(),
        system_language: crate::i18n::system(),
    }
}

#[tauri::command]
pub fn get_accent() -> Result<Accent, String> {
    accent::read()
}

/// Called by the page after its first paint: shows the window, created
/// hidden (`window::reveal`).
#[tauri::command]
pub fn show_window(app: tauri::AppHandle) {
    crate::window::reveal(&app);
}

/// Called by the page after its first render with data: records the time
/// since "open" (also in `data\logs\workbench-window.log`, for the
/// measurements).
#[tauri::command]
pub fn window_ready(state: State<'_, AppState>) -> Option<u64> {
    let started = lock(&state.window_started).take()?;
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    *lock(&state.last_open_ms) = Some(ms);
    if state.layout.logs_dir().is_dir()
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(state.layout.window_log())
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "{secs} open_ms={ms}");
    }
    Some(ms)
}

/// The root of this window: the group of the settings.
#[derive(Debug, Serialize)]
pub struct RootView {
    pub root: PathBuf,
    pub integrated: Option<PathBuf>,
    pub status: root_repair::Status,
}

#[tauri::command]
pub fn get_root(state: State<'_, AppState>) -> RootView {
    RootView {
        root: state.layout.root.clone(),
        integrated: root_repair::integrated_root(&state.user),
        status: root_repair::status(&state.layout, &root_repair::Identity::current()),
    }
}

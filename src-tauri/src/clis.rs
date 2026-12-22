//! The screen "CLIs" (phase 25): the CLIs Workbench installs (one version
//! each) and the ones it only detects. The core reads them
//! (`workbench_core::clis`); here they are listed, queued and removed.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use workbench_core::appsettings::features::Area;
use workbench_core::clis::{
    self, AccountView, Catalog, Cli, Found, Installed, LatestView, RemovePlan, detect::DetectEnv,
};
use workbench_core::install::download::{DirFetcher, HttpFetcher, RecycleBin};
use workbench_core::integration;
use workbench_core::php::catalog::Refresh;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::winapi;

use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, JobStatus, Work};
use crate::state::AppState;
use crate::tr;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn find(id: &str) -> Result<&'static Cli, String> {
    clis::find(id).ok_or_else(|| tr!(i18n::t().errors.cli_unknown, id = id))
}

fn refuse_off(state: &AppState) -> Result<(), String> {
    if state.areas().is_on(Area::Clis) {
        Ok(())
    } else {
        Err(tr!(i18n::t().errors.feature_off, area = Area::Clis.key()))
    }
}

/// One CLI on the screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliView {
    pub id: String,
    pub label: String,
    pub link: String,
    pub managed: bool,
    /// The version of Workbench (`bin\<id>\current`).
    pub installed: Option<Installed>,
    /// The user PATH entry of a managed one, and whether it is there.
    pub path_entry: Option<String>,
    pub path_ok: bool,
    pub found: Vec<Found>,
    /// It has an account to read, and reading it asks a server.
    pub account: bool,
    pub account_network: bool,
    /// The newest version of one only detected can be looked for.
    pub latest: bool,
}

/// Every CLI: what Workbench installed and the copies on the PC. The version
/// commands that do not go to the network run (each with a time limit); the
/// rest is read from files.
#[tauri::command]
pub async fn get_clis(state: State<'_, AppState>) -> Result<Vec<CliView>, String> {
    if !state.areas().is_on(Area::Clis) {
        return Ok(Vec::new());
    }
    let (layout, user, system) = (
        state.layout.clone(),
        state.user.clone(),
        state.system.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let path = workbench_core::platform::env::read_path(&user)
            .map(|v| v.entries())
            .unwrap_or_default();
        let de = DetectEnv {
            layout: &layout,
            user: &user,
            system: &system,
            runner: &RealRunner,
            run_versions: true,
        };
        clis::all()
            .iter()
            .map(|c| {
                let entry = clis::path_entry(&layout, c);
                CliView {
                    id: c.id.clone(),
                    label: c.label.clone(),
                    link: c.link.clone(),
                    managed: c.managed.is_some(),
                    installed: clis::current(&layout, c),
                    path_ok: entry.as_ref().is_some_and(|e| {
                        workbench_core::platform::pathvar::position(&path, e).is_some()
                    }),
                    path_entry: entry.map(|e| e.display().to_string()),
                    found: clis::detect(&de, c),
                    account: c.account.is_some(),
                    account_network: c.account.as_ref().is_some_and(|a| a.network),
                    latest: c.latest.is_some(),
                }
            })
            .collect()
    })
    .await
    .map_err(err)
}

/// The account of a CLI: only the identity. One that asks a server runs only
/// with `network` (the person asked).
#[tauri::command]
pub async fn get_cli_account(
    state: State<'_, AppState>,
    id: String,
    network: bool,
) -> Result<AccountView, String> {
    refuse_off(&state)?;
    let c = find(&id)?;
    let (layout, user, system) = (
        state.layout.clone(),
        state.user.clone(),
        state.system.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let de = DetectEnv {
            layout: &layout,
            user: &user,
            system: &system,
            runner: &RealRunner,
            run_versions: false,
        };
        let exe: Option<PathBuf> = clis::account_exe(&clis::detect(&de, c));
        clis::account(&RealRunner, c, exe.as_deref(), network)
    })
    .await
    .map_err(err)
}

/// The versions of a managed CLI: the cache, or the network with `refresh`.
#[tauri::command]
pub async fn get_cli_catalog(
    state: State<'_, AppState>,
    id: String,
    refresh: bool,
) -> Result<Catalog, String> {
    let c = find(&id)?;
    let layout = state.layout.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if refresh {
            let fetcher = HttpFetcher::new().map_err(err)?;
            clis::catalog::load(
                &layout,
                c,
                &fetcher,
                Refresh::IfOlder(Duration::from_secs(60)),
            )
            .map_err(err)
        } else {
            let none = DirFetcher {
                dir: PathBuf::new(),
            };
            clis::catalog::load(&layout, c, &none, Refresh::Never).map_err(err)
        }
    })
    .await
    .map_err(err)?
}

/// Docker, only detected: the context, the engine (asked only through a
/// local pipe) and Compose. `None` without a `docker.exe`.
#[tauri::command]
pub async fn get_docker(
    state: State<'_, AppState>,
) -> Result<Option<clis::docker::Status>, String> {
    if !state.areas().is_on(Area::Clis) {
        return Ok(None);
    }
    let (layout, user, system) = (
        state.layout.clone(),
        state.user.clone(),
        state.system.clone(),
    );
    tauri::async_runtime::spawn_blocking(move || {
        let de = DetectEnv {
            layout: &layout,
            user: &user,
            system: &system,
            runner: &RealRunner,
            run_versions: false,
        };
        let exe = find("docker").map(|c| clis::account_exe(&clis::detect(&de, c)))?;
        Ok(exe.map(|e| clis::docker::status(&RealRunner, &e, &clis::docker::pipe_exists)))
    })
    .await
    .map_err(err)?
}

/// The newest version of a CLI only detected: the cache, or the official
/// source of the vendor with `refresh` (the person asked).
#[tauri::command]
pub async fn get_cli_latest(
    state: State<'_, AppState>,
    id: String,
    refresh: bool,
) -> Result<LatestView, String> {
    let c = find(&id)?;
    let layout = state.layout.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if refresh {
            let fetcher = HttpFetcher::new().map_err(err)?;
            clis::latest::load(
                &layout,
                c,
                &fetcher,
                Refresh::IfOlder(Duration::from_secs(60)),
            )
            .map_err(err)
        } else {
            let none = DirFetcher {
                dir: PathBuf::new(),
            };
            clis::latest::load(&layout, c, &none, Refresh::Never).map_err(err)
        }
    })
    .await
    .map_err(err)?
}

fn cached(state: &AppState, c: &Cli) -> Result<Catalog, String> {
    let none = DirFetcher {
        dir: PathBuf::new(),
    };
    clis::catalog::load(&state.layout, c, &none, Refresh::Never).map_err(err)
}

fn queue(app: &AppHandle, state: &AppState, work: Work) -> Result<Job, String> {
    let job = state.jobs.push(work)?;
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
    Ok(job)
}

/// Queues the install of a managed CLI (`version`: one of the cached list;
/// none: the newest).
#[tauri::command]
pub fn install_cli(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    version: Option<String>,
) -> Result<Job, String> {
    let c = find(&id)?;
    let plan = clis::plan_install(&state.layout, c, &cached(&state, c)?, version.as_deref())
        .map_err(err)?;
    queue(&app, &state, Work::Cli { cli: c, plan })
}

/// Queues the update of a managed CLI to the newest cached version (`None`:
/// it is already the newest).
#[tauri::command]
pub fn update_cli(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Job>, String> {
    let c = find(&id)?;
    match clis::plan_update(&state.layout, c, &cached(&state, c)?, None).map_err(err)? {
        Some(plan) => queue(&app, &state, Work::Cli { cli: c, plan }).map(Some),
        None => Ok(None),
    }
}

/// What a removal takes away (the dialog shows it before).
#[tauri::command]
pub async fn plan_cli_remove(state: State<'_, AppState>, id: String) -> Result<RemovePlan, String> {
    clis::plan_remove(&state.layout, find(&id)?).map_err(err)
}

/// Sends the version of a managed CLI to the Recycle Bin, with `current`
/// (on its own thread, for COM). The PATH entry stays until the next
/// integration or disconnection.
#[tauri::command]
pub async fn apply_cli_remove(
    state: State<'_, AppState>,
    id: String,
    delete_package: bool,
) -> Result<(), String> {
    let c = find(&id)?;
    let plan = clis::plan_remove(&state.layout, c).map_err(err)?;
    if state.jobs.list().iter().any(|j| {
        j.tool == c.id.as_str() && matches!(j.status, JobStatus::Queued | JobStatus::Running)
    }) {
        return Err(i18n::t().errors.being_updated.clone());
    }
    let layout = state.layout.clone();
    let key = state.user.clone();
    let vars = std::thread::spawn(move || {
        let vars = integration::cli_vars(&layout, c, &key)?;
        clis::apply_remove(&layout, c, &plan, &RecycleBin, delete_package)?;
        integration::remove_cli_vars(&layout, &key, &vars)?;
        Ok::<_, workbench_core::Error>(vars)
    })
    .join()
    .map_err(|_| i18n::t().errors.remove_failed.clone())?
    .map_err(err)?;
    if !vars.is_empty() && !state.user.is_test() {
        winapi::broadcast_environment_change().map_err(err)?;
    }
    Ok(())
}

/// Opens the official page of a CLI: only the link of its manifest, never
/// an address from the window.
#[tauri::command]
pub fn open_cli_link(id: String) -> Result<(), String> {
    let c = find(&id)?;
    if !c.link.starts_with("https://") {
        return Err(tr!(i18n::t().errors.bad_url, url = c.link));
    }
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &c.link])
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            tr!(
                i18n::t().errors.open_failed,
                what = &i18n::t().errors.browser,
                error = e
            )
        })
}

/// Plans taking another copy of a managed CLI out of the PATH (read-only).
#[tauri::command]
pub async fn plan_cli_unpath(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<clis::UnpathPlan, String> {
    let c = find(&id)?;
    clis::unpath::plan(
        &state.layout,
        &state.user,
        &state.system,
        c,
        &PathBuf::from(path),
    )
    .map_err(err)
}

/// Takes the copy out of the user PATH, with a backup, when the PATH is
/// still the one the window showed (`expected`). The system PATH entries are
/// the elevated `cli-system` action, asked by the window.
#[tauri::command]
pub async fn apply_cli_unpath(
    state: State<'_, AppState>,
    id: String,
    path: String,
    expected: String,
) -> Result<(), String> {
    let c = find(&id)?;
    let plan = clis::unpath::plan(
        &state.layout,
        &state.user,
        &state.system,
        c,
        &PathBuf::from(path),
    )
    .map_err(err)?;
    if plan.user.current.raw != expected {
        return Err(err(workbench_core::Error::PathChanged {
            scope: workbench_core::platform::env::Scope::User,
        }));
    }
    if clis::unpath::apply(&state.layout, &plan)
        .map_err(err)?
        .is_some()
        && !state.user.is_test()
    {
        winapi::broadcast_environment_change().map_err(err)?;
    }
    Ok(())
}

/// Opens Settings > Apps of Windows, where a copy installed by another
/// installer is uninstalled (Workbench never uninstalls it).
#[tauri::command]
pub fn open_apps_settings() -> Result<(), String> {
    Command::new("explorer.exe")
        .arg("ms-settings:appsfeatures")
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            tr!(
                i18n::t().errors.open_failed,
                what = &i18n::t().errors.explorer,
                error = e
            )
        })
}

/// The argument of `explorer.exe` that selects a file. Explorer reads it
/// itself, not by the C rules: the whole argument in quotes (what `arg` does
/// with a space, as in `Program Files` or a user folder) is not understood,
/// and Explorer opens Documents. A Windows path never has a `"`.
fn select_arg(p: &Path) -> String {
    format!("/select,\"{}\"", p.display())
}

/// Opens the folder of a copy found (Explorer, with it selected).
#[tauri::command]
pub fn open_cli_folder(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    let c = find(&id)?;
    let p = PathBuf::from(&path);
    // Only a copy the detection found (the window cannot name another file).
    let (layout, user, system) = (&state.layout, &state.user, &state.system);
    let de = DetectEnv {
        layout,
        user,
        system,
        runner: &RealRunner,
        run_versions: false,
    };
    if !clis::detect(&de, c).iter().any(|f| f.path == p) {
        return Err(tr!(i18n::t().errors.missing, path = path));
    }
    Command::new("explorer.exe")
        .raw_arg(select_arg(&p))
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            tr!(
                i18n::t().errors.open_failed,
                what = &i18n::t().errors.explorer,
                error = e
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_select_argument_quotes_only_the_path() {
        let p = Path::new(r"C:\Program Files\GitHub CLI\gh.exe");
        assert_eq!(
            select_arg(p),
            r#"/select,"C:\Program Files\GitHub CLI\gh.exe""#
        );
    }
}

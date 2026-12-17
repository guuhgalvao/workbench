//! Commands of the version management (phase 5): the catalog, the queue,
//! updates, removal and the extensions screen. As everywhere in the app,
//! the page sends build names, never paths; plans are kept here and the
//! "apply" commands use exactly the plan that was shown.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use workbench_core::install::download::{DirFetcher, HttpFetcher, NoProgress, RecycleBin, Tools};
use workbench_core::php::catalog::{self, Catalog, Entry, Refresh};
use workbench_core::php::discovery::{self, PhpInstall};
use workbench_core::php::extensions::{self, EditOutcome, ExtInfo, IniEdit};
use workbench_core::php::install::{self, RealPhp, RunnerProbe, UpdateOptions, UpdatePlan};
use workbench_core::php::overrides::{self, Item};
use workbench_core::php::profile::{self, ModuleProbe};
use workbench_core::php::remove::{self, RemovePlan};
use workbench_core::php::{self, Active};
use workbench_core::tools::packages::{self, Package};

use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, Work};
use crate::state::{AppState, lock};
use crate::tr;
use crate::tray;

/// The cached catalog is used for 12 hours.
const CATALOG_MAX_AGE: Duration = Duration::from_secs(12 * 3600);

fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

fn install_by_name(state: &AppState, name: &str) -> Result<PhpInstall, String> {
    discovery::discover(&state.layout)
        .map_err(err)?
        .installs
        .into_iter()
        .find(|i| i.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| tr!(i18n::t().errors.php_not_in_bin, name = name))
}

fn load_catalog(state: &AppState, refresh: Refresh) -> Result<Catalog, String> {
    let fetcher = HttpFetcher::new().map_err(err)?;
    catalog::load(&state.layout, &fetcher, refresh).map_err(err)
}

/// A newer patch for an installed build.
#[derive(Debug, Serialize)]
pub struct UpdateHint {
    /// Installed build (folder name).
    pub from: String,
    /// The newer build (folder name) and its version.
    pub to: String,
    pub version: String,
}

#[derive(Debug, Serialize)]
pub struct CatalogView {
    pub entries: Vec<Entry>,
    pub fetched_at: Option<String>,
    /// Why the list could not be (re)downloaded.
    pub error: Option<String>,
    pub updates: Vec<UpdateHint>,
    /// The packages still in `data\downloads`.
    pub packages: Vec<Package>,
}

/// The builds available for download, with their state on this PC.
/// `offline`: cache only (for the update badges); `refresh`: download again.
#[tauri::command]
pub async fn get_catalog(
    state: State<'_, AppState>,
    refresh: bool,
    offline: bool,
) -> Result<CatalogView, String> {
    let policy = if offline {
        Refresh::Never
    } else if refresh {
        Refresh::Always
    } else {
        Refresh::IfOlder(CATALOG_MAX_AGE)
    };
    let (c, error) = match load_catalog(&state, policy) {
        Ok(c) => {
            let e = c.refresh_error.clone();
            (c, e)
        }
        Err(e) => (
            catalog::load(
                &state.layout,
                &DirFetcher {
                    dir: Default::default(),
                },
                Refresh::Never,
            )
            .map_err(err)?,
            Some(e),
        ),
    };
    let found = discovery::discover(&state.layout).map_err(err)?;
    let active = match php::active(&state.layout, &found).map_err(err)? {
        Active::Build { install } => Some(install.name),
        Active::Unknown { .. } => None,
    };
    let entries = catalog::entries(&c, &state.layout, &found, active.as_deref()).map_err(err)?;
    let updates = found
        .installs
        .iter()
        .filter_map(|i| {
            let r = c.latest_patch(&i.build.version, i.build.compiler)?;
            let installed = found
                .installs
                .iter()
                .any(|x| x.name.eq_ignore_ascii_case(&r.name));
            (!installed).then(|| UpdateHint {
                from: i.name.clone(),
                to: r.name.clone(),
                version: r.version.to_string(),
            })
        })
        .collect();
    Ok(CatalogView {
        packages: packages::list(&state.layout, "php"),
        entries,
        fetched_at: c.fetched_at,
        error,
        updates,
    })
}

#[tauri::command]
pub fn get_jobs(state: State<'_, AppState>) -> Vec<Job> {
    state.jobs.list()
}

fn changed(app: &AppHandle, state: &AppState) {
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
}

/// Queues the install of a build of the (cached) catalog.
#[tauri::command]
pub fn install_version(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Job, String> {
    let c = load_catalog(&state, Refresh::Never)?;
    let plan = install::plan_install(&state.layout, &c, &name).map_err(err)?;
    let job = state.jobs.push(Work::Install(plan))?;
    changed(&app, &state);
    Ok(job)
}

#[tauri::command]
pub fn cancel_job(app: AppHandle, state: State<'_, AppState>, id: u64) {
    state.jobs.cancel(id);
    changed(&app, &state);
}

#[tauri::command]
pub fn retry_job(app: AppHandle, state: State<'_, AppState>, id: u64) -> Result<(), String> {
    state.jobs.retry(id)?;
    changed(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn dismiss_job(app: AppHandle, state: State<'_, AppState>, id: u64) {
    state.jobs.dismiss(id);
    changed(&app, &state);
}

/// Plans the update of an installed build (`None`: up to date). Runs
/// `php -n -m` to compare the old php.ini with the profile.
#[tauri::command]
pub async fn plan_update(
    state: State<'_, AppState>,
    name: String,
) -> Result<Option<UpdatePlan>, String> {
    let from = install_by_name(&state, &name)?;
    let c = load_catalog(&state, Refresh::Never)?;
    let plan =
        install::plan_update(&state.layout, &c, &from, &RunnerProbe(&RealPhp)).map_err(err)?;
    *lock(&state.pending_update) = plan.clone();
    Ok(plan)
}

/// Queues the planned update. `use_new`: point the junction at the new
/// build; `remove_old`: then send the old build to the Recycle Bin.
#[tauri::command]
pub fn apply_update(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    use_new: bool,
    remove_old: bool,
) -> Result<Job, String> {
    let plan = lock(&state.pending_update)
        .take()
        .filter(|p| p.from.eq_ignore_ascii_case(&name))
        .ok_or_else(|| i18n::t().errors.update_expired.clone())?;
    if remove_old && plan.active && !use_new {
        return Err(i18n::t().errors.old_is_active.clone());
    }
    let job = state.jobs.push(Work::Update {
        plan,
        opts: UpdateOptions {
            use_new,
            remove_old,
        },
    })?;
    changed(&app, &state);
    Ok(job)
}

/// Plans moving a build to the Recycle Bin (refuses the active one).
#[tauri::command]
pub async fn plan_remove(state: State<'_, AppState>, name: String) -> Result<RemovePlan, String> {
    let plan = remove::plan_remove(&state.layout, &name).map_err(err)?;
    *lock(&state.pending_remove) = Some(plan.clone());
    Ok(plan)
}

/// Moves the planned build to the Recycle Bin (on its own thread, for COM).
#[tauri::command]
pub async fn apply_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    keep_package: bool,
) -> Result<(), String> {
    let plan = lock(&state.pending_remove)
        .take()
        .filter(|p| p.name.eq_ignore_ascii_case(&name))
        .ok_or_else(|| i18n::t().errors.remove_expired.clone())?;
    if state.jobs.list().iter().any(|j| {
        j.from.as_deref() == Some(plan.name.as_str())
            && matches!(
                j.status,
                crate::jobs::JobStatus::Queued | crate::jobs::JobStatus::Running
            )
    }) {
        return Err(i18n::t().errors.being_updated.clone());
    }
    if let Some(why) = crate::services::php_remove_blocker(&state, &plan.name) {
        return Err(why);
    }
    let layout = state.layout.clone();
    let result = std::thread::spawn(move || {
        remove::apply_remove(&layout, &plan, &RecycleBin)?;
        if !keep_package {
            packages::delete(&layout, "php", &plan.name);
        }
        Ok::<_, workbench_core::Error>(())
    })
    .join()
    .map_err(|_| i18n::t().errors.remove_failed.clone())?;
    tray::refresh(&app);
    result.map_err(err)
}

#[derive(Debug, Serialize)]
pub struct ExtensionsView {
    pub name: String,
    pub version: String,
    pub extensions: Vec<ExtInfo>,
    /// The profile could not be read (the list has no profile marks).
    pub profile_error: Option<String>,
}

/// Every extension of a build (runs `php -n -m`).
#[tauri::command]
pub async fn get_extensions(
    state: State<'_, AppState>,
    name: String,
) -> Result<ExtensionsView, String> {
    let i = install_by_name(&state, &name)?;
    let (p, profile_error) = match profile::load(&state.layout.profile_path()) {
        Ok(p) => (Some(p), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let over = overrides::load(&state.layout, &i.name).map_err(err)?;
    let builtins = RunnerProbe(&RealPhp).builtins(&i).map_err(err)?;
    Ok(ExtensionsView {
        name: i.name.clone(),
        version: i.build.version.to_string(),
        extensions: extensions::list(p.as_ref(), over.as_ref(), &i, &builtins).map_err(err)?,
        profile_error,
    })
}

/// A php.ini change asked by the extensions screen.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum IniAction {
    Toggle {
        ext: String,
        on: bool,
    },
    ApplyProfile,
    /// "Voltar ao perfil": one item leaves the build's override.
    OverrideReset {
        item: Item,
    },
}

/// Plans a php.ini change (diff, what cannot be applied). "Aplicar perfil"
/// downloads the missing PECL zips now, so the plan is exact.
#[tauri::command]
pub async fn plan_ini_edit(
    state: State<'_, AppState>,
    name: String,
    action: IniAction,
) -> Result<IniEdit, String> {
    let i = install_by_name(&state, &name)?;
    let edit = match action {
        IniAction::Toggle { ext, on } => {
            let p = profile::load(&state.layout.profile_path()).ok();
            let builtins = RunnerProbe(&RealPhp).builtins(&i).map_err(err)?;
            extensions::plan_toggle(&state.layout, p.as_ref(), &i, &builtins, &ext, on)
                .map_err(err)?
        }
        IniAction::ApplyProfile => {
            let fetcher = HttpFetcher::new().map_err(err)?;
            let tools = Tools {
                fetcher: &fetcher,
                trash: &RecycleBin,
                progress: &NoProgress,
            };
            extensions::plan_apply_profile(&state.layout, &tools, &RealPhp, &i, true)
                .map_err(err)?
        }
        IniAction::OverrideReset { item } => {
            let fetcher = HttpFetcher::new().map_err(err)?;
            let tools = Tools {
                fetcher: &fetcher,
                trash: &RecycleBin,
                progress: &NoProgress,
            };
            extensions::plan_override_edit(
                &state.layout,
                &tools,
                &RealPhp,
                &i,
                |o, _| match &item {
                    Item::Setting(k) => {
                        o.settings.remove(k);
                    }
                    Item::Extension(n) => {
                        o.extensions.remove(n);
                    }
                },
                true,
            )
            .map_err(err)?
        }
    };
    *lock(&state.pending_edit) = Some(edit.clone());
    Ok(edit)
}

/// Writes the planned php.ini change (dated backup, then `php -m`).
#[tauri::command]
pub async fn apply_ini_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<EditOutcome, String> {
    let edit = lock(&state.pending_edit)
        .take()
        .filter(|e| e.build.eq_ignore_ascii_case(&name))
        .ok_or_else(|| i18n::t().errors.change_expired.clone())?;
    let i = install_by_name(&state, &name)?;
    let fetcher = HttpFetcher::new().map_err(err)?;
    let tools = Tools {
        fetcher: &fetcher,
        trash: &RecycleBin,
        progress: &NoProgress,
    };
    let out = extensions::apply_edit(&state.layout, &tools, &RealPhp, &i, &edit).map_err(err);
    if out.is_ok() {
        crate::services::php_ini_changed(&app, vec![name.clone()]);
    }
    tray::refresh(&app);
    out
}

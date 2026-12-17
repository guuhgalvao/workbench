//! Commands of the "Perfil do PHP" screen (the editable profile, the
//! per-build overrides, the migration) and of the app settings (accent).
//!
//! As everywhere in the app, the page sends names and a draft, never paths;
//! every write uses exactly the plan that was shown.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::appsettings::{self, Accent, AppSettings, Theme};
use workbench_core::install::download::{HttpFetcher, NoProgress, RecycleBin, Tools};
use workbench_core::php::discovery::{self, PhpInstall};
use workbench_core::php::install::{RealPhp, RunnerProbe};
use workbench_core::php::overrides::{self, Item, MigrationBuild};
use workbench_core::php::profile::{self, Deviation, OrderedMap, Pecl, Profile, ZendExtension};
use workbench_core::php::profile_edit::{
    self, ApplyAllOutcome, ApplyAllPlan, Available, Draft, Issue, KNOWN_SETTINGS, Known,
    ProfileSave, SaveOutcome,
};

use crate::i18n;
use crate::state::{AppState, lock};
use crate::tr;
use crate::tray;

/// Event the window listens to after the app settings change.
pub const SETTINGS_CHANGED: &str = "settings-changed";

fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

#[derive(Debug, Serialize)]
pub struct BuildRef {
    pub name: String,
    pub version: String,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct OverrideView {
    pub build: String,
    pub version: String,
    /// `override-setting` and `override-extension` deviations.
    pub items: Vec<Deviation>,
}

/// Everything the profile screen shows.
#[derive(Debug, Serialize)]
pub struct ProfileView {
    pub path: PathBuf,
    pub draft: Draft,
    pub paths: OrderedMap,
    pub pecl: Vec<Pecl>,
    pub zend: Vec<ZendExtension>,
    /// `{"gd": {"<8.0": "gd2"}}`.
    pub extension_name_by_version:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    pub known: &'static [Known],
    pub available: Vec<Available>,
    pub overrides: Vec<OverrideView>,
    pub issues: Vec<Issue>,
    /// Values of the `php.ini-development` of the active (or first) build,
    /// shown for the common settings the profile does not set.
    pub defaults: OrderedMap,
    pub builds: Vec<BuildRef>,
}

fn installs(state: &AppState) -> Result<Vec<PhpInstall>, String> {
    Ok(discovery::discover(&state.layout).map_err(err)?.installs)
}

#[tauri::command]
pub fn get_profile(state: State<'_, AppState>) -> Result<ProfileView, String> {
    let p = profile::load(&state.layout.profile_path()).map_err(err)?;
    let found = discovery::discover(&state.layout).map_err(err)?;
    let snap = crate::state::snapshot(&state).map_err(err)?;
    let active = snap
        .builds
        .iter()
        .find(|b| b.active)
        .map(|b| b.name.clone());
    let mut overs = Vec::new();
    for i in &found.installs {
        if let Some(o) = overrides::load(&state.layout, &i.name).map_err(err)? {
            overs.push(OverrideView {
                build: i.name.clone(),
                version: i.build.version.to_string(),
                items: overrides::deviations(&p, &o),
            });
        }
    }
    let defaults = found
        .installs
        .iter()
        .find(|i| Some(&i.name) == active.as_ref())
        .or(found.installs.first())
        .map(|i| profile_edit::template_defaults(&p, i))
        .unwrap_or_default();
    Ok(ProfileView {
        path: state.layout.profile_path(),
        draft: profile_edit::draft_of(&p),
        paths: p.paths.clone(),
        pecl: p.pecl.clone(),
        zend: p.zend_extensions.clone(),
        extension_name_by_version: p.extension_name_by_version.clone(),
        known: KNOWN_SETTINGS,
        available: profile_edit::available_extensions(&p, &found),
        issues: profile_edit::validate(&p, &profile_edit::template_keys(&p, &found)),
        overrides: overs,
        defaults,
        builds: found
            .installs
            .iter()
            .map(|i| BuildRef {
                name: i.name.clone(),
                version: i.build.version.to_string(),
                active: Some(&i.name) == active.as_ref(),
            })
            .collect(),
    })
}

fn draft_profile(state: &AppState, draft: &Draft) -> Result<Profile, String> {
    let base = profile::load(&state.layout.profile_path()).map_err(err)?;
    Ok(profile_edit::apply_draft(&base, draft))
}

/// Validation of a draft while it is edited (no php.exe runs).
#[tauri::command]
pub fn check_profile_draft(state: State<'_, AppState>, draft: Draft) -> Result<Vec<Issue>, String> {
    let p = draft_profile(&state, &draft)?;
    let found = discovery::discover(&state.layout).map_err(err)?;
    Ok(profile_edit::validate(
        &p,
        &profile_edit::template_keys(&p, &found),
    ))
}

/// "Salvar…": the diff of profile.json and the overrides it replaces.
#[tauri::command]
pub fn plan_profile_save(state: State<'_, AppState>, draft: Draft) -> Result<ProfileSave, String> {
    let plan =
        profile_edit::plan_save(&state.layout, draft_profile(&state, &draft)?).map_err(err)?;
    *lock(&state.pending_save) = Some(plan.clone());
    Ok(plan)
}

#[tauri::command]
pub fn apply_profile_save(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SaveOutcome, String> {
    let plan = lock(&state.pending_save)
        .take()
        .ok_or_else(|| i18n::t().errors.save_expired.clone())?;
    let out = profile_edit::apply_save(&state.layout, &RecycleBin, &plan).map_err(err);
    tray::refresh(&app);
    out
}

fn plan_all(state: &AppState, new: Profile) -> Result<ApplyAllPlan, String> {
    let fetcher = HttpFetcher::new().map_err(err)?;
    let tools = Tools {
        fetcher: &fetcher,
        trash: &RecycleBin,
        progress: &NoProgress,
    };
    // The missing PECL zips are downloaded now, so the plan is exact.
    let plan =
        profile_edit::plan_apply_all(&state.layout, &tools, &RealPhp, new, true).map_err(err)?;
    *lock(&state.pending_apply_all) = Some(plan.clone());
    Ok(plan)
}

/// "Salvar e aplicar a todas…": one plan per build (runs php.exe).
#[tauri::command]
pub async fn plan_profile_apply_all(
    state: State<'_, AppState>,
    draft: Draft,
) -> Result<ApplyAllPlan, String> {
    let new = draft_profile(&state, &draft)?;
    plan_all(&state, new)
}

/// "Usar em todas": one override item goes to the profile, applied to all.
#[tauri::command]
pub async fn plan_promote(
    state: State<'_, AppState>,
    name: String,
    item: Item,
) -> Result<ApplyAllPlan, String> {
    let i = installs(&state)?
        .into_iter()
        .find(|i| i.name.eq_ignore_ascii_case(&name))
        .ok_or_else(|| tr!(i18n::t().errors.php_not_in_bin, name = name))?;
    let o = overrides::load(&state.layout, &i.name)
        .map_err(err)?
        .ok_or_else(|| i18n::t().errors.no_overrides.clone())?;
    let base = profile::load(&state.layout.profile_path()).map_err(err)?;
    let new = profile_edit::promoted(&base, &o, &i.build.version, &item)
        .ok_or_else(|| i18n::t().errors.no_override_item.clone())?;
    plan_all(&state, new)
}

#[tauri::command]
pub async fn apply_profile_apply_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApplyAllOutcome, String> {
    let plan = lock(&state.pending_apply_all)
        .take()
        .ok_or_else(|| i18n::t().errors.confirm_expired.clone())?;
    let fetcher = HttpFetcher::new().map_err(err)?;
    let tools = Tools {
        fetcher: &fetcher,
        trash: &RecycleBin,
        progress: &NoProgress,
    };
    let out = profile_edit::apply_apply_all(&state.layout, &tools, &RealPhp, &plan).map_err(err);
    if out.is_ok() {
        let builds = workbench_core::php::discovery::discover(&state.layout)
            .map(|f| f.installs.into_iter().map(|i| i.name).collect())
            .unwrap_or_default();
        crate::services::php_ini_changed(&app, builds);
    }
    tray::refresh(&app);
    out
}

/// The differences of the php.ini files that can become overrides.
#[tauri::command]
pub async fn plan_migration(state: State<'_, AppState>) -> Result<Vec<MigrationBuild>, String> {
    let plan = overrides::plan_migration(&state.layout, &RunnerProbe(&RealPhp)).map_err(err)?;
    *lock(&state.pending_migration) = Some(plan.clone());
    Ok(plan)
}

#[tauri::command]
pub fn apply_migration(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<PathBuf>, String> {
    let plan = lock(&state.pending_migration)
        .take()
        .ok_or_else(|| i18n::t().errors.migration_expired.clone())?;
    let out = overrides::apply_migration(&state.layout, &RecycleBin, &plan).map_err(err);
    tray::refresh(&app);
    out
}

// ------------------------------------------------------------------ settings

#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    appsettings::load(&state.layout).map_err(err)
}

/// "Usar a cor de destaque do Windows".
#[tauri::command]
pub fn set_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    accent: Accent,
) -> Result<AppSettings, String> {
    let mut s = appsettings::load(&state.layout).unwrap_or_default();
    s.accent = accent;
    appsettings::save(&state.layout, &s).map_err(err)?;
    let _ = app.emit(SETTINGS_CHANGED, &s);
    Ok(s)
}

/// "Idioma" (phase 17): "system" or a language of the app. The tray menu,
/// the tooltip and the window title change at once, without a restart.
#[tauri::command]
pub fn set_language(
    app: AppHandle,
    state: State<'_, AppState>,
    language: String,
) -> Result<AppSettings, String> {
    let mut s = appsettings::load(&state.layout).unwrap_or_default();
    s.language = language;
    appsettings::save(&state.layout, &s).map_err(err)?;
    crate::i18n::set(&s.language);
    crate::window::apply_settings(&app, s.theme);
    tray::refresh(&app);
    let _ = app.emit(SETTINGS_CHANGED, &s);
    Ok(s)
}

/// `settings.json` was replaced by an import: the language, the theme and the
/// window follow it.
pub fn settings_replaced(app: &AppHandle) {
    let state = app.state::<AppState>();
    let s = appsettings::load(&state.layout).unwrap_or_default();
    crate::i18n::set(&s.language);
    crate::window::apply_settings(app, s.theme);
    let _ = app.emit(SETTINGS_CHANGED, &s);
}

/// "Tema" (phase 17): the one of Windows, light or dark. The window (and
/// its Mica) follows; the tray menu and the task dialogs stay native.
#[tauri::command]
pub fn set_theme(
    app: AppHandle,
    state: State<'_, AppState>,
    theme: Theme,
) -> Result<AppSettings, String> {
    let mut s = appsettings::load(&state.layout).unwrap_or_default();
    s.theme = theme;
    appsettings::save(&state.layout, &s).map_err(err)?;
    crate::window::apply_settings(&app, s.theme);
    let _ = app.emit(SETTINGS_CHANGED, &s);
    Ok(s)
}

/// The order and the hidden cards of the dashboard (phase 17). Empty
/// lists are the order of the app ("Restaurar padrão").
#[tauri::command]
pub fn set_dashboard(
    app: AppHandle,
    state: State<'_, AppState>,
    order: Vec<String>,
    hidden: Vec<String>,
) -> Result<AppSettings, String> {
    let mut s = appsettings::load(&state.layout).unwrap_or_default();
    s.dashboard = appsettings::Dashboard { order, hidden };
    appsettings::save(&state.layout, &s).map_err(err)?;
    let _ = app.emit(SETTINGS_CHANGED, &s);
    Ok(s)
}

/// "Gerenciador padrão" (phase 19): `None` is Automatic (as before). A
/// manager Workbench does not have is refused.
#[tauri::command]
pub fn set_package_manager(
    app: AppHandle,
    state: State<'_, AppState>,
    manager: Option<appsettings::PackageManager>,
) -> Result<AppSettings, String> {
    workbench_core::projects::manager::set_default(&state.layout, manager).map_err(err)?;
    let s = appsettings::load(&state.layout).unwrap_or_default();
    let _ = app.emit(SETTINGS_CHANGED, &s);
    Ok(s)
}

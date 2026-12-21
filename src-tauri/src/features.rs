//! "Ferramentas em uso" (phase 25): the areas of the window a person uses
//! (Settings > Tools). The core says what each area is
//! (`appsettings::features`); here they are read and changed.

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use workbench_core::appsettings::{
    self,
    features::{self, Area, Blocker},
};

use crate::i18n;
use crate::profile::SETTINGS_CHANGED;
use crate::state::AppState;
use crate::tr;
use crate::tray;

/// One area of Settings > Tools.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeatureView {
    pub area: Area,
    pub on: bool,
    /// Something of the area is installed.
    pub installed: bool,
    /// Why it cannot be turned off now (empty: it can).
    pub blockers: Vec<Blocker>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn running(state: &AppState) -> Vec<String> {
    state
        .supervisor
        .get()
        .map(|s| s.status())
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.state.is_active())
        .map(|s| s.key)
        .collect()
}

fn views(state: &AppState) -> Result<Vec<FeatureView>, String> {
    let areas = state.areas();
    let s = appsettings::load(&state.layout).map_err(err)?;
    let running = running(state);
    Ok(Area::ALL
        .into_iter()
        .map(|a| FeatureView {
            area: a,
            on: areas.is_on(a),
            installed: a.in_use(&state.layout),
            blockers: if areas.is_on(a) {
                features::blockers(&state.layout, &s, a, &running)
            } else {
                Vec::new()
            },
        })
        .collect())
}

/// The areas, on or off, with what keeps each one on.
#[tauri::command]
pub async fn get_features(state: State<'_, AppState>) -> Result<Vec<FeatureView>, String> {
    views(&state)
}

/// Turns an area on or off. Off is refused while something keeps it on
/// (a service running or starting with Workbench, the sites).
#[tauri::command]
pub async fn set_feature(
    app: AppHandle,
    state: State<'_, AppState>,
    area: Area,
    on: bool,
) -> Result<Vec<FeatureView>, String> {
    let mut s = appsettings::load(&state.layout).map_err(err)?;
    if !on {
        let b = features::blockers(&state.layout, &s, area, &running(&state));
        if !b.is_empty() {
            return Err(tr!(i18n::t().errors.feature_blocked, area = area.key()));
        }
    }
    features::settle(&state.layout, &mut s);
    s.features.insert(area.key().to_string(), on);
    appsettings::save(&state.layout, &s).map_err(err)?;
    let _ = app.emit(SETTINGS_CHANGED, &s);
    tray::refresh(&app);
    views(&state)
}

//! The actions that need administrator (phase 23): the window shows what the
//! script would change (run without elevation), and "Aplicar" asks Windows.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use workbench_core::admin::{self, Action, Options, Step};
use workbench_core::install::download::{HttpFetcher, NoProgress, RecycleBin, Tools};

use crate::state::AppState;

#[derive(Serialize)]
pub struct AdminView {
    /// What the script printed (in English, as the script writes it).
    pub output: String,
    /// The script did not stop: it can be applied, or it was applied.
    pub ok: bool,
}

fn step_of(
    state: &AppState,
    action: Action,
    undo: Option<String>,
    options: Option<Options>,
) -> Result<Step, String> {
    let mut step = Step::new(action);
    step.undo = undo;
    step.options = options.unwrap_or_default();
    // The user environment is read here, never taken from the page.
    step.options.user_env = if action.reads_user_env() {
        admin::user_env(&state.user).map_err(|e| e.to_string())?
    } else {
        Default::default()
    };
    Ok(step)
}

#[tauri::command]
pub async fn plan_admin(
    app: AppHandle,
    action: Action,
    undo: Option<String>,
    options: Option<Options>,
) -> Result<AdminView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let step = step_of(&state, action, undo, options)?;
        let r = admin::simulate(&state.layout, &step).map_err(|e| e.to_string())?;
        Ok(AdminView {
            ok: r.ok(),
            output: r.output,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `None`: the person refused the prompt of Windows, and nothing changed.
#[tauri::command]
pub async fn apply_admin(
    app: AppHandle,
    action: Action,
    undo: Option<String>,
    options: Option<Options>,
) -> Result<Option<AdminView>, String> {
    let handle = app.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let step = step_of(&state, action, undo, options)?;
        if action == Action::Vcredist {
            let fetcher = HttpFetcher::new().map_err(|e| e.to_string())?;
            let tools = Tools {
                fetcher: &fetcher,
                trash: &RecycleBin,
                progress: &NoProgress,
            };
            admin::download_vcredist(&state.layout, &tools).map_err(|e| e.to_string())?;
        }
        let exe = state.layout.workbench_exe();
        let report = admin::request(&state.layout, &exe, vec![step]).map_err(|e| e.to_string())?;
        Ok::<_, String>(report.map(|r| AdminView {
            ok: r.steps.iter().all(admin::StepResult::ok),
            output: r.steps.iter().map(|s| s.output.as_str()).collect(),
        }))
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("state-changed", ());
    Ok(out)
}

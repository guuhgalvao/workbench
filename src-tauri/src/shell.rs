//! Settings > Terminal (phase 22): the hook of PowerShell. The page only
//! chooses the PowerShell and sees the diff of the block; the profile stays in
//! the core.

use tauri::State;
use workbench_core::shell::{self, HookPlan, HookStatus, ShellEnv, ShellHost};

use crate::i18n;
use crate::services::{blocking, err};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookAction {
    Install,
    Remove,
}

fn plan(
    layout: &workbench_core::Layout,
    env: &ShellEnv,
    action: HookAction,
    host: ShellHost,
) -> Result<HookPlan, String> {
    match action {
        HookAction::Install => shell::plan_install(layout, env, &[host]),
        HookAction::Remove => shell::plan_remove(layout, env, &[host]),
    }
    .map_err(err)
}

fn shell_env(state: &AppState) -> Result<ShellEnv, String> {
    ShellEnv::for_layout(&state.layout, state.home.as_deref()).map_err(err)
}

#[tauri::command]
pub async fn get_shell_hook(state: State<'_, AppState>) -> Result<HookStatus, String> {
    let (layout, env) = (state.layout.clone(), shell_env(&state)?);
    blocking(move || shell::hook_status(&layout, &env).map_err(err)).await
}

#[tauri::command]
pub fn plan_shell_hook(
    state: State<'_, AppState>,
    action: HookAction,
    host: ShellHost,
) -> Result<HookPlan, String> {
    plan(&state.layout, &shell_env(&state)?, action, host)
}

/// Writes what [`plan_shell_hook`] showed: refused when something changed
/// since.
#[tauri::command]
pub fn apply_shell_hook(
    state: State<'_, AppState>,
    action: HookAction,
    host: ShellHost,
    check: String,
) -> Result<(), String> {
    let env = shell_env(&state)?;
    let plan = plan(&state.layout, &env, action, host)?;
    if plan.check != check {
        return Err(i18n::t().errors.profile_changed.clone());
    }
    shell::apply_hook(&state.layout, &env, &plan).map_err(err)?;
    Ok(())
}

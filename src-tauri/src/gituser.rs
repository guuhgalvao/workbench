//! Commands of the Git page (phase 18): the user's Git config, the settings of
//! Workbench, the global ignore file and the SSH keys.
//!
//! The page sends what the user chose (a key and a value, a pattern, a key
//! name); the plans are kept here and "apply" uses exactly the plan that was
//! shown. Only the masked diff of a file goes to the page, never its text, and
//! a private key never goes anywhere: the page only learns that it exists.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use workbench_core::git::{self, Change, ConfigView, FilePlan, Scope, SshKey};
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::git as git_tool;
use workbench_core::util::textdiff::Hunk;

use crate::state::{AppState, PendingGit, lock};
use crate::tray;

fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

/// What the Git page shows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitUserView {
    /// `git.exe` of Workbench is there.
    pub git_installed: bool,
    pub config: Option<ConfigView>,
    pub ignore_path: std::path::PathBuf,
    pub ignore_patterns: Vec<String>,
    pub keys: Vec<SshKey>,
    pub ssh_dir: std::path::PathBuf,
    pub agent: git::AgentStatus,
    /// `etc\git\gitconfig` or the `[include]` of it is missing.
    pub system_config_missing: bool,
    /// The profile is a test folder, not the real one.
    pub test_profile: bool,
}

#[tauri::command]
pub fn get_git_user(state: State<'_, AppState>) -> Result<GitUserView, String> {
    let env = state.git_env()?;
    let git_installed = env.exe.is_file();
    let config = if git_installed {
        git::read_view(&RealRunner, &env).ok()
    } else {
        None
    };
    let ignore_path = git::ignore_path(
        &env,
        config.as_ref().and_then(|c| c.excludes_file.as_deref()),
    );
    let keygen = git::keygen_exe(&state.layout);
    Ok(GitUserView {
        git_installed,
        ignore_patterns: git::read_patterns(&ignore_path).unwrap_or_default(),
        keys: git::list_keys(&RealRunner, &env, &keygen).map_err(err)?,
        ssh_dir: env.ssh_dir(),
        agent: git::agent_status(),
        system_config_missing: git_installed
            && git_tool::plan_repair(
                &state.layout,
                git_tool::system::system_git_config().as_deref(),
            )
            .map(|p| !p.is_noop())
            .unwrap_or(false),
        test_profile: env.isolated,
        ignore_path,
        config,
    })
}

/// A change the page asks for.
#[derive(Debug, Deserialize)]
pub struct ChangeArg {
    pub key: String,
    /// `null` takes the key out.
    pub value: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScopeArg {
    Global,
    Workbench,
}

/// The plan the page confirms: the masked diff and where it is written.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPlanView {
    pub path: std::path::PathBuf,
    pub changed: bool,
    pub exists: bool,
    pub hunks: Vec<Hunk>,
    pub backup: std::path::PathBuf,
    /// What the file is: `config`, `ignore` or `settings`.
    pub kind: &'static str,
}

fn view(plan: &FilePlan, kind: &'static str) -> GitPlanView {
    GitPlanView {
        path: plan.path.clone(),
        changed: plan.changed,
        exists: plan.exists,
        hunks: plan.hunks.clone(),
        backup: plan.backup.clone(),
        kind,
    }
}

#[tauri::command]
pub fn plan_git_config(
    state: State<'_, AppState>,
    scope: ScopeArg,
    changes: Vec<ChangeArg>,
) -> Result<GitPlanView, String> {
    let env = state.git_env()?;
    let changes: Vec<Change> = changes
        .into_iter()
        .map(|c| Change {
            key: c.key,
            value: c.value,
        })
        .collect();
    let scope = match scope {
        ScopeArg::Global => Scope::Global,
        ScopeArg::Workbench => Scope::Workbench,
    };
    let plan = git::plan_changes(&state.layout, &RealRunner, &env, scope, &changes).map_err(err)?;
    let v = view(&plan, "config");
    *lock(&state.pending_git) = Some(PendingGit::File(plan));
    Ok(v)
}

#[tauri::command]
pub fn plan_git_ignore(
    state: State<'_, AppState>,
    add: Vec<String>,
    remove: Vec<String>,
) -> Result<GitPlanView, String> {
    let env = state.git_env()?;
    let excludes = if env.exe.is_file() {
        git::read_view(&RealRunner, &env)
            .ok()
            .and_then(|c| c.excludes_file)
    } else {
        None
    };
    let path = git::ignore_path(&env, excludes.as_deref());
    let plan = git::plan_edit(&state.layout, &env, &path, &add, &remove).map_err(err)?;
    let v = view(&plan, "ignore");
    *lock(&state.pending_git) = Some(PendingGit::File(plan));
    Ok(v)
}

/// The settings of Workbench for the Git installed: the seeded
/// `etc\git\gitconfig` and the `[include]` in the Git's own file.
#[tauri::command]
pub fn plan_git_repair(state: State<'_, AppState>) -> Result<GitPlanView, String> {
    let plan = git_tool::plan_repair(
        &state.layout,
        git_tool::system::system_git_config().as_deref(),
    )
    .map_err(err)?;
    let v = GitPlanView {
        path: plan.system.path.clone(),
        changed: !plan.is_noop(),
        exists: plan.system.exists,
        hunks: plan.system.hunks.clone(),
        backup: plan.system.backup.clone(),
        kind: "settings",
    };
    *lock(&state.pending_git) = Some(PendingGit::Repair(plan));
    Ok(v)
}

/// Writes the plan that was shown (backup first; refused when the file
/// changed in between).
#[tauri::command]
pub fn apply_git_plan(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let pending = lock(&state.pending_git).take();
    match pending {
        Some(PendingGit::File(plan)) => {
            let env = state.git_env()?;
            plan.apply(&env).map_err(err)?;
        }
        Some(PendingGit::Repair(plan)) => {
            git_tool::apply_repair(&state.layout, &plan).map_err(err)?;
        }
        None => return Err(crate::i18n::t().errors.fix_expired.clone()),
    }
    tray::refresh(&app);
    Ok(())
}

#[tauri::command]
pub fn cancel_git_plan(state: State<'_, AppState>) {
    *lock(&state.pending_git) = None;
}

/// Generates an `ed25519` key in a console of its own, where `ssh-keygen`
/// asks for the passphrase. Returns whether the key exists afterwards.
#[tauri::command]
pub async fn git_ssh_new(
    state: State<'_, AppState>,
    name: String,
    comment: String,
) -> Result<bool, String> {
    let env = state.git_env()?;
    let keygen = git::keygen_exe(&state.layout);
    if !keygen.is_file() {
        return Err(crate::i18n::t().errors.git_not_installed.clone());
    }
    let key = git::plan_new_key(&env, &name, &comment).map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || git::generate(&env, &keygen, &key, true))
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

/// `ssh-add` of Windows in a console, for the passphrase.
#[tauri::command]
pub async fn git_ssh_add(state: State<'_, AppState>, name: String) -> Result<bool, String> {
    let env = state.git_env()?;
    tauri::async_runtime::spawn_blocking(move || git::add_to_agent(&env, &name, true))
        .await
        .map_err(|e| e.to_string())?
        .map(|code| code == 0)
        .map_err(err)
}

/// Puts the public key on the clipboard (only a `.pub` file is read).
#[tauri::command]
pub fn copy_git_public_key(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let env = state.git_env()?;
    let text = git::read_public(&env, &name).map_err(err)?;
    crate::clipboard::set_text(&text)
}

/// Opens `.ssh` in Explorer (the folder only).
#[tauri::command]
pub fn open_ssh_folder(state: State<'_, AppState>) -> Result<(), String> {
    let env = state.git_env()?;
    let dir = env.ssh_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::actions::open_folder(&dir)
}

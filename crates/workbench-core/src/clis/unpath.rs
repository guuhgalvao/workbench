//! Takes another copy of a managed CLI out of the PATH (phase 25, after the
//! tests of 0.25.0-rc.1): only the PATH entry of its folder leaves; the
//! program stays where it is (nothing is uninstalled or deleted, rule 2).
//!
//! Only for a CLI that Workbench manages and has installed, so the one of
//! Workbench is what a terminal finds afterwards. The user PATH changes here,
//! with a backup; the system PATH only through the elevated `cli-system`
//! action, which the person runs (rules 1 and 4). A folder with other
//! programs never leaves the PATH (the folder of Docker Desktop has
//! `kubectl.exe` and `docker.exe`): the plan names them and refuses.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::Cli;
use super::detect::{Origin, expand, origin_of, variables};
use super::install;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::backup;
use crate::platform::env::{self, EnvKey, EnvValue, Hive, Scope, ValueKind};
use crate::platform::pathvar;
use crate::platform::userpath::{self, PathRemoval};

/// Why a copy cannot leave the PATH.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// The CLI is only detected: without it there would be none.
    NotManaged,
    /// The one of Workbench is not installed.
    NotInstalled,
    /// Not a program of this CLI (another name, or gone).
    NotACopy,
    /// The copy of Workbench itself, or a folder of the root.
    OfWorkbench,
    /// An alias of the Store or of WinGet: the folder is shared.
    Alias,
    /// An npm, pnpm, Yarn or Bun global: the folder is shared.
    Npm,
    /// Its folder is not in the PATH (a global of another Node).
    NotOnPath,
    /// The folder has other programs, which would leave with it.
    Shared,
}

/// What taking a copy out of the PATH changes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpathPlan {
    pub id: String,
    /// The program found.
    pub copy: PathBuf,
    pub folder: PathBuf,
    /// The change of the user PATH (nothing removed when the folder is not
    /// in it).
    pub user: PathRemoval,
    /// The entries of the system PATH, as written, that give this folder:
    /// they leave only through the elevated `cli-system` action.
    pub system: Vec<String>,
    /// The other programs of the folder (at most [`MAX_OTHERS`]).
    pub others: Vec<String>,
    pub refusal: Option<Refusal>,
}

impl UnpathPlan {
    /// The `wb` command that takes the system entries out (as administrator).
    pub fn system_command(&self) -> Option<String> {
        if self.system.is_empty() || self.refusal.is_some() {
            return None;
        }
        let entries: Vec<String> = self
            .system
            .iter()
            .map(|e| format!("--entry \"{e}\""))
            .collect();
        Some(format!(
            "wb admin run cli-system --cli {} {} --apply",
            self.id,
            entries.join(" ")
        ))
    }
}

/// The most other programs a plan names.
pub const MAX_OTHERS: usize = 12;

/// The extensions a terminal runs from a PATH folder.
const RUNNABLE: &[&str] = &["exe", "cmd", "bat", "com", "ps1"];

/// The other programs of `folder`: the ones a terminal runs, other than the
/// names of `cli` and the uninstallers of its installer.
pub fn other_programs(cli: &Cli, folder: &Path) -> Vec<String> {
    let own: Vec<String> = cli.names.iter().map(|n| n.to_lowercase()).collect();
    let mut out: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            let lower = name.to_lowercase();
            let runnable = Path::new(&lower)
                .extension()
                .is_some_and(|x| RUNNABLE.contains(&x.to_string_lossy().as_ref()));
            runnable
                && !own.contains(&lower)
                && !lower.starts_with("unins")
                && !lower.starts_with("uninstall")
        })
        .collect();
    out.sort_by_key(|n| n.to_lowercase());
    out.truncate(MAX_OTHERS);
    out
}

/// The PATH of `key`; a key without one has an empty PATH.
fn read_path(key: &EnvKey) -> Result<EnvValue> {
    match env::read_path(key) {
        Err(Error::ValueMissing { .. }) => Ok(EnvValue {
            kind: ValueKind::ExpandSz,
            raw: String::new(),
        }),
        other => other,
    }
}

/// The entries of the PATH of `key`, as written, whose folder is `folder`.
fn entries_of(key: &EnvKey, user: &EnvKey, folder: &Path) -> Result<Vec<String>> {
    let vars = variables(user);
    let wanted = pathvar::normalize(&folder.to_string_lossy());
    Ok(read_path(key)?
        .entries()
        .into_iter()
        .filter(|raw| {
            expand(raw.trim(), &vars).is_some_and(|e| pathvar::normalize(e.trim()) == wanted)
        })
        .collect())
}

/// Plans taking `copy` (a program of `cli` found in the PATH) out of it.
/// Read-only.
pub fn plan(
    layout: &Layout,
    user: &EnvKey,
    system: &EnvKey,
    cli: &Cli,
    copy: &Path,
) -> Result<UnpathPlan> {
    let folder = copy.parent().map(Path::to_path_buf).unwrap_or_default();
    let current = read_path(user)?;
    let mut p = UnpathPlan {
        id: cli.id.clone(),
        copy: copy.to_path_buf(),
        folder: folder.clone(),
        user: userpath::remove(user, current, &[]),
        system: Vec::new(),
        others: Vec::new(),
        refusal: None,
    };
    let name = copy
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let refusal = if cli.managed.is_none() {
        Some(Refusal::NotManaged)
    } else if install::installed(layout, cli).is_empty() {
        Some(Refusal::NotInstalled)
    } else if !cli.names.iter().any(|n| n.to_lowercase() == name)
        || fs::symlink_metadata(copy).is_err()
        || !copy.is_absolute()
    {
        Some(Refusal::NotACopy)
    } else if pathvar::is_within(&folder.to_string_lossy(), &layout.root) {
        Some(Refusal::OfWorkbench)
    } else {
        match origin_of(layout, cli, &folder, false) {
            Origin::Workbench => Some(Refusal::OfWorkbench),
            Origin::Alias => Some(Refusal::Alias),
            Origin::Npm => Some(Refusal::Npm),
            Origin::System | Origin::User => None,
        }
    };
    if refusal.is_some() {
        p.refusal = refusal;
        return Ok(p);
    }
    let in_user = entries_of(user, user, &folder)?;
    p.system = entries_of(system, user, &folder)?;
    if in_user.is_empty() && p.system.is_empty() {
        p.refusal = Some(Refusal::NotOnPath);
        return Ok(p);
    }
    p.others = other_programs(cli, &folder);
    if !p.others.is_empty() {
        p.refusal = Some(Refusal::Shared);
        p.system.clear();
        return Ok(p);
    }
    let raw: Vec<PathBuf> = in_user.iter().map(PathBuf::from).collect();
    p.user = userpath::remove(user, p.user.current.clone(), &raw);
    Ok(p)
}

/// Takes the user PATH entries of a plan out, with a backup of the PATH
/// first. Refuses a refused plan, `HKLM` and a PATH that changed after the
/// plan. Returns the backup folder, or `None` when the user PATH had none
/// (the system entries are the elevated action). Does not broadcast
/// `WM_SETTINGCHANGE` (the caller does, for real keys).
pub fn apply(layout: &Layout, plan: &UnpathPlan) -> Result<Option<PathBuf>> {
    if let Some(r) = plan.refusal {
        return Err(Error::BadData {
            what: plan.copy.display().to_string(),
            message: format!("it cannot leave the PATH ({r:?})"),
        });
    }
    let key = &plan.user.key;
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    if plan.user.is_noop() {
        return Ok(None);
    }
    if env::read_path(key)? != plan.user.current {
        return Err(Error::PathChanged { scope: Scope::User });
    }
    let dir = backup::backup_path(layout, Scope::User, key)?;
    env::write(key, "Path", &plan.user.new)?;
    Ok(Some(dir))
}

#[cfg(test)]
mod tests;

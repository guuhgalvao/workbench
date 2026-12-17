//! Leaving nvm-windows (`wb node migrate-nvm`): the user side of the move.
//!
//! - Moves `<root>\nodejs` (the nvm symlink, renamed as a link) and
//!   `<root>\nvm` to `_archive\nvm\` (or `_archive\nvm-<ts>\` when that
//!   exists). Nothing is deleted.
//! - Removes `NVM_HOME` and `NVM_SYMLINK` from the user environment, and the
//!   nvm entries and the stand-alone pnpm folder (`%LOCALAPPDATA%\pnpm`,
//!   once the managed pnpm is installed) from the user PATH, with a backup.
//!
//! The system side (`HKLM`: the PATH entries and the variables) is removed by
//! the elevated script [`SYSTEM_SCRIPT`], which the user runs first: until
//! then the apply is refused, so `node` never stops working in between.
//! A Node version must be installed in `bin\node`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::backup;
use crate::platform::env::{self, EnvKey, EnvValue, Hive, Scope, ValueKind};
use crate::platform::pathvar;
use crate::platform::userpath::{self, PathRemoval};
use crate::platform::winapi;
use crate::tools::{self, Tool};

/// The elevated script for the system side.
pub const SYSTEM_SCRIPT: &str = "wb admin run nvm-system --apply";
/// The nvm-windows variables.
pub const VARS: [&str; 2] = ["NVM_HOME", "NVM_SYMLINK"];
const PATH: &str = "Path";

/// A rename into `_archive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    /// The item is a link (the `nodejs` symlink): the link itself moves.
    pub link: bool,
}

/// What [`apply`] will do. Read-only.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigratePlan {
    pub moves: Vec<Move>,
    /// `NVM_HOME` / `NVM_SYMLINK` of the user environment, removed.
    pub user_vars: Vec<(String, EnvValue)>,
    pub path_exists: bool,
    /// nvm and stand-alone pnpm entries removed from the user PATH.
    pub path: PathRemoval,
    /// The stand-alone pnpm folder stays in the PATH because the managed
    /// pnpm is not installed yet.
    pub pnpm_kept: Option<String>,
    /// What still points at nvm in the system environment (run
    /// [`SYSTEM_SCRIPT`] first).
    pub system_left: Vec<String>,
    /// Why the migration cannot run now.
    pub blocked: Vec<String>,
}

impl MigratePlan {
    pub fn is_noop(&self) -> bool {
        self.moves.is_empty() && self.user_vars.is_empty() && self.path.is_noop()
    }
}

/// What [`apply`] did.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateOutcome {
    pub backup: Option<PathBuf>,
    pub moved: Vec<Move>,
    pub vars_removed: Vec<String>,
    pub path_removed: Vec<String>,
}

impl MigrateOutcome {
    pub fn changed_environment(&self) -> bool {
        !self.vars_removed.is_empty() || !self.path_removed.is_empty()
    }
}

/// `_archive\nvm`, or `_archive\nvm-<ts>` when it exists.
fn archive_target(layout: &Layout) -> PathBuf {
    let base = layout.archive_dir().join("nvm");
    if fs::symlink_metadata(&base).is_err() {
        return base;
    }
    layout
        .archive_dir()
        .join(format!("nvm-{}", winapi::local_timestamp()))
}

/// The entries of the system PATH and the system variables of nvm.
fn system_leftovers(layout: &Layout, system: &EnvKey) -> Result<Vec<String>> {
    let mut out = Vec::new();
    if let Ok(path) = env::read_path(system) {
        for e in path.entries() {
            if pathvar::is_within(&e, &layout.nvm_dir())
                || pathvar::normalize(&e)
                    == pathvar::normalize(&layout.nvm_symlink().to_string_lossy())
            {
                out.push(format!("system PATH: {e}"));
            }
        }
    }
    for v in VARS {
        if let Some(val) = env::read(system, v)? {
            out.push(format!("system variable {v} = {}", val.raw));
        }
    }
    Ok(out)
}

/// Plans the migration. `legacy_pnpm` is the stand-alone pnpm folder
/// (`%LOCALAPPDATA%\pnpm`), removed from the user PATH once the managed
/// pnpm is installed.
pub fn plan(
    layout: &Layout,
    user: &EnvKey,
    system: &EnvKey,
    legacy_pnpm: Option<&Path>,
) -> Result<MigratePlan> {
    let archive = archive_target(layout);
    let mut moves = Vec::new();
    for (from, name) in [(layout.nvm_symlink(), "nodejs"), (layout.nvm_dir(), "nvm")] {
        if let Ok(m) = fs::symlink_metadata(&from) {
            moves.push(Move {
                link: m.file_type().is_symlink()
                    || crate::platform::junction::is_reparse_point(&from),
                to: archive.join(name),
                from,
            });
        }
    }
    let mut user_vars = Vec::new();
    for v in VARS {
        if let Some(val) = env::read(user, v)? {
            user_vars.push((v.to_string(), val));
        }
    }
    let (path_exists, current) = match env::read(user, PATH)? {
        Some(v) => (true, v),
        None => (
            false,
            EnvValue {
                kind: ValueKind::ExpandSz,
                raw: String::new(),
            },
        ),
    };
    let pnpm_installed = !tools::discover(layout, Tool::Pnpm)?.installs.is_empty();
    let mut remove = vec![layout.nvm_dir(), layout.nvm_symlink()];
    let mut pnpm_kept = None;
    if let Some(p) = legacy_pnpm {
        let entries = current.entries();
        let literal = PathBuf::from(r"%LOCALAPPDATA%\pnpm");
        let present = pathvar::position(&entries, p).is_some()
            || pathvar::position(&entries, &literal).is_some();
        if pnpm_installed {
            remove.push(p.to_path_buf());
            remove.push(literal);
        } else if present {
            pnpm_kept = Some(p.display().to_string());
        }
    }
    let path = userpath::remove(user, current, &remove);
    let system_left = system_leftovers(layout, system)?;
    let mut blocked = Vec::new();
    if !system_left.is_empty() {
        blocked.push(format!(
            "the system environment still points at nvm: run {SYSTEM_SCRIPT} first (Windows asks for administrator)"
        ));
    }
    if tools::discover(layout, Tool::Node)?.installs.is_empty() {
        blocked.push("no Node version in bin\\node: install one first (wb node install)".into());
    }
    Ok(MigratePlan {
        moves,
        user_vars,
        path_exists,
        path,
        pnpm_kept,
        system_left,
        blocked,
    })
}

/// Applies a plan: refuses a blocked plan, `HKLM` and values changed after
/// the plan; backs up the user PATH and the nvm variables, moves the folders
/// (the link first; the link goes back if the folder cannot move), then
/// writes the environment.
pub fn apply(layout: &Layout, plan: &MigratePlan) -> Result<MigrateOutcome> {
    if let Some(why) = plan.blocked.first() {
        return Err(Error::Migration {
            what: "nvm-windows".into(),
            message: why.clone(),
        });
    }
    let key = &plan.path.key;
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    let mut out = MigrateOutcome::default();
    if plan.is_noop() {
        return Ok(out);
    }
    let expected = plan.path_exists.then(|| plan.path.current.clone());
    if env::read(key, PATH)? != expected {
        return Err(Error::PathChanged { scope: Scope::User });
    }
    for (name, value) in &plan.user_vars {
        if env::read(key, name)?.as_ref() != Some(value) {
            return Err(Error::EnvChanged { name: name.clone() });
        }
    }
    let write_env = !plan.path.is_noop() || !plan.user_vars.is_empty();
    if write_env {
        let mut names = vec![PATH];
        names.extend(VARS);
        out.backup = Some(backup::backup_environment(
            layout,
            "migrate-nvm",
            key,
            &names,
        )?);
    }
    for m in &plan.moves {
        if fs::symlink_metadata(&m.to).is_ok() {
            return Err(Error::Migration {
                what: m.to.display().to_string(),
                message: "already exists".into(),
            });
        }
    }
    for m in &plan.moves {
        if let Some(parent) = m.to.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        if let Err(e) = fs::rename(&m.from, &m.to) {
            // Put back what already moved, so nothing is half done.
            for done in out.moved.iter().rev() {
                let _ = fs::rename(&done.to, &done.from);
            }
            return Err(Error::Migration {
                what: m.from.display().to_string(),
                message: format!(
                    "could not move it to {} ({e}); is a node.exe from it running?",
                    m.to.display()
                ),
            });
        }
        out.moved.push(m.clone());
    }
    if !plan.path.is_noop() {
        env::write(key, PATH, &plan.path.new)?;
        out.path_removed = plan.path.removed.clone();
    }
    for (name, _) in &plan.user_vars {
        env::remove(key, name)?;
        out.vars_removed.push(name.clone());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestDir, TestKey, fake_node_install, fake_pnpm_install};

    #[test]
    fn moves_nvm_to_the_archive_and_cleans_the_user_environment() {
        let t = TestDir::new("nvm-migrate");
        let l = t.layout();
        let k = TestKey::new("nvm-migrate");
        let nvm = l.nvm_dir();
        fs::create_dir_all(nvm.join("v24.16.0")).unwrap();
        fs::write(nvm.join("nvm.exe"), b"x").unwrap();
        // A junction stands in for the nvm symlink (creating a symlink needs
        // admin or the Developer Mode).
        ::junction::create(nvm.join("v24.16.0"), l.nvm_symlink()).unwrap();
        let pnpm = t.path.join(r"Local\pnpm");
        let rest = format!(r"C:\a;{};{};C:\b", pnpm.display(), nvm.display());
        k.set_user_path(&rest, ValueKind::Sz);
        k.set_user_value("NVM_HOME", &nvm.to_string_lossy(), ValueKind::ExpandSz);
        k.set_user_value(
            "NVM_SYMLINK",
            &l.nvm_symlink().to_string_lossy(),
            ValueKind::ExpandSz,
        );
        k.set_system_path(
            &format!(
                r"C:\Windows;{};{}",
                nvm.display(),
                l.nvm_symlink().display()
            ),
            ValueKind::Sz,
        );

        // Blocked: the system still has nvm, and there is no Node in bin\node.
        let p = plan(&l, &k.user(), &k.system(), Some(&pnpm)).unwrap();
        assert_eq!(p.blocked.len(), 2);
        assert_eq!(p.system_left.len(), 2);
        assert!(matches!(apply(&l, &p), Err(Error::Migration { .. })));

        k.set_system_path(r"C:\Windows", ValueKind::Sz);
        fake_node_install(&l, "24.22.3", &[]);
        let p = plan(&l, &k.user(), &k.system(), Some(&pnpm)).unwrap();
        assert!(p.blocked.is_empty());
        // The managed pnpm is not installed: the stand-alone one stays.
        assert!(p.pnpm_kept.is_some());
        fake_pnpm_install(&l, "12.22.0");
        let p = plan(&l, &k.user(), &k.system(), Some(&pnpm)).unwrap();
        assert_eq!(p.pnpm_kept, None);
        assert_eq!(p.moves.len(), 2);
        assert!(p.moves[0].link && !p.moves[1].link);
        assert_eq!(p.moves[1].to, l.archive_dir().join(r"nvm\nvm"));

        let out = apply(&l, &p).unwrap();
        assert_eq!(out.moved.len(), 2);
        assert!(!nvm.exists() && fs::symlink_metadata(l.nvm_symlink()).is_err());
        assert!(l.archive_dir().join(r"nvm\nvm\nvm.exe").is_file());
        assert!(crate::platform::junction::is_reparse_point(
            &l.archive_dir().join(r"nvm\nodejs")
        ));
        let path = env::read_path(&k.user()).unwrap();
        assert_eq!(path.raw, r"C:\a;C:\b");
        assert_eq!(path.kind, ValueKind::Sz);
        assert_eq!(env::read(&k.user(), "NVM_HOME").unwrap(), None);
        let b = backup::read_env_backup(out.backup.as_ref().unwrap()).unwrap();
        assert_eq!(b.values.len(), 3);
        assert!(
            plan(&l, &k.user(), &k.system(), Some(&pnpm))
                .unwrap()
                .is_noop()
        );
    }
}

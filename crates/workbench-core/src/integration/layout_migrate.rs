//! The data and tmp layout of phase 16 (part 2): the caches in one folder
//! per tool (`data\npm\cache`, `data\pnpm\cache`, `data\uv\cache`,
//! `data\python\…`), the PHP temporaries in `tmp\php` and the logs in
//! `data\logs`.
//!
//! `wb layout migrate` moves what a root from before still has in the old
//! places ([`Layout::old_locations`]): it renames the folders (refusing when
//! one is in use, never replacing anything), moves the PHP temporaries of
//! `tmp\` into `tmp\php`, points the user variables and the npmrc of each
//! Node version at the new folders, and changes the four paths of the PHP
//! profile that still have the old default (then every php.ini, with its
//! diff and backup). Everything is backed up first in
//! `data\backup\<ts>-layout`, which [`plan_undo`] reads to undo it.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{VarPlan, VarState, plan_vars, refuse_hklm};
use crate::error::{Error, Result};
use crate::install::download::{self, Tools};
use crate::layout::Layout;
use crate::php::install::PhpRunner;
use crate::php::profile;
use crate::php::profile_edit::{self, ApplyAllOutcome, ApplyAllPlan};
use crate::platform::backup;
use crate::platform::env::{self, EnvKey, EnvValue};
use crate::platform::{pathvar, winapi};
use crate::tools::{self, Tool, node};

/// The paths of the PHP profile that moved: key, the value before phase 16,
/// the new one.
pub const PROFILE_PATHS: &[(&str, &str, &str)] = &[
    (
        "error_log",
        "{root}/tmp/php_errors.log",
        "{root}/data/logs/php_errors.log",
    ),
    ("session.save_path", "{root}/tmp", "{root}/tmp/php"),
    ("upload_tmp_dir", "{root}/tmp", "{root}/tmp/php"),
    ("sys_temp_dir", "{root}/tmp", "{root}/tmp/php"),
];

const JOURNAL: &str = "moves.json";
const LABEL: &str = "layout";

/// A rename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// The npmrc of a Node version whose `cache=` is still `data\npm-cache`.
#[derive(Debug, Clone, Serialize)]
pub struct NpmrcChange {
    pub path: PathBuf,
    #[serde(skip)]
    pub current: String,
    #[serde(skip)]
    pub new: String,
}

/// A path of the PHP profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileKey {
    pub key: String,
    /// The value in `profile.json`.
    pub value: String,
    /// The value of the new layout.
    pub new: String,
}

/// What a root still has in the old layout. Read-only, without `php.exe`
/// (the doctor uses it).
#[derive(Debug, Clone, Serialize)]
pub struct Pending {
    pub key: EnvKey,
    /// The folders and logs to move.
    pub moves: Vec<Move>,
    /// Moves whose destination exists already: the migration refuses them.
    pub conflicts: Vec<Move>,
    /// The PHP temporaries in `tmp\` (sessions, Symfony Process, Pint),
    /// moved to `tmp\php` when not in use.
    pub temp_files: Vec<PathBuf>,
    /// The user variables still pointing at an old place.
    pub vars: Vec<VarPlan>,
    pub npmrc: Vec<NpmrcChange>,
    /// The profile paths with the old default: they change.
    pub profile: Vec<ProfileKey>,
    /// The profile paths changed by hand: they stay (`new` is the new
    /// default, for the warning).
    pub profile_kept: Vec<ProfileKey>,
}

impl Pending {
    /// Nothing left in the old layout (the temporaries and the paths kept
    /// by hand do not count).
    pub fn is_noop(&self) -> bool {
        self.moves.is_empty()
            && self.conflicts.is_empty()
            && self.vars.is_empty()
            && self.npmrc.is_empty()
            && self.profile.is_empty()
    }
}

/// True when `raw` is the place of before phase 16 of what is now `new`
/// ([`Layout::old_locations`]): the migration moves it.
pub fn is_old_value(layout: &Layout, new: &Path, raw: &str) -> bool {
    let n = |p: &Path| pathvar::normalize(&p.to_string_lossy());
    layout
        .old_locations()
        .iter()
        .any(|(old, to)| n(to) == n(new) && pathvar::normalize(raw) == n(old))
}

/// `sess_*`, `sf_proc_*` and the 32-hex caches of Laravel Pint.
fn is_php_temp(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("sess_")
        || crate::cleanup::temp::is_sf_proc(&n)
        || crate::cleanup::temp::is_hex32(&n)
}

/// `php_errors.log` -> `php_errors-from-tmp.log`: a log moved next to the
/// one the new layout already started.
fn beside(to: &Path) -> PathBuf {
    let stem = to
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = to
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    to.with_file_name(format!("{stem}-from-tmp{ext}"))
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// What is still in the old layout. Read-only.
pub fn pending(layout: &Layout, user: &EnvKey) -> Result<Pending> {
    let (mut moves, mut conflicts) = (Vec::new(), Vec::new());
    for (from, to) in layout.old_locations() {
        let Ok(m) = fs::symlink_metadata(&from) else {
            continue;
        };
        let to = if m.is_file() && exists(&to) {
            beside(&to)
        } else {
            to
        };
        let mv = Move { from, to };
        if exists(&mv.to) {
            conflicts.push(mv);
        } else {
            moves.push(mv);
        }
    }

    let mut temp_files: Vec<PathBuf> = fs::read_dir(layout.tmp_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| is_php_temp(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    temp_files.sort();

    let vars: Vec<VarPlan> = plan_vars(layout, user, true)?
        .into_iter()
        .filter(|v| matches!(v.state, VarState::Obsolete { .. }))
        .collect();

    let old_cache = layout.data_dir().join("npm-cache");
    let mut npmrc = Vec::new();
    for i in tools::discover(layout, Tool::Node)?.installs {
        let path = node::npmrc_path(&i.dir);
        let Ok(current) = fs::read_to_string(&path) else {
            continue;
        };
        let old = current.lines().any(|l| {
            l.split_once('=').is_some_and(|(k, v)| {
                k.trim().eq_ignore_ascii_case("cache")
                    && pathvar::normalize(v.trim())
                        == pathvar::normalize(&old_cache.to_string_lossy())
            })
        });
        if old {
            let new = node::npmrc_text(layout, Some(&current));
            npmrc.push(NpmrcChange { path, current, new });
        }
    }

    let (mut prof, mut kept) = (Vec::new(), Vec::new());
    let path = layout.profile_path();
    if path.is_file() {
        let p = profile::load(&path)?;
        for (key, old, new) in PROFILE_PATHS {
            let Some(value) = p.paths.get(key) else {
                continue;
            };
            let k = ProfileKey {
                key: key.to_string(),
                value: value.to_string(),
                new: new.to_string(),
            };
            if value == *old {
                prof.push(k);
            } else if value != *new {
                kept.push(k);
            }
        }
    }

    Ok(Pending {
        key: user.clone(),
        moves,
        conflicts,
        temp_files,
        vars,
        npmrc,
        profile: prof,
        profile_kept: kept,
    })
}

/// What [`apply`] will do.
#[derive(Debug, Clone, Serialize)]
pub struct LayoutPlan {
    #[serde(flatten)]
    pub pending: Pending,
    /// The profile saved with the new paths and every php.ini written
    /// from it (with the diffs).
    pub apply_all: Option<ApplyAllPlan>,
}

impl LayoutPlan {
    pub fn is_noop(&self) -> bool {
        self.pending.is_noop() && self.pending.temp_files.is_empty()
    }
}

/// Plans the migration. Read-only (runs `php -m` for the php.ini plans);
/// `download_pecl` as in [`profile_edit::plan_apply_all`].
pub fn plan(
    layout: &Layout,
    user: &EnvKey,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    download_pecl: bool,
) -> Result<LayoutPlan> {
    let pending = pending(layout, user)?;
    let apply_all = if pending.profile.is_empty() {
        None
    } else {
        let mut p = profile::load(&layout.profile_path())?;
        for k in &pending.profile {
            p.paths.insert(k.key.clone(), k.new.clone());
        }
        Some(profile_edit::plan_apply_all(
            layout,
            tools,
            php,
            p,
            download_pecl,
        )?)
    };
    Ok(LayoutPlan { pending, apply_all })
}

/// `moves.json` of the backup folder.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Journal {
    pub schema: u32,
    /// Every rename done, temporaries included.
    pub moves: Vec<Move>,
    /// Each npmrc and its copy in the backup folder.
    pub npmrc: Vec<Move>,
    /// The backup folder of the profile and the php.ini (`<ts>-apply-all`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apply_all: Option<PathBuf>,
}

fn write_journal(dir: &Path, j: &Journal) -> Result<()> {
    let text = serde_json::to_string_pretty(j).map_err(|e| Error::Json {
        path: dir.join(JOURNAL),
        source: e,
    })?;
    download::write_replace(&dir.join(JOURNAL), text.as_bytes())
}

fn read_journal(dir: &Path) -> Result<Journal> {
    let p = dir.join(JOURNAL);
    let text = fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
    serde_json::from_str(&text).map_err(|e| Error::Json { path: p, source: e })
}

/// What [`apply`] did.
#[derive(Debug, Clone, Serialize)]
pub struct LayoutOutcome {
    pub backup: PathBuf,
    pub moved: Vec<Move>,
    /// PHP temporaries moved to `tmp\php` (the ones in use stay).
    pub temp_moved: usize,
    pub vars_set: Vec<String>,
    pub npmrc_written: Vec<PathBuf>,
    pub apply_all: Option<ApplyAllOutcome>,
}

impl LayoutOutcome {
    pub fn changed_environment(&self) -> bool {
        !self.vars_set.is_empty()
    }
}

fn migration_error(what: &Path, message: String) -> Error {
    Error::Migration {
        what: what.display().to_string(),
        message,
    }
}

/// Renames `moves` in order; on a failure, the ones already done go back
/// and the error names the folder.
fn rename_all(moves: &[Move]) -> Result<Vec<Move>> {
    let mut done: Vec<Move> = Vec::new();
    for m in moves {
        if let Some(parent) = m.to.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        if let Err(e) = winapi::rename_no_replace(&m.from, &m.to) {
            for d in done.iter().rev() {
                let _ = winapi::rename_no_replace(&d.to, &d.from);
            }
            return Err(migration_error(
                &m.from,
                format!(
                    "could not move it to {} ({e}); close what uses it and try again",
                    m.to.display()
                ),
            ));
        }
        done.push(m.clone());
    }
    Ok(done)
}

/// Refuses when the php.ini plans are stale or the profile has errors.
fn check_apply_all(a: &ApplyAllPlan) -> Result<()> {
    if a.save.has_errors() {
        return Err(migration_error(
            &a.save.path,
            "the profile has errors (wb doctor)".into(),
        ));
    }
    if fs::read_to_string(&a.save.path).ok().as_deref() != Some(a.save.current.as_str()) {
        return Err(Error::FileChanged {
            path: a.save.path.clone(),
        });
    }
    for e in &a.builds {
        if fs::read_to_string(&e.ini).ok() != e.current {
            return Err(Error::FileChanged {
                path: e.ini.clone(),
            });
        }
    }
    Ok(())
}

/// Applies a plan: checks that nothing changed since it (before writing
/// anything), backs up, renames, then the variables, the npmrc and the
/// profile with every php.ini. The caller broadcasts `WM_SETTINGCHANGE`
/// (real keys) and restarts the PHP groups.
pub fn apply(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    plan: &LayoutPlan,
) -> Result<LayoutOutcome> {
    let p = &plan.pending;
    let key = &p.key;
    refuse_hklm(key)?;
    if let Some(c) = p.conflicts.first() {
        return Err(migration_error(
            &c.from,
            format!(
                "{} exists already: move one of them aside by hand",
                c.to.display()
            ),
        ));
    }
    for v in &p.vars {
        if env::read(key, &v.name)?.as_ref() != v.value() {
            return Err(Error::EnvChanged {
                name: v.name.clone(),
            });
        }
    }
    for c in &p.npmrc {
        if fs::read_to_string(&c.path).ok().as_deref() != Some(c.current.as_str()) {
            return Err(Error::FileChanged {
                path: c.path.clone(),
            });
        }
    }
    if let Some(a) = &plan.apply_all {
        check_apply_all(a)?;
    }

    let names: Vec<&str> = p.vars.iter().map(|v| v.name.as_str()).collect();
    let dir = backup::backup_environment(layout, LABEL, key, &names)?;
    let mut journal = Journal {
        schema: 1,
        moves: p.moves.clone(),
        ..Journal::default()
    };
    for (n, c) in p.npmrc.iter().enumerate() {
        let copy = dir.join(format!(r"npmrc\{n}.npmrc"));
        download::write_replace(&copy, c.current.as_bytes())?;
        journal.npmrc.push(Move {
            from: c.path.clone(),
            to: copy,
        });
    }
    // Written before the renames: an interruption still leaves the list.
    write_journal(&dir, &journal)?;

    let moved = rename_all(&p.moves)?;
    let mut temp_moved = 0;
    if !p.temp_files.is_empty() {
        let php_tmp = layout.php_tmp();
        fs::create_dir_all(&php_tmp).map_err(|e| Error::io(&php_tmp, e))?;
        for f in &p.temp_files {
            let Some(name) = f.file_name() else { continue };
            let to = php_tmp.join(name);
            if !exists(&to) && winapi::rename_no_replace(f, &to).is_ok() {
                journal.moves.push(Move {
                    from: f.clone(),
                    to,
                });
                temp_moved += 1;
            }
        }
    }
    write_journal(&dir, &journal)?;

    let mut vars_set = Vec::new();
    for v in &p.vars {
        if let VarState::Obsolete { value } = &v.state {
            env::write(
                key,
                &v.name,
                &EnvValue {
                    kind: value.kind,
                    raw: v.ours.clone(),
                },
            )?;
            vars_set.push(v.name.clone());
        }
    }
    let mut npmrc_written = Vec::new();
    for c in &p.npmrc {
        download::write_replace(&c.path, c.new.as_bytes())?;
        npmrc_written.push(c.path.clone());
    }
    let apply_all = match &plan.apply_all {
        Some(a) => {
            let out = profile_edit::apply_apply_all(layout, tools, php, a)?;
            journal.apply_all = Some(out.backup_dir.clone());
            write_journal(&dir, &journal)?;
            Some(out)
        }
        None => None,
    };
    Ok(LayoutOutcome {
        backup: dir,
        moved,
        temp_moved,
        vars_set,
        npmrc_written,
        apply_all,
    })
}

// -------------------------------------------------------------------- undo

/// A variable as it goes back.
#[derive(Debug, Clone, Serialize)]
pub struct VarRestore {
    pub name: String,
    pub now: Option<EnvValue>,
    pub before: Option<EnvValue>,
}

/// What [`apply_undo`] will do, from a `<ts>-layout` backup folder.
#[derive(Debug, Clone, Serialize)]
pub struct UndoPlan {
    pub dir: PathBuf,
    pub key: EnvKey,
    /// The renames back (`from` is the new place).
    pub moves: Vec<Move>,
    /// Renames that cannot go back: the new place is gone or the old one
    /// exists again.
    pub skipped: Vec<Move>,
    pub vars: Vec<VarRestore>,
    /// Each npmrc and the copy it gets back from.
    pub npmrc: Vec<Move>,
    /// The profile and every php.ini as they were before.
    pub apply_all: Option<ApplyAllPlan>,
}

impl UndoPlan {
    pub fn is_noop(&self) -> bool {
        self.moves.is_empty()
            && self.vars.is_empty()
            && self.npmrc.is_empty()
            && self
                .apply_all
                .as_ref()
                .is_none_or(|a| a.save.is_noop() && a.builds.iter().all(|b| b.is_noop()))
    }
}

/// Plans undoing the migration saved in `dir`. Read-only.
pub fn plan_undo(
    layout: &Layout,
    user: &EnvKey,
    dir: &Path,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    download_pecl: bool,
) -> Result<UndoPlan> {
    let journal = read_journal(dir)?;
    let env_backup = backup::read_env_backup(dir)?;
    if env_backup.key != *user {
        return Err(migration_error(
            dir,
            format!("this backup is of {}, not of {user}", env_backup.key),
        ));
    }
    let (mut moves, mut skipped) = (Vec::new(), Vec::new());
    for m in journal.moves.iter().rev() {
        let back = Move {
            from: m.to.clone(),
            to: m.from.clone(),
        };
        if exists(&back.from) && !exists(&back.to) {
            moves.push(back);
        } else {
            skipped.push(back);
        }
    }
    let mut vars = Vec::new();
    for (name, before) in env_backup.values {
        let now = env::read(user, &name)?;
        if now != before {
            vars.push(VarRestore { name, now, before });
        }
    }
    let npmrc = journal
        .npmrc
        .into_iter()
        .filter(|m| fs::read(&m.from).ok() != fs::read(&m.to).ok())
        .collect();
    let apply_all = match &journal.apply_all {
        Some(b) => {
            let before = profile::load(&b.join("profile.json"))?;
            Some(profile_edit::plan_apply_all(
                layout,
                tools,
                php,
                before,
                download_pecl,
            )?)
        }
        None => None,
    };
    Ok(UndoPlan {
        dir: dir.to_path_buf(),
        key: user.clone(),
        moves,
        skipped,
        vars,
        npmrc,
        apply_all,
    })
}

/// What [`apply_undo`] did.
#[derive(Debug, Clone, Serialize)]
pub struct UndoOutcome {
    pub moved: Vec<Move>,
    pub vars_restored: Vec<String>,
    pub npmrc_restored: Vec<PathBuf>,
    pub apply_all: Option<ApplyAllOutcome>,
}

impl UndoOutcome {
    pub fn changed_environment(&self) -> bool {
        !self.vars_restored.is_empty()
    }
}

/// Undoes the migration: the renames back, the variables, the npmrc and
/// the profile with every php.ini (a new backup of those).
pub fn apply_undo(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    plan: &UndoPlan,
) -> Result<UndoOutcome> {
    refuse_hklm(&plan.key)?;
    for v in &plan.vars {
        if env::read(&plan.key, &v.name)? != v.now {
            return Err(Error::EnvChanged {
                name: v.name.clone(),
            });
        }
    }
    if let Some(a) = &plan.apply_all {
        check_apply_all(a)?;
    }
    let moved = rename_all(&plan.moves)?;
    let mut vars_restored = Vec::new();
    for v in &plan.vars {
        match &v.before {
            Some(b) => env::write(&plan.key, &v.name, b)?,
            None => {
                env::remove(&plan.key, &v.name)?;
            }
        }
        vars_restored.push(v.name.clone());
    }
    let mut npmrc_restored = Vec::new();
    for m in &plan.npmrc {
        let text = fs::read(&m.to).map_err(|e| Error::io(&m.to, e))?;
        download::write_replace(&m.from, &text)?;
        npmrc_restored.push(m.from.clone());
    }
    let apply_all = match &plan.apply_all {
        Some(a) => Some(profile_edit::apply_apply_all(layout, tools, php, a)?),
        None => None,
    };
    Ok(UndoOutcome {
        moved,
        vars_restored,
        npmrc_restored,
        apply_all,
    })
}

#[cfg(test)]
mod tests;

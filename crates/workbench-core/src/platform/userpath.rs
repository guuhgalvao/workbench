//! Edits of the user PATH: plan first (read-only), then apply with a backup.
//!
//! Only entries that are missing are added, at the start, in the given order.
//! Every other entry keeps its exact spelling and position, `%VARS%` stay
//! unexpanded and the value kind (`REG_SZ`/`REG_EXPAND_SZ`) is preserved.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::backup;
use crate::platform::env::{self, EnvKey, EnvValue, Hive, Scope};
use crate::platform::pathvar;

/// A planned change of the user PATH.
#[derive(Debug, Clone, Serialize)]
pub struct PathEdit {
    pub key: EnvKey,
    pub current: EnvValue,
    pub new: EnvValue,
    /// Entries that will be added (at the start).
    pub added: Vec<String>,
    /// Obsolete entries of an earlier integration replaced in place (old,
    /// new; the new one is not in `added`).
    pub replaced: Vec<(String, String)>,
}

impl PathEdit {
    pub fn is_noop(&self) -> bool {
        self.added.is_empty() && self.replaced.is_empty()
    }
}

/// Plans adding the missing `entries` at the start of the PATH of `key`.
/// Entries already present (compared normalized) are left where they are.
pub fn plan_prepend(key: &EnvKey, entries: &[PathBuf]) -> Result<PathEdit> {
    Ok(prepend(key, env::read_path(key)?, entries))
}

/// Pure part of [`plan_prepend`]: the edit that adds the missing `entries` to
/// the `current` value of `key`.
pub fn prepend(key: &EnvKey, current: EnvValue, entries: &[PathBuf]) -> PathEdit {
    let existing = current.entries();
    let mut added: Vec<String> = Vec::new();
    for e in entries {
        let s = e.to_string_lossy().into_owned();
        let dup = added
            .iter()
            .any(|a| pathvar::normalize(a) == pathvar::normalize(&s));
        if pathvar::position(&existing, e).is_none() && !dup {
            added.push(s);
        }
    }
    let raw = if added.is_empty() {
        current.raw.clone()
    } else if current.raw.is_empty() {
        pathvar::join(&added)
    } else {
        format!("{};{}", pathvar::join(&added), current.raw)
    };
    PathEdit {
        key: key.clone(),
        new: EnvValue {
            kind: current.kind,
            raw,
        },
        current,
        added,
        replaced: Vec::new(),
    }
}

/// Replaces each obsolete entry of `current` by its new entry, in place.
/// When the new entry is already in the PATH, the obsolete one is just
/// dropped. Returns the new value and the replacements (as written). Pure.
pub fn replace_obsolete(
    current: &EnvValue,
    pairs: &[(PathBuf, PathBuf)],
) -> (EnvValue, Vec<(String, String)>) {
    let entries = current.entries();
    let mut out: Vec<String> = Vec::new();
    let mut replaced = Vec::new();
    for e in &entries {
        match pairs
            .iter()
            .find(|(old, _)| pathvar::normalize(e) == pathvar::normalize(&old.to_string_lossy()))
        {
            Some((_, new)) => {
                let new_s = new.to_string_lossy().into_owned();
                let present = pathvar::position(&entries, new).is_some()
                    || out
                        .iter()
                        .any(|o| pathvar::normalize(o) == pathvar::normalize(&new_s));
                if !present {
                    out.push(new_s.clone());
                }
                replaced.push((e.clone(), new_s));
            }
            None => out.push(e.clone()),
        }
    }
    let raw = if replaced.is_empty() {
        current.raw.clone()
    } else {
        pathvar::join(&out)
    };
    (
        EnvValue {
            kind: current.kind,
            raw,
        },
        replaced,
    )
}

/// A planned removal of entries from a PATH.
#[derive(Debug, Clone, Serialize)]
pub struct PathRemoval {
    pub key: EnvKey,
    pub current: EnvValue,
    pub new: EnvValue,
    /// Entries that will be removed, as written in the PATH.
    pub removed: Vec<String>,
}

impl PathRemoval {
    pub fn is_noop(&self) -> bool {
        self.removed.is_empty()
    }
}

/// Removes every entry equal (normalized) to one of `entries` from `current`.
/// The other entries keep their exact spelling and order (empty ones too) and
/// the kind is preserved. Pure.
pub fn remove(key: &EnvKey, current: EnvValue, entries: &[PathBuf]) -> PathRemoval {
    let wanted: Vec<String> = entries
        .iter()
        .map(|e| pathvar::normalize(&e.to_string_lossy()))
        .filter(|e| !e.is_empty())
        .collect();
    let (removed, kept): (Vec<String>, Vec<String>) = current
        .entries()
        .into_iter()
        .partition(|e| wanted.contains(&pathvar::normalize(e)));
    let raw = if removed.is_empty() {
        current.raw.clone()
    } else {
        pathvar::join(&kept)
    };
    PathRemoval {
        key: key.clone(),
        new: EnvValue {
            kind: current.kind,
            raw,
        },
        current,
        removed,
    }
}

/// Plans adding `bin\php\current` to the user PATH (the fixed entry that makes
/// the junction switch visible in every terminal).
pub fn plan_ensure_current(layout: &Layout, key: &EnvKey) -> Result<PathEdit> {
    plan_prepend(key, &[layout.current_link()])
}

/// Applies a plan: refuses `HKLM` and a PATH that changed after the plan,
/// backs up the current value to `data\backup`, then writes the new value with
/// the same kind. Returns the backup folder, or `None` for a no-op plan.
/// Does not broadcast `WM_SETTINGCHANGE` (the caller does, for real keys).
pub fn apply(layout: &Layout, edit: &PathEdit) -> Result<Option<PathBuf>> {
    if edit.key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: edit.key.to_string(),
        });
    }
    if edit.is_noop() {
        return Ok(None);
    }
    if env::read_path(&edit.key)? != edit.current {
        return Err(Error::PathChanged { scope: Scope::User });
    }
    let dir = backup::backup_path(layout, Scope::User, &edit.key)?;
    env::write(&edit.key, "Path", &edit.new)?;
    Ok(Some(dir))
}

/// True when `entry` is in the PATH of `key`.
pub fn contains(key: &EnvKey, entry: &Path) -> Result<bool> {
    Ok(pathvar::position(&env::read_path(key)?.entries(), entry).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::env::ValueKind;
    use crate::testing::{TestDir, TestKey};

    #[test]
    fn adds_current_at_the_start_preserving_the_rest() {
        let t = TestDir::new("up-add");
        let l = t.layout();
        let k = TestKey::new("up-add");
        let rest = r"%USERPROFILE%\bin;;C:\Program Files\x\";
        k.set_user_path(rest, ValueKind::ExpandSz);

        let plan = plan_ensure_current(&l, &k.user()).unwrap();
        assert_eq!(
            plan.added,
            [l.current_link().to_string_lossy().into_owned()]
        );
        assert_eq!(plan.new.kind, ValueKind::ExpandSz);
        assert_eq!(
            plan.new.raw,
            format!("{};{rest}", l.current_link().display())
        );
        // Planning does not write.
        assert_eq!(env::read_path(&k.user()).unwrap().raw, rest);

        let dir = apply(&l, &plan).unwrap().expect("backup folder");
        assert_eq!(env::read_path(&k.user()).unwrap(), plan.new);
        assert_eq!(backup::read_backup(&dir).unwrap().raw, rest);
        assert!(contains(&k.user(), &l.current_link()).unwrap());

        // Second run: nothing to do, nothing written, no backup.
        let again = plan_ensure_current(&l, &k.user()).unwrap();
        assert!(again.is_noop());
        assert_eq!(apply(&l, &again).unwrap(), None);
        assert_eq!(backup::list_backups(&l, Scope::User).unwrap().len(), 1);
    }

    #[test]
    fn present_entry_is_left_in_place() {
        let t = TestDir::new("up-present");
        let l = t.layout();
        let k = TestKey::new("up-present");
        let other = format!(
            r"C:\a;{}\;C:\b",
            l.current_link().to_string_lossy().to_uppercase()
        );
        k.set_user_path(&other, ValueKind::Sz);
        let plan = plan_ensure_current(&l, &k.user()).unwrap();
        assert!(plan.is_noop());
        assert_eq!(plan.new.raw, other);
    }

    #[test]
    fn empty_path_and_several_entries() {
        let k = TestKey::new("up-empty");
        k.set_user_path("", ValueKind::Sz);
        let plan = plan_prepend(
            &k.user(),
            &[
                PathBuf::from(r"C:\a"),
                PathBuf::from(r"c:\A\"),
                PathBuf::from(r"C:\b"),
            ],
        )
        .unwrap();
        assert_eq!(plan.new.raw, r"C:\a;C:\b");
        assert_eq!(plan.added.len(), 2);
    }

    #[test]
    fn remove_keeps_the_rest_byte_for_byte() {
        let k = EnvKey::user();
        let cur = EnvValue {
            kind: ValueKind::ExpandSz,
            raw: r"C:\A\;%USERPROFILE%\bin;;c:/a;C:\b\".into(),
        };
        let r = remove(&k, cur.clone(), &[PathBuf::from(r"C:\a")]);
        assert_eq!(r.removed, [r"C:\A\", "c:/a"]);
        assert_eq!(r.new.raw, r"%USERPROFILE%\bin;;C:\b\");
        assert_eq!(r.new.kind, ValueKind::ExpandSz);

        let none = remove(&k, cur.clone(), &[PathBuf::from(r"C:\zzz")]);
        assert!(none.is_noop());
        assert_eq!(none.new, cur);
    }

    #[test]
    fn refuses_a_changed_path_and_hklm() {
        let t = TestDir::new("up-race");
        let l = t.layout();
        let k = TestKey::new("up-race");
        k.set_user_path(r"C:\a", ValueKind::Sz);
        let plan = plan_ensure_current(&l, &k.user()).unwrap();
        k.set_user_path(r"C:\b", ValueKind::Sz);
        assert!(matches!(apply(&l, &plan), Err(Error::PathChanged { .. })));
        assert_eq!(env::read_path(&k.user()).unwrap().raw, r"C:\b");

        let mut hklm = plan.clone();
        hklm.key = EnvKey::system();
        assert!(matches!(
            apply(&l, &hklm),
            Err(Error::SystemWriteForbidden { .. })
        ));
    }
}

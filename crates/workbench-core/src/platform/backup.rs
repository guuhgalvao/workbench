//! PATH backups in `data\backup\<yyyyMMdd-HHmmss>-path-<scope>\`:
//! `path.json` (read by restore) and `path.reg` (manual restore by double click).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::env::{self, EnvKey, EnvValue, Hive, Scope, ValueKind};
use crate::platform::pathvar;
use crate::platform::winapi;

const SCHEMA: u32 = 1;
const JSON_NAME: &str = "path.json";
const REG_NAME: &str = "path.reg";

/// Contents of `path.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathBackup {
    pub schema: u32,
    pub created: String,
    pub scope: Scope,
    pub key: EnvKey,
    pub kind: ValueKind,
    pub raw: String,
}

impl PathBackup {
    pub fn value(&self) -> EnvValue {
        EnvValue {
            kind: self.kind,
            raw: self.raw.clone(),
        }
    }
}

/// Creates a new `data\backup\<ts>-<label>[-n]` folder. Returns it and the timestamp.
pub(crate) fn new_backup_dir(layout: &Layout, label: &str) -> Result<(PathBuf, String)> {
    let created = winapi::local_timestamp();
    let base = layout.backup_dir();
    let mut dir = base.join(format!("{created}-{label}"));
    let mut n = 2;
    while dir.exists() {
        dir = base.join(format!("{created}-{label}-{n}"));
        n += 1;
    }
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok((dir, created))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value).map_err(|e| Error::Json {
        path: path.to_path_buf(),
        source: e,
    })?;
    fs::write(path, json).map_err(|e| Error::io(path, e))
}

/// Writes `path.json` and `path.reg` for `value` into `dir`.
fn write_path_files(
    dir: &Path,
    created: &str,
    scope: Scope,
    key: &EnvKey,
    value: &EnvValue,
) -> Result<()> {
    let b = PathBackup {
        schema: SCHEMA,
        created: created.to_string(),
        scope,
        key: key.clone(),
        kind: value.kind,
        raw: value.raw.clone(),
    };
    write_json(&dir.join(JSON_NAME), &b)?;
    let reg_path = dir.join(REG_NAME);
    fs::write(&reg_path, utf16_bom(&to_reg_file(key, "Path", value)))
        .map_err(|e| Error::io(&reg_path, e))
}

/// Saves the current PATH of `key`. Never changes the registry.
pub fn backup_path(layout: &Layout, scope: Scope, key: &EnvKey) -> Result<PathBuf> {
    let value = env::read_path(key)?;
    let (dir, created) = new_backup_dir(layout, &format!("path-{scope}"))?;
    write_path_files(&dir, &created, scope, key, &value)?;
    Ok(dir)
}

const ENV_JSON_NAME: &str = "environment.json";
const ENV_REG_NAME: &str = "environment.reg";

/// Contents of `environment.json`: several user variables, `None` when absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvBackup {
    pub schema: u32,
    pub created: String,
    pub key: EnvKey,
    pub values: Vec<(String, Option<EnvValue>)>,
}

/// Saves the user variables `names` of `key` to `data\backup\<ts>-<label>\`:
/// `environment.json`, `environment.reg` (sets them back by double click,
/// deleting the ones that did not exist) and, when `Path` is among them and
/// exists, `path.json`/`path.reg` (so `wb path restore` accepts the folder).
/// Never changes the registry.
pub fn backup_environment(
    layout: &Layout,
    label: &str,
    key: &EnvKey,
    names: &[&str],
) -> Result<PathBuf> {
    let mut values = Vec::new();
    for n in names {
        values.push((n.to_string(), env::read(key, n)?));
    }
    let (dir, created) = new_backup_dir(layout, label)?;
    if let Some((_, Some(path))) = values.iter().find(|(n, _)| n.eq_ignore_ascii_case("Path")) {
        write_path_files(&dir, &created, Scope::User, key, path)?;
    }
    let reg_path = dir.join(ENV_REG_NAME);
    let pairs: Vec<(&str, Option<&EnvValue>)> = values
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_ref()))
        .collect();
    fs::write(&reg_path, utf16_bom(&to_reg_file_values(key, &pairs)))
        .map_err(|e| Error::io(&reg_path, e))?;
    write_json(
        &dir.join(ENV_JSON_NAME),
        &EnvBackup {
            schema: SCHEMA,
            created,
            key: key.clone(),
            values,
        },
    )?;
    Ok(dir)
}

/// Reads `environment.json` from a backup folder.
pub fn read_env_backup(dir: &Path) -> Result<EnvBackup> {
    let p = dir.join(ENV_JSON_NAME);
    let text = fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
    serde_json::from_str(&text).map_err(|e| Error::Json { path: p, source: e })
}

/// Reads `path.json` from a backup folder.
pub fn read_backup(dir: &Path) -> Result<PathBackup> {
    let p = dir.join(JSON_NAME);
    let text = fs::read_to_string(&p).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::NotABackup {
            path: dir.to_path_buf(),
        },
        _ => Error::io(&p, e),
    })?;
    let b: PathBackup = serde_json::from_str(&text).map_err(|e| Error::Json {
        path: p.clone(),
        source: e,
    })?;
    if b.schema != SCHEMA {
        return Err(Error::NotABackup {
            path: dir.to_path_buf(),
        });
    }
    Ok(b)
}

/// PATH backup folders of a scope, oldest first.
pub fn list_backups(layout: &Layout, scope: Scope) -> Result<Vec<PathBuf>> {
    let base = layout.backup_dir();
    let rd = match fs::read_dir(&base) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(&base, e)),
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(JSON_NAME).is_file())
        .filter(|p| read_backup(p).map(|b| b.scope == scope).unwrap_or(false))
        .collect();
    out.sort();
    Ok(out)
}

/// The newest PATH backup of a scope.
pub fn latest_backup(layout: &Layout, scope: Scope) -> Result<PathBuf> {
    list_backups(layout, scope)?
        .pop()
        .ok_or_else(|| Error::NoBackup {
            path: layout.backup_dir(),
        })
}

/// What a restore would change.
#[derive(Debug, Clone, Serialize)]
pub struct RestorePlan {
    pub dir: PathBuf,
    pub backup: PathBackup,
    pub current: EnvValue,
    /// Entries in the backup and not in the current value (come back).
    pub added: Vec<String>,
    /// Entries in the current value and not in the backup (go away).
    pub removed: Vec<String>,
}

impl RestorePlan {
    /// True when restoring would write exactly what is there.
    pub fn is_noop(&self) -> bool {
        self.current == self.backup.value()
    }
}

/// Compares a backup with the current PATH of `key`. Read-only.
pub fn plan_restore(dir: &Path, scope: Scope, key: &EnvKey) -> Result<RestorePlan> {
    let backup = read_backup(dir)?;
    if backup.scope != scope {
        return Err(Error::BackupScope {
            expected: scope,
            found: backup.scope,
        });
    }
    let current = env::read_path(key)?;
    let cur = current.entries();
    let old = pathvar::split(&backup.raw);
    Ok(RestorePlan {
        dir: dir.to_path_buf(),
        added: pathvar::added(&cur, &old),
        removed: pathvar::added(&old, &cur),
        backup,
        current,
    })
}

/// Applies a plan: refuses if the PATH changed since the plan was made, backs
/// up the current value, then writes the backup value with its kind.
/// Returns the folder of the pre-restore backup. Does not broadcast.
pub fn apply_restore(layout: &Layout, plan: &RestorePlan, key: &EnvKey) -> Result<PathBuf> {
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    if env::read_path(key)? != plan.current {
        return Err(Error::PathChanged {
            scope: plan.backup.scope,
        });
    }
    let before = backup_path(layout, plan.backup.scope, key)?;
    env::write(key, "Path", &plan.backup.value())?;
    Ok(before)
}

/// A `.reg` file (Registry Editor 5.00) that sets one value.
pub fn to_reg_file(key: &EnvKey, name: &str, value: &EnvValue) -> String {
    to_reg_file_values(key, &[(name, Some(value))])
}

/// A `.reg` file that sets several values of one key; `None` deletes the value.
pub fn to_reg_file_values(key: &EnvKey, values: &[(&str, Option<&EnvValue>)]) -> String {
    let hive = match key.hive {
        Hive::CurrentUser => "HKEY_CURRENT_USER",
        Hive::LocalMachine => "HKEY_LOCAL_MACHINE",
        Hive::Refused => "HKEY_CURRENT_USER",
    };
    let mut out = format!(
        "Windows Registry Editor Version 5.00\r\n\r\n[{hive}\\{}]\r\n",
        key.subkey
    );
    for (name, value) in values {
        let data = match value {
            Some(v) => reg_data(v),
            None => "-".to_string(),
        };
        out.push_str(&format!("\"{}\"={data}\r\n", escape(name)));
    }
    out
}

fn reg_data(value: &EnvValue) -> String {
    match value.kind {
        ValueKind::Sz => format!("\"{}\"", escape(&value.raw)),
        ValueKind::ExpandSz => {
            let bytes: Vec<String> = value
                .raw
                .encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes)
                .map(|b| format!("{b:02x}"))
                .collect();
            format!("hex(2):{}", bytes.join(","))
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// UTF-16LE with BOM, the encoding regedit writes for version 5.00 files.
fn utf16_bom(s: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestDir, TestKey};

    #[test]
    fn reg_file_for_both_kinds() {
        let k = EnvKey::user();
        let sz = to_reg_file(
            &k,
            "Path",
            &EnvValue {
                kind: ValueKind::Sz,
                raw: r#"C:\a;C:\"q""#.into(),
            },
        );
        assert!(sz.starts_with(
            "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Environment]\r\n"
        ));
        assert!(sz.contains(r#""Path"="C:\\a;C:\\\"q\"""#), "{sz}");

        let ex = to_reg_file(
            &k,
            "Path",
            &EnvValue {
                kind: ValueKind::ExpandSz,
                raw: "%A%".into(),
            },
        );
        assert!(
            ex.contains(r#""Path"=hex(2):25,00,41,00,25,00,00,00"#),
            "{ex}"
        );
    }

    #[test]
    fn backup_plan_and_restore() {
        let t = TestDir::new("backup");
        let l = t.layout();
        let key = TestKey::new("backup");
        let k = key.user();
        key.set_user_path(r"C:\a;%X%\b;C:\c", ValueKind::ExpandSz);

        let dir = backup_path(&l, Scope::User, &k).unwrap();
        assert!(dir.starts_with(l.backup_dir()));
        assert!(
            dir.file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("-path-user")
        );
        let reg = fs::read(dir.join(REG_NAME)).unwrap();
        assert_eq!(&reg[..2], &[0xFF, 0xFE]);
        let b = read_backup(&dir).unwrap();
        assert_eq!(b.kind, ValueKind::ExpandSz);
        assert_eq!(b.raw, r"C:\a;%X%\b;C:\c");

        // Unchanged: no-op plan.
        let p = plan_restore(&dir, Scope::User, &k).unwrap();
        assert!(p.is_noop() && p.added.is_empty() && p.removed.is_empty());

        // Change the PATH and its kind, then restore.
        key.set_user_path(r"C:\a;C:\new", ValueKind::Sz);
        let p = plan_restore(&dir, Scope::User, &k).unwrap();
        assert!(!p.is_noop());
        assert_eq!(p.added, vec![r"%X%\b".to_string(), r"C:\c".to_string()]);
        assert_eq!(p.removed, vec![r"C:\new".to_string()]);
        let before = apply_restore(&l, &p, &k).unwrap();
        assert_eq!(env::read_path(&k).unwrap(), b.value());
        assert_eq!(read_backup(&before).unwrap().raw, r"C:\a;C:\new");

        assert_eq!(list_backups(&l, Scope::User).unwrap().len(), 2);
        assert_eq!(latest_backup(&l, Scope::User).unwrap(), before);
        assert!(list_backups(&l, Scope::System).unwrap().is_empty());
        assert!(matches!(
            plan_restore(&dir, Scope::System, &key.system()),
            Err(Error::BackupScope { .. })
        ));
    }

    #[test]
    fn restore_refuses_a_path_changed_after_the_plan() {
        let t = TestDir::new("backup-race");
        let l = t.layout();
        let key = TestKey::new("backup-race");
        let k = key.user();
        key.set_user_path(r"C:\a", ValueKind::Sz);
        let dir = backup_path(&l, Scope::User, &k).unwrap();
        key.set_user_path(r"C:\b", ValueKind::Sz);
        let p = plan_restore(&dir, Scope::User, &k).unwrap();
        key.set_user_path(r"C:\c", ValueKind::Sz);
        assert!(matches!(
            apply_restore(&l, &p, &k),
            Err(Error::PathChanged { .. })
        ));
        assert_eq!(env::read_path(&k).unwrap().raw, r"C:\c");
    }

    #[test]
    fn restore_to_hklm_is_refused() {
        let t = TestDir::new("backup-hklm");
        let l = t.layout();
        let key = TestKey::new("backup-hklm");
        key.set_user_path(r"C:\a", ValueKind::Sz);
        let dir = backup_path(&l, Scope::User, &key.user()).unwrap();
        let mut p = plan_restore(&dir, Scope::User, &key.user()).unwrap();
        p.backup.scope = Scope::System;
        assert!(matches!(
            apply_restore(&l, &p, &EnvKey::system()),
            Err(Error::SystemWriteForbidden { .. })
        ));
    }

    #[test]
    fn environment_backup_with_an_absent_value() {
        let t = TestDir::new("backup-env");
        let l = t.layout();
        let key = TestKey::new("backup-env");
        key.set_user_path(r"C:\a;%X%", ValueKind::ExpandSz);
        let dir =
            backup_environment(&l, "integrate", &key.user(), &["Path", "COMPOSER_HOME"]).unwrap();
        assert!(dir.to_string_lossy().ends_with("-integrate"));
        let b = read_env_backup(&dir).unwrap();
        assert_eq!(b.values[0].1.as_ref().unwrap().raw, r"C:\a;%X%");
        assert_eq!(b.values[1], ("COMPOSER_HOME".to_string(), None));
        // path.json makes the folder usable by `wb path restore`.
        assert_eq!(read_backup(&dir).unwrap().raw, r"C:\a;%X%");
        assert_eq!(
            list_backups(&l, Scope::User).unwrap(),
            std::slice::from_ref(&dir)
        );
        let reg = fs::read(dir.join(ENV_REG_NAME)).unwrap();
        let text = String::from_utf16(
            &reg[2..]
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert!(text.contains("\"Path\"=hex(2):"), "{text}");
        assert!(text.contains("\"COMPOSER_HOME\"=-\r\n"), "{text}");
    }

    #[test]
    fn missing_and_invalid_backups() {
        let t = TestDir::new("backup-none");
        let l = t.layout();
        assert!(matches!(
            latest_backup(&l, Scope::User),
            Err(Error::NoBackup { .. })
        ));
        assert!(matches!(
            read_backup(&t.path),
            Err(Error::NotABackup { .. })
        ));
    }
}

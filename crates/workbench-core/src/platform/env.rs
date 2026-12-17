//! Environment variables in the registry (user and system scopes).
//!
//! Values are read and written raw: `%VARS%` are never expanded and the value
//! kind found (`REG_SZ` or `REG_EXPAND_SZ`) is preserved. Writing to `HKLM`
//! is refused by design.

use std::fmt;

use serde::{Deserialize, Serialize};
use winreg::RegKey;
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, RegType,
};
use winreg::types::FromRegValue;

use crate::error::{Error, Result};
use crate::platform::pathvar;

/// Which environment a PATH belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    System,
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Scope::User => "user",
            Scope::System => "system",
        })
    }
}

/// Registry hive of an environment key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hive {
    #[serde(rename = "HKCU")]
    CurrentUser,
    #[serde(rename = "HKLM")]
    LocalMachine,
    /// No registry key at all: what a test root has when no fake key was
    /// given (phase 23). Reads find nothing; writes are refused, so the real
    /// `HKCU\Environment` and `Run` key are never reached from a test root.
    #[serde(rename = "none")]
    Refused,
}

/// Subkey of `HKCU` that test keys must live under.
pub const TEST_KEY_PREFIX: &str = r"Software\WorkbenchTest\";

const USER_SUBKEY: &str = "Environment";
const SYSTEM_SUBKEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

/// A registry key that holds environment variables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvKey {
    pub hive: Hive,
    pub subkey: String,
}

impl EnvKey {
    /// `HKCU\Environment`.
    pub fn user() -> Self {
        EnvKey {
            hive: Hive::CurrentUser,
            subkey: USER_SUBKEY.into(),
        }
    }

    /// `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment` (read-only).
    pub fn system() -> Self {
        EnvKey {
            hive: Hive::LocalMachine,
            subkey: SYSTEM_SUBKEY.into(),
        }
    }

    /// A fake key under `HKCU\Software\WorkbenchTest\`. Accepts the subkey with
    /// or without the `HKCU\` / `HKEY_CURRENT_USER\` prefix.
    pub fn test(subkey: &str) -> Result<Self> {
        let s = subkey.trim().trim_matches('\\');
        let s = strip_prefix_ci(s, r"HKEY_CURRENT_USER\")
            .or_else(|| strip_prefix_ci(s, r"HKCU\"))
            .unwrap_or(s);
        match strip_prefix_ci(s, TEST_KEY_PREFIX) {
            Some(rest) if !rest.trim_matches('\\').is_empty() && !rest.contains("..") => {
                Ok(EnvKey {
                    hive: Hive::CurrentUser,
                    subkey: s.to_string(),
                })
            }
            _ => Err(Error::TestKeyRequired {
                key: subkey.to_string(),
            }),
        }
    }

    /// The key of a test root that has no fake key: reads nothing, writes
    /// nothing ([`Hive::Refused`]).
    pub fn refused() -> Self {
        EnvKey {
            hive: Hive::Refused,
            subkey: String::new(),
        }
    }

    /// True for keys under `HKCU\Software\WorkbenchTest\` and for the
    /// refused key: neither reaches the real registry.
    pub fn is_test(&self) -> bool {
        self.hive == Hive::Refused
            || (self.hive == Hive::CurrentUser
                && strip_prefix_ci(&self.subkey, TEST_KEY_PREFIX).is_some())
    }

    fn root(&self) -> Result<RegKey> {
        Ok(RegKey::predef(match self.hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
            Hive::Refused => return Err(Error::TestRootRealKey),
        }))
    }
}

impl fmt::Display for EnvKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let h = match self.hive {
            Hive::CurrentUser => "HKCU",
            Hive::LocalMachine => "HKLM",
            Hive::Refused => return write!(f, "(no registry key: test root)"),
        };
        write!(f, r"{h}\{}", self.subkey)
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// Registry value kind of an environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValueKind {
    #[serde(rename = "REG_SZ")]
    Sz,
    #[serde(rename = "REG_EXPAND_SZ")]
    ExpandSz,
}

impl ValueKind {
    fn reg_type(self) -> RegType {
        match self {
            ValueKind::Sz => RegType::REG_SZ,
            ValueKind::ExpandSz => RegType::REG_EXPAND_SZ,
        }
    }
}

impl fmt::Display for ValueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ValueKind::Sz => "REG_SZ",
            ValueKind::ExpandSz => "REG_EXPAND_SZ",
        })
    }
}

/// A raw (unexpanded) environment value and its kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvValue {
    pub kind: ValueKind,
    pub raw: String,
}

impl EnvValue {
    pub fn entries(&self) -> Vec<String> {
        pathvar::split(&self.raw)
    }
}

fn reg_err(key: &EnvKey, e: std::io::Error) -> Error {
    Error::Registry {
        key: key.to_string(),
        source: e,
    }
}

/// Reads a value without expanding `%VARS%`. `None` when the value does not exist.
pub fn read(key: &EnvKey, name: &str) -> Result<Option<EnvValue>> {
    if key.hive == Hive::Refused {
        return Ok(None);
    }
    let k = key
        .root()?
        .open_subkey_with_flags(&key.subkey, KEY_QUERY_VALUE)
        .map_err(|e| reg_err(key, e))?;
    let v = match k.get_raw_value(name) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(reg_err(key, e)),
    };
    let kind = match v.vtype {
        RegType::REG_SZ => ValueKind::Sz,
        RegType::REG_EXPAND_SZ => ValueKind::ExpandSz,
        other => {
            return Err(Error::UnsupportedValueKind {
                key: key.to_string(),
                name: name.to_string(),
                kind: format!("{other:?}"),
            });
        }
    };
    // Decode UTF-16LE as is (no expansion), dropping the trailing NULs.
    let raw = String::from_reg_value(&v).map_err(|e| reg_err(key, e))?;
    Ok(Some(EnvValue {
        kind,
        raw: raw.trim_end_matches('\0').to_string(),
    }))
}

/// The string values of a key (name, raw data), read-only; other kinds are
/// left out. Phase 22 reads the `Run` key with it.
pub fn list(key: &EnvKey) -> Result<Vec<(String, String)>> {
    if key.hive == Hive::Refused {
        return Ok(Vec::new());
    }
    let k = key
        .root()?
        .open_subkey_with_flags(&key.subkey, KEY_QUERY_VALUE)
        .map_err(|e| reg_err(key, e))?;
    let mut out = Vec::new();
    for item in k.enum_values() {
        let (name, v) = item.map_err(|e| reg_err(key, e))?;
        if matches!(v.vtype, RegType::REG_SZ | RegType::REG_EXPAND_SZ) {
            let raw = String::from_reg_value(&v).map_err(|e| reg_err(key, e))?;
            out.push((name, raw.trim_end_matches('\0').to_string()));
        }
    }
    Ok(out)
}

/// Writes a value with the given kind, then reads it back and compares.
/// Refuses `HKLM`: Workbench never writes the system environment.
pub fn write(key: &EnvKey, name: &str, value: &EnvValue) -> Result<()> {
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    let k = key
        .root()?
        .open_subkey_with_flags(&key.subkey, KEY_SET_VALUE | KEY_QUERY_VALUE)
        .map_err(|e| reg_err(key, e))?;
    let mut bytes: Vec<u8> = value
        .raw
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.shrink_to_fit();
    let rv = winreg::RegValue {
        bytes: bytes.into(),
        vtype: value.kind.reg_type(),
    };
    k.set_raw_value(name, &rv).map_err(|e| reg_err(key, e))?;
    match read(key, name)? {
        Some(back) if &back == value => Ok(()),
        _ => Err(Error::ReadBackMismatch {
            key: key.to_string(),
            name: name.to_string(),
        }),
    }
}

/// Deletes a value. Returns `false` when it did not exist. Refuses `HKLM`.
pub fn remove(key: &EnvKey, name: &str) -> Result<bool> {
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    let k = key
        .root()?
        .open_subkey_with_flags(&key.subkey, KEY_SET_VALUE | KEY_QUERY_VALUE)
        .map_err(|e| reg_err(key, e))?;
    match k.delete_value(name) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(reg_err(key, e)),
    }
    match read(key, name)? {
        None => Ok(true),
        Some(_) => Err(Error::ReadBackMismatch {
            key: key.to_string(),
            name: name.to_string(),
        }),
    }
}

/// Reads `Path` from a key; a missing value is an error.
pub fn read_path(key: &EnvKey) -> Result<EnvValue> {
    read(key, "Path")?.ok_or_else(|| Error::ValueMissing {
        key: key.to_string(),
        name: "Path".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestKey;

    #[test]
    fn test_keys_must_be_under_workbench_test() {
        assert!(EnvKey::test(r"Software\WorkbenchTest\a\Environment").is_ok());
        assert!(EnvKey::test(r"HKCU\Software\WorkbenchTest\a").is_ok());
        assert!(EnvKey::test(r"hkey_current_user\software\workbenchtest\a").is_ok());
        for bad in [
            "Environment",
            r"Software\WorkbenchTest",
            r"Software\WorkbenchTest\",
            r"Software\Other\Environment",
            r"HKLM\Software\WorkbenchTest\a",
            r"Software\WorkbenchTest\..\..\Environment",
        ] {
            assert!(EnvKey::test(bad).is_err(), "{bad}");
        }
        assert!(EnvKey::test(r"Software\WorkbenchTest\a").unwrap().is_test());
        assert!(!EnvKey::user().is_test());
    }

    #[test]
    fn hklm_writes_are_refused() {
        let v = EnvValue {
            kind: ValueKind::Sz,
            raw: "x".into(),
        };
        assert!(matches!(
            write(&EnvKey::system(), "WorkbenchNeverWritten", &v),
            Err(Error::SystemWriteForbidden { .. })
        ));
    }

    #[test]
    fn round_trip_preserves_kind_and_unexpanded_vars() {
        let t = TestKey::new("env-roundtrip");
        let k = t.user();
        for v in [
            EnvValue {
                kind: ValueKind::Sz,
                raw: r"C:\a;%USERPROFILE%\bin;;C:\b\".into(),
            },
            EnvValue {
                kind: ValueKind::ExpandSz,
                raw: r"%SystemRoot%\system32;C:\Program Files\x".into(),
            },
            EnvValue {
                kind: ValueKind::Sz,
                raw: String::new(),
            },
        ] {
            write(&k, "Path", &v).unwrap();
            assert_eq!(read_path(&k).unwrap(), v);
        }
        assert_eq!(read(&k, "Missing").unwrap(), None);
        assert!(matches!(
            read_path(&t.system()),
            Err(Error::ValueMissing { .. })
        ));
    }

    #[test]
    fn remove_values() {
        let t = TestKey::new("env-remove");
        let k = t.user();
        let v = EnvValue {
            kind: ValueKind::Sz,
            raw: r"C:\x".into(),
        };
        write(&k, "COMPOSER_HOME", &v).unwrap();
        assert!(remove(&k, "COMPOSER_HOME").unwrap());
        assert_eq!(read(&k, "COMPOSER_HOME").unwrap(), None);
        assert!(!remove(&k, "COMPOSER_HOME").unwrap());
        assert!(matches!(
            remove(&EnvKey::system(), "WorkbenchNeverWritten"),
            Err(Error::SystemWriteForbidden { .. })
        ));
    }

    #[test]
    fn other_value_kinds_are_rejected() {
        let t = TestKey::new("env-kind");
        t.set_dword("Path", 1);
        assert!(matches!(
            read(&t.user(), "Path"),
            Err(Error::UnsupportedValueKind { .. })
        ));
    }
}

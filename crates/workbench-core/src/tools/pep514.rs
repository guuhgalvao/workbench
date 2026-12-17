//! The Python versions of Workbench in the Windows registry (PEP 514), so
//! `py.exe`, `uv` and editors find every line, not only the active one
//! (approved on 2026-12-02, phase 14).
//!
//! - One key per line under the company `Workbench`:
//!   `HKCU\Software\Python\Workbench\<x.y>`, its `InstallPath` naming the
//!   line junction (`bin\python\<x.y>`), never a patch folder.
//! - Only the user hive, only the company key of Workbench: the keys of
//!   other companies (`PythonCore` of the Python install manager) are never
//!   touched.
//! - A root other than `C:\workbench` (the tests, a fake root) writes under
//!   `HKCU\Software\WorkbenchTest\pep514-<hash of the root>\Python\Workbench`,
//!   where no Python tool looks.

use std::path::PathBuf;

use serde::Serialize;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::env::TEST_KEY_PREFIX;
use crate::platform::pathvar;

/// The company of the keys.
pub const COMPANY: &str = "Workbench";

/// A line to register.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `3.13`.
    pub tag: String,
    /// `3.13.18`.
    pub version: String,
    /// `bin\python\3.13`.
    pub install_path: PathBuf,
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// `Software\Python\Workbench` for `C:\workbench`; a test key for any
/// other root.
pub fn company_key(layout: &Layout) -> String {
    if layout.is_real() {
        format!(r"Software\Python\{COMPANY}")
    } else {
        let root = pathvar::normalize(&layout.root.to_string_lossy());
        format!(
            r"{TEST_KEY_PREFIX}pep514-{:016x}\Python\{COMPANY}",
            fnv(&root)
        )
    }
}

/// The parent of [`company_key`] for a test root (removed whole by
/// [`clear`]); `None` for the real one.
fn test_parent(layout: &Layout) -> Option<String> {
    let k = company_key(layout);
    k.strip_suffix(&format!(r"\Python\{COMPANY}"))
        .filter(|p| p.starts_with(TEST_KEY_PREFIX))
        .map(str::to_string)
}

fn reg_err(key: &str, source: std::io::Error) -> Error {
    Error::Registry {
        key: format!(r"HKCU\{key}"),
        source,
    }
}

/// The lines registered now (tag and `InstallPath`).
pub fn read(layout: &Layout) -> Result<Vec<Entry>> {
    let key = company_key(layout);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let company = match hkcu.open_subkey_with_flags(&key, KEY_READ) {
        Ok(k) => k,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(reg_err(&key, e)),
    };
    let mut out = Vec::new();
    for tag in company.enum_keys().flatten() {
        let Ok(t) = company.open_subkey_with_flags(&tag, KEY_READ) else {
            continue;
        };
        let version: String = t.get_value("Version").unwrap_or_default();
        let path: String = t
            .open_subkey_with_flags("InstallPath", KEY_READ)
            .and_then(|p| p.get_value(""))
            .unwrap_or_default();
        out.push(Entry {
            tag,
            version,
            install_path: PathBuf::from(path),
        });
    }
    out.sort_by(|a, b| b.tag.cmp(&a.tag));
    Ok(out)
}

fn write_entry(company: &RegKey, key: &str, e: &Entry) -> Result<()> {
    let sub = format!(r"{key}\{}", e.tag);
    let (t, _) = company
        .create_subkey_with_flags(&e.tag, KEY_WRITE | KEY_READ)
        .map_err(|err| reg_err(&sub, err))?;
    let set = |k: &RegKey, name: &str, value: &str| {
        k.set_value(name, &value.to_string())
            .map_err(|err| reg_err(&sub, err))
    };
    set(&t, "DisplayName", &format!("Python {} (Workbench)", e.tag))?;
    set(&t, "SupportUrl", "https://www.python.org/")?;
    set(&t, "Version", &e.version)?;
    set(&t, "SysVersion", &e.tag)?;
    set(&t, "SysArchitecture", "64bit")?;
    let (ip, _) = t
        .create_subkey_with_flags("InstallPath", KEY_WRITE | KEY_READ)
        .map_err(|err| reg_err(&sub, err))?;
    let dir = e.install_path.display().to_string();
    set(&ip, "", &dir)?;
    set(
        &ip,
        "ExecutablePath",
        &e.install_path.join("python.exe").display().to_string(),
    )?;
    set(
        &ip,
        "WindowedExecutablePath",
        &e.install_path.join("pythonw.exe").display().to_string(),
    )?;
    Ok(())
}

/// Makes the registered lines exactly `want`: writes each one (values are
/// rewritten, so a new patch updates `Version`), deletes the other tags of
/// the company, and the company key when nothing is left.
pub fn sync(layout: &Layout, want: &[Entry]) -> Result<()> {
    let key = company_key(layout);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if want.is_empty() {
        return clear(layout);
    }
    let (company, _) = hkcu
        .create_subkey_with_flags(&key, KEY_WRITE | KEY_READ)
        .map_err(|e| reg_err(&key, e))?;
    company
        .set_value("DisplayName", &COMPANY.to_string())
        .map_err(|e| reg_err(&key, e))?;
    company
        .set_value("SupportUrl", &"https://www.python.org/".to_string())
        .map_err(|e| reg_err(&key, e))?;
    for e in want {
        write_entry(&company, &key, e)?;
    }
    let old: Vec<String> = company.enum_keys().flatten().collect();
    for tag in old {
        if !want.iter().any(|e| e.tag.eq_ignore_ascii_case(&tag)) {
            company
                .delete_subkey_all(&tag)
                .map_err(|e| reg_err(&format!(r"{key}\{tag}"), e))?;
        }
    }
    Ok(())
}

/// Removes the company key of Workbench (and, for a test root, its parent).
pub fn clear(layout: &Layout) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = test_parent(layout).unwrap_or_else(|| company_key(layout));
    match hkcu.delete_subkey_all(&key) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(reg_err(&key, e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    #[test]
    fn the_real_root_writes_the_workbench_company() {
        assert_eq!(
            company_key(&Layout::real(crate::layout::DEFAULT_ROOT)),
            r"Software\Python\Workbench"
        );
        let t = TestDir::new("pep514-key");
        let k = company_key(&Layout::new(&t.path));
        assert!(k.starts_with(r"Software\WorkbenchTest\pep514-"), "{k}");
        assert!(k.ends_with(r"\Python\Workbench"), "{k}");
    }

    #[test]
    fn sync_writes_and_removes_lines() {
        let t = TestDir::new("pep514-sync");
        let l = Layout::new(&t.path);
        let e = |tag: &str, v: &str| Entry {
            tag: tag.into(),
            version: v.into(),
            install_path: t.path.join(format!(r"bin\python\{tag}")),
        };
        sync(&l, &[e("3.13", "3.13.18"), e("3.12", "3.12.16")]).unwrap();
        let got = read(&l).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].tag, "3.13");
        assert_eq!(got[0].version, "3.13.18");
        sync(&l, &[e("3.13", "3.13.19")]).unwrap();
        let got = read(&l).unwrap();
        assert_eq!(got, [e("3.13", "3.13.19")]);
        sync(&l, &[]).unwrap();
        assert!(read(&l).unwrap().is_empty());
        clear(&l).unwrap();
    }
}

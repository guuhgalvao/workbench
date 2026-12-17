//! Finds the PHP builds in `bin\php`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::php::version::{BuildName, parse_dir_name};
use crate::platform::pathvar;
use crate::platform::winapi;

/// Result of checking a folder against its own `php.exe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum BuildCheck {
    /// The version resource of `php.exe` matches the folder name.
    Ok,
    /// `php.exe` has no version resource (not a real PHP build?).
    NoVersionResource,
    /// The version resource says something else.
    VersionMismatch { found: String },
}

/// A supported (NTS x64) PHP build.
#[derive(Debug, Clone, Serialize)]
pub struct PhpInstall {
    pub dir: PathBuf,
    pub name: String,
    pub build: BuildName,
    pub check: BuildCheck,
}

impl PhpInstall {
    pub fn exe(&self) -> PathBuf {
        self.dir.join("php.exe")
    }

    pub fn ini(&self) -> PathBuf {
        self.dir.join("php.ini")
    }
}

/// A folder in `bin\php` that is not a usable build, and why.
#[derive(Debug, Clone, Serialize)]
pub struct Ignored {
    pub name: String,
    pub reason: String,
}

/// Everything found in `bin\php`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Discovery {
    /// Supported builds, newest first.
    pub installs: Vec<PhpInstall>,
    pub ignored: Vec<Ignored>,
}

impl Discovery {
    /// The build whose folder is `dir` (compared case-insensitively).
    pub fn find_by_dir(&self, dir: &Path) -> Option<&PhpInstall> {
        let want = pathvar::normalize(&dir.to_string_lossy());
        self.installs
            .iter()
            .find(|i| pathvar::normalize(&i.dir.to_string_lossy()) == want)
    }

    /// Resolves a user query: an exact folder name, or a version (`8.3`,
    /// `8.3.36`, `8.3.36-1`). Several matches pick the newest.
    pub fn resolve(&self, query: &str) -> Result<&PhpInstall> {
        let q = query.trim();
        if let Some(i) = self
            .installs
            .iter()
            .find(|i| i.name.eq_ignore_ascii_case(q))
        {
            return Ok(i);
        }
        // `installs` is sorted newest first.
        self.installs
            .iter()
            .find(|i| i.build.version.matches(q))
            .ok_or_else(|| Error::VersionNotFound {
                query: q.to_string(),
                available: self
                    .installs
                    .iter()
                    .map(|i| i.build.version.to_string())
                    .collect(),
            })
    }
}

/// Names in `bin\php` that belong to the junction, not to a build.
const LINK_NAMES: [&str; 2] = ["current", "current.new"];

/// Scans `bin\php`. A missing folder gives an empty result.
pub fn discover(layout: &Layout) -> Result<Discovery> {
    let dir = layout.php_dir();
    let mut out = Discovery::default();
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(Error::io(&dir, e)),
    };
    for entry in rd {
        let entry = entry.map_err(|e| Error::io(&dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if LINK_NAMES.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| Error::io(&path, e))?;
        if !meta.is_dir() {
            continue;
        }
        let ignore = |reason: &str| Ignored {
            name: name.clone(),
            reason: reason.to_string(),
        };
        if crate::platform::junction::is_reparse_point(&path) {
            out.ignored.push(ignore("link, not a build folder"));
            continue;
        }
        let Some(build) = parse_dir_name(&name) else {
            out.ignored.push(ignore(
                "name does not follow php-<version>-nts-Win32-<compiler>-x64",
            ));
            continue;
        };
        if !build.is_supported() {
            out.ignored.push(ignore("not an NTS x64 build"));
            continue;
        }
        let exe = path.join("php.exe");
        if !exe.is_file() {
            out.ignored.push(ignore("php.exe not found"));
            continue;
        }
        if has_ts_core_dll(&path) {
            out.ignored
                .push(ignore("thread-safe core DLL (php*ts.dll) found"));
            continue;
        }
        let check = match winapi::file_version(&exe)? {
            None => BuildCheck::NoVersionResource,
            Some((a, b, c, _)) => {
                let v = build.version;
                if (a, b, c) == (v.major, v.minor, v.patch) {
                    BuildCheck::Ok
                } else {
                    BuildCheck::VersionMismatch {
                        found: format!("{a}.{b}.{c}"),
                    }
                }
            }
        };
        out.installs.push(PhpInstall {
            dir: path,
            name,
            build,
            check,
        });
    }
    out.installs.sort_by(|a, b| {
        b.build
            .version
            .cmp(&a.build.version)
            .then(a.name.cmp(&b.name))
    });
    out.ignored.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// NTS builds ship `php7.dll`/`php8.dll`; TS builds ship `php7ts.dll`/`php8ts.dll`.
fn has_ts_core_dll(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        n.starts_with("php")
            && n.ends_with("ts.dll")
            && n[3..n.len() - 6].chars().all(|c| c.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests;

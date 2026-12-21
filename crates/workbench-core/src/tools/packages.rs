//! The downloaded packages of the versions, in `data\downloads`: whose each
//! file is, and their removal. A package is deleted for good once its version
//! is installed and checked; `manifest.json` keeps the checksums, so a later
//! download is still compared with the first one.
//!
//! Packages that are read again are not of one version and are never listed
//! here: PECL (every new PHP), PostGIS (every PostgreSQL update) and WordPress
//! (every new site).

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::Tool;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::php::version::parse_dir_name;
use crate::platform::winapi;

/// A package in `data\downloads` and the version it installs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Package {
    /// The version folder in `bin\<key>`, installed or not.
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
}

const EXTENSIONS: [&str; 5] = [".zip", ".tar.gz", ".tgz", ".phar", ".exe"];

/// The file is a downloaded program, not a part, a bad file or a catalog.
pub fn is_package_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    EXTENSIONS.iter().any(|e| name.ends_with(e))
}

/// The keys with packages of versions: PHP, every tool and every managed
/// CLI (`gh`, `kubectl`).
fn keys() -> impl Iterator<Item = &'static str> {
    std::iter::once("php")
        .chain(Tool::ALL.into_iter().map(Tool::key))
        .chain(crate::clis::managed().map(|c| c.id.as_str()))
}

/// The version folder `path` installs, as (`php` or [`Tool::key`], name).
/// `None` for a file that is not the package of a version.
pub fn owner(layout: &Layout, path: &Path) -> Option<(&'static str, String)> {
    let rel = path.strip_prefix(layout.downloads_dir()).ok()?;
    let parts: Vec<&str> = rel.iter().filter_map(|p| p.to_str()).collect();
    let (&top, &file) = (parts.first()?, parts.last()?);
    if parts.len() < 2 || !is_package_file(file) {
        return None;
    }
    let key = keys().find(|k| k.eq_ignore_ascii_case(top))?;
    // The version folder of `<key>\<version>\<file>`.
    let parent = (parts.len() == 3).then(|| parts[1]);
    let stem = file.strip_suffix(".zip").unwrap_or(file);
    let name = match key {
        // `<key>\<folder>.zip`.
        "php" | "node" | "nginx" => stem.to_string(),
        // postgresql-18.7-2-windows-x64-binaries -> postgresql-18.7-windows-x64.
        "postgresql" => {
            let v = stem.strip_prefix("postgresql-")?.split('-').next()?;
            format!("postgresql-{v}-windows-x64")
        }
        // python\<release>\cpython-3.13.2+20250212-….tar.gz.
        "python" => {
            let v = file.strip_prefix("cpython-")?.split('+').next()?;
            format!("python-{v}-win-x64")
        }
        // A CLI: `<id>\<version>\<file>` -> `<id>-<version>-win-x64`.
        k if crate::clis::find(k).is_some_and(|c| c.managed.is_some()) => {
            crate::clis::install::folder_name(k, &crate::util::semver::Version::parse(parent?)?)
        }
        // `<key>\<version>\<file>`.
        _ => {
            let tool = Tool::ALL.into_iter().find(|t| t.key() == key)?;
            let s = tool.spec();
            format!("{}{}{}", s.prefix, parent?, s.suffix)
        }
    };
    Some((key, name))
}

/// The packages of `key` (`php` or a [`Tool::key`]).
pub fn list(layout: &Layout, key: &str) -> Vec<Package> {
    let mut out = Vec::new();
    let mut stack = vec![layout.downloads_dir().join(key)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            // Links are not followed.
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file()
                && let Some((k, name)) = owner(layout, &entry.path())
                && k.eq_ignore_ascii_case(key)
            {
                out.push(Package {
                    name,
                    path: entry.path(),
                    bytes: meta.len(),
                });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The version folder with a package that `query` names: the folder name, the
/// exact version, or the only version it matches (`24`, `8.4`).
pub fn find_name(layout: &Layout, key: &str, query: &str) -> Result<String> {
    let q = query.trim();
    let mut names: Vec<String> = list(layout, key).into_iter().map(|p| p.name).collect();
    names.sort();
    names.dedup();
    if let Some(n) = names.iter().find(|n| n.eq_ignore_ascii_case(q)) {
        return Ok(n.clone());
    }
    let tool = Tool::ALL.into_iter().find(|t| t.key() == key);
    // (name, the version is exactly the query, the version matches it)
    let hits: Vec<(&String, bool)> = names
        .iter()
        .filter_map(|n| {
            let (exact, matches) = match tool {
                Some(t) => {
                    let v = t.parse_folder(n)?;
                    (v.to_string() == q, v.matches(q))
                }
                None => {
                    let v = parse_dir_name(n)?.version;
                    (v.to_string() == q, v.matches(q))
                }
            };
            (exact || matches).then_some((n, exact))
        })
        .collect();
    if let Some((n, _)) = hits.iter().find(|(_, exact)| *exact) {
        return Ok((*n).clone());
    }
    match hits[..] {
        [(one, _)] => Ok(one.clone()),
        [] => Err(Error::BadData {
            what: "data\\downloads".into(),
            message: format!("there is no downloaded package of {key} {q}"),
        }),
        _ => Err(Error::AmbiguousVersion {
            query: q.to_string(),
            candidates: hits.iter().map(|(n, _)| (*n).clone()).collect(),
        }),
    }
}

/// The size of the packages of one version (0 without any).
pub fn size(layout: &Layout, key: &str, name: &str) -> u64 {
    list(layout, key)
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(name))
        .map(|p| p.bytes)
        .sum()
}

/// Deletes one package for good, and its version folder when it is left
/// empty. A file in use stays (`false`).
pub fn delete_file(layout: &Layout, path: &Path) -> bool {
    let downloads = layout.downloads_dir();
    if !path.starts_with(&downloads) || winapi::in_use(path) || fs::remove_file(path).is_err() {
        return false;
    }
    // `<key>\<version>\`: the version folder, never `<key>` or above.
    if let Some(dir) = path.parent()
        && dir.parent().and_then(Path::parent) == Some(downloads.as_path())
    {
        let _ = fs::remove_dir(dir);
    }
    true
}

/// Deletes the packages of one version. Returns the ones deleted.
pub fn delete(layout: &Layout, key: &str, name: &str) -> Vec<Package> {
    list(layout, key)
        .into_iter()
        .filter(|p| p.name.eq_ignore_ascii_case(name))
        .filter(|p| delete_file(layout, &p.path))
        .collect()
}

#[cfg(test)]
mod tests;

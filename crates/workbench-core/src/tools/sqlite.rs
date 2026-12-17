//! SQLite (phase 21, approved on 2026-12-10): the official command-line tools
//! for Windows x64 of `sqlite.org`.
//!
//! - **Catalog:** the "product data for scripts to read" block of
//!   `www.sqlite.org/download.html`: version, relative URL, size and
//!   SHA3-256 (the only hash the site publishes). It lists the current version
//!   only; an older one is listed (and installable) when this PC downloaded it
//!   before, by the SHA-256 the manifest recorded then.
//! - **Folders:** `bin\sqlite\sqlite-<x.y.z[.w]>-win-x64` (`sqlite3.exe`,
//!   `sqldiff.exe`, `sqlite3_rsync.exe`) and the `bin\sqlite\current`
//!   junction, in the user PATH. A version line is the major (`3`).
//! - **Check:** `sqlite3.exe` is a 64-bit program (the PE header and
//!   `-version`) of the expected version.
//! - Workbench always runs `current\sqlite3.exe` by its full path: another
//!   `sqlite3` in the PATH of the system (the 32-bit one of the Android SDK)
//!   changes nothing it does.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher, Manifest};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
};
use crate::util::semver::Version;

/// The download page, with the product data.
pub const DOWNLOAD_URL: &str = "https://www.sqlite.org/download.html";
/// What the relative URLs of the product data are relative to.
pub const SITE: &str = "https://www.sqlite.org/";
const PRODUCT: &str = "sqlite-tools-win-x64-";
const SHA3_PREFIX: &str = "sha3-256-";
/// `IMAGE_FILE_MACHINE_AMD64` of the PE header.
const MACHINE_AMD64: u16 = 0x8664;

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "sqlite",
    label: "SQLite",
    exe: "sqlite3.exe",
    prefix: "sqlite-",
    suffix: "-win-x64",
    four_numbers: true,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &SqliteHooks,
};

/// The version of the digits in a file name: `3550000` is 3.55.0 and
/// `3XXYYZZ` is 3.XX.YY.ZZ.
fn decode_version(digits: &str) -> Option<Version> {
    if digits.len() != 7 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |r: std::ops::Range<usize>| digits[r].parse::<u32>().ok();
    let mut v = Version::new(n(0..1)?, n(1..3)?, n(3..5)?);
    v.update = n(5..7)?;
    Some(v)
}

/// `<yyyy>/sqlite-tools-win-x64-<7 digits>.zip`: the version, or `None` for
/// any other path.
fn zip_version(relative: &str) -> Option<Version> {
    let (year, file) = relative.split_once('/')?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    decode_version(file.strip_prefix(PRODUCT)?.strip_suffix(".zip")?)
}

/// The download of a release has the exact format of the product data.
pub fn is_zip_url(url: &str) -> bool {
    url.strip_prefix(SITE)
        .is_some_and(|r| zip_version(r).is_some())
}

fn release(v: Version, url: String, size: Option<u64>) -> ToolRelease {
    ToolRelease {
        tool: Tool::Sqlite,
        version: v,
        name: Tool::Sqlite.folder_name(&v),
        file: format!("{v}/{}", url.rsplit('/').next().unwrap_or_default()),
        url,
        date: String::new(),
        channel: Channel::Release,
        lts: None,
        security: false,
        npm: None,
        size,
        sha256: None,
        md5: None,
        min_php: None,
        until: None,
        integrity: None,
    }
}

/// The releases of the product data of the download page.
pub fn parse_page(text: &str) -> Result<Vec<ToolRelease>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("PRODUCT,") else {
            continue;
        };
        let fields: Vec<&str> = rest.split(',').collect();
        let [_, relative, size, sha3] = fields[..] else {
            continue;
        };
        let Some(v) = zip_version(relative) else {
            continue;
        };
        let sha3 = sha3.trim().to_ascii_lowercase();
        let size: Option<u64> = size.trim().parse().ok();
        if size.is_none() || sha3.len() != 64 || !sha3.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let mut r = release(v, format!("{SITE}{relative}"), size);
        r.integrity = Some(format!("{SHA3_PREFIX}{sha3}"));
        out.push(r);
    }
    if out.is_empty() {
        return Err(Error::BadData {
            what: DOWNLOAD_URL.into(),
            message: format!("the product data does not list {PRODUCT}<version>.zip"),
        });
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(out)
}

/// The versions this PC downloaded before that the page no longer lists, by
/// the SHA-256 of the manifest (which was checked against the SHA3-256).
fn recorded(layout: &Layout, listed: &[ToolRelease]) -> Result<Vec<ToolRelease>> {
    let manifest = Manifest::load(layout)?;
    let prefix = format!("{}/", Tool::Sqlite.key());
    Ok(manifest
        .files
        .iter()
        .filter(|(k, _)| k.starts_with(&prefix))
        .filter_map(|(_, e)| {
            let v = zip_version(e.url.strip_prefix(SITE)?)?;
            if listed.iter().any(|r| r.version == v) {
                return None;
            }
            let mut r = release(v, e.url.clone(), Some(e.size));
            r.sha256 = Some(e.sha256.clone());
            Some(r)
        })
        .collect())
}

/// Loads the catalog (cache `data\downloads\catalog\sqlite\download.html`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Sqlite.catalog_dir(layout),
        "download.html",
        DOWNLOAD_URL,
        fetcher,
        refresh,
        |t| parse_page(t).map(|_| ()),
    )?;
    let mut releases = match &c.text {
        Some(t) => parse_page(t)?,
        None => Vec::new(),
    };
    releases.extend(recorded(layout, &releases)?);
    releases.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(ToolCatalog {
        tool: Tool::Sqlite,
        releases,
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// The `Machine` of the PE header of a program.
pub(crate) fn pe_machine(path: &Path) -> Result<Option<u16>> {
    let io = |e| Error::io(path, e);
    let mut f = fs::File::open(path).map_err(io)?;
    let mut dos = [0u8; 0x40];
    if f.read_exact(&mut dos).is_err() || &dos[..2] != b"MZ" {
        return Ok(None);
    }
    let at = u32::from_le_bytes([dos[0x3c], dos[0x3d], dos[0x3e], dos[0x3f]]);
    let mut head = [0u8; 6];
    if f.seek(SeekFrom::Start(u64::from(at))).is_err()
        || f.read_exact(&mut head).is_err()
        || &head[..4] != b"PE\0\0"
    {
        return Ok(None);
    }
    Ok(Some(u16::from_le_bytes([head[4], head[5]])))
}

/// `sqlite3.exe` is a 64-bit program that prints version `v`. Returns the
/// version line. The home of the process is the version folder, so no
/// `.sqliterc` of the user is read.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join(SPEC.exe);
    if !exe.is_file() {
        return Err(check(name, "sqlite3.exe not found in the zip"));
    }
    if pe_machine(&exe)? != Some(MACHINE_AMD64) {
        return Err(check(name, "sqlite3.exe is not a 64-bit (x64) program"));
    }
    let home = dir.display().to_string();
    let out = runner.run(
        &exe,
        &["-version".into()],
        &[
            ("HOME".to_string(), home.clone()),
            ("USERPROFILE".to_string(), home),
        ],
    )?;
    let line = out.stdout.lines().next().unwrap_or("").trim().to_string();
    if out.code != 0 || !line.starts_with(&format!("{v} ")) || !line.contains("(64-bit)") {
        return Err(check(
            name,
            format!("sqlite3 -version says \"{line}\", not {v} (64-bit)"),
        ));
    }
    Ok(line)
}

/// `bin\sqlite\current\sqlite3.exe`, or the newest installed one when the
/// junction is missing; `None` when SQLite is not installed.
pub fn exe(layout: &Layout) -> Result<Option<PathBuf>> {
    let link = Tool::Sqlite.current_link(layout).join(SPEC.exe);
    if link.is_file() {
        return Ok(Some(link));
    }
    let found = tools::discover(layout, Tool::Sqlite)?;
    Ok(found.installs.first().map(|i| i.exe()))
}

fn checked_url(r: &ToolRelease) -> Result<()> {
    if is_zip_url(&r.url) {
        Ok(())
    } else {
        Err(Error::BadData {
            what: r.name.clone(),
            message: format!("{} is not a download of the SQLite tools", r.url),
        })
    }
}

struct SqliteHooks;

impl Hooks for SqliteHooks {
    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn verifiable(&self, r: &ToolRelease) -> bool {
        r.integrity.is_some() || r.sha256.is_some()
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, r: &ToolRelease) -> Result<(Expect, String)> {
        checked_url(r)?;
        let source = "www.sqlite.org".to_string();
        if let Some(sha3) = r
            .integrity
            .as_deref()
            .and_then(|i| i.strip_prefix(SHA3_PREFIX))
        {
            return Ok((
                Expect::Sha3_256 {
                    sha3: sha3.to_string(),
                    size: r.size,
                    source: source.clone(),
                },
                source,
            ));
        }
        let sha256 = r.sha256.clone().ok_or_else(|| Error::NoChecksum {
            name: r.name.clone(),
        })?;
        let source = "manifest.json (first download)".to_string();
        Ok((
            Expect::Sha256 {
                sha256,
                source: source.clone(),
            },
            source,
        ))
    }

    fn arrange(&self, _r: &ToolRelease, staging: &Path) -> Result<()> {
        tools::flatten_single_folder(staging, SPEC.exe)
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|v| (v, None))
    }
}

#[cfg(test)]
mod tests;

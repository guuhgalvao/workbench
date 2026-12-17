//! Builds available for download: `releases.json` (the current patch of each
//! minor, with SHA-256) plus the `archives` listing (older patches; the
//! recent ones have their SHA-256 in a `<zip>.spdx.json` SBOM).
//!
//! Only NTS x64 builds of PHP 7.4 to 8.5 (the versions the profile covers).
//! Builds without a published SHA-256 are listed but not installable.
//! Both sources are cached in `data\downloads\catalog\`; without network the
//! cached list is used.

use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download::{self, Fetcher, Manifest};
use crate::layout::Layout;
use crate::php::discovery::Discovery;
use crate::php::version::{Compiler, PhpVersion, parse_dir_name};
use crate::platform::winapi;

pub const RELEASES_BASE: &str = "https://downloads.php.net/~windows/releases/";
pub const RELEASES_URL: &str = "https://downloads.php.net/~windows/releases/releases.json";
pub const ARCHIVES_URL: &str = "https://downloads.php.net/~windows/releases/archives/";

/// Oldest and newest minor listed (the range the profile covers).
pub const MIN_MINOR: (u16, u16) = (7, 4);
pub const MAX_MINOR: (u16, u16) = (8, 5);

/// Where the SHA-256 of a build comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Checksum {
    /// In `releases.json`.
    Published { sha256: String },
    /// In `<zip>.spdx.json` (fetched when installing).
    Spdx { url: String },
    /// Not published: not installable.
    None,
}

/// A build that can be downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Release {
    /// Folder name in `bin\php` (`php-8.3.36-1-nts-Win32-vs16-x64`).
    pub name: String,
    pub zip: String,
    pub url: String,
    /// `8.3.36-1` in JSON.
    #[serde(serialize_with = "as_string")]
    pub version: PhpVersion,
    pub compiler: Compiler,
    /// Approximate size in bytes, from the listing.
    pub size: Option<u64>,
    /// `yyyy-mm-dd` of the build.
    pub date: Option<String>,
    /// The current patch of its minor (listed in `releases.json`).
    pub latest: bool,
    pub checksum: Checksum,
}

impl Release {
    pub fn installable(&self) -> bool {
        !matches!(self.checksum, Checksum::None)
    }

    /// `data\downloads\php\<zip>`.
    pub fn zip_path(&self, layout: &Layout) -> PathBuf {
        layout.downloads_dir().join("php").join(&self.zip)
    }
}

fn as_string<S: serde::Serializer>(v: &PhpVersion, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.collect_str(v)
}

fn in_range(v: &PhpVersion) -> bool {
    v.cmp_minor(MIN_MINOR.0, MIN_MINOR.1).is_ge() && v.cmp_minor(MAX_MINOR.0, MAX_MINOR.1).is_le()
}

/// `php-8.3.36-1-nts-Win32-vs16-x64.zip` -> name and build, when it is a
/// supported build in range.
fn release_name(zip: &str) -> Option<(String, crate::php::version::BuildName)> {
    let name = zip.strip_suffix(".zip")?;
    let b = parse_dir_name(name)?;
    (b.is_supported() && in_range(&b.version)).then(|| (name.to_string(), b))
}

/// `32.6MB`, `22MB`, `512KB`, ` 32M`, `900K` -> bytes (approximate).
fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_uppercase();
    let s = s.strip_suffix('B').unwrap_or(&s);
    let (num, mult) = if let Some(n) = s.strip_suffix('G') {
        (n, 1u64 << 30)
    } else if let Some(n) = s.strip_suffix('M') {
        (n, 1 << 20)
    } else if let Some(n) = s.strip_suffix('K') {
        (n, 1 << 10)
    } else {
        (s, 1)
    };
    let n: f64 = num.trim().parse().ok()?;
    Some((n * mult as f64) as u64)
}

#[derive(Deserialize)]
struct RelZip {
    path: String,
    size: Option<String>,
    sha256: Option<String>,
}

#[derive(Deserialize)]
struct RelBuild {
    mtime: Option<String>,
    zip: Option<RelZip>,
}

/// The NTS x64 builds of `releases.json`.
pub fn parse_releases(json: &str) -> Result<Vec<Release>> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| Error::BadData {
        what: "releases.json".into(),
        message: e.to_string(),
    })?;
    let obj = v.as_object().ok_or_else(|| Error::BadData {
        what: "releases.json".into(),
        message: "not an object".into(),
    })?;
    let mut out = Vec::new();
    for entry in obj.values() {
        let Some(builds) = entry.as_object() else {
            continue;
        };
        for (key, b) in builds {
            if !key.starts_with("nts-") || !key.ends_with("-x64") {
                continue;
            }
            let Ok(b) = serde_json::from_value::<RelBuild>(b.clone()) else {
                continue;
            };
            let Some(zip) = b.zip else { continue };
            let Some((name, build)) = release_name(&zip.path) else {
                continue;
            };
            let checksum = match zip.sha256 {
                Some(s) if download::is_sha256(&s) => Checksum::Published {
                    sha256: s.to_ascii_lowercase(),
                },
                _ => Checksum::None,
            };
            out.push(Release {
                url: format!("{RELEASES_BASE}{}", zip.path),
                name,
                zip: zip.path,
                version: build.version,
                compiler: build.compiler,
                size: zip.size.as_deref().and_then(parse_size),
                date: b.mtime.map(|m| m.chars().take(10).collect()),
                latest: true,
                checksum,
            });
        }
    }
    Ok(out)
}

static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"href="([^"/]+\.zip)">[^<]*</a></td><td[^>]*>\s*(\d{4}-\d{2}-\d{2})[^<]*</td><td[^>]*>\s*([^<]*?)\s*</td>"#,
    )
    .expect("valid regex")
});
static HREF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"href="([^"/]+\.zip)(\.spdx\.json)?""#).expect("valid regex"));

/// The NTS x64 builds of the `archives` listing (Apache index).
pub fn parse_archives(html: &str) -> Vec<Release> {
    let mut rows = std::collections::HashMap::new();
    for c in ROW.captures_iter(html) {
        rows.insert(c[1].to_string(), (c[2].to_string(), c[3].to_string()));
    }
    let mut spdx = std::collections::HashSet::new();
    let mut zips = Vec::new();
    for c in HREF.captures_iter(html) {
        if c.get(2).is_some() {
            spdx.insert(c[1].to_ascii_lowercase());
        } else {
            zips.push(c[1].to_string());
        }
    }
    let mut out = Vec::new();
    for zip in zips {
        let Some((name, build)) = release_name(&zip) else {
            continue;
        };
        let (date, size) = rows
            .get(&zip)
            .map(|(d, s)| (Some(d.clone()), parse_size(s)))
            .unwrap_or((None, None));
        let checksum = if spdx.contains(&zip.to_ascii_lowercase()) {
            Checksum::Spdx {
                url: format!("{ARCHIVES_URL}{zip}.spdx.json"),
            }
        } else {
            Checksum::None
        };
        out.push(Release {
            url: format!("{ARCHIVES_URL}{zip}"),
            name,
            zip,
            version: build.version,
            compiler: build.compiler,
            size,
            date,
            latest: false,
            checksum,
        });
    }
    out
}

/// `releases.json` wins over the archives for the same build. Newest first.
pub fn merge(releases: Vec<Release>, archives: Vec<Release>) -> Vec<Release> {
    let mut out = releases;
    for a in archives {
        if !out.iter().any(|r| r.name.eq_ignore_ascii_case(&a.name)) {
            out.push(a);
        }
    }
    out.sort_by(|a, b| b.version.cmp(&a.version).then(a.name.cmp(&b.name)));
    out
}

/// When to go to the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// Cache only (an empty catalog when there is none).
    Never,
    /// When the cache is missing or older than this.
    IfOlder(Duration),
    Always,
}

/// The list of builds.
#[derive(Debug, Clone, Serialize)]
pub struct Catalog {
    pub releases: Vec<Release>,
    /// When the list was downloaded (`yyyy-MM-ddTHH:mm:ss`); `None` without cache.
    pub fetched_at: Option<String>,
    /// Why the refresh failed (the cached list is shown).
    pub refresh_error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fetched {
    fetched_at: String,
    unix: u64,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Reads the catalog, from the cache or the network (see [`Refresh`]).
pub fn load(layout: &Layout, fetcher: &dyn Fetcher, refresh: Refresh) -> Result<Catalog> {
    let dir = layout.catalog_dir();
    let rel_path = dir.join("releases.json");
    let arc_path = dir.join("archives.html");
    let meta_path = dir.join("fetched.json");
    let meta: Option<Fetched> = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let cached = meta.is_some() && rel_path.is_file() && arc_path.is_file();
    let need = match refresh {
        Refresh::Never => false,
        Refresh::Always => true,
        Refresh::IfOlder(d) => {
            !cached
                || meta
                    .as_ref()
                    .is_none_or(|m| now_unix().saturating_sub(m.unix) > d.as_secs())
        }
    };
    let mut refresh_error = None;
    let mut fetched_at = meta.map(|m| m.fetched_at);
    if need {
        let got = fetcher
            .text(RELEASES_URL)
            .and_then(|r| parse_releases(&r).map(|_| r))
            .and_then(|r| fetcher.text(ARCHIVES_URL).map(|a| (r, a)));
        match got {
            Ok((r, a)) => {
                download::write_replace(&rel_path, r.as_bytes())?;
                download::write_replace(&arc_path, a.as_bytes())?;
                let m = Fetched {
                    fetched_at: winapi::local_iso(),
                    unix: now_unix(),
                };
                download::write_replace(
                    &meta_path,
                    serde_json::to_string(&m).expect("serializable").as_bytes(),
                )?;
                fetched_at = Some(m.fetched_at);
            }
            Err(e) if cached => refresh_error = Some(e.to_string()),
            Err(e) => return Err(e),
        }
    }
    if !rel_path.is_file() || !arc_path.is_file() {
        return Ok(Catalog {
            releases: Vec::new(),
            fetched_at: None,
            refresh_error,
        });
    }
    let r = fs::read_to_string(&rel_path).map_err(|e| Error::io(&rel_path, e))?;
    let a = fs::read_to_string(&arc_path).map_err(|e| Error::io(&arc_path, e))?;
    Ok(Catalog {
        releases: merge(parse_releases(&r)?, parse_archives(&a)),
        fetched_at,
        refresh_error,
    })
}

impl Catalog {
    /// A build by exact name, or the newest installable one matching a
    /// version query (`8.3`, `8.3.35`, `8.3.36-1`).
    pub fn find(&self, query: &str) -> Result<&Release> {
        let q = query.trim();
        if let Some(r) = self
            .releases
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(q))
        {
            return Ok(r);
        }
        let matching: Vec<&Release> = self
            .releases
            .iter()
            .filter(|r| r.version.matches(q))
            .collect();
        if let Some(r) = matching.iter().find(|r| r.installable()) {
            return Ok(r);
        }
        match matching.first() {
            Some(r) => Err(Error::NoChecksum {
                name: r.name.clone(),
            }),
            None => Err(Error::NotInCatalog {
                query: q.to_string(),
            }),
        }
    }

    /// The newest installable patch of the same minor and compiler, when it
    /// is newer than `version`.
    pub fn latest_patch(&self, version: &PhpVersion, compiler: Compiler) -> Option<&Release> {
        self.releases
            .iter()
            .filter(|r| {
                r.installable()
                    && r.compiler == compiler
                    && r.version.major == version.major
                    && r.version.minor == version.minor
                    && r.version > *version
            })
            .max_by(|a, b| a.version.cmp(&b.version))
    }
}

/// The SHA-256 a build must match, and where it comes from (`releases.json`
/// or `spdx`). Fetches and caches the SPDX file when needed.
pub fn resolve_sha256(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    release: &Release,
) -> Result<(String, &'static str)> {
    match &release.checksum {
        Checksum::Published { sha256 } => Ok((sha256.clone(), "releases.json")),
        Checksum::None => Err(Error::NoChecksum {
            name: release.name.clone(),
        }),
        Checksum::Spdx { url } => {
            let path = layout
                .catalog_dir()
                .join("spdx")
                .join(format!("{}.spdx.json", release.zip));
            let text = match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => {
                    let t = fetcher.text(url)?;
                    spdx_sha256(&t, &release.zip)?;
                    download::write_replace(&path, t.as_bytes())?;
                    t
                }
            };
            Ok((spdx_sha256(&text, &release.zip)?, "spdx"))
        }
    }
}

/// The SHA-256 of `zip` in an SPDX document (`packages[].checksums`).
pub fn spdx_sha256(json: &str, zip: &str) -> Result<String> {
    let bad = |message: &str| Error::BadData {
        what: format!("{zip}.spdx.json"),
        message: message.to_string(),
    };
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    let pkg = v["packages"]
        .as_array()
        .and_then(|ps| {
            ps.iter().find(|p| {
                p["packageFileName"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(zip))
            })
        })
        .ok_or_else(|| bad("no package for the zip"))?;
    pkg["checksums"]
        .as_array()
        .and_then(|cs| {
            cs.iter()
                .find(|c| c["algorithm"].as_str() == Some("SHA256"))
                .and_then(|c| c["checksumValue"].as_str())
        })
        .filter(|s| download::is_sha256(s))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| bad("no SHA256 checksum"))
}

/// State of a build of the catalog on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum EntryState {
    /// In `bin\php`, ready to use.
    Installed { active: bool },
    /// The zip is in `data\downloads` (as recorded in the manifest): installs
    /// without network.
    Downloaded,
    /// Can be downloaded and installed.
    Available,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    #[serde(flatten)]
    pub release: Release,
    #[serde(flatten)]
    pub state: EntryState,
}

/// The installable builds of the catalog (and the installed ones) with
/// their state on this PC. Builds without a published SHA-256 are left out:
/// Workbench does not install them. `active` is the folder name of the
/// active build.
pub fn entries(
    catalog: &Catalog,
    layout: &Layout,
    found: &Discovery,
    active: Option<&str>,
) -> Result<Vec<Entry>> {
    let manifest = Manifest::load(layout)?;
    Ok(catalog
        .releases
        .iter()
        .filter_map(|r| {
            let installed = found
                .installs
                .iter()
                .any(|i| i.name.eq_ignore_ascii_case(&r.name));
            if !installed && !r.installable() {
                return None;
            }
            let state = if installed {
                EntryState::Installed {
                    active: active.is_some_and(|a| a.eq_ignore_ascii_case(&r.name)),
                }
            } else if is_downloaded(layout, &manifest, r) {
                EntryState::Downloaded
            } else {
                EntryState::Available
            };
            Some(Entry {
                release: r.clone(),
                state,
            })
        })
        .collect())
}

/// The zip is in `data\downloads` with the size recorded in the manifest
/// (the SHA-256 is checked again when installing).
pub fn is_downloaded(layout: &Layout, manifest: &Manifest, r: &Release) -> bool {
    let path = r.zip_path(layout);
    match (manifest.get(layout, &path), fs::metadata(&path)) {
        (Some(e), Ok(m)) => m.len() == e.size,
        _ => false,
    }
}

#[cfg(test)]
mod tests;

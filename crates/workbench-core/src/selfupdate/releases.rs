//! The releases of the public repository: the list from the GitHub API,
//! cached in `data\downloads\catalog\workbench.json` with its `ETag`. Asked
//! only on request, or when "look for updates" is on.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::AppVersion;
use crate::appsettings::UpdateChannel;
use crate::error::{Error, Result};
use crate::install::download::{DirFetcher, Fetcher, HttpFetcher, is_sha256, write_replace};
use crate::layout::Layout;
use crate::platform::winapi;

pub const RELEASES_URL: &str =
    "https://api.github.com/repos/guuhgalvao/workbench/releases?per_page=30";
const DOWNLOADS: &str = "https://github.com/guuhgalvao/workbench/releases/download";

/// The file with the SHA-256 of the others.
pub const SUMS: &str = "SHA256SUMS";

/// How long the list is good for.
pub const CACHE_SECS: u64 = 12 * 3600;
/// "Look now" asks GitHub at most once in this time.
pub const ASK_SECS: u64 = 60;
/// The notes kept of a release.
const NOTES_MAX: usize = 32 * 1024;

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
}

/// A release that can be installed: it has the zip and the checksums.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: AppVersion,
    pub prerelease: bool,
    /// `yyyy-mm-dd`.
    pub date: String,
    /// The notes, as written on GitHub (Markdown): shown as text.
    pub notes: String,
    pub size: Option<u64>,
    /// The SHA-256 GitHub records for `SHA256SUMS`.
    pub sums_sha256: Option<String>,
}

impl Release {
    pub fn zip_name(&self) -> String {
        format!("workbench-{}.zip", self.version)
    }

    /// The address of a file of this release (never the one the API gives).
    pub fn url(&self, file: &str) -> String {
        format!("{DOWNLOADS}/{}/{file}", self.version.tag())
    }
}

/// `data\downloads\catalog\workbench.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseList {
    #[serde(default)]
    pub etag: Option<String>,
    /// Seconds since 1970 of the last answer of GitHub.
    pub checked: u64,
    /// The same, as local time.
    pub checked_at: String,
    pub releases: Vec<Release>,
}

impl ReleaseList {
    /// The newest release of `channel` that is newer than `current`.
    pub fn newer(&self, channel: UpdateChannel, current: &AppVersion) -> Option<&Release> {
        self.releases
            .iter()
            .filter(|r| channel == UpdateChannel::Pre || !r.prerelease)
            .filter(|r| r.version > *current)
            .max_by(|a, b| a.version.cmp(&b.version))
    }

    /// GitHub answered for the last time more than `secs` ago.
    pub fn is_older_than(&self, secs: u64) -> bool {
        let now = now();
        self.checked > now || now - self.checked >= secs
    }

    pub fn find(&self, v: &AppVersion) -> Option<&Release> {
        self.releases.iter().find(|r| r.version == *v)
    }
}

/// When to ask GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Never: only what is cached.
    Never,
    /// When the cache is older than [`CACHE_SECS`].
    Old,
    /// Now (not twice in [`ASK_SECS`]).
    Now,
}

/// Where the releases come from: GitHub for a real root, and only a local
/// folder (`--update-dir`) for a test one.
pub fn fetcher(layout: &Layout, update_dir: Option<&Path>) -> Result<Box<dyn Fetcher>> {
    match (layout.is_real(), update_dir) {
        (true, None) => Ok(Box::new(HttpFetcher::new()?)),
        (false, Some(dir)) => Ok(Box::new(DirFetcher {
            dir: dir.to_path_buf(),
        })),
        (true, Some(_)) => super::refused("--update-dir is only for a test root"),
        (false, None) => super::refused("a test root reads its releases from --update-dir"),
    }
}

pub fn list_path(layout: &Layout) -> PathBuf {
    layout.catalog_dir().join("workbench.json")
}

fn bad(message: impl ToString) -> Error {
    Error::BadData {
        what: RELEASES_URL.into(),
        message: message.to_string(),
    }
}

fn parse(text: &str) -> Result<Vec<Release>> {
    let rows: Vec<GhRelease> = serde_json::from_str(text).map_err(bad)?;
    let mut out: Vec<Release> = rows
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = AppVersion::parse(&r.tag_name).filter(|v| v.tag() == r.tag_name)?;
            let zip = format!("workbench-{version}.zip");
            let zip = r.assets.iter().find(|a| a.name == zip)?;
            let sums = r.assets.iter().find(|a| a.name == SUMS)?;
            let mut notes = r.body.unwrap_or_default().replace("\r\n", "\n");
            if notes.len() > NOTES_MAX {
                let mut cut = NOTES_MAX;
                while !notes.is_char_boundary(cut) {
                    cut -= 1;
                }
                notes.truncate(cut);
            }
            Some(Release {
                prerelease: r.prerelease || version.is_pre(),
                date: r
                    .published_at
                    .unwrap_or_default()
                    .chars()
                    .take(10)
                    .collect(),
                notes,
                size: zip.size,
                sums_sha256: sums
                    .digest
                    .as_deref()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .filter(|h| is_sha256(h))
                    .map(str::to_ascii_lowercase),
                version,
            })
        })
        .collect();
    out.sort_by(|a, b| b.version.cmp(&a.version));
    out.dedup_by(|a, b| a.version == b.version);
    Ok(out)
}

/// The cached list, if there is one that reads.
pub fn cached(layout: &Layout) -> Option<ReleaseList> {
    serde_json::from_slice(&fs::read(list_path(layout)).ok()?).ok()
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The releases, asking GitHub as `ask` says. `None`: never asked so far.
pub fn releases(layout: &Layout, fetcher: &dyn Fetcher, ask: Ask) -> Result<Option<ReleaseList>> {
    releases_at(layout, fetcher, ask, now())
}

pub(super) fn releases_at(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    ask: Ask,
    now: u64,
) -> Result<Option<ReleaseList>> {
    let old = cached(layout);
    let limit = match ask {
        Ask::Never => return Ok(old),
        Ask::Old => CACHE_SECS,
        Ask::Now => ASK_SECS,
    };
    // A clock that went back makes the cache old, not new for ever.
    if let Some(o) = &old
        && o.checked <= now
        && now - o.checked < limit
    {
        return Ok(old);
    }
    let etag = old.as_ref().and_then(|o| o.etag.clone());
    let mut list = match (fetcher.text_if_changed(RELEASES_URL, etag.as_deref())?, old) {
        (Some((text, etag)), _) => ReleaseList {
            etag,
            checked: 0,
            checked_at: String::new(),
            releases: parse(&text)?,
        },
        (None, Some(o)) => o,
        (None, None) => return Err(bad("not modified, and there is no cached list")),
    };
    list.checked = now;
    list.checked_at = winapi::local_iso();
    let text = serde_json::to_string_pretty(&list).map_err(bad)?;
    write_replace(&list_path(layout), text.as_bytes())?;
    Ok(Some(list))
}

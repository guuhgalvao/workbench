//! The newest version of a CLI only detected (phase 25): read from the
//! official source of the vendor named in the manifest, only when the person
//! asks (cache: `data\downloads\catalog\<id>\latest`). Opening the screen
//! reads only the cache.

use serde::Serialize;

use super::catalog::catalog_dir;
use super::manifest::{Cli, Latest};
use crate::error::{Error, Result};
use crate::install::download::Fetcher;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::tools;
use crate::util::semver::Version;

/// What is known of the newest version.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LatestView {
    pub id: String,
    /// `None`: never looked for (or the cache is gone).
    pub version: Option<String>,
    pub fetched_at: Option<String>,
    pub refresh_error: Option<String>,
}

/// The address read for `l`.
pub fn url(l: &Latest) -> String {
    match l {
        Latest::GithubTags { repo, .. } => {
            format!("https://api.github.com/repos/{repo}/tags?per_page=100")
        }
        Latest::GithubRelease { repo, .. } => {
            format!("https://api.github.com/repos/{repo}/releases/latest")
        }
        Latest::Json { url, .. } => url.clone(),
    }
}

fn bad(message: impl Into<String>) -> Error {
    Error::BadData {
        what: "the newest version".into(),
        message: message.into(),
    }
}

/// The newest version in `text`, the answer of [`url`].
pub fn parse(l: &Latest, text: &str) -> Result<Version> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
    match l {
        Latest::GithubTags { major, .. } => v
            .as_array()
            .ok_or_else(|| bad("not a list of tags"))?
            .iter()
            .filter_map(|t| t.get("name")?.as_str())
            .filter_map(|n| Version::parse(n.trim_start_matches('v')))
            .filter(|v| v.major == *major)
            .max()
            .ok_or_else(|| bad(format!("no tag {major}.*"))),
        Latest::GithubRelease { tag_prefix, .. } => {
            let tag = v
                .get("tag_name")
                .and_then(|t| t.as_str())
                .ok_or_else(|| bad("no tag_name"))?;
            tag.strip_prefix(tag_prefix.as_str())
                .and_then(Version::parse)
                .ok_or_else(|| bad(format!("not a version: {tag:?}")))
        }
        Latest::Json { pointer, .. } => {
            let s = v
                .pointer(pointer)
                .and_then(|x| x.as_str())
                .ok_or_else(|| bad(format!("no {pointer}")))?;
            Version::parse(s).ok_or_else(|| bad(format!("not a version: {s:?}")))
        }
    }
}

/// The newest version of `cli` (`Refresh::Never`: the cache only).
pub fn load(
    layout: &Layout,
    cli: &Cli,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<LatestView> {
    let Some(l) = &cli.latest else {
        return Err(Error::BadData {
            what: cli.id.clone(),
            message: "Workbench does not look for the newest version of this CLI".into(),
        });
    };
    let c = tools::cached_text(
        &catalog_dir(layout, &cli.id).join("latest"),
        "latest.json",
        &url(l),
        fetcher,
        refresh,
        |t| parse(l, t).map(|_| ()),
    )?;
    Ok(LatestView {
        id: cli.id.clone(),
        version: match &c.text {
            Some(t) => Some(parse(l, t)?.to_string()),
            None => None,
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

#[cfg(test)]
mod tests;

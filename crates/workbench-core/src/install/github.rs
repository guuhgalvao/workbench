//! GitHub releases, shared by pnpm, Mailpit and cloudflared.
//!
//! - The API answer of `https://api.github.com/repos/<owner>/<repo>/releases`.
//! - Only releases that are not drafts or pre-releases, tagged `v<x.y.z>`
//!   (or `<x.y.z>`, as cloudflared), with the wanted asset.
//! - SHA-256: the `digest` GitHub records for the asset (neither project
//!   publishes a checksum file). Assets without it are left out, so their
//!   releases are not installable.

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::install::download::is_sha256;
use crate::util::semver::Version;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
}

/// One asset of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub version: Version,
    pub url: String,
    pub size: Option<u64>,
    /// Lowercase hex, from the `digest`.
    pub sha256: String,
    /// `yyyy-mm-dd`.
    pub date: String,
}

/// The `asset` of each release in the API answer `text` (from `url`), newest
/// first, one per version.
pub fn assets(text: &str, url: &str, asset: &str) -> Result<Vec<Asset>> {
    assets_with(text, url, &|t| Version::parse(t), &|_| asset.to_string())
}

/// Like [`assets`], for a project whose tags and asset names do not follow
/// `v<x.y.z>` and one fixed name (Git for Windows: tag `v2.56.1.windows.2`,
/// asset `PortableGit-2.56.1.2-64-bit.7z.exe`). `parse_tag` gives the version
/// of a tag (or none: the release is skipped) and `asset_name` the asset to
/// look for in that version's release.
pub fn assets_with(
    text: &str,
    url: &str,
    parse_tag: &dyn Fn(&str) -> Option<Version>,
    asset_name: &dyn Fn(&Version) -> String,
) -> Result<Vec<Asset>> {
    let rows: Vec<GhRelease> = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: url.into(),
        message: e.to_string(),
    })?;
    let mut out: Vec<Asset> = rows
        .into_iter()
        .filter(|r| !r.prerelease && !r.draft)
        .filter_map(|r| {
            // `v1.34.0` (pnpm, Mailpit) or `2026.11.2` (cloudflared).
            let version = parse_tag(&r.tag_name)?;
            let asset = asset_name(&version);
            let a = r.assets.into_iter().find(|a| a.name == asset)?;
            let sha256 = a
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .filter(|h| is_sha256(h))?
                .to_ascii_lowercase();
            Some(Asset {
                version,
                url: a.browser_download_url,
                size: a.size,
                sha256,
                date: r
                    .published_at
                    .as_deref()
                    .map(|d| d.chars().take(10).collect())
                    .unwrap_or_default(),
            })
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.version));
    out.dedup_by(|a, b| a.version == b.version);
    Ok(out)
}

//! The versions of a managed CLI (cache: `data\downloads\catalog\<id>`).

use serde::Serialize;

use super::manifest::{Cli, Source};
use crate::error::{Error, Result};
use crate::install::download::Fetcher;
use crate::install::github;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::tools;
use crate::util::semver::Version;

/// A version that can be installed.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: Version,
    /// The file downloaded (`gh_2.81.0_windows_amd64.zip`, `kubectl.exe`).
    pub file: String,
    pub url: String,
    /// The SHA-256 published with it (the `digest` of GitHub), or where it is.
    pub check: Check,
    /// `2026-12-04`, when known.
    pub date: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Check {
    Sha256 {
        sha256: String,
    },
    /// A `.sha256` file next to the download, read at install.
    Sha256Url {
        url: String,
    },
}

/// The versions, newest first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub id: String,
    pub releases: Vec<Release>,
    pub fetched_at: Option<String>,
    pub refresh_error: Option<String>,
}

impl Catalog {
    pub fn newest(&self) -> Option<&Release> {
        self.releases.first()
    }

    /// `2.81.0`, `2.81` or `2` (the newest that matches).
    pub fn find(&self, query: &str) -> Result<&Release> {
        self.releases
            .iter()
            .find(|r| r.version.matches(query))
            .ok_or_else(|| Error::NotInCatalog {
                query: query.to_string(),
            })
    }
}

/// `data\downloads\catalog\<id>`.
pub fn catalog_dir(layout: &Layout, id: &str) -> std::path::PathBuf {
    layout.catalog_dir().join(id)
}

/// The GitHub API address of the releases of `repo`.
pub fn releases_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases")
}

fn fill(template: &str, v: &Version) -> String {
    template.replace("{v}", &v.to_string())
}

/// Parses the GitHub releases of a CLI.
pub fn parse_github(text: &str, repo: &str, tag_prefix: &str, asset: &str) -> Result<Vec<Release>> {
    let url = releases_url(repo);
    let parse_tag = |tag: &str| Version::parse(tag.strip_prefix(tag_prefix)?);
    let name = |v: &Version| fill(asset, v);
    Ok(github::assets_with(text, &url, &parse_tag, &name)?
        .into_iter()
        .map(|a| Release {
            file: fill(asset, &a.version),
            url: a.url,
            check: Check::Sha256 { sha256: a.sha256 },
            date: a.date,
            version: a.version,
        })
        .collect())
}

/// The version in a `stable.txt` (`v1.35.0`).
pub fn parse_stable(text: &str) -> Result<Version> {
    let line = text.lines().next().unwrap_or("").trim();
    Version::parse(line).ok_or_else(|| Error::BadData {
        what: "stable.txt".into(),
        message: format!("not a version: {line:?}"),
    })
}

fn stable_release(base: &str, file: &str, v: Version) -> Release {
    let path = fill(file, &v);
    let url = format!("{}/{path}", base.trim_end_matches('/'));
    Release {
        file: path.rsplit('/').next().unwrap_or(&path).to_string(),
        check: Check::Sha256Url {
            url: format!("{url}.sha256"),
        },
        url,
        date: String::new(),
        version: v,
    }
}

/// Loads the versions of a managed CLI (`None` for a detected one).
pub fn load(
    layout: &Layout,
    cli: &Cli,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<Catalog> {
    let Some(m) = &cli.managed else {
        return Err(Error::BadData {
            what: cli.id.clone(),
            message: "Workbench does not install this CLI".into(),
        });
    };
    let dir = catalog_dir(layout, &cli.id);
    match &m.source {
        Source::Github {
            repo,
            tag_prefix,
            asset,
        } => {
            let c = tools::cached_text(
                &dir,
                "releases.json",
                &releases_url(repo),
                fetcher,
                refresh,
                |t| parse_github(t, repo, tag_prefix, asset).map(|_| ()),
            )?;
            Ok(Catalog {
                id: cli.id.clone(),
                releases: match &c.text {
                    Some(t) => parse_github(t, repo, tag_prefix, asset)?,
                    None => Vec::new(),
                },
                fetched_at: c.fetched_at,
                refresh_error: c.refresh_error,
            })
        }
        Source::StableTxt { base, lines, file } => {
            let base = base.trim_end_matches('/');
            let get = |name: &str, refresh: Refresh| {
                tools::cached_text(
                    &dir.join(name),
                    "version.txt",
                    &format!("{base}/{name}.txt"),
                    fetcher,
                    refresh,
                    |t| parse_stable(t).map(|_| ()),
                )
            };
            let top = get("stable", refresh)?;
            let mut releases = Vec::new();
            let mut refresh_error = top.refresh_error.clone();
            if let Some(t) = &top.text {
                let newest = parse_stable(t)?;
                releases.push(stable_release(base, file, newest));
                // The lines before: their newest patch, from `stable-1.N.txt`.
                for back in 1..=*lines {
                    let Some(minor) = newest.minor.checked_sub(back) else {
                        break;
                    };
                    let name = format!("stable-{}.{minor}", newest.major);
                    match get(&name, refresh) {
                        Ok(c) => {
                            if let Some(v) = c.text.as_deref().and_then(|t| parse_stable(t).ok()) {
                                releases.push(stable_release(base, file, v));
                            }
                            refresh_error = refresh_error.or(c.refresh_error);
                        }
                        Err(e) => refresh_error = refresh_error.or(Some(e.to_string())),
                    }
                }
            }
            Ok(Catalog {
                id: cli.id.clone(),
                releases,
                fetched_at: top.fetched_at,
                refresh_error,
            })
        }
    }
}

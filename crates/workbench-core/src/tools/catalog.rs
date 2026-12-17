//! The catalog of a tool: the releases, the cached answer of its source and
//! the entries shown to the user.

use super::*;

// ------------------------------------------------------------------ catalog

/// Release channel of a version line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// A Node LTS line.
    Lts,
    /// The Node line newer than every LTS line.
    Current,
    /// An older Node line that never became LTS (not listed).
    Old,
    /// A pnpm release line.
    Release,
    /// An Nginx line with an even minor (1.30).
    Stable,
    /// An Nginx line with an odd minor (1.31): newer features, more updates.
    Mainline,
}

/// A version that can be downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolRelease {
    pub tool: Tool,
    pub version: Version,
    /// Folder name in `bin\<tool>`.
    pub name: String,
    pub url: String,
    /// `data\downloads\<tool>\…` relative path of the zip.
    pub file: String,
    /// `yyyy-mm-dd`.
    pub date: String,
    pub channel: Channel,
    /// Codename of the LTS line (`Krypton`), for every version of the line.
    pub lts: Option<String>,
    /// A security release.
    pub security: bool,
    /// npm bundled with this Node version.
    pub npm: Option<String>,
    pub size: Option<u64>,
    /// SHA-256 known up front (pnpm: the `digest` of the GitHub asset). Node
    /// reads it from the `SHASUMS256.txt` of the version when installing.
    pub sha256: Option<String>,
    /// MD5 published with the release (MySQL), when there is no SHA-256.
    pub md5: Option<String>,
    /// The PHP a version needs (`7.2.5`, Composer, phase 18); left out of
    /// the output of the other tools.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_php: Option<String>,
    /// The day the support of an LTS line ends (`2026-12-31`, Composer).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// The `integrity` of the npm registry (`sha512-<base64>`, Yarn, phase
    /// 19); left out of the output of the other tools.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,
}

impl ToolRelease {
    pub fn zip_path(&self, l: &Layout) -> PathBuf {
        self.tool
            .downloads_dir(l)
            .join(self.file.replace('/', "\\"))
    }

    /// The major version line (`24`).
    pub fn line(&self) -> u32 {
        self.version.major
    }
}

/// The versions of a tool that can be downloaded, newest first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCatalog {
    pub tool: Tool,
    pub releases: Vec<ToolRelease>,
    pub fetched_at: Option<String>,
    pub refresh_error: Option<String>,
}

impl ToolCatalog {
    /// An exact folder name; `latest`; for Node `lts`, `lts/*` or
    /// `lts/<codename>`; or the newest version matching `24`, `24.22`…
    pub fn find(&self, query: &str) -> Result<&ToolRelease> {
        let q = query.trim().to_ascii_lowercase();
        let listed = || {
            self.releases
                .iter()
                .filter(|r| r.channel != Channel::Old || r.lts.is_some())
        };
        let hit = if q == "latest"
            || q == "node"
            || q == "current"
            || (q == "stable" && self.tool == Tool::Composer)
        {
            listed().find(|r| r.channel != Channel::Mainline)
        } else if q == "lts" || q == "lts/*" {
            self.releases.iter().find(|r| r.lts.is_some())
        } else if let Some(name) = q.strip_prefix("lts/") {
            self.releases.iter().find(|r| {
                r.lts
                    .as_deref()
                    .is_some_and(|l| l.eq_ignore_ascii_case(name))
            })
        } else {
            self.releases
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case(&q))
                .or_else(|| self.releases.iter().find(|r| exact(&r.version, &q)))
                .or_else(|| self.releases.iter().find(|r| r.version.matches(&q)))
        };
        hit.ok_or_else(|| Error::NotInCatalog {
            query: query.trim().to_string(),
        })
    }

    /// The newest release of the line of `v` ([`Tool::same_line`]), when
    /// newer than `v`.
    pub fn latest_patch(&self, v: &Version) -> Option<&ToolRelease> {
        self.releases
            .iter()
            // A Composer preview is never an update (it is listed with --all).
            .filter(|r| !(self.tool == Tool::Composer && r.channel == Channel::Mainline))
            .find(|r| self.tool.same_line(&r.version, v))
            .filter(|r| r.version > *v)
    }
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

/// A cached text: the file, when it was fetched and why a refresh failed.
pub(crate) struct CachedText {
    pub text: Option<String>,
    pub fetched_at: Option<String>,
    pub refresh_error: Option<String>,
}

/// Reads `<dir>\<file>`, refreshing it from `url` per `refresh`. `validate`
/// must accept the downloaded text before it replaces the cache.
pub(crate) fn cached_text(
    dir: &Path,
    file: &str,
    url: &str,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
    validate: impl Fn(&str) -> Result<()>,
) -> Result<CachedText> {
    let path = dir.join(file);
    let meta_path = dir.join("fetched.json");
    let meta: Option<Fetched> = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let cached = meta.is_some() && path.is_file();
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
        match fetcher.text(url).and_then(|t| validate(&t).map(|_| t)) {
            Ok(t) => {
                download::write_replace(&path, t.as_bytes())?;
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
    let text = if path.is_file() {
        Some(fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?)
    } else {
        fetched_at = None;
        None
    };
    Ok(CachedText {
        text,
        fetched_at,
        refresh_error,
    })
}

/// The SHA-256 of a GitHub asset (its `digest`), source `github`.
pub(crate) fn digest_expect(r: &ToolRelease) -> Result<(Expect, String)> {
    let sha256 = r.sha256.clone().ok_or_else(|| Error::NoChecksum {
        name: r.name.clone(),
    })?;
    Ok((
        Expect::Sha256 {
            sha256,
            source: "github".into(),
        },
        "github".into(),
    ))
}

/// A GitHub release asset as a release of `tool` (pnpm, Mailpit).
pub(crate) fn release_of(tool: Tool, asset: &str, a: github::Asset) -> ToolRelease {
    let v = a.version;
    ToolRelease {
        tool,
        version: v,
        name: tool.folder_name(&v),
        url: a.url,
        file: format!("{v}/{asset}"),
        date: a.date,
        channel: Channel::Release,
        lts: None,
        security: false,
        npm: None,
        size: a.size,
        sha256: Some(a.sha256),
        md5: None,
        min_php: None,
        until: None,
        integrity: None,
    }
}

/// Loads the catalog of a tool (see [`Refresh`]).
pub fn load_catalog(
    layout: &Layout,
    tool: Tool,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    tool.spec().hooks.load_catalog(layout, fetcher, refresh)
}

/// A release with its state on this PC.
#[derive(Debug, Clone, Serialize)]
pub struct ToolEntry {
    #[serde(flatten)]
    pub release: ToolRelease,
    #[serde(flatten)]
    pub state: EntryState,
}

/// The listed releases (and the installed ones) with their state. Old Node
/// lines that never became LTS are left out unless installed.
pub fn entries(
    catalog: &ToolCatalog,
    layout: &Layout,
    found: &Found,
    active: Option<&str>,
) -> Result<Vec<ToolEntry>> {
    let manifest = Manifest::load(layout)?;
    Ok(catalog
        .releases
        .iter()
        .filter_map(|r| {
            let installed = found
                .installs
                .iter()
                .any(|i| i.name.eq_ignore_ascii_case(&r.name));
            if !installed && r.channel == Channel::Old {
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
            Some(ToolEntry {
                release: r.clone(),
                state,
            })
        })
        .collect())
}

/// The zip is in `data\downloads` with the size recorded in the manifest.
pub fn is_downloaded(layout: &Layout, manifest: &Manifest, r: &ToolRelease) -> bool {
    let path = r.zip_path(layout);
    match (manifest.get(layout, &path), fs::metadata(&path)) {
        (Some(e), Ok(m)) => m.len() == e.size,
        _ => false,
    }
}

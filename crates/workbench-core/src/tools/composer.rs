//! Composer (phase 18): the PHP dependency manager, managed like
//! `cloudflared` (a loose file with versions and a `current` junction).
//!
//! - **Catalog:** `getcomposer.org/versions` (the `stable` and `preview`
//!   channels; the `snapshot` channel and the 1.x line are not offered). The
//!   stable line is the default; the 2.2 line is the LTS, with the date its
//!   support ends. Each release carries the PHP it needs (`min-php`). The
//!   SHA-256 is the `/download/<v>/composer.phar.sha256sum` of the version,
//!   read when installing; any `x.y.z` the site publishes can be installed.
//! - **Folders:** `bin\composer\composer-<v>\composer.phar` and the
//!   `bin\composer\current` junction. The user PATH keeps `bin\composer`
//!   (phase 1): the launchers `composer.bat` and `composer` live there and
//!   are fixed, written by Workbench (`launchers`).
//! - **No `self-update`:** the switch of versions is Workbench's. The
//!   launchers refuse the command; Composer has no setting that turns it
//!   off, so a phar changed behind our back is found by the Doctor
//!   (`composer-modified`) comparing it with the manifest.
//! - **Before this phase** `bin\composer\composer.phar` was a loose file:
//!   [`phar`] still finds it, and `migrate` moves it into a version
//!   folder without downloading or deleting anything.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
};
use crate::util::semver::Version;

mod info;
mod launchers;
mod migrate;
#[cfg(test)]
mod tests;

pub use info::*;
pub use launchers::*;
pub use migrate::*;

/// Where the channels and their versions are listed.
pub const VERSIONS_URL: &str = "https://getcomposer.org/versions";
/// The LTS line (its releases carry [`LTS_LINE`] as the line name).
pub const LTS_LINE: &str = "2.2";
/// What the manifest and the messages call the origin of the checksum.
pub const SOURCE: &str = "getcomposer.org";

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "composer",
    label: "Composer",
    exe: "composer.phar",
    prefix: "composer-",
    suffix: "",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &ComposerHooks,
};

/// `https://getcomposer.org/download/<v>/composer.phar`.
pub fn phar_url(v: &Version) -> String {
    format!("https://getcomposer.org/download/{v}/composer.phar")
}

/// The published checksum of a version.
pub fn sha256_url(v: &Version) -> String {
    format!("{}.sha256sum", phar_url(v))
}

/// The line of `v` that an update stays in: the LTS line (2.2) or the rest
/// of Composer 2.
pub fn is_lts(v: &Version) -> bool {
    format!("{}.{}", v.major, v.minor) == LTS_LINE
}

/// `70205` -> `7.2.5` (the `min-php` of `getcomposer.org/versions`).
pub fn min_php_text(n: u32) -> String {
    format!("{}.{}.{}", n / 10_000, (n / 100) % 100, n % 100)
}

#[derive(serde::Deserialize)]
struct Entry {
    path: String,
    version: String,
    #[serde(rename = "min-php")]
    min_php: Option<u32>,
    #[serde(default)]
    lts: bool,
    #[serde(rename = "maintenance-until")]
    until: Option<String>,
}

#[derive(serde::Deserialize)]
struct Versions {
    #[serde(default)]
    stable: Vec<Entry>,
    #[serde(default)]
    preview: Vec<Entry>,
}

fn release_of(e: &Entry, channel: Channel) -> Option<ToolRelease> {
    let version = Version::parse(&e.version)?;
    if !e.path.starts_with("/download/") {
        return None;
    }
    let lts = e.lts || is_lts(&version);
    Some(ToolRelease {
        tool: Tool::Composer,
        version,
        name: Tool::Composer.folder_name(&version),
        url: phar_url(&version),
        file: format!("{version}/composer.phar"),
        date: String::new(),
        channel: if lts { Channel::Lts } else { channel },
        lts: lts.then(|| LTS_LINE.to_string()),
        security: false,
        npm: None,
        size: None,
        sha256: None,
        md5: None,
        min_php: e.min_php.map(min_php_text),
        until: e.until.clone().filter(|_| lts),
        integrity: None,
    })
}

/// Parses `getcomposer.org/versions`, newest first: the stable channel
/// (and the LTS), then the preview versions the stable channel does not
/// have. A `snapshot` (a commit, not a version) is never listed.
pub fn parse_releases(text: &str) -> Result<Vec<ToolRelease>> {
    let v: Versions = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: VERSIONS_URL.into(),
        message: e.to_string(),
    })?;
    let mut out: Vec<ToolRelease> = v
        .stable
        .iter()
        .filter_map(|e| release_of(e, Channel::Stable))
        .collect();
    for e in &v.preview {
        if let Some(r) = release_of(e, Channel::Mainline)
            && !out.iter().any(|o| o.version == r.version)
        {
            out.push(r);
        }
    }
    if out.is_empty() {
        return Err(Error::BadData {
            what: VERSIONS_URL.into(),
            message: "no version listed".into(),
        });
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(out)
}

/// Loads the catalog (cache `data\downloads\catalog\composer\versions.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Composer.catalog_dir(layout),
        "versions.json",
        VERSIONS_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Composer,
        releases: match &c.text {
            Some(t) => parse_releases(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// A version the site publishes but the catalog does not list (an older
/// `2.10.3`): the release for `query`, an exact `x.y.z`, whose checksum is
/// read from the site when installing.
pub fn release_for(query: &str) -> Option<ToolRelease> {
    let q = query.trim();
    let version = Version::parse(q.strip_prefix(['v', 'V']).unwrap_or(q))?;
    // Composer 1 is gone (and the plan leaves it out).
    (version.major == 2).then(|| ToolRelease {
        tool: Tool::Composer,
        version,
        name: Tool::Composer.folder_name(&version),
        url: phar_url(&version),
        file: format!("{version}/composer.phar"),
        date: String::new(),
        channel: if is_lts(&version) {
            Channel::Lts
        } else {
            Channel::Stable
        },
        lts: is_lts(&version).then(|| LTS_LINE.to_string()),
        security: false,
        npm: None,
        size: None,
        sha256: None,
        md5: None,
        min_php: None,
        until: None,
        integrity: None,
    })
}

/// The phar every command uses: the active version (`current`) or, before
/// the migration, the loose `bin\composer\composer.phar` of phase 1.
pub fn phar(layout: &Layout) -> Option<PathBuf> {
    let current = Tool::Composer.current_link(layout).join(SPEC.exe);
    if current.is_file() {
        return Some(current);
    }
    let legacy = legacy_phar(layout);
    legacy.is_file().then_some(legacy)
}

/// `bin\composer\composer.phar`, the loose file of before phase 18.
pub fn legacy_phar(layout: &Layout) -> PathBuf {
    layout.composer_dir().join(SPEC.exe)
}

/// The PHP that runs Composer: the active one, when there is one.
pub fn php_exe(layout: &Layout) -> Option<PathBuf> {
    let p = layout.current_link().join("php.exe");
    p.is_file().then_some(p)
}

/// The environment of a Composer run by Workbench.
pub fn env(layout: &Layout) -> Vec<(String, String)> {
    vec![
        (
            "COMPOSER_HOME".into(),
            layout.composer_home().display().to_string(),
        ),
        ("COMPOSER_NO_INTERACTION".into(), "1".into()),
        ("NO_COLOR".into(), "1".into()),
    ]
}

/// The `Composer version x.y.z` of the output of `composer --version`.
/// Deprecation notices of an old Composer on a new PHP may come first.
pub fn parse_version_output(text: &str) -> Option<Version> {
    text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("Composer version ")?;
        Version::parse(rest.split_whitespace().next()?)
    })
}

/// What `php composer.phar --version` says, with the active PHP. `None`
/// when there is no active PHP to ask.
pub fn run_version(
    runner: &dyn Runner,
    layout: &Layout,
    phar: &Path,
) -> Result<Option<(Option<Version>, String)>> {
    let Some(php) = php_exe(layout) else {
        return Ok(None);
    };
    let out = runner.run(
        &php,
        &[
            phar.display().to_string(),
            "--version".into(),
            "--no-ansi".into(),
        ],
        &env(layout),
    )?;
    let text = format!("{}{}", out.stdout, out.stderr);
    let line = text
        .lines()
        .find(|l| l.contains("Composer version"))
        .or_else(|| text.lines().find(|l| !l.trim().is_empty()))
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(Some((parse_version_output(&text), line)))
}

/// `composer.phar` exists and, with an active PHP, prints `v`. Returns the
/// version line (empty without a PHP to ask).
pub(crate) fn check_build(
    runner: &dyn Runner,
    layout: &Layout,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let phar = dir.join(SPEC.exe);
    if !phar.is_file() {
        return Err(check(name, "composer.phar not found"));
    }
    match run_version(runner, layout, &phar)? {
        None => Ok(String::new()),
        Some((Some(found), line)) if found == *v => Ok(line),
        Some((_, line)) => Err(check(
            name,
            format!(
                "composer.phar --version says \"{line}\", not {v} (is the active PHP too old for it?)"
            ),
        )),
    }
}

/// The checksum of `v` from `.sha256sum` (`<hex>  composer.phar`).
pub fn published_sha256(fetcher: &dyn Fetcher, v: &Version) -> Result<String> {
    let url = sha256_url(v);
    let text = fetcher.text(&url)?;
    let hex = text.split_whitespace().next().unwrap_or("");
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(hex.to_ascii_lowercase())
    } else {
        Err(Error::BadData {
            what: url,
            message: "no SHA-256 in the answer".into(),
        })
    }
}

struct ComposerHooks;

impl Hooks for ComposerHooks {
    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn expect(
        &self,
        _: &Layout,
        fetcher: &dyn Fetcher,
        r: &ToolRelease,
    ) -> Result<(Expect, String)> {
        let sha256 = published_sha256(fetcher, &r.version)?;
        Ok((
            Expect::Sha256 {
                sha256,
                source: SOURCE.into(),
            },
            SOURCE.into(),
        ))
    }

    fn single_file(&self) -> bool {
        true
    }

    fn fallback_release(&self, query: &str) -> Option<ToolRelease> {
        release_for(query)
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, ins.layout, &r.name, &r.version, dir).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_build(ins.runner, ins.layout, &r.name, &r.version, dir).map(|v| (v, None))
    }

    /// After a version was installed, removed or made active: the fixed
    /// launchers follow the `current` junction.
    fn after_change(&self, layout: &Layout) -> Result<()> {
        ensure_launchers(layout).map(|_| ())
    }
}

/// An error for a command that needs an installed Composer.
pub fn not_installed() -> Error {
    Error::BadData {
        what: "Composer".into(),
        message: "Composer is not installed (wb composer install stable --apply)".into(),
    }
}

/// How the Composer of this PC stands, for the Doctor and the screens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Standing {
    /// Neither a version folder nor a loose phar.
    Missing,
    /// Only the loose phar of before phase 18 (run `wb composer migrate`).
    Unmanaged,
    /// A version folder and the `current` junction point to each other.
    Managed,
    /// Versions are installed but `current` does not point to one.
    NoCurrent,
}

/// See [`Standing`].
pub fn standing(layout: &Layout) -> Result<Standing> {
    let found = tools::discover(layout, Tool::Composer)?;
    let active = tools::active(layout, &found)?;
    Ok(if active.install().is_some() {
        Standing::Managed
    } else if !found.installs.is_empty() {
        Standing::NoCurrent
    } else if legacy_phar(layout).is_file() {
        Standing::Unmanaged
    } else {
        Standing::Missing
    })
}

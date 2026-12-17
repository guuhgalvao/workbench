//! Yarn (phase 19): every version, the 1.x (classic) and the 2+ (Berry), in
//! one tool.
//!
//! - **Catalog:** the npm registry, the only source that publishes a
//!   checksum for both lines (the GitHub assets of `yarnpkg/yarn` have no
//!   `digest`, and the releases of `yarnpkg/berry` have no assets). The
//!   package `yarn` gives the 1.x (its `berry` tag, 2.4.3, is left out) and
//!   `@yarnpkg/cli-dist` the 2+. Pre-releases are not offered. Each tarball
//!   is checked by its `integrity` (SHA-512); the SHA-256 of the first
//!   download goes to the manifest. The `signatures` and `attestations` of
//!   the registry are not checked (they would need a crypto crate).
//! - **Folders:** `bin\yarn\yarn-<v>` (the package without its `package\`
//!   root: `bin\yarn.js` and `lib\`), the `bin\yarn\current` junction and the
//!   fixed launchers `bin\yarn\yarn.cmd`, `yarnpkg.cmd` and `yarn` (sh), which
//!   run `wb yarn exec` ([`ensure_launchers`]). `bin\yarn` is the user PATH entry.
//! - **The version of a project** ([`resolve`]): the `yarnPath` of a
//!   `.yarnrc.yml`, then `packageManager: yarn@<v>` of `package.json`, then
//!   the active version. The project is never written.
//! - **Cache and globals:** set by the launcher for each run, per major, only
//!   when not already in the environment ([`run_env`]); never in
//!   `HKCU\Environment` (the same names mean different things in 1.x and 2+).
//! - **Node:** a version is a `.js` run by the `node` of the PATH (the one
//!   of the terminal of the project), or `bin\node\current`. Yarn 2+ needs
//!   Node 18.12 or newer.
//! - **Corepack** is not used: Workbench never runs `corepack enable`, and
//!   `bin\yarn` comes before Node in the PATH.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
    first_line,
};
use crate::util::semver::Version;

/// The elevated script that takes the Yarn of the system (the MSI) out of
/// the system PATH (phase 19).
pub const SYSTEM_SCRIPT: &str = "wb admin run yarn-system --apply";

mod launchers;
mod resolve;
#[cfg(test)]
mod tests;

pub use launchers::*;
pub use resolve::*;

/// The metadata of the package `yarn` (the 1.x line).
pub const CLASSIC_URL: &str = "https://registry.npmjs.org/yarn";
/// The metadata of the package `@yarnpkg/cli-dist` (Yarn 2+).
pub const BERRY_URL: &str = "https://registry.npmjs.org/@yarnpkg/cli-dist";
/// What the manifest and the messages call the origin of the checksum.
pub const SOURCE: &str = "registry.npmjs.org";
/// The oldest Node major Yarn 2+ runs on (`engines.node` is `>=18.12.0`).
pub const BERRY_MIN_NODE: u32 = 18;

/// `bin\yarn\yarn-<v>` (`bin\yarn.js` of the npm package).
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "yarn",
    label: "Yarn",
    exe: r"bin\yarn.js",
    prefix: "yarn-",
    suffix: "",
    four_numbers: false,
    two_numbers: false,
    strip_root: true,
    version_resource: false,
    minor_lines: false,
    hooks: &YarnHooks,
};

struct YarnHooks;

impl Hooks for YarnHooks {
    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn verifiable(&self, r: &ToolRelease) -> bool {
        r.integrity.is_some()
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, r: &ToolRelease) -> Result<(Expect, String)> {
        let sha512 = r
            .integrity
            .as_deref()
            .and_then(|i| i.strip_prefix("sha512-"))
            .ok_or_else(|| Error::NoChecksum {
                name: r.name.clone(),
            })?;
        Ok((
            Expect::Sha512 {
                sha512: sha512.to_string(),
                source: SOURCE.into(),
            },
            format!("{SOURCE} (integrity SHA-512)"),
        ))
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.layout, ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_build(ins.layout, ins.runner, &r.name, &r.version, dir).map(|v| (v, None))
    }

    fn after_change(&self, layout: &Layout) -> Result<()> {
        ensure_launchers(layout).map(|_| ())
    }
}

/// The tarball of a version: `yarn-<v>.tgz` (1.x) or `cli-dist-<v>.tgz` (2+).
pub fn tarball_url(v: &Version) -> String {
    if v.major == 1 {
        format!("{CLASSIC_URL}/-/yarn-{v}.tgz")
    } else {
        format!("{BERRY_URL}/-/cli-dist-{v}.tgz")
    }
}

#[derive(Deserialize)]
struct Doc {
    #[serde(default)]
    versions: BTreeMap<String, DocVersion>,
    #[serde(default)]
    time: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
struct DocVersion {
    dist: Dist,
}

#[derive(Deserialize)]
struct Dist {
    tarball: String,
    #[serde(default)]
    integrity: Option<String>,
}

/// Parses the registry metadata of `yarn` (`classic`: only the 1.x) or of
/// `@yarnpkg/cli-dist` (only 2+), newest first. A version without a
/// SHA-512 `integrity`, with a tarball elsewhere or with a pre-release tag
/// is left out.
pub fn parse_registry(text: &str, classic: bool) -> Result<Vec<ToolRelease>> {
    let doc: Doc = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: if classic { CLASSIC_URL } else { BERRY_URL }.into(),
        message: e.to_string(),
    })?;
    let mut out: Vec<ToolRelease> = doc
        .versions
        .iter()
        .filter_map(|(key, ver)| {
            let v = Version::parse(key)?;
            if (v.major == 1) != classic || v.major == 0 {
                return None;
            }
            let url = tarball_url(&v);
            if ver.dist.tarball != url {
                return None;
            }
            let integrity = ver
                .dist
                .integrity
                .clone()
                .filter(|i| i.starts_with("sha512-"))?;
            let file = url.rsplit('/').next().unwrap_or_default();
            let date = doc
                .time
                .get(key)
                .and_then(|t| t.as_str())
                .map(|t| t.chars().take(10).collect())
                .unwrap_or_default();
            Some(ToolRelease {
                tool: Tool::Yarn,
                version: v,
                name: Tool::Yarn.folder_name(&v),
                file: format!("{v}/{file}"),
                url,
                date,
                channel: Channel::Release,
                lts: None,
                security: false,
                npm: None,
                size: None,
                sha256: None,
                md5: None,
                min_php: None,
                until: None,
                integrity: Some(integrity),
            })
        })
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(out)
}

/// Loads the catalog (cache: `data\downloads\catalog\yarn\classic` and
/// `…\berry`, one answer of the registry each).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let dir = Tool::Yarn.catalog_dir(layout);
    let mut releases = Vec::new();
    let mut fetched_at: Option<String> = None;
    let mut errors = Vec::new();
    for (sub, url, classic) in [("berry", BERRY_URL, false), ("classic", CLASSIC_URL, true)] {
        let c = tools::cached_text(&dir.join(sub), "package.json", url, fetcher, refresh, |t| {
            parse_registry(t, classic).map(|_| ())
        })?;
        if let Some(t) = &c.text {
            releases.extend(parse_registry(t, classic)?);
        }
        // The older of the two answers.
        fetched_at = match (fetched_at, c.fetched_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        errors.extend(c.refresh_error);
    }
    releases.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(ToolCatalog {
        tool: Tool::Yarn,
        releases,
        fetched_at,
        refresh_error: (!errors.is_empty()).then(|| errors.join("; ")),
    })
}

/// The Node a Workbench check runs Yarn with: the active one, or (for Yarn
/// 2+ when the active one is older than 18) the newest installed that is
/// new enough.
pub fn node_for_check(layout: &Layout, v: &Version) -> Option<PathBuf> {
    let found = tools::discover(layout, Tool::Node).ok()?;
    let active = tools::active(layout, &found)
        .ok()
        .and_then(|a| a.install().cloned());
    let fits = |n: &Version| v.major == 1 || n.major >= BERRY_MIN_NODE;
    if let Some(a) = active.filter(|a| fits(&a.version)) {
        return Some(a.dir.join("node.exe"));
    }
    found
        .installs
        .iter()
        .filter(|i| fits(&i.version))
        .max_by_key(|i| i.version)
        .map(|i| i.dir.join("node.exe"))
}

/// `bin\yarn.js` exists and `node bin\yarn.js --version` says `v`.
pub(crate) fn check_build(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let js = dir.join(SPEC.exe);
    if !js.is_file() {
        return Err(check(name, r"bin\yarn.js not found in the package"));
    }
    let Some(node) = node_for_check(layout, v) else {
        let need = if v.major == 1 { "" } else { " 18.12 or newer" };
        return Err(check(
            name,
            format!("Yarn runs on Node{need}, which is not installed: wb node install lts --apply"),
        ));
    };
    let env: Vec<(String, String)> = run_env(layout, v.major)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let out = runner.run(&node, &[js.display().to_string(), "--version".into()], &env)?;
    let first = first_line(&out);
    if out.code != 0 || first != v.to_string() {
        return Err(check(
            name,
            format!("unexpected yarn --version: {first} {}", out.stderr.trim()),
        ));
    }
    Ok(first)
}

/// The environment a Yarn of `major` runs with (the launcher sets each one
/// only when the environment does not have it):
/// - 1.x: `YARN_CACHE_FOLDER = data\yarn\cache`, `YARN_GLOBAL_FOLDER =
///   data\yarn\global`, `YARN_PREFIX = data\yarn` (the global programs in
///   `data\yarn\bin`) and `YARN_DISABLE_SELF_UPDATE_CHECK`;
/// - 2+: `YARN_GLOBAL_FOLDER = data\yarn\berry` (its global cache is in
///   `berry\cache`). Never `YARN_CACHE_FOLDER`, which in Berry moves the
///   cache of the project and would break its zero-install.
pub fn run_env(layout: &Layout, major: u32) -> Vec<(&'static str, String)> {
    let s = |p: PathBuf| p.display().to_string();
    if major == 1 {
        vec![
            ("YARN_CACHE_FOLDER", s(layout.yarn_cache())),
            ("YARN_GLOBAL_FOLDER", s(layout.yarn_global())),
            ("YARN_PREFIX", s(layout.yarn_home())),
            ("YARN_DISABLE_SELF_UPDATE_CHECK", "true".into()),
        ]
    } else {
        vec![("YARN_GLOBAL_FOLDER", s(layout.yarn_berry()))]
    }
}

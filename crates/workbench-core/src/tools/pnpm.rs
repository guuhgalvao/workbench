//! pnpm managed apart from Node (decided on 2026-11-20, option a).
//!
//! - Catalog: the GitHub releases of `pnpm/pnpm` (API), only releases that
//!   are not pre-releases, tagged `v<x.y.z>`, with a `pnpm-win32-x64.zip`
//!   asset. The release publishes no checksum file: the SHA-256 is the
//!   `digest` GitHub records for the asset.
//! - Folders: `bin\pnpm\pnpm-<x.y.z>-win-x64` and the `bin\pnpm\current`
//!   junction, independent of the Node version.
//! - Environment (user, by "Integrate this PC"): `PNPM_HOME = data\pnpm`
//!   (global packages in `global\`, the store in `store\`, and the shims of
//!   the global packages in `bin\`, which is the user PATH entry
//!   `data\pnpm\bin`), and the cache and the
//!   state in `data\` through `pnpm_config_cache_dir` and
//!   `pnpm_config_state_dir` (pnpm 11+ reads `pnpm_config_*`, not
//!   `npm_config_*`; without them they would go to `%LOCALAPPDATA%`).

use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::install::download::{Expect, Fetcher};
use crate::install::github;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check, first_line,
};
use crate::util::semver::Version;

/// `bin\pnpm\pnpm-<x.y.z>-win-x64` (`pnpm.exe` at the root of the zip).
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "pnpm",
    label: "pnpm",
    exe: "pnpm.exe",
    prefix: "pnpm-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &PnpmHooks,
};

struct PnpmHooks;

impl Hooks for PnpmHooks {
    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn verifiable(&self, r: &ToolRelease) -> bool {
        r.sha256.is_some()
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, r: &ToolRelease) -> Result<(Expect, String)> {
        tools::digest_expect(r)
    }

    fn arrange(&self, _r: &ToolRelease, staging: &Path) -> Result<()> {
        tools::flatten_single_folder(staging, SPEC.exe)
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
}

/// The releases of `pnpm/pnpm` (newest first).
pub const RELEASES_URL: &str = "https://api.github.com/repos/pnpm/pnpm/releases?per_page=100";
/// The Windows x64 asset of a release.
pub const ASSET: &str = "pnpm-win32-x64.zip";

/// `PNPM_HOME`.
pub const PNPM_HOME: &str = "PNPM_HOME";
/// The pnpm cache folder (`cacheDir`).
pub const CACHE_VAR: &str = "pnpm_config_cache_dir";
/// The pnpm state folder (`stateDir`).
pub const STATE_VAR: &str = "pnpm_config_state_dir";

/// The user variables pnpm needs, with the Workbench values.
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    vec![
        (PNPM_HOME, layout.pnpm_home()),
        (CACHE_VAR, layout.pnpm_cache()),
        (STATE_VAR, layout.pnpm_state()),
    ]
}

fn env_pairs(layout: &Layout) -> Vec<(String, String)> {
    env_vars(layout)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.display().to_string()))
        .collect()
}

/// Parses the GitHub API answer into releases, newest first. Releases
/// without the Windows zip or its SHA-256 are left out.
pub fn parse_releases(text: &str) -> Result<Vec<ToolRelease>> {
    Ok(github::assets(text, RELEASES_URL, ASSET)?
        .into_iter()
        .map(|a| tools::release_of(Tool::Pnpm, ASSET, a))
        .collect())
}

/// Loads the pnpm catalog (cache: `data\downloads\catalog\pnpm\releases.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Pnpm.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Pnpm,
        releases: match &c.text {
            Some(t) => parse_releases(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `pnpm.exe` exists and `pnpm -v` says `v` (run with the Workbench
/// environment, so nothing goes to `%LOCALAPPDATA%`).
pub(crate) fn check_build(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("pnpm.exe");
    if !exe.is_file() {
        return Err(check(name, "pnpm.exe not found in the zip"));
    }
    let out = runner.run(&exe, &["-v".into()], &env_pairs(layout))?;
    let first = first_line(&out);
    if out.code != 0 || first != v.to_string() {
        return Err(check(
            name,
            format!("unexpected pnpm -v: {first} {}", out.stderr.trim()),
        ));
    }
    Ok(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_releases() {
        let text = r#"[
 {"tag_name":"v12.22.0","prerelease":false,"published_at":"2026-11-17T20:20:31Z","assets":[
   {"name":"pnpm-darwin-x64.tar.gz","browser_download_url":"https://github.com/x/a","size":1,"digest":"sha256:00"},
   {"name":"pnpm-win32-x64.zip","browser_download_url":"https://github.com/pnpm/pnpm/releases/download/v12.22.0/pnpm-win32-x64.zip","size":28100000,"digest":"sha256:0A9C1BC147202089B12D91F43349F6F9AE26DF191EE704DEE313BA3F9A0A8FFE"}]},
 {"tag_name":"pnpr@0.1.0-alpha.21","prerelease":true,"assets":[]},
 {"tag_name":"v11.28.13","prerelease":false,"published_at":"2026-11-17T20:12:21Z","assets":[
   {"name":"pnpm-win32-x64.zip","browser_download_url":"https://github.com/pnpm/pnpm/releases/download/v11.28.13/pnpm-win32-x64.zip","size":44100000,"digest":null}]},
 {"tag_name":"v12.21.0","prerelease":false,"published_at":"2026-11-13T21:02:22Z","assets":[
   {"name":"pnpm-win32-x64.zip","browser_download_url":"https://github.com/pnpm/pnpm/releases/download/v12.21.0/pnpm-win32-x64.zip","size":26400000,"digest":"sha256:4fb64bb37e46c788309e0fd4ea93beb512546fdc7348121194fb704fbb72c09c"}]}
]"#;
        let r = parse_releases(text).unwrap();
        crate::testing::assert_package_owner(&r);
        let v: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
        assert_eq!(v, ["12.22.0", "12.21.0"], "no digest, no release");
        assert_eq!(r[0].name, "pnpm-12.22.0-win-x64");
        assert_eq!(r[0].file, "12.22.0/pnpm-win32-x64.zip");
        assert_eq!(r[0].date, "2026-11-17");
        assert_eq!(
            r[0].sha256.as_deref(),
            Some("0a9c1bc147202089b12d91f43349f6f9ae26df191ee704dee313ba3f9a0a8ffe")
        );
    }
}

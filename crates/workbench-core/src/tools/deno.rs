//! Deno (phase 19, approved on 2026-12-08) as a runtime and a package manager
//! of the projects.
//!
//! - Catalog: the GitHub releases of `denoland/deno` (API), tagged
//!   `v<x.y.z>`, with `deno-x86_64-pc-windows-msvc.zip` (`deno.exe` at the
//!   root); the SHA-256 is the asset `digest`, as for uv.
//! - Folders: `bin\deno\deno-<x.y.z>-win-x64` and the `bin\deno\current`
//!   junction. Lines are `major.minor` (2.8, 2.9).
//! - Environment (user, by "Integrate this PC", only with a Deno of Workbench
//!   installed): `DENO_DIR = data\deno\cache`, `DENO_INSTALL_ROOT = data\deno`
//!   (its programs in `data\deno\bin`) and `DENO_NO_UPDATE_CHECK = 1`.
//! - The signature (Authenticode) of `deno.exe` is checked on install, as for
//!   cloudflared: it must be valid and the publisher's.
//! - `deno upgrade` is not blocked: the Diagnostic finds a `deno.exe` that no
//!   longer matches the manifest (`deno-modified`).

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

/// `bin\deno\deno-<x.y.z>-win-x64`.
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "deno",
    label: "Deno",
    exe: "deno.exe",
    prefix: "deno-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: true,
    hooks: &DenoHooks,
};

struct DenoHooks;

impl Hooks for DenoHooks {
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

    fn configure(&self, _: &ToolInstaller<'_>, staging: &Path, _: Option<&Path>) -> Result<()> {
        // `deno upgrade` replaces deno.exe: the seal lets the Diagnostic see it.
        tools::seal::write(staging, SPEC.exe)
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

/// The releases of `denoland/deno` (newest first).
pub const RELEASES_URL: &str = "https://api.github.com/repos/denoland/deno/releases?per_page=30";
/// The Windows x64 asset of a release.
pub const ASSET: &str = "deno-x86_64-pc-windows-msvc.zip";

/// The name of the publisher in the Authenticode signature of `deno.exe`.
pub const SIGNER: &str = "Deno Land";

pub const DIR_VAR: &str = "DENO_DIR";
pub const INSTALL_ROOT_VAR: &str = "DENO_INSTALL_ROOT";
pub const NO_UPDATE_CHECK_VAR: &str = "DENO_NO_UPDATE_CHECK";

/// The user variables Deno needs, with the Workbench values (one of them is
/// a word, not a folder).
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    vec![
        (DIR_VAR, layout.deno_cache()),
        (INSTALL_ROOT_VAR, layout.deno_home()),
        (NO_UPDATE_CHECK_VAR, PathBuf::from("1")),
    ]
}

/// [`env_vars`] as strings, for a command run by Workbench.
pub fn env_pairs(layout: &Layout) -> Vec<(String, String)> {
    env_vars(layout)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.display().to_string()))
        .collect()
}

/// Parses the GitHub API answer into releases, newest first.
pub fn parse_releases(text: &str) -> Result<Vec<ToolRelease>> {
    Ok(github::assets(text, RELEASES_URL, ASSET)?
        .into_iter()
        .map(|a| tools::release_of(Tool::Deno, ASSET, a))
        .collect())
}

/// Loads the Deno catalog (cache: `data\downloads\catalog\deno\releases.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Deno.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Deno,
        releases: match &c.text {
            Some(t) => parse_releases(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `deno.exe` exists and `deno --version` names `v` (`deno 2.9.8 (stable, …)`).
pub(crate) fn check_build(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("deno.exe");
    if !exe.is_file() {
        return Err(check(name, "deno.exe not found in the zip"));
    }
    match runner.signer(&exe)? {
        Some(s) if s.contains(SIGNER) => {}
        Some(s) => {
            return Err(check(
                name,
                format!("deno.exe is signed by {s}, not {SIGNER}"),
            ));
        }
        None => {
            return Err(check(name, "deno.exe has no valid Authenticode signature"));
        }
    }
    let out = runner.run(&exe, &["--version".into()], &env_pairs(layout))?;
    let first = first_line(&out);
    let said = first.split_whitespace().nth(1).unwrap_or("");
    if out.code != 0 || !first.starts_with("deno ") || said != v.to_string() {
        return Err(check(
            name,
            format!("unexpected deno --version: {first} {}", out.stderr.trim()),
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
 {"tag_name":"v2.9.8","prerelease":false,"published_at":"2026-12-03T10:00:00Z","assets":[
   {"name":"deno-x86_64-pc-windows-msvc.zip.sha256sum","browser_download_url":"https://github.com/denoland/deno/releases/download/v2.9.8/deno-x86_64-pc-windows-msvc.zip.sha256sum","size":100},
   {"name":"deno-x86_64-pc-windows-msvc.zip","browser_download_url":"https://github.com/denoland/deno/releases/download/v2.9.8/deno-x86_64-pc-windows-msvc.zip","size":42000000,"digest":"sha256:12c4aa5774d2924cbc8b9b7a6b351951f9dfc5d7f11995742ed558434114bd1d"}]},
 {"tag_name":"v2.9.7","prerelease":false,"assets":[]}
]"#;
        let r = parse_releases(text).unwrap();
        crate::testing::assert_package_owner(&r);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "deno-2.9.8-win-x64");
        assert_eq!(r[0].file, "2.9.8/deno-x86_64-pc-windows-msvc.zip");
    }
}

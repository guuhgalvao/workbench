//! Bun (phase 19, approved on 2026-12-08) as a package manager and runtime of
//! the projects.
//!
//! - Catalog: the GitHub releases of `oven-sh/bun` (API), tagged
//!   `bun-v<x.y.z>`, with `bun-windows-x64.zip` (or the `-baseline` build on a
//!   CPU without AVX2); the SHA-256 is the asset `digest`, as for uv.
//! - Folders: `bin\bun\bun-<x.y.z>-win-x64` (`bun.exe`, plus `bunx.exe`, a
//!   hard link made on install, as the official installer does) and the
//!   `bin\bun\current` junction. Lines are `major.minor` (1.3, 1.4).
//! - Environment (user, by "Integrate this PC", only with a Bun of Workbench
//!   installed): `BUN_INSTALL = data\bun` (global packages, their programs in
//!   `data\bun\bin`, and the cache in `install\cache`).
//! - The signature (Authenticode) of `bun.exe` is checked on install, as for
//!   cloudflared: it must be valid and the publisher's.
//! - `bun upgrade` is not blocked (a launcher in front of a native program
//!   costs more than it gives): the Diagnostic finds a `bun.exe` that no longer
//!   matches the manifest (`bun-modified`).

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::install::github;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check, first_line,
};
use crate::util::semver::Version;

/// `bin\bun\bun-<x.y.z>-win-x64`.
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "bun",
    label: "Bun",
    exe: "bun.exe",
    prefix: "bun-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: true,
    hooks: &BunHooks,
};

struct BunHooks;

impl Hooks for BunHooks {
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
        // `bunx` is `bun` run under another name: a hard link, or a copy.
        let bunx = staging.join("bunx.exe");
        if !bunx.exists() {
            let bun = staging.join(SPEC.exe);
            if std::fs::hard_link(&bun, &bunx).is_err() {
                std::fs::copy(&bun, &bunx).map_err(|e| Error::io(&bunx, e))?;
            }
        }
        // `bun upgrade` replaces bun.exe: the seal lets the Diagnostic see it.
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

/// The releases of `oven-sh/bun` (newest first).
pub const RELEASES_URL: &str = "https://api.github.com/repos/oven-sh/bun/releases?per_page=30";
/// The Windows x64 asset of a release.
pub const ASSET: &str = "bun-windows-x64.zip";
/// For a CPU without AVX2.
pub const ASSET_BASELINE: &str = "bun-windows-x64-baseline.zip";

pub const INSTALL_VAR: &str = "BUN_INSTALL";

/// The names of the publisher in the Authenticode signature of `bun.exe`
/// (the company of Bun is Codeblog Corp, its maker Oven).
pub const SIGNERS: [&str; 2] = ["Codeblog", "Oven"];

/// The asset of this PC: the normal build needs AVX2.
pub fn asset() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    let avx2 = std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    let avx2 = true;
    if avx2 { ASSET } else { ASSET_BASELINE }
}

/// The user variable Bun needs, with the Workbench value.
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    vec![(INSTALL_VAR, layout.bun_home())]
}

/// [`env_vars`] as strings, for a command run by Workbench.
pub fn env_pairs(layout: &Layout) -> Vec<(String, String)> {
    env_vars(layout)
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.display().to_string()))
        .collect()
}

/// The version of a tag (`bun-v1.4.5`).
fn parse_tag(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix("bun-")?)
}

/// Parses the GitHub API answer into releases, newest first, for `asset`.
pub fn parse_releases_for(text: &str, asset: &'static str) -> Result<Vec<ToolRelease>> {
    Ok(
        github::assets_with(text, RELEASES_URL, &parse_tag, &|_| asset.to_string())?
            .into_iter()
            .map(|a| tools::release_of(Tool::Bun, asset, a))
            .collect(),
    )
}

/// Loads the Bun catalog (cache: `data\downloads\catalog\bun\releases.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let asset = asset();
    let c = tools::cached_text(
        &Tool::Bun.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases_for(t, asset).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Bun,
        releases: match &c.text {
            Some(t) => parse_releases_for(t, asset)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `bun.exe` exists and `bun --version` prints `v` (`1.4.5`).
pub(crate) fn check_build(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("bun.exe");
    if !exe.is_file() {
        return Err(check(name, "bun.exe not found in the zip"));
    }
    match runner.signer(&exe)? {
        Some(s) if SIGNERS.iter().any(|n| s.contains(n)) => {}
        Some(s) => {
            return Err(check(
                name,
                format!("bun.exe is signed by {s}, not by the publisher of Bun"),
            ));
        }
        None => {
            return Err(check(name, "bun.exe has no valid Authenticode signature"));
        }
    }
    let out = runner.run(&exe, &["--version".into()], &env_pairs(layout))?;
    let first = first_line(&out);
    if out.code != 0 || first != v.to_string() {
        return Err(check(
            name,
            format!("unexpected bun --version: {first} {}", out.stderr.trim()),
        ));
    }
    Ok(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"[
 {"tag_name":"bun-v1.4.5","prerelease":false,"published_at":"2026-12-02T10:00:00Z","assets":[
   {"name":"bun-windows-x64.zip","browser_download_url":"https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/bun-windows-x64.zip","size":38000000,"digest":"sha256:12c4aa5774d2924cbc8b9b7a6b351951f9dfc5d7f11995742ed558434114bd1d"},
   {"name":"bun-windows-x64-baseline.zip","browser_download_url":"https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/bun-windows-x64-baseline.zip","size":38100000,"digest":"sha256:f64c14a4fc791e50d0b11186b0b9e8d743c35ceeed3943f5dacd43c7c20f928f"}]},
 {"tag_name":"bun-v1.3.9","prerelease":false,"published_at":"2026-11-20T10:00:00Z","assets":[]},
 {"tag_name":"canary","prerelease":true,"assets":[]}
]"#;

    #[test]
    fn parses_the_releases_of_the_normal_and_the_baseline_build() {
        let r = parse_releases_for(TEXT, ASSET).unwrap();
        crate::testing::assert_package_owner(&r);
        assert_eq!(
            r.len(),
            1,
            "a release without the asset or a tag that is not a version is left out"
        );
        assert_eq!(r[0].name, "bun-1.4.5-win-x64");
        assert_eq!(r[0].file, "1.4.5/bun-windows-x64.zip");
        assert!(r[0].sha256.as_deref().unwrap().starts_with("12c4aa57"));
        let b = parse_releases_for(TEXT, ASSET_BASELINE).unwrap();
        crate::testing::assert_package_owner(&b);
        assert_eq!(b[0].name, "bun-1.4.5-win-x64", "same folder, other zip");
        assert!(b[0].sha256.as_deref().unwrap().starts_with("f64c14a4"));
        assert!(b[0].url.ends_with("bun-windows-x64-baseline.zip"));
    }

    #[test]
    fn the_version_comes_from_the_tag() {
        assert_eq!(parse_tag("bun-v1.4.5").unwrap().to_string(), "1.4.5");
        assert!(parse_tag("v1.4.5").is_none());
        assert!(parse_tag("canary").is_none());
    }
}

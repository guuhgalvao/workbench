//! `uv` (phase 14, approved on 2026-12-02) as a tool for the projects, not
//! as the manager of the Python versions.
//!
//! - Catalog: the GitHub releases of `astral-sh/uv` (API), tagged `<x.y.z>`,
//!   with the `uv-x86_64-pc-windows-msvc.zip` asset; the SHA-256 is its
//!   `digest`, as for pnpm.
//! - Folders: `bin\uv\uv-<x.y.z>-win-x64` and the `bin\uv\current` junction.
//! - Environment (user, by "Integrate this PC"), so uv uses only the Python
//!   of Workbench and keeps everything in `data\`: `UV_PYTHON_DOWNLOADS =
//!   never`, `UV_PYTHON_PREFERENCE = only-system` (the PATH and the PEP 514
//!   keys of Workbench), `UV_CACHE_DIR = data\uv\cache`,
//!   `UV_PYTHON_INSTALL_DIR = data\uv\python` (unused while downloads are
//!   off), `UV_TOOL_DIR = data\uv\tools` and `UV_TOOL_BIN_DIR = data\uv\bin`
//!   (an entry of the user PATH).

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

/// `bin\uv\uv-<x.y.z>-win-x64` (`uv.exe`, `uvx.exe`, `uvw.exe`).
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "uv",
    label: "uv",
    exe: "uv.exe",
    prefix: "uv-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &UvHooks,
};

struct UvHooks;

impl Hooks for UvHooks {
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

/// The releases of `astral-sh/uv` (newest first).
pub const RELEASES_URL: &str = "https://api.github.com/repos/astral-sh/uv/releases?per_page=30";
/// The Windows x64 asset of a release.
pub const ASSET: &str = "uv-x86_64-pc-windows-msvc.zip";

pub const CACHE_VAR: &str = "UV_CACHE_DIR";
pub const DOWNLOADS_VAR: &str = "UV_PYTHON_DOWNLOADS";
pub const PREFERENCE_VAR: &str = "UV_PYTHON_PREFERENCE";
pub const PYTHON_DIR_VAR: &str = "UV_PYTHON_INSTALL_DIR";
pub const TOOL_DIR_VAR: &str = "UV_TOOL_DIR";
pub const TOOL_BIN_VAR: &str = "UV_TOOL_BIN_DIR";

/// The user variables uv needs, with the Workbench values (two of them are
/// words, not folders).
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    vec![
        (DOWNLOADS_VAR, PathBuf::from("never")),
        (PREFERENCE_VAR, PathBuf::from("only-system")),
        (CACHE_VAR, layout.uv_cache()),
        (PYTHON_DIR_VAR, layout.uv_python_dir()),
        (TOOL_DIR_VAR, layout.uv_tool_dir()),
        (TOOL_BIN_VAR, layout.uv_tool_bin()),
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
        .map(|a| tools::release_of(Tool::Uv, ASSET, a))
        .collect())
}

/// Loads the uv catalog (cache: `data\downloads\catalog\uv\releases.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Uv.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Uv,
        releases: match &c.text {
            Some(t) => parse_releases(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `uv.exe` exists and `uv --version` names `v` (`uv 0.13.12 (…)`).
pub(crate) fn check_build(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("uv.exe");
    if !exe.is_file() {
        return Err(check(name, "uv.exe not found in the zip"));
    }
    let out = runner.run(&exe, &["--version".into()], &env_pairs(layout))?;
    let first = first_line(&out);
    let said = first.split_whitespace().nth(1).unwrap_or("");
    if out.code != 0 || !first.starts_with("uv ") || said != v.to_string() {
        return Err(check(
            name,
            format!("unexpected uv --version: {first} {}", out.stderr.trim()),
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
 {"tag_name":"0.13.12","prerelease":false,"published_at":"2026-12-01T22:25:48Z","assets":[
   {"name":"uv-x86_64-pc-windows-msvc.zip.sha256","browser_download_url":"https://github.com/astral-sh/uv/releases/download/0.13.12/uv-x86_64-pc-windows-msvc.zip.sha256","size":90,"digest":"sha256:f64c14a4fc791e50d0b11186b0b9e8d743c35ceeed3943f5dacd43c7c20f928f"},
   {"name":"uv-x86_64-pc-windows-msvc.zip","browser_download_url":"https://github.com/astral-sh/uv/releases/download/0.13.12/uv-x86_64-pc-windows-msvc.zip","size":15700000,"digest":"sha256:12c4aa5774d2924cbc8b9b7a6b351951f9dfc5d7f11995742ed558434114bd1d"}]},
 {"tag_name":"0.13.11","prerelease":false,"published_at":"2026-11-28T10:00:00Z","assets":[]}
]"#;
        let r = parse_releases(text).unwrap();
        crate::testing::assert_package_owner(&r);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "uv-0.13.12-win-x64");
        assert_eq!(r[0].file, "0.13.12/uv-x86_64-pc-windows-msvc.zip");
    }
}

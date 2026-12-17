//! Git for Windows (phase 18), managed like the other tools.
//!
//! - **Package:** the PortableGit of the Git for Windows releases
//!   (`git-for-windows/git`, asset `PortableGit-<v>-64-bit.7z.exe`): Git, Bash,
//!   `git-lfs`, the Git Credential Manager and OpenSSH, in one 7-Zip
//!   self-extracting program.
//! - **Catalog:** the GitHub releases (API), tagged `v2.56.1.windows.2`. The
//!   version is `2.56.1.2` (the first release of a Git version, `windows.1`,
//!   is just `2.56.1`, as the asset says). Only the newest stable release is
//!   offered: there is one version at a time.
//! - **Checks:** the SHA-256 of the asset (its GitHub `digest`) before
//!   anything runs, and the Authenticode signature of the Git for Windows
//!   maintainer **before** the self-extractor is run.
//! - **Folders:** `bin\git\git-<v>-win-x64` (`cmd\git.exe` inside) and the
//!   `bin\git\current` junction; `bin\git\current\cmd` is in the user PATH.
//! - **One version:** `install` refuses a second one; `update` installs the
//!   newer, switches `current` and sends the old one to the Recycle Bin.
//! - **Configuration:** `etc\git\gitconfig` is Workbench's and lives outside the
//!   version folder. Every version's `etc\gitconfig` gets an `[include]` of it,
//!   so it survives updates ([`system`] plans and writes the file).

use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::install::github;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{self, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check};
use crate::util::semver::Version;

pub mod system;

/// The releases of `git-for-windows/git` (newest first).
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/git-for-windows/git/releases?per_page=30";
/// The elevated script that takes the Git of the system out of the system PATH.
pub const SYSTEM_SCRIPT: &str = "wb admin run git-system --apply";
/// Who signs the Git for Windows programs (the simple name of the certificate).
pub const SIGNER: &str = "Johannes Schindelin";

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "git",
    label: "Git",
    exe: r"cmd\git.exe",
    prefix: "git-",
    suffix: "-win-x64",
    four_numbers: true,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &GitHooks,
};

/// The version of a release tag: `v2.56.1.windows.2` is `2.56.1.2`, and
/// `v2.56.1.windows.1` is `2.56.1`. Release candidates (`-rc0`) and any other
/// shape are not versions.
pub fn parse_tag(tag: &str) -> Option<Version> {
    let t = tag.trim().strip_prefix(['v', 'V'])?;
    let (base, n) = t.split_once(".windows.")?;
    let n: u32 = n.parse().ok()?;
    let mut v = Version::parse(base)?;
    if n > 1 {
        v.update = n;
    }
    Some(v)
}

/// The tag of a version (the inverse of [`parse_tag`]).
pub fn tag_of(v: &Version) -> String {
    format!(
        "v{}.{}.{}.windows.{}",
        v.major,
        v.minor,
        v.patch,
        v.update.max(1)
    )
}

/// The asset of a version: `PortableGit-2.56.1.2-64-bit.7z.exe`.
pub fn asset_name(v: &Version) -> String {
    format!("PortableGit-{v}-64-bit.7z.exe")
}

/// What `git --version` prints for a version: `git version 2.56.1.windows.2`.
pub fn version_text(v: &Version) -> String {
    format!(
        "git version {}.{}.{}.windows.{}",
        v.major,
        v.minor,
        v.patch,
        v.update.max(1)
    )
}

/// Parses the GitHub API answer into releases, newest first.
pub fn parse_releases(text: &str) -> Result<Vec<ToolRelease>> {
    Ok(
        github::assets_with(text, RELEASES_URL, &parse_tag, &asset_name)?
            .into_iter()
            .map(|a| {
                let asset = asset_name(&a.version);
                tools::release_of(Tool::Git, &asset, a)
            })
            .collect(),
    )
}

/// Loads the catalog (cache `data\downloads\catalog\git\releases.json`): the
/// newest release only.
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Git.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    let mut releases = match &c.text {
        Some(t) => parse_releases(t)?,
        None => Vec::new(),
    };
    releases.truncate(1);
    Ok(ToolCatalog {
        tool: Tool::Git,
        releases,
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// The version in the catalog read last time (no network) when it is newer
/// than `installed`.
pub fn newer_in_cache(layout: &Layout, installed: &Version) -> Option<Version> {
    let path = Tool::Git.catalog_dir(layout).join("releases.json");
    let text = fs::read_to_string(path).ok()?;
    parse_releases(&text)
        .ok()?
        .into_iter()
        .map(|r| r.version)
        .max()
        .filter(|v| v > installed)
}

/// The `[include]` that points the Git of a version at `etc\git\gitconfig`.
pub fn include_text(layout: &Layout) -> String {
    format!(
        "[include]\n\tpath = {}\n",
        layout.git_config().to_string_lossy().replace('\\', "/")
    )
}

/// The Git of a version includes the Workbench configuration.
pub fn has_include(layout: &Layout, version_dir: &Path) -> bool {
    let want = layout
        .git_config()
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    fs::read_to_string(version_dir.join(r"etc\gitconfig"))
        .map(|t| {
            t.replace('\\', "/")
                .to_ascii_lowercase()
                .contains(&format!("path = {want}"))
        })
        .unwrap_or(false)
}

/// Adds the `[include]` to the `etc\gitconfig` of a version folder (when
/// it is not there).
fn write_include(layout: &Layout, version_dir: &Path) -> Result<()> {
    if has_include(layout, version_dir) {
        return Ok(());
    }
    let path = version_dir.join(r"etc\gitconfig");
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&include_text(layout));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    fs::write(&path, text).map_err(|e| Error::io(&path, e))
}

/// What [`apply_repair`] will do (also what `install` does for the
/// configuration of Workbench).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairPlan {
    /// The Git folder that has no `[include]` of `etc\git\gitconfig` yet.
    pub include_in: Option<std::path::PathBuf>,
    /// The `etc\git\gitconfig` to seed (a no-op when the file exists).
    pub system: system::SystemConfigPlan,
}

impl RepairPlan {
    pub fn is_noop(&self) -> bool {
        self.include_in.is_none() && self.system.is_noop()
    }
}

/// Plans the settings of Workbench for the Git installed: the `[include]`
/// in its `etc\gitconfig` and the seeded `etc\git\gitconfig`. `source` is the
/// Git of the system whose installer choices are migrated (see
/// [`system::system_git_config`]). Reads only.
pub fn plan_repair(layout: &Layout, source: Option<&Path>) -> Result<RepairPlan> {
    let found = tools::discover(layout, Tool::Git)?;
    let include_in = found
        .installs
        .first()
        .filter(|i| !has_include(layout, &i.dir))
        .map(|i| i.dir.clone());
    Ok(RepairPlan {
        include_in,
        system: system::plan(layout, source)?,
    })
}

/// Writes what [`plan_repair`] planned.
pub fn apply_repair(layout: &Layout, plan: &RepairPlan) -> Result<()> {
    system::apply(layout, &plan.system)?;
    if let Some(dir) = &plan.include_in {
        write_include(layout, dir)?;
    }
    Ok(())
}

/// The environment of a check: no configuration of the user or the system
/// is read.
fn clean_env() -> Vec<(String, String)> {
    vec![
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ("GIT_CONFIG_GLOBAL".into(), "NUL".into()),
    ]
}

/// `cmd\git.exe` prints the version and `git lfs` answers. Returns the
/// version line.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join(SPEC.exe);
    if !exe.is_file() {
        return Err(check(name, r"cmd\git.exe not found"));
    }
    let out = runner.run(&exe, &["--version".into()], &clean_env())?;
    let line = tools::first_line(&out);
    if out.code != 0 || !line.eq_ignore_ascii_case(&version_text(v)) {
        return Err(check(
            name,
            format!("git --version says \"{line}\", not \"{}\"", version_text(v)),
        ));
    }
    let lfs = runner.run(&exe, &["lfs".into(), "version".into()], &clean_env())?;
    if lfs.code != 0 || !lfs.stdout.contains("git-lfs/") {
        return Err(check(name, "git lfs version does not answer"));
    }
    Ok(line)
}

struct GitHooks;

impl Hooks for GitHooks {
    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, r: &ToolRelease) -> Result<(Expect, String)> {
        tools::digest_expect(r)
    }

    fn single_version(&self) -> bool {
        true
    }

    /// The one version installed is the active one: `current` points at it.
    fn after_change(&self, layout: &Layout) -> Result<()> {
        let found = tools::discover(layout, Tool::Git)?;
        if let [only] = &found.installs[..] {
            crate::install::current::switch(&Tool::Git.current_link(layout), &only.dir)?;
        }
        Ok(())
    }

    /// Runs the self-extracting 7-Zip into the staging folder, but only after
    /// the program carries the Git for Windows signature.
    fn extract(&self, ins: &ToolInstaller<'_>, downloaded: &Path, staging: &Path) -> Result<bool> {
        let name = downloaded
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match ins.runner.signer(downloaded)? {
            Some(s) if s.contains(SIGNER) => {}
            Some(s) => {
                return Err(check(
                    &name,
                    format!("the installer is signed by {s}, not {SIGNER}"),
                ));
            }
            None => {
                return Err(check(
                    &name,
                    "the installer has no valid Authenticode signature",
                ));
            }
        }
        fs::create_dir_all(staging).map_err(|e| Error::io(staging, e))?;
        let out = ins.runner.run(
            downloaded,
            &[format!("-o{}", staging.display()), "-y".into()],
            &[],
        )?;
        if out.code != 0 {
            return Err(check(
                &name,
                format!("the extraction failed (exit code {})", out.code),
            ));
        }
        Ok(true)
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    /// The `[include]` of the Workbench configuration, in every version.
    fn configure(
        &self,
        ins: &ToolInstaller<'_>,
        staging: &Path,
        _carry: Option<&Path>,
    ) -> Result<()> {
        write_include(ins.layout, staging)
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|v| (v, None))
    }
}

#[cfg(test)]
mod tests;

//! Install, update and remove a managed CLI. One version only, as the Git:
//! an update installs the new one next to the old, switches `current` and
//! sends the old one to the Recycle Bin.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::catalog::{Catalog, Check, Release};
use super::manifest::{Cli, Managed, Run};
use crate::appsettings::features::{self, Area};
use crate::error::{Error, Result};
use crate::install::download::{self, Expect, Stage, Trash};
use crate::install::{archive, current, staging};
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::platform::junction::{self, LinkState};
use crate::tools::{ToolInstaller, packages, seal};
use crate::util::semver::Version;

/// An installed version.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub version: Version,
    /// `gh-2.81.0-win-x64`.
    pub name: String,
    pub dir: PathBuf,
    /// `current` points at it.
    pub active: bool,
}

/// `bin\<id>`.
pub fn bin_dir(layout: &Layout, id: &str) -> PathBuf {
    layout.root.join("bin").join(id)
}

/// `bin\<id>\current`.
pub fn current_link(layout: &Layout, id: &str) -> PathBuf {
    bin_dir(layout, id).join("current")
}

/// The entry of the user PATH of a managed CLI: `bin\<id>\current[\<inner>]`.
pub fn path_entry(layout: &Layout, cli: &Cli) -> Option<PathBuf> {
    let m = cli.managed.as_ref()?;
    let link = current_link(layout, &cli.id);
    Some(match &m.inner {
        Some(inner) => link.join(inner),
        None => link,
    })
}

/// `<id>-<version>-win-x64`.
pub fn folder_name(id: &str, v: &Version) -> String {
    format!("{id}-{v}-win-x64")
}

/// `data\downloads\<id>\<version>\<file>`.
pub fn download_path(layout: &Layout, id: &str, r: &Release) -> PathBuf {
    layout
        .downloads_dir()
        .join(id)
        .join(r.version.to_string())
        .join(&r.file)
}

/// The versions in `bin\<id>` (normally one).
pub fn installed(layout: &Layout, cli: &Cli) -> Vec<Installed> {
    let dir = bin_dir(layout, &cli.id);
    let target = match junction::read(&current_link(layout, &cli.id)) {
        Ok(LinkState::Junction(t)) => Some(t),
        _ => None,
    };
    let prefix = format!("{}-", cli.id);
    let mut out: Vec<Installed> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let v = name.strip_prefix(&prefix)?.strip_suffix("-win-x64")?;
            let version = Version::parse(v)?;
            let path = e.path();
            Some(Installed {
                active: target.as_deref().is_some_and(|t| same_path(t, &path)),
                version,
                name,
                dir: path,
            })
        })
        .collect();
    out.sort_by_key(|i| std::cmp::Reverse(i.version));
    out
}

fn same_path(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        p.to_string_lossy()
            .trim_start_matches(r"\\?\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    n(a) == n(b)
}

/// The version `current` points at.
pub fn current(layout: &Layout, cli: &Cli) -> Option<Installed> {
    installed(layout, cli).into_iter().find(|i| i.active)
}

/// The version an update or a removal starts from: the one `current` points
/// at, or, without the junction, the newest folder; and the other folders,
/// left by an update that found the old version in use, which go along.
fn in_use_and_left(layout: &Layout, cli: &Cli) -> Option<(Installed, Vec<Installed>)> {
    let all = installed(layout, cli);
    let now = all
        .iter()
        .find(|i| i.active)
        .or_else(|| all.first())
        .cloned()?;
    let left = all.into_iter().filter(|i| i.name != now.name).collect();
    Some((now, left))
}

/// Sends `left` to the Recycle Bin; one that stays (in use) is a note.
fn sweep(trash: &dyn Trash, id: &str, left: &[Installed], notes: &mut Vec<String>) {
    for old in left {
        let gone = trash.trash(&old.dir).and_then(|()| {
            if old.dir.exists() {
                Err(Error::Trash {
                    path: old.dir.clone(),
                    message: "the folder is still there (in use?)".into(),
                })
            } else {
                Ok(())
            }
        });
        if let Err(e) = gone {
            notes.push(format!("{} stayed in bin\\{id}: {e}", old.name));
        }
    }
}

/// A planned install (or update: `replaces` is the version that leaves).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    pub id: String,
    pub release: Release,
    /// `gh-2.81.0-win-x64`.
    pub name: String,
    pub dest: PathBuf,
    pub download: PathBuf,
    /// The package is already downloaded (checked again at install).
    pub downloaded: bool,
    pub replaces: Option<Installed>,
    /// Other version folders (left by an update that found one in use):
    /// they go to the Recycle Bin too.
    pub leftovers: Vec<Installed>,
}

fn managed(cli: &Cli) -> Result<&Managed> {
    cli.managed.as_ref().ok_or_else(|| Error::BadData {
        what: cli.id.clone(),
        message: "Workbench does not install this CLI: it is only detected".into(),
    })
}

fn plan_release(
    layout: &Layout,
    cli: &Cli,
    release: &Release,
    replaces: Option<Installed>,
    leftovers: Vec<Installed>,
) -> InstallPlan {
    let name = folder_name(&cli.id, &release.version);
    let download = download_path(layout, &cli.id, release);
    InstallPlan {
        id: cli.id.clone(),
        dest: bin_dir(layout, &cli.id).join(&name),
        downloaded: download.is_file(),
        download,
        name,
        release: release.clone(),
        replaces,
        leftovers,
    }
}

/// Plans the install of `query` (the newest without it). One version only:
/// with one installed, it is refused (the update changes it).
pub fn plan_install(
    layout: &Layout,
    cli: &Cli,
    catalog: &Catalog,
    query: Option<&str>,
) -> Result<InstallPlan> {
    managed(cli)?;
    if let Some(i) = installed(layout, cli).into_iter().next() {
        return Err(Error::AlreadyInstalled { name: i.name });
    }
    let release = match query {
        Some(q) => catalog.find(q)?,
        None => catalog.newest().ok_or_else(|| Error::NotInCatalog {
            query: cli.id.clone(),
        })?,
    };
    Ok(plan_release(layout, cli, release, None, Vec::new()))
}

/// Plans the update to the newest version (or `query`); `None` when the one
/// installed is already it.
pub fn plan_update(
    layout: &Layout,
    cli: &Cli,
    catalog: &Catalog,
    query: Option<&str>,
) -> Result<Option<InstallPlan>> {
    managed(cli)?;
    let Some((now, left)) = in_use_and_left(layout, cli) else {
        return Err(Error::TargetMissing {
            path: bin_dir(layout, &cli.id),
        });
    };
    let release = match query {
        Some(q) => catalog.find(q)?,
        None => catalog.newest().ok_or_else(|| Error::NotInCatalog {
            query: cli.id.clone(),
        })?,
    };
    if release.version == now.version || (query.is_none() && release.version < now.version) {
        return Ok(None);
    }
    Ok(Some(plan_release(layout, cli, release, Some(now), left)))
}

/// The result of an install or update.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    pub name: String,
    pub version: String,
    /// What did not stop it: the old version left in place (in use).
    pub notes: Vec<String>,
}

fn check_err(name: &str, message: impl Into<String>) -> Error {
    Error::BuildCheck {
        name: name.to_string(),
        message: message.into(),
    }
}

/// The SHA-256 to check the download against.
fn expect_of(ins: &ToolInstaller<'_>, r: &Release) -> Result<Expect> {
    Ok(match &r.check {
        Check::Sha256 { sha256 } => Expect::Sha256 {
            sha256: sha256.to_lowercase(),
            source: "github".into(),
        },
        Check::Sha256Url { url } => {
            let text = ins.tools.fetcher.text(url)?;
            let sha256 = text.split_whitespace().next().unwrap_or("").to_lowercase();
            if !download::is_sha256(&sha256) {
                return Err(Error::NoChecksum {
                    name: r.file.clone(),
                });
            }
            Expect::Sha256 {
                sha256,
                source: url.clone(),
            }
        }
    })
}

/// The time the version check of a new version may take.
pub const CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// The version printed by `run` (the first group of its pattern), with the
/// variables of the manifest and a time limit.
pub fn version_of(
    runner: &dyn Runner,
    exe: &Path,
    run: &Run,
    env: &[(String, String)],
) -> Result<Option<String>> {
    let out = runner.run_timeout(exe, &run.args, env, CHECK_TIMEOUT)?;
    let re = regex::Regex::new(&run.pattern).map_err(|e| Error::BadData {
        what: "pattern".into(),
        message: e.to_string(),
    })?;
    let text = format!("{}\n{}", out.stdout, out.stderr);
    Ok(re
        .captures(&text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string()))
}

/// `tmp\clis\<id>`: the `{tmp}` of `checkEnv`.
pub fn check_dir(layout: &Layout, id: &str) -> PathBuf {
    layout.tmp_dir().join("clis").join(id)
}

/// The variables of the version check: `env`, then `checkEnv` with `{tmp}`
/// filled in (the folder is made first).
pub(super) fn check_env(layout: &Layout, cli: &Cli, m: &Managed) -> Result<Vec<(String, String)>> {
    let mut out = m.env.clone();
    if m.check_env.iter().any(|(_, v)| v.contains("{tmp}")) {
        let dir = check_dir(layout, &cli.id);
        fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        let tmp = dir.to_string_lossy();
        out.extend(
            m.check_env
                .iter()
                .map(|(k, v)| (k.clone(), v.replace("{tmp}", &tmp))),
        );
    } else {
        out.extend(m.check_env.iter().cloned());
    }
    Ok(out)
}

/// The folder of the executable inside a version folder.
fn exe_dir(dir: &Path, m: &Managed) -> PathBuf {
    match &m.inner {
        Some(inner) => dir.join(inner),
        None => dir.to_path_buf(),
    }
}

/// Unpacks, checks (signature, version) and seals a version in `dir`.
fn build(
    ins: &ToolInstaller<'_>,
    cli: &Cli,
    m: &Managed,
    plan: &InstallPlan,
    dir: &Path,
) -> Result<()> {
    let file = &plan.download;
    let tools = &ins.tools;
    let is_zip = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let at = exe_dir(dir, m);
    if is_zip {
        archive::extract_all(file, dir, tools, m.strip_top)?;
    } else {
        fs::create_dir_all(&at).map_err(|e| Error::io(&at, e))?;
        let to = at.join(&m.exe);
        fs::copy(file, &to).map_err(|e| Error::io(&to, e))?;
    }
    let exe = at.join(&m.exe);
    if !exe.is_file() {
        return Err(check_err(
            &plan.name,
            format!("{} not found in the package", m.exe),
        ));
    }
    tools.progress.report(Stage::Checking);
    if !m.signer.is_empty() {
        match ins.runner.signer(&exe)? {
            Some(s) if m.signer.iter().any(|n| s.contains(n.as_str())) => {}
            Some(s) => {
                return Err(check_err(
                    &plan.name,
                    format!(
                        "{} is signed by {s}, not by the publisher of {}",
                        m.exe, cli.label
                    ),
                ));
            }
            None => {
                return Err(check_err(
                    &plan.name,
                    format!("{} has no valid Authenticode signature", m.exe),
                ));
            }
        }
    }
    let printed = version_of(ins.runner, &exe, &m.check, &check_env(ins.layout, cli, m)?)?;
    let want = plan.release.version.to_string();
    if printed.as_deref() != Some(want.as_str()) {
        return Err(check_err(
            &plan.name,
            format!(
                "{} says version {}, not {want}",
                m.exe,
                printed.as_deref().unwrap_or("?")
            ),
        ));
    }
    tools.progress.report(Stage::Configuring);
    for alias in &m.aliases {
        let link = at.join(alias);
        fs::hard_link(&exe, &link).map_err(|e| Error::io(&link, e))?;
    }
    if m.seal {
        seal::write(&at, &m.exe)?;
    }
    Ok(())
}

/// Installs (or updates to) the version of `plan`: download, check, unpack
/// in `tmp\staging`, rename into `bin\<id>`, switch `current`; an update then
/// sends the old version to the Recycle Bin (if it is in use, it stays, with a
/// note). The package is deleted once the version is checked.
pub fn install(ins: &ToolInstaller<'_>, cli: &Cli, plan: &InstallPlan) -> Result<InstallOutcome> {
    let m = managed(cli)?;
    let layout = ins.layout;
    let tools = &ins.tools;
    if let Some(old) = &plan.replaces
        && in_use_and_left(layout, cli).map(|(c, _)| c.name) != Some(old.name.clone())
    {
        return Err(Error::FileChanged {
            path: old.dir.clone(),
        });
    }
    let slot = staging::reserve(layout, &plan.name, &plan.dest)?;
    tools.progress.report(Stage::Resolving);
    let expect = expect_of(ins, &plan.release)?;
    download::fetch_verified(layout, tools, &plan.release.url, &plan.download, &expect)?;
    slot.build(tools, |dir| {
        build(ins, cli, m, plan, dir)?;
        tools.progress.report(Stage::Moving);
        slot.commit()
    })?;
    current::switch(&current_link(layout, &cli.id), &plan.dest)?;
    let mut notes = Vec::new();
    let old = plan.replaces.iter().chain(&plan.leftovers).cloned();
    sweep(tools.trash, &cli.id, &old.collect::<Vec<_>>(), &mut notes);
    packages::delete_file(layout, &plan.download);
    let _ = features::enable_on_install(layout, Area::Clis);
    tools.progress.report(Stage::Done);
    Ok(InstallOutcome {
        name: plan.name.clone(),
        version: plan.release.version.to_string(),
        notes,
    })
}

/// A planned removal: the version, the `current` junction and, optionally,
/// the package that is still in `data\downloads`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovePlan {
    pub id: String,
    pub installed: Installed,
    /// Other version folders, left by an update: they go too.
    pub leftovers: Vec<Installed>,
    pub link: PathBuf,
    pub packages: Vec<PathBuf>,
}

pub fn plan_remove(layout: &Layout, cli: &Cli) -> Result<RemovePlan> {
    managed(cli)?;
    let (i, leftovers) = in_use_and_left(layout, cli).ok_or_else(|| Error::TargetMissing {
        path: bin_dir(layout, &cli.id),
    })?;
    let packages = packages::list(layout, &cli.id)
        .into_iter()
        .filter(|p| {
            std::iter::once(&i)
                .chain(&leftovers)
                .any(|v| p.name.eq_ignore_ascii_case(&v.name))
        })
        .map(|p| p.path)
        .collect();
    Ok(RemovePlan {
        id: cli.id.clone(),
        link: current_link(layout, &cli.id),
        installed: i,
        leftovers,
        packages,
    })
}

/// The version goes to the Recycle Bin, then `current` (the junction only)
/// and the folders an update left. If the folder of the version stays (an
/// executable in use), nothing else changes. Returns the notes: a left
/// folder still in use.
pub fn apply_remove(
    layout: &Layout,
    cli: &Cli,
    plan: &RemovePlan,
    trash: &dyn Trash,
    delete_package: bool,
) -> Result<Vec<String>> {
    let i = &plan.installed;
    if !i.dir.is_dir() {
        return Err(Error::TargetMissing {
            path: i.dir.clone(),
        });
    }
    trash.trash(&i.dir)?;
    if i.dir.exists() {
        return Err(Error::Trash {
            path: i.dir.clone(),
            message: "the folder is still there (in use?)".into(),
        });
    }
    if junction::is_reparse_point(&plan.link) {
        fs::remove_dir(&plan.link).map_err(|e| Error::io(&plan.link, e))?;
    }
    let mut notes = Vec::new();
    sweep(trash, &cli.id, &plan.leftovers, &mut notes);
    if delete_package {
        for p in &plan.packages {
            packages::delete_file(layout, p);
        }
    }
    Ok(notes)
}

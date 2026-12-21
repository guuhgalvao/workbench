//! Installing and updating PHP builds.
//!
//! [`install`] is atomic for `bin\php`: everything happens in
//! `tmp\staging\<name>` (download, extraction, `php -n -v`, PECL DLLs,
//! php.ini from the profile, `php -m` against the profile), and only the
//! last step renames the folder into `bin\php` (same volume). A failure or a
//! cancel before that leaves `bin\php` untouched; the staging folder goes to
//! the Recycle Bin, and a partial download stays as `.part` to be resumed.
//!
//! [`apply_update`] installs the new patch next to the old one, which stays,
//! and switches the junction to it when asked.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::install::archive;
use crate::install::download::{self, Expect, Manifest, Stage, Tools};
use crate::install::staging;
use crate::layout::Layout;
use crate::php;
use crate::php::catalog::{self, Catalog, Release};
use crate::php::discovery::{self, PhpInstall};
use crate::php::inigen::{self, NotApplied, Reason};
use crate::php::overrides;
use crate::php::profile::{self, Deviation, ModuleProbe, Pecl, Profile};
use crate::php::version::{BuildName, Compiler, PhpVersion, parse_dir_name};
use crate::platform::exec::Output;
use crate::platform::winapi;

// ------------------------------------------------------------------ php.exe

/// Runs `php.exe` and reads its version resource. [`RealPhp`] in production;
/// the tests use a fake.
pub trait PhpRunner: Send + Sync {
    fn run(&self, exe: &Path, args: &[String]) -> Result<Output>;
    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>>;
}

/// The real `php.exe`, without a console window.
pub struct RealPhp;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl PhpRunner for RealPhp {
    fn run(&self, exe: &Path, args: &[String]) -> Result<Output> {
        let out = Command::new(exe)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| Error::io(exe, e))?;
        Ok(Output {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        winapi::file_version(exe)
    }
}

/// `php -n -m` through a [`PhpRunner`], as a [`ModuleProbe`].
pub struct RunnerProbe<'a>(pub &'a dyn PhpRunner);

impl ModuleProbe for RunnerProbe<'_> {
    fn builtins(&self, install: &PhpInstall) -> Result<Vec<String>> {
        let out = self.0.run(&install.exe(), &["-n".into(), "-m".into()])?;
        Ok(profile::parse_modules(&out.stdout))
    }
}

/// Lines of a `php` run that mean a startup problem.
pub fn startup_warnings(out: &Output) -> Vec<String> {
    out.stdout
        .lines()
        .chain(out.stderr.lines())
        .filter(|l| {
            ["Warning", "Startup", "Deprecated", "Notice"]
                .iter()
                .any(|w| l.contains(w))
        })
        .map(|l| l.trim().to_string())
        .collect()
}

/// `php_*.dll` names in a folder (lowercase).
pub fn dll_names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
                .filter(|n| n.starts_with("php_") && n.ends_with(".dll"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

// ------------------------------------------------------------------ PECL

/// A PECL extension of the profile, for one build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PeclItem {
    pub name: String,
    pub version: String,
    pub url: Option<String>,
    /// `data\downloads\pecl\<name>\<version>\<zip>`.
    pub zip: PathBuf,
    /// The zip is already downloaded (as recorded in the manifest).
    pub ready: bool,
}

/// The PECL extensions of the profile for a minor and compiler.
pub fn pecl_items(
    layout: &Layout,
    p: &Profile,
    v: &PhpVersion,
    compiler: Compiler,
) -> Result<Vec<PeclItem>> {
    let manifest = Manifest::load(layout)?;
    Ok(p.pecl
        .iter()
        .map(|x| pecl_item(layout, &manifest, x, v, compiler))
        .collect())
}

fn pecl_item(
    layout: &Layout,
    manifest: &Manifest,
    x: &Pecl,
    v: &PhpVersion,
    compiler: Compiler,
) -> PeclItem {
    let minor = v.minor_str();
    let zip_name = format!(
        "php_{}-{}-{minor}-nts-{compiler}-x64.zip",
        x.name, x.version
    );
    let url = x.url_template.as_ref().map(|t| {
        t.replace("{peclVersion}", &x.version)
            .replace("{phpMinor}", &minor)
            .replace("{ts}", "nts")
            .replace("{compiler}", compiler.as_str())
            .replace("{arch}", "x64")
    });
    let zip = layout
        .downloads_dir()
        .join("pecl")
        .join(&x.name)
        .join(&x.version)
        .join(zip_name);
    let ready = match (manifest.get(layout, &zip), fs::metadata(&zip)) {
        (Some(e), Ok(m)) => m.len() == e.size,
        _ => false,
    };
    PeclItem {
        name: x.name.to_ascii_lowercase(),
        version: x.version.clone(),
        url,
        zip,
        ready,
    }
}

/// Downloads (or reuses) a PECL zip and copies `php_<name>.dll` into `ext`
/// when it is not there. `Ok(None)` when it was installed; `Ok(Some(..))`
/// says why it could not be (no build for this version, download error).
pub fn install_pecl(
    layout: &Layout,
    tools: &Tools<'_>,
    item: &PeclItem,
    ext: &Path,
) -> Result<Option<NotApplied>> {
    let dll_name = format!("php_{}.dll", item.name);
    let dll = ext.join(&dll_name);
    if dll.is_file() {
        return Ok(None);
    }
    let not = |reason| {
        Ok(Some(NotApplied {
            item: format!("extension={}", item.name),
            reason,
        }))
    };
    let Some(url) = &item.url else {
        return not(Reason::PeclFailed {
            message: "the profile has no urlTemplate".into(),
        });
    };
    match download::fetch_verified(layout, tools, url, &item.zip, &Expect::Tofu) {
        Ok(_) => {}
        Err(Error::Http { status: 404, .. }) => {
            return not(Reason::PeclUnavailable { url: url.clone() });
        }
        Err(e) => return Err(e),
    }
    archive::extract_one(&item.zip, &dll_name, &dll)?;
    Ok(None)
}

// ------------------------------------------------------------------ install

/// What [`install`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallPlan {
    pub release: Release,
    /// `bin\php\<name>`.
    pub dest: PathBuf,
    /// `data\downloads\php\<zip>`.
    pub zip: PathBuf,
    /// The zip is already downloaded: installs without network (its SHA-256
    /// is checked again).
    pub zip_ready: bool,
    pub pecl: Vec<PeclItem>,
    /// After a patch update: the old build whose override the new build
    /// takes (its php.ini is generated with it, and the file is copied).
    pub carry_from: Option<String>,
}

/// Plans the install of a build of the catalog (exact name or version query).
pub fn plan_install(layout: &Layout, catalog: &Catalog, query: &str) -> Result<InstallPlan> {
    let release = catalog.find(query)?.clone();
    plan_release(layout, release)
}

fn plan_release(layout: &Layout, release: Release) -> Result<InstallPlan> {
    if !release.installable() {
        return Err(Error::NoChecksum { name: release.name });
    }
    let dest = layout.php_dir().join(&release.name);
    if dest.exists() {
        return Err(Error::AlreadyInstalled { name: release.name });
    }
    let p = profile::load(&layout.profile_path())?;
    let manifest = Manifest::load(layout)?;
    let pecl = p
        .pecl
        .iter()
        .map(|x| pecl_item(layout, &manifest, x, &release.version, release.compiler))
        .collect();
    Ok(InstallPlan {
        zip: release.zip_path(layout),
        zip_ready: catalog::is_downloaded(layout, &manifest, &release),
        dest,
        pecl,
        release,
        carry_from: None,
    })
}

/// What an install, update or profile run uses.
pub struct Installer<'a> {
    pub layout: &'a Layout,
    pub tools: Tools<'a>,
    pub php: &'a dyn PhpRunner,
}

/// Result of [`install`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallOutcome {
    pub name: String,
    pub dir: PathBuf,
    /// False when the zip was already in `data\downloads`.
    pub downloaded: bool,
    pub sha256: String,
    /// Where the SHA-256 came from (`releases.json` or `spdx`).
    pub checksum_source: String,
    /// What of the profile could not be applied, and why.
    pub not_applied: Vec<NotApplied>,
    /// Modules listed by `php -m` in the final folder.
    pub modules: Vec<String>,
    /// Problem found by `php -m` after the move (the folder stays).
    pub final_problem: Option<String>,
}

fn check(name: &str, message: impl Into<String>) -> Error {
    Error::BuildCheck {
        name: name.to_string(),
        message: message.into(),
    }
}

/// Profile modules `php -m` must list, skipping what was not applied.
fn wanted_modules(p: &Profile, v: &PhpVersion, not_applied: &[NotApplied]) -> Vec<String> {
    let skipped = |d: String| not_applied.iter().any(|n| n.item == d);
    let mut out = Vec::new();
    for e in &p.extensions {
        if !skipped(format!("extension={}", profile::extension_file(p, v, e))) {
            out.push(e.to_ascii_lowercase());
        }
    }
    for x in &p.pecl {
        let n = x.name.to_ascii_lowercase();
        if !skipped(format!("extension={n}")) {
            out.push(n);
        }
    }
    for z in &p.zend_extensions {
        let n = z.name.to_ascii_lowercase();
        if !skipped(format!("zend_extension={n}")) {
            out.push(format!("zend {n}"));
        }
    }
    out
}

/// Runs `php -m` (with `args` before `-m`) and checks the modules and the
/// startup warnings. Returns the modules.
fn check_modules(
    php: &dyn PhpRunner,
    name: &str,
    exe: &Path,
    args: &[String],
    wanted: &[String],
) -> Result<Vec<String>> {
    let mut all = args.to_vec();
    all.push("-m".into());
    let out = php.run(exe, &all)?;
    let warnings = startup_warnings(&out);
    if !warnings.is_empty() {
        return Err(check(name, format!("php -m: {}", warnings.join(" | "))));
    }
    let modules = profile::parse_modules(&out.stdout);
    let missing: Vec<&String> = wanted.iter().filter(|w| !modules.contains(w)).collect();
    if !missing.is_empty() {
        return Err(check(
            name,
            format!(
                "php -m does not list {}",
                missing
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    let mut m = modules;
    m.dedup();
    Ok(m)
}

/// `php -n -v` says NTS and the right version; the version resource agrees.
fn check_build(php: &dyn PhpRunner, name: &str, build: &BuildName, exe: &Path) -> Result<()> {
    if !exe.is_file() {
        return Err(check(name, "php.exe not found in the zip"));
    }
    let out = php.run(exe, &["-n".into(), "-v".into()])?;
    let first = out.stdout.lines().next().unwrap_or("").trim().to_string();
    let v = build.version;
    if out.code != 0
        || !first.starts_with(&format!("PHP {} ", v.release_str()))
        || !first.contains("NTS")
    {
        return Err(check(
            name,
            format!("unexpected php -n -v: {first} {}", out.stderr.trim()),
        ));
    }
    match php.file_version(exe)? {
        Some((a, b, c, _)) if (a, b, c) == (v.major, v.minor, v.patch) => Ok(()),
        Some((a, b, c, _)) => Err(check(
            name,
            format!("php.exe version resource is {a}.{b}.{c}"),
        )),
        None => Err(check(name, "php.exe has no version resource")),
    }
}

/// Installs the build of `plan` into `bin\php` (see the module docs).
pub fn install(ins: &Installer<'_>, plan: &InstallPlan) -> Result<InstallOutcome> {
    let layout = ins.layout;
    let tools = &ins.tools;
    let r = &plan.release;
    let build = parse_dir_name(&r.name).ok_or_else(|| check(&r.name, "not a build name"))?;
    let slot = staging::reserve(layout, &r.name, &plan.dest)?;
    let base = profile::load(&layout.profile_path())?;
    let over = overrides::load(layout, plan.carry_from.as_deref().unwrap_or(&r.name))?;
    let p = overrides::effective(&base, over.as_ref(), &build.version);

    tools.progress.report(Stage::Resolving);
    let (sha256, source) = catalog::resolve_sha256(layout, tools.fetcher, r)?;
    let fetched = download::fetch_verified(
        layout,
        tools,
        &r.url,
        &plan.zip,
        &Expect::Sha256 {
            sha256: sha256.clone(),
            source: source.to_string(),
        },
    )?;
    // PECL zips: downloaded before anything is extracted.
    let mut not_applied = Vec::new();
    let mut pecl_ok = Vec::new();
    for item in &plan.pecl {
        if tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        let Some(url) = &item.url else {
            pecl_ok.push(item);
            continue;
        };
        match download::fetch_verified(layout, tools, url, &item.zip, &Expect::Tofu) {
            Ok(_) => pecl_ok.push(item),
            Err(Error::Http { status: 404, .. }) => not_applied.push(NotApplied {
                item: format!("extension={}", item.name),
                reason: Reason::PeclUnavailable { url: url.clone() },
            }),
            Err(e) => return Err(e),
        }
    }

    slot.build(tools, |staging| {
        tools
            .progress
            .report(Stage::Extracting { done: 0, total: 0 });
        archive::extract_all(&fetched.path, staging, tools, false)?;

        tools.progress.report(Stage::Checking);
        let exe = staging.join("php.exe");
        check_build(ins.php, &r.name, &build, &exe)?;

        tools.progress.report(Stage::Configuring);
        let ext = staging.join("ext");
        for item in pecl_ok {
            if let Some(n) = install_pecl(layout, tools, item, &ext)? {
                not_applied.push(n);
            }
        }
        let tmpl_name = p.ini_base.as_deref().unwrap_or("php.ini-development");
        let tmpl_path = staging.join(tmpl_name);
        let template = fs::read_to_string(&tmpl_path)
            .map_err(|_| check(&r.name, format!("{tmpl_name} not found in the zip")))?;
        let builtins =
            profile::parse_modules(&ins.php.run(&exe, &["-n".into(), "-m".into()])?.stdout);
        let dlls = dll_names(&ext);
        let date = winapi::local_minute();
        let g = inigen::generate(&inigen::Input {
            profile: &p,
            layout,
            version: &build.version,
            version_dir: &plan.dest,
            builtins: &builtins,
            ext_dlls: Some(&dlls),
            template: &template,
            date: &date,
        });
        let ini = staging.join("php.ini");
        fs::write(&ini, &g.text).map_err(|e| Error::io(&ini, e))?;
        not_applied.extend(g.not_applied);
        // The folders of the profile paths (PHP does not create them).
        for dir in [layout.php_tmp(), layout.logs_dir()] {
            fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        }
        let cacert = layout.cacert_path();
        // The bundle of PHP (cacert.pem plus the local CA, phase 10).
        let _ = crate::web::ssl::write_bundle(layout);
        if !cacert.is_file() {
            not_applied.push(NotApplied {
                item: "curl.cainfo / openssl.cafile".into(),
                reason: Reason::CacertMissing {
                    path: cacert.display().to_string(),
                },
            });
        }

        tools.progress.report(Stage::Validating);
        let wanted = wanted_modules(&p, &build.version, &not_applied);
        check_modules(
            ins.php,
            &r.name,
            &exe,
            &[
                "-c".into(),
                ini.display().to_string(),
                "-d".into(),
                format!("extension_dir={}", ext.display()),
            ],
            &wanted,
        )?;

        if tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        tools.progress.report(Stage::Moving);
        slot.commit()?;
        if let Some(from) = &plan.carry_from {
            overrides::carry(layout, from, &r.name)?;
        }

        let (modules, final_problem) =
            match check_modules(ins.php, &r.name, &plan.dest.join("php.exe"), &[], &wanted) {
                Ok(m) => (m, None),
                Err(e) => (Vec::new(), Some(e.to_string())),
            };
        // Installed and checked: the package is not needed anymore.
        if final_problem.is_none() {
            crate::tools::packages::delete_file(layout, &fetched.path);
        }
        // Phase 25: a PHP just installed turns its area on.
        let _ = crate::appsettings::features::enable_on_install(
            layout,
            crate::appsettings::features::Area::Php,
        );
        tools.progress.report(Stage::Done);
        Ok(InstallOutcome {
            name: r.name.clone(),
            dir: plan.dest.clone(),
            downloaded: fetched.downloaded,
            sha256: sha256.clone(),
            checksum_source: source.to_string(),
            not_applied: not_applied.clone(),
            modules,
            final_problem,
        })
    })
}

// ------------------------------------------------------------------ update

/// What [`apply_update`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdatePlan {
    /// The installed build (folder name) and its version.
    pub from: String,
    pub from_version: String,
    /// The installed build is the active one.
    pub active: bool,
    pub install: InstallPlan,
    /// Differences of the old php.ini from its profile + override: they are
    /// not carried to the new build (its php.ini is generated from the
    /// profile and the override, which is carried).
    pub not_carried: Vec<Deviation>,
    /// Extensions enabled in the old php.ini that the profile does not list.
    pub extra_extensions: Vec<String>,
    /// Why the old php.ini could not be compared.
    pub report_error: Option<String>,
}

/// Plans the update of an installed build to the newest patch of its minor
/// and compiler. `Ok(None)` when it is up to date, or when the newest patch
/// is already installed.
pub fn plan_update(
    layout: &Layout,
    catalog: &Catalog,
    from: &PhpInstall,
    probe: &dyn ModuleProbe,
) -> Result<Option<UpdatePlan>> {
    let Some(release) = catalog.latest_patch(&from.build.version, from.build.compiler) else {
        return Ok(None);
    };
    if layout.php_dir().join(&release.name).exists() {
        return Ok(None);
    }
    let mut install = plan_release(layout, release.clone())?;
    if overrides::path(layout, &from.name).is_file() {
        install.carry_from = Some(from.name.clone());
    }
    let found = discovery::discover(layout)?;
    let active = matches!(
        php::active(layout, &found)?,
        php::Active::Build { install } if install.name.eq_ignore_ascii_case(&from.name)
    );
    let (mut not_carried, mut extra, mut report_error) = (Vec::new(), Vec::new(), None);
    match overrides::load_effective(layout, from)
        .and_then(|e| profile::build_report(&e.profile, layout, from, probe))
    {
        Ok(r) => {
            not_carried = r.deviations;
            extra = r.extra;
        }
        Err(e) => report_error = Some(e.to_string()),
    }
    Ok(Some(UpdatePlan {
        from: from.name.clone(),
        from_version: from.build.version.to_string(),
        active,
        install,
        not_carried,
        extra_extensions: extra,
        report_error,
    }))
}

/// Result of [`apply_update`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateOutcome {
    pub install: InstallOutcome,
    /// The junction now points to the new build.
    pub switched: bool,
    /// DLLs in the old `ext\` that the new one does not have.
    pub missing_dlls: Vec<String>,
    /// The old build went to the Recycle Bin.
    pub old_removed: bool,
    /// Why the old build could not go to the Recycle Bin (the update itself
    /// succeeded; the old build stays in `bin\php`).
    pub remove_problem: Option<String>,
}

/// What [`apply_update`] does besides installing the new patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateOptions {
    /// Point the junction at the new build.
    pub use_new: bool,
    /// Send the old build to the Recycle Bin once the new one is installed
    /// (and active, when the old one was the active build).
    pub remove_old: bool,
}

/// Installs the new patch next to the old one; with `use_new`, points the
/// junction at it; with `remove_old`, then sends the old build to the
/// Recycle Bin. Removing the old build while it stays active is refused
/// before anything is downloaded.
pub fn apply_update(
    ins: &Installer<'_>,
    plan: &UpdatePlan,
    opts: UpdateOptions,
) -> Result<UpdateOutcome> {
    let UpdateOptions {
        use_new,
        remove_old,
    } = opts;
    if remove_old && plan.active && !use_new {
        return Err(Error::ActiveBuild {
            name: plan.from.clone(),
        });
    }
    let out = install(ins, &plan.install)?;
    let old_ext = ins.layout.php_dir().join(&plan.from).join("ext");
    let new_dlls = dll_names(&out.dir.join("ext"));
    let missing_dlls = dll_names(&old_ext)
        .into_iter()
        .filter(|d| !new_dlls.contains(d))
        .collect();
    let switched = if use_new {
        php::use_version(ins.layout, &out.name)?;
        true
    } else {
        false
    };
    let (mut old_removed, mut remove_problem) = (false, None);
    if remove_old {
        // The new build is installed: a failure here does not undo it.
        match crate::php::remove::plan_remove(ins.layout, &plan.from)
            .and_then(|p| crate::php::remove::apply_remove(ins.layout, &p, ins.tools.trash))
        {
            Ok(()) => {
                old_removed = true;
                // The old build went: so does its package.
                crate::tools::packages::delete(ins.layout, "php", &plan.from);
            }
            Err(e) => remove_problem = Some(e.to_string()),
        }
    }
    Ok(UpdateOutcome {
        install: out,
        switched,
        missing_dlls,
        old_removed,
        remove_problem,
    })
}

#[cfg(test)]
mod tests;

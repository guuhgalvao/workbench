//! Python (phase 14): the builds of `astral-sh/python-build-standalone`.
//!
//! - Catalog: the tags of the repository (GitHub API, a few KB) give the
//!   newest release (a date, `20261201`); its `SHA256SUMS` (about 140 KB)
//!   lists every file with its SHA-256. A release holds only the newest patch
//!   of each line, so the catalog is one version per line, from
//!   [`MIN_MINOR`]; pre-releases (`3.16.0a2`) and free-threaded builds are
//!   left out. A tag without `SHA256SUMS` yet (a release being published)
//!   falls back to the one before.
//! - The file: `cpython-<x.y.z>+<tag>-x86_64-pc-windows-msvc-install_only_stripped.tar.gz`
//!   (the build `uv` uses: no debug symbols), with a top `python\` folder.
//! - Folders: `bin\python\python-<x.y.z>-win-x64`, the `current` junction,
//!   and one junction per line, `bin\python\<x.y>`, pointing at its newest
//!   patch ([`sync_lines`]). The Windows registry (PEP 514) names the line
//!   junctions, so `py.exe`, `uv` and editors find every line; a venv made
//!   from a line junction survives a patch update.
//! - Each version gets a `python3.exe` (a copy of `python.exe`: the build has
//!   none, and `python3` would otherwise reach the aliases in `WindowsApps`)
//!   and the `pip` launchers in `Scripts\` when missing, written offline by
//!   the `distlib` that pip carries, pointing at the line junction.
//! - Environment (user, by "Integrate this PC"): `PIP_CACHE_DIR =
//!   data\python\pip-cache` (a variable, because the `pip.ini` of a version
//!   is not read inside a venv) and `PYTHONUSERBASE = data\python\user` (`pip
//!   install --user`; Python keeps one folder per line in it).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::install::download::{self, Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::tools::pep514;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
    first_line,
};
use crate::util::semver::Version;

/// The tags of the repository (newest first in practice; sorted anyway).
pub const TAGS_URL: &str =
    "https://api.github.com/repos/astral-sh/python-build-standalone/tags?per_page=10";
/// Where the files of a release are.
pub const DOWNLOAD_BASE: &str =
    "https://github.com/astral-sh/python-build-standalone/releases/download/";
/// The file name tail of the Windows x64 build.
pub const FLAVOR: &str = "x86_64-pc-windows-msvc-install_only_stripped.tar.gz";
/// Oldest line listed (3.10).
pub const MIN_MINOR: u32 = 10;
/// How many tags are tried when the newest has no `SHA256SUMS` yet.
const TAGS_TRIED: usize = 3;

/// `PIP_CACHE_DIR`.
pub const PIP_CACHE_VAR: &str = "PIP_CACHE_DIR";
/// `PYTHONUSERBASE`.
pub const USER_BASE_VAR: &str = "PYTHONUSERBASE";

/// `bin\python\python-<x.y.z>-win-x64` (the archive has a `python\` top folder).
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "python",
    label: "Python",
    exe: "python.exe",
    prefix: "python-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: true,
    // python.exe says 3.13.18150.1013 (micro * 1000 + level and serial).
    version_resource: false,
    minor_lines: true,
    hooks: &PythonHooks,
};

struct PythonHooks;

impl Hooks for PythonHooks {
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
        let sha256 = r.sha256.clone().ok_or_else(|| Error::NoChecksum {
            name: r.name.clone(),
        })?;
        Ok((
            Expect::Sha256 {
                sha256,
                source: "SHA256SUMS".into(),
            },
            "SHA256SUMS".into(),
        ))
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    fn configure(
        &self,
        ins: &ToolInstaller<'_>,
        staging: &Path,
        _carry: Option<&Path>,
    ) -> Result<()> {
        configure(ins.layout, ins.runner, staging)
    }

    fn validate(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, staging: &Path) -> Result<()> {
        check_modules(ins.runner, &r.name, staging).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        let v = check_build(ins.runner, &r.name, &r.version, dir)?;
        let m = check_modules(ins.runner, &r.name, dir)?;
        Ok((v, Some(m.pip)))
    }

    fn globals(&self, dir: &Path) -> Vec<String> {
        globals(dir)
    }

    fn after_change(&self, layout: &Layout) -> Result<()> {
        sync_lines(layout).map(|_| ())
    }
}

// ------------------------------------------------------------------ catalog

#[derive(Debug, Deserialize)]
struct TagRow {
    name: String,
}

/// The release tags (`yyyymmdd`) of the tags API answer, newest first.
pub fn parse_tags(text: &str) -> Result<Vec<String>> {
    let rows: Vec<TagRow> = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: TAGS_URL.into(),
        message: e.to_string(),
    })?;
    let mut tags: Vec<String> = rows
        .into_iter()
        .map(|r| r.name)
        .filter(|n| n.len() == 8 && n.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    tags.sort_by(|a, b| b.cmp(a));
    tags.dedup();
    if tags.is_empty() {
        return Err(Error::BadData {
            what: TAGS_URL.into(),
            message: "no release tag".into(),
        });
    }
    Ok(tags)
}

static SUMS_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9a-fA-F]{64})\s+\*?cpython-(\d+)\.(\d+)\.(\d+)\+(\d{8})-x86_64-pc-windows-msvc-install_only_stripped\.tar\.gz$",
    )
    .expect("regex")
});

/// The release file of `v` in the release `tag`.
pub fn file_name(v: &Version, tag: &str) -> String {
    format!("cpython-{v}+{tag}-{FLAVOR}")
}

/// The releases of a `SHA256SUMS` of the release `tag`, newest first: one per
/// line from 3.[`MIN_MINOR`], stable versions only.
pub fn parse_sums(text: &str, tag: &str) -> Vec<ToolRelease> {
    let date = format!("{}-{}-{}", &tag[..4], &tag[4..6], &tag[6..8]);
    let mut out: Vec<ToolRelease> = text
        .lines()
        .filter_map(|l| {
            let c = SUMS_LINE.captures(l.trim())?;
            if &c[5] != tag {
                return None;
            }
            let v = Version::new(c[2].parse().ok()?, c[3].parse().ok()?, c[4].parse().ok()?);
            if v.major != 3 || v.minor < MIN_MINOR {
                return None;
            }
            let file = file_name(&v, tag);
            Some(ToolRelease {
                tool: Tool::Python,
                version: v,
                name: Tool::Python.folder_name(&v),
                url: format!("{DOWNLOAD_BASE}{tag}/{}", file.replace('+', "%2B")),
                file: format!("{tag}/{file}"),
                date: date.clone(),
                channel: Channel::Release,
                lts: None,
                security: false,
                npm: None,
                size: None,
                sha256: Some(c[1].to_ascii_lowercase()),
                md5: None,
                min_php: None,
                until: None,
                integrity: None,
            })
        })
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    out.dedup_by(|a, b| a.version == b.version);
    out
}

/// `SHA256SUMS` of a release, from the cache (`sums\<tag>.txt`: a published
/// release never changes) or downloaded. `Ok(None)` for a release without it.
fn sums_of(
    dir: &Path,
    tag: &str,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<Option<String>> {
    let cache = dir.join("sums").join(format!("{tag}.txt"));
    if let Ok(t) = fs::read_to_string(&cache) {
        return Ok(Some(t));
    }
    if matches!(refresh, Refresh::Never) {
        return Ok(None);
    }
    match fetcher.text(&format!("{DOWNLOAD_BASE}{tag}/SHA256SUMS")) {
        Ok(t) => {
            if parse_sums(&t, tag).is_empty() {
                return Ok(None);
            }
            download::write_replace(&cache, t.as_bytes())?;
            Ok(Some(t))
        }
        Err(Error::Http { status: 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Loads the Python catalog (cache: `data\downloads\catalog\python\`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let dir = Tool::Python.catalog_dir(layout);
    let c = tools::cached_text(&dir, "tags.json", TAGS_URL, fetcher, refresh, |t| {
        parse_tags(t).map(|_| ())
    })?;
    let mut refresh_error = c.refresh_error;
    let mut releases = Vec::new();
    if let Some(text) = &c.text {
        for tag in parse_tags(text)?.iter().take(TAGS_TRIED) {
            match sums_of(&dir, tag, fetcher, refresh) {
                Ok(Some(t)) => {
                    releases = parse_sums(&t, tag);
                    break;
                }
                Ok(None) => continue,
                Err(e) => {
                    refresh_error.get_or_insert_with(|| e.to_string());
                    continue;
                }
            }
        }
    }
    Ok(ToolCatalog {
        tool: Tool::Python,
        releases,
        fetched_at: c.fetched_at,
        refresh_error,
    })
}

// ------------------------------------------------------------------ checks

/// `python.exe` and its `python3XY.dll` exist, and `python -V` says `v`.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("python.exe");
    if !exe.is_file() {
        return Err(check(name, "python.exe not found in the archive"));
    }
    let dll = dir.join(format!("python{}{}.dll", v.major, v.minor));
    if !dll.is_file() {
        return Err(check(
            name,
            format!("{} not found in the archive", dll.display()),
        ));
    }
    let out = runner.run(&exe, &["-V".into()], &[])?;
    let first = first_line(&out);
    if out.code != 0 || first != format!("Python {v}") {
        return Err(check(
            name,
            format!("unexpected python -V: {first} {}", out.stderr.trim()),
        ));
    }
    Ok(first)
}

/// What [`check_modules`] reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modules {
    pub ssl: String,
    pub sqlite: String,
    pub pip: String,
}

/// The check of the standard modules and pip, run with `-I` (no user site,
/// no `PYTHON*` variable). Prints `ssl <...>`, `sqlite <...>`, `venv ok` and
/// `pip <version>`.
pub const MODULES_SCRIPT: &str = "import ssl, sqlite3, venv, ensurepip, pip; \
print('ssl', ssl.OPENSSL_VERSION); print('sqlite', sqlite3.sqlite_version); \
print('venv ok'); print('pip', pip.__version__)";

/// `ssl`, `sqlite3`, `venv` and `pip` import, `python3.exe` and
/// `Scripts\pip.exe` are there.
pub(crate) fn check_modules(runner: &dyn Runner, name: &str, dir: &Path) -> Result<Modules> {
    let exe = dir.join("python.exe");
    let out = runner.run(
        &exe,
        &["-I".into(), "-c".into(), MODULES_SCRIPT.into()],
        &[],
    )?;
    let get = |key: &str| {
        out.stdout.lines().find_map(|l| {
            l.trim()
                .strip_prefix(key)
                .and_then(|r| r.strip_prefix(' '))
                .map(|r| r.trim().to_string())
        })
    };
    let (Some(ssl), Some(sqlite), Some(_), Some(pip)) =
        (get("ssl"), get("sqlite"), get("venv"), get("pip"))
    else {
        return Err(check(
            name,
            format!(
                "the standard modules or pip do not load: {}",
                out.stderr.trim()
            ),
        ));
    };
    if out.code != 0 {
        return Err(check(name, format!("python exited {}", out.code)));
    }
    for f in ["python3.exe", r"Scripts\pip.exe"] {
        if !dir.join(f).is_file() {
            return Err(check(name, format!("{f} is missing")));
        }
    }
    Ok(Modules {
        ssl,
        sqlite,
        pip: format!("pip {pip}"),
    })
}

/// Writes the `pip` launchers with the `distlib` pip carries (offline):
/// `argv` = the interpreter the launchers run, the `Scripts` folder and the
/// line (`3.13`). Prints the files written.
pub const LAUNCHERS_SCRIPT: &str = "import sys\n\
from pip._vendor.distlib.scripts import ScriptMaker\n\
exe, scripts, line = sys.argv[1:4]\n\
m = ScriptMaker(None, scripts)\n\
m.executable = exe\n\
m.clobber = True\n\
m.variants = set([''])\n\
spec = ' = pip._internal.cli.main:main'\n\
for f in m.make_multiple(['pip' + spec, 'pip3' + spec, 'pip' + line + spec]):\n    print(f)\n";

/// `bin\python\<x.y>`: the line junction of a version.
pub fn line_link(layout: &Layout, v: &Version) -> PathBuf {
    Tool::Python.dir(layout).join(line_of(v))
}

/// `3.13`.
pub fn line_of(v: &Version) -> String {
    format!("{}.{}", v.major, v.minor)
}

/// The version of a version folder (`python-3.13.18-win-x64`).
pub fn version_of_dir(dir: &Path) -> Option<Version> {
    Tool::Python.parse_folder(&dir.file_name()?.to_string_lossy())
}

/// `python3.exe` and the `pip` launchers of a version being installed.
fn configure(layout: &Layout, runner: &dyn Runner, staging: &Path) -> Result<()> {
    let exe = staging.join("python.exe");
    let py3 = staging.join("python3.exe");
    if !py3.is_file() {
        fs::copy(&exe, &py3).map_err(|e| Error::io(&py3, e))?;
    }
    if staging.join(r"Scripts\pip.exe").is_file() {
        return Ok(());
    }
    write_launchers(layout, runner, staging)
}

/// Writes `pip.exe`, `pip3.exe` and `pip3.X.exe` of a version folder, pointed
/// at the junction of its line (again, after the root moved).
pub(crate) fn write_launchers(layout: &Layout, runner: &dyn Runner, staging: &Path) -> Result<()> {
    let exe = staging.join("python.exe");
    let scripts = staging.join("Scripts");
    fs::create_dir_all(&scripts).map_err(|e| Error::io(&scripts, e))?;
    // The staging folder is named after the version.
    let v = version_of_dir(staging)
        .ok_or_else(|| check(&staging.display().to_string(), "unknown version"))?;
    let target = line_link(layout, &v).join("python.exe");
    let out = runner.run(
        &exe,
        &[
            "-I".into(),
            "-c".into(),
            LAUNCHERS_SCRIPT.into(),
            target.display().to_string(),
            scripts.display().to_string(),
            line_of(&v),
        ],
        &[],
    )?;
    let name = staging
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if out.code != 0 || !scripts.join("pip.exe").is_file() {
        return Err(check(
            &name,
            format!("the pip launchers were not written: {}", out.stderr.trim()),
        ));
    }
    Ok(())
}

/// Packages installed in the `site-packages` of a version, besides pip,
/// setuptools and wheel (an update does not carry them).
pub fn globals(dir: &Path) -> Vec<String> {
    let sp = dir.join(r"Lib\site-packages");
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&sp) else {
        return out;
    };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Some(stem) = n.strip_suffix(".dist-info") else {
            continue;
        };
        let pkg = stem.rsplit_once('-').map(|(p, _)| p).unwrap_or(stem);
        if ["pip", "setuptools", "wheel"]
            .iter()
            .any(|x| x.eq_ignore_ascii_case(pkg))
        {
            continue;
        }
        out.push(pkg.to_string());
    }
    out.sort();
    out
}

/// The user variables Python needs, with the Workbench values.
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    vec![
        (PIP_CACHE_VAR, layout.pip_cache()),
        (USER_BASE_VAR, layout.python_user_base()),
    ]
}

// ------------------------------------------------------------------ lines

/// A version line after [`sync_lines`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// `3.13`.
    pub line: String,
    /// `bin\python\3.13`.
    pub link: PathBuf,
    /// The version folder it points to; `None` when the line has no version
    /// left (the junction stays, dangling: nothing is deleted).
    pub target: Option<PathBuf>,
}

/// Points each line junction (`bin\python\<x.y>`) at the newest installed
/// patch of its line and writes the PEP 514 keys of the lines (and removes
/// the keys of lines without a version). Junctions of lines without a
/// version are left as they are.
pub fn sync_lines(layout: &Layout) -> Result<Vec<Line>> {
    let found = tools::discover(layout, Tool::Python)?;
    let mut lines: Vec<Line> = Vec::new();
    let mut keep: Vec<pep514::Entry> = Vec::new();
    for i in &found.installs {
        let line = line_of(&i.version);
        if lines.iter().any(|l| l.line == line) {
            continue; // newest first: the first one is the newest patch
        }
        let link = line_link(layout, &i.version);
        let up_to_date = matches!(junction::read(&link)?, LinkState::Junction(t)
            if pathvar::normalize(&t.to_string_lossy()) == pathvar::normalize(&i.dir.to_string_lossy()));
        if !up_to_date {
            junction::switch(&link, &i.dir)?;
        }
        keep.push(pep514::Entry {
            tag: line.clone(),
            version: i.version.to_string(),
            install_path: link.clone(),
        });
        lines.push(Line {
            line,
            link,
            target: Some(i.dir.clone()),
        });
    }
    // Line junctions of lines with no version left.
    if let Ok(rd) = fs::read_dir(Tool::Python.dir(layout)) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if Version::parse_short(&n).is_some()
                && junction::is_reparse_point(&e.path())
                && !lines.iter().any(|l| l.line == n)
            {
                lines.push(Line {
                    line: n,
                    link: e.path(),
                    target: None,
                });
            }
        }
    }
    pep514::sync(layout, &keep)?;
    lines.sort_by(|a, b| {
        let (va, vb) = (Version::parse_short(&a.line), Version::parse_short(&b.line));
        vb.cmp(&va)
    });
    Ok(lines)
}

/// The lines whose junction does not point at the newest installed patch
/// (missing, dangling or on an older one): what [`sync_lines`] would fix.
/// Read-only; `target` is the patch it should point to.
pub fn stale_lines(layout: &Layout) -> Result<Vec<Line>> {
    let found = tools::discover(layout, Tool::Python)?;
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for i in &found.installs {
        let line = line_of(&i.version);
        if seen.contains(&line) {
            continue;
        }
        seen.push(line.clone());
        let link = line_link(layout, &i.version);
        let ok = matches!(junction::read(&link)?, LinkState::Junction(t)
            if pathvar::normalize(&t.to_string_lossy()) == pathvar::normalize(&i.dir.to_string_lossy()));
        if !ok {
            out.push(Line {
                line,
                link,
                target: Some(i.dir.clone()),
            });
        }
    }
    Ok(out)
}

/// The installed version a folder resolves to through a line or `current`
/// junction (`bin\python\3.13` -> `python-3.13.18-win-x64`).
pub fn resolve_link(path: &Path) -> Option<PathBuf> {
    match junction::read(path).ok()? {
        LinkState::Junction(t) => Some(t),
        _ => None,
    }
}

#[cfg(test)]
mod tests;

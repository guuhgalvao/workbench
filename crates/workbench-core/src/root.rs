//! Where the root is, and whether it is the real one (phase 23, 11/12/2026).
//!
//! The order: `--root`; otherwise the root that holds the executable (the
//! `Workbench.exe` in the root, or the `wb.exe` / `Workbench.exe` in
//! `<root>\bin\wb`); otherwise `C:\workbench`. An executable in a `target`
//! folder always uses `C:\workbench`.
//!
//! **Test mode is explicit and the default is the test.** A root is a test
//! root when it came from `--root`, when it has the marker
//! `etc\test-root.json` (which also carries the fake registry keys and the
//! fake profile of the user) or when it lies inside `%TEMP%`. Only
//! [`resolve`] and [`resolve_dir`] build a real [`Layout`].

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::layout::{DEFAULT_ROOT, Layout};
use crate::platform::autostart;
use crate::platform::env::EnvKey;

mod empty;
mod location;

pub use empty::{CACERT_URL, DEFAULT_PROFILE, Missing, ensure_structure, fetch_cacert, missing};
pub use location::{MAX_ROOT_LEN, Place, Problem, check_location, check_location_in};

/// The marker of a test root, relative to the root.
pub const MARKER: &str = r"etc\test-root.json";

/// How the root was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `--root`.
    Flag,
    /// The folder of the executable.
    Executable,
    /// Nothing else applied: `C:\workbench`.
    Default,
}

/// The fake keys and the fake user profile of a test root, from the flags or
/// from the marker (the flags win).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TestEnv {
    pub user_env_key: Option<String>,
    pub system_env_key: Option<String>,
    pub run_key: Option<String>,
    pub home: Option<PathBuf>,
}

/// The registry keys and the user profile of this run.
#[derive(Debug, Clone)]
pub struct Env {
    pub user: EnvKey,
    pub system: EnvKey,
    pub run: EnvKey,
    pub home: Option<PathBuf>,
}

/// The root found, and how.
#[derive(Debug, Clone)]
pub struct Found {
    pub layout: Layout,
    pub source: Source,
}

/// True for a folder that is a Workbench root: it has the PHP profile or the
/// settings of the app.
pub fn is_root(dir: &Path) -> bool {
    dir.join(r"etc\php\profile.json").is_file() || dir.join(r"data\settings.json").is_file()
}

/// True for a folder with the layout of the release zip: `Workbench.exe` and
/// `bin\wb\wb.exe`. Extracted in `C:\workbench`, it becomes the root without
/// asking (the app builds the rest); anywhere else, the app asks.
pub fn is_release_layout(dir: &Path) -> bool {
    dir.join("Workbench.exe").is_file() && dir.join(r"bin\wb\wb.exe").is_file()
}

/// True for a root that is only a test: it has the marker or lies in `%TEMP%`.
pub fn is_test_location(dir: &Path) -> bool {
    dir.join(MARKER).is_file() || in_temp(dir)
}

/// The marker of a root, when it has one and it reads.
pub fn read_marker(dir: &Path) -> Option<TestEnv> {
    let text = std::fs::read_to_string(dir.join(MARKER)).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Finds the root. `flag` is the `--root` value; `exe` is the running
/// executable.
pub fn resolve(flag: Option<&Path>, exe: Option<&Path>) -> Found {
    if let Some(root) = flag {
        return Found {
            layout: Layout::new(root),
            source: Source::Flag,
        };
    }
    if let Some(dir) = exe.and_then(root_of_exe) {
        return Found {
            layout: layout_of(&dir),
            source: Source::Executable,
        };
    }
    Found {
        layout: Layout::real(DEFAULT_ROOT),
        source: Source::Default,
    }
}

/// The layout of a folder known to be a root (the Yarn launcher knows its
/// own folder): real unless it is a test location.
pub fn resolve_dir(dir: &Path) -> Layout {
    layout_of(dir)
}

fn layout_of(dir: &Path) -> Layout {
    if is_test_location(dir) {
        Layout::new(dir)
    } else {
        Layout::real(dir)
    }
}

/// True for an executable that runs outside any root (a loose
/// `Workbench.exe`: the app asks where the root is). A build in `target`
/// is not loose: it uses `C:\workbench`.
pub fn is_loose(exe: &Path) -> bool {
    !exe.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("target"))
        && root_of_exe(exe).is_none()
}

/// True for a `Workbench.exe` started from inside the zip (Explorer and the
/// archive programs unpack it to `%TEMP%`): a folder there that is neither a
/// root nor a fake one. It must not become a test root by accident.
pub fn is_unpacked_to_temp(exe: &Path) -> bool {
    exe.parent()
        .is_some_and(|d| in_temp(d) && !is_root(d) && !d.join(MARKER).is_file())
}

/// The root that holds the executable, if the executable is in one.
fn root_of_exe(exe: &Path) -> Option<PathBuf> {
    if exe
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("target"))
    {
        return None;
    }
    let dir = exe.parent()?;
    let name = dir.file_name()?;
    let candidate = if name.eq_ignore_ascii_case("wb")
        && dir
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
    {
        dir.parent()?.parent()?.to_path_buf()
    } else if exe.file_name()?.eq_ignore_ascii_case("workbench.exe") {
        dir.to_path_buf()
    } else {
        return None;
    };
    // A test location counts as a root even when it is still empty: a fake
    // root must never fall back to the real `C:\workbench`.
    (is_root(&candidate) || is_test_location(&candidate)).then_some(candidate)
}

/// The keys and the profile of this run. `flags` are the values of
/// `--user-env-key`, `--system-env-key`, `--run-key` and `--home`.
///
/// - A real root uses the real keys, unless a flag gives a fake one.
/// - A test root uses the flag, then the marker, and otherwise has **no**
///   user key and no `Run` key (a write is refused). The system key is only
///   read, so the real one stays when nothing says otherwise.
pub fn env_for(layout: &Layout, flags: TestEnv) -> Result<Env> {
    let marker = if layout.is_real() {
        TestEnv::default()
    } else {
        read_marker(&layout.root).unwrap_or_default()
    };
    let pick = |flag: Option<String>, marker: Option<String>| flag.or(marker);
    let user = pick(flags.user_env_key, marker.user_env_key);
    let system = pick(flags.system_env_key, marker.system_env_key);
    let run = pick(flags.run_key, marker.run_key);
    let home = flags.home.or(marker.home);
    if home.is_some() && layout.is_real() {
        return Err(Error::HomeNeedsTestRoot);
    }
    let fake = |v: Option<String>, real: EnvKey, test_default: EnvKey| match v {
        Some(k) => EnvKey::test(&k),
        None if layout.is_real() => Ok(real),
        None => Ok(test_default),
    };
    Ok(Env {
        user: fake(user, EnvKey::user(), EnvKey::refused())?,
        system: fake(system, EnvKey::system(), EnvKey::system())?,
        run: fake(run, autostart::run_key(), EnvKey::refused())?,
        home,
    })
}

/// True when `dir` lies inside the `%TEMP%` of this user (long names, case
/// and the `\\?\` prefix ignored).
fn in_temp(dir: &Path) -> bool {
    let temp = plain(&std::env::temp_dir());
    let d = plain(dir);
    !temp.is_empty() && (d == temp || d.starts_with(&format!("{temp}\\")))
}

fn plain(p: &Path) -> String {
    let full = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = full.to_string_lossy().replace('/', "\\");
    s.trim_start_matches(r"\\?\")
        .trim_end_matches('\\')
        .to_lowercase()
}

#[cfg(test)]
mod tests;

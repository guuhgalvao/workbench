//! Which Yarn runs in a folder, and how the launcher runs it.
//!
//! From the folder up, the nearest of:
//! 1. a `.yarnrc.yml` with `yarnPath`: the Yarn of the project
//!    (`.yarn\releases\yarn-<v>.cjs`), run as it is;
//! 2. a `package.json` with `packageManager`: `yarn@<v>` runs that version
//!    when installed, or the newest installed of the same major with a
//!    warning, or stops with the command that installs it (nothing is
//!    downloaded on its own); another manager (`pnpm@…`) is refused, as
//!    Corepack and Yarn itself do;
//!
//! and, without either, the active version. A `package.json` without
//! `packageManager` (a workspace) does not stop the search. Nothing in the
//! project is written.

use std::ffi::OsStr;
use std::fs;

use serde::Serialize;

use super::*;

/// What runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Choice {
    /// The `yarnPath` of a `.yarnrc.yml`: the project's own Yarn.
    YarnPath { rc: PathBuf, script: PathBuf },
    /// `packageManager: yarn@<v>`, that version installed.
    Pinned {
        package: PathBuf,
        requested: String,
        version: Version,
        dir: PathBuf,
    },
    /// The version asked is not installed: the newest of its major runs.
    SameMajor {
        package: PathBuf,
        requested: String,
        version: Version,
        dir: PathBuf,
    },
    /// No project setting: the active version.
    Active { version: Version, dir: PathBuf },
}

impl Choice {
    /// The `yarn.js` (or the `yarnPath` script) that runs.
    pub fn script(&self) -> PathBuf {
        match self {
            Choice::YarnPath { script, .. } => script.clone(),
            Choice::Pinned { dir, .. }
            | Choice::SameMajor { dir, .. }
            | Choice::Active { dir, .. } => dir.join(SPEC.exe),
        }
    }

    /// The version of Workbench that runs (none for a `yarnPath`).
    pub fn version(&self) -> Option<Version> {
        match self {
            Choice::YarnPath { .. } => None,
            Choice::Pinned { version, .. }
            | Choice::SameMajor { version, .. }
            | Choice::Active { version, .. } => Some(*version),
        }
    }

    /// The warning the launcher prints before running.
    pub fn warning(&self) -> Option<String> {
        match self {
            Choice::SameMajor {
                package,
                requested,
                version,
                ..
            } => Some(format!(
                "warning: Yarn {requested} (packageManager in {}) is not installed; running {version}. Install it: wb yarn install {requested} --apply",
                package.display()
            )),
            _ => None,
        }
    }
}

/// Why nothing runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Refusal {
    /// The `yarnPath` of a `.yarnrc.yml` points to a missing file.
    YarnPathMissing { rc: PathBuf, script: PathBuf },
    /// `packageManager` names another manager.
    OtherManager { package: PathBuf, manager: String },
    /// `packageManager` asks for a Yarn major that is not installed.
    NotInstalled { package: PathBuf, requested: String },
    /// `packageManager` is not `yarn@<x.y.z>`.
    Invalid { package: PathBuf, value: String },
    /// No project setting and no active version.
    NoVersion,
}

impl Refusal {
    /// The message of the launcher (the CLI speaks English).
    pub fn message(&self) -> String {
        match self {
            Refusal::YarnPathMissing { rc, script } => format!(
                "yarnPath in {} points to {}, which does not exist.",
                rc.display(),
                script.display()
            ),
            Refusal::OtherManager { package, manager } => format!(
                "This project uses {manager} (packageManager in {}), not Yarn.",
                package.display()
            ),
            Refusal::NotInstalled { package, requested } => format!(
                "This project asks for Yarn {requested} (packageManager in {}), which is not installed: wb yarn install {requested} --apply",
                package.display()
            ),
            Refusal::Invalid { package, value } => format!(
                "packageManager in {} is not a Yarn version Workbench understands: {value}",
                package.display()
            ),
            Refusal::NoVersion => {
                "No Yarn version is active: wb yarn install latest --apply".to_string()
            }
        }
    }
}

/// The `yarnPath` of a `.yarnrc.yml` text (a top-level key).
pub fn yarn_path_of(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let v = l.strip_prefix("yarnPath:")?.trim();
        let v = v
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(v);
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// The `packageManager` of a `package.json`, split: (`yarn`, `4.5.1`). The
/// `+sha512.…` hash of Corepack is dropped.
pub fn package_manager_of(package_json: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(package_json).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let pm = v.get("packageManager")?.as_str()?.trim();
    let (name, rest) = match pm.strip_prefix('@') {
        // A scoped name: `@scope/name@1.0.0`.
        Some(scoped) => {
            let (n, r) = scoped.split_once('@')?;
            (format!("@{n}"), r)
        }
        None => {
            let (n, r) = pm.split_once('@').unwrap_or((pm, ""));
            (n.to_string(), r)
        }
    };
    let version = rest.split('+').next().unwrap_or("").trim().to_string();
    Some((name, version))
}

fn installed(layout: &Layout) -> Vec<tools::ToolInstall> {
    let mut v = tools::discover(layout, Tool::Yarn)
        .map(|f| f.installs)
        .unwrap_or_default();
    v.sort_by_key(|i| std::cmp::Reverse(i.version));
    v
}

/// The Yarn that runs in `cwd` (see the module docs).
pub fn resolve(layout: &Layout, cwd: &Path) -> std::result::Result<Choice, Refusal> {
    for dir in cwd.ancestors() {
        let rc = dir.join(".yarnrc.yml");
        if let Some(p) = fs::read_to_string(&rc)
            .ok()
            .as_deref()
            .and_then(yarn_path_of)
        {
            let script = dir.join(p.replace('/', "\\"));
            return if script.is_file() {
                Ok(Choice::YarnPath { rc, script })
            } else {
                Err(Refusal::YarnPathMissing { rc, script })
            };
        }
        let package = dir.join("package.json");
        let Some((name, requested)) = package_manager_of(&package) else {
            continue;
        };
        if name != "yarn" {
            return Err(Refusal::OtherManager {
                package,
                manager: name,
            });
        }
        let Some(want) = Version::parse(&requested) else {
            return Err(Refusal::Invalid {
                package,
                value: format!("{name}@{requested}"),
            });
        };
        let all = installed(layout);
        if let Some(i) = all.iter().find(|i| i.version == want) {
            return Ok(Choice::Pinned {
                package,
                requested,
                version: i.version,
                dir: i.dir.clone(),
            });
        }
        return match all.iter().find(|i| i.version.major == want.major) {
            Some(i) => Ok(Choice::SameMajor {
                package,
                requested,
                version: i.version,
                dir: i.dir.clone(),
            }),
            None => Err(Refusal::NotInstalled { package, requested }),
        };
    }
    let found = tools::discover(layout, Tool::Yarn).map_err(|_| Refusal::NoVersion)?;
    match tools::active(layout, &found)
        .ok()
        .and_then(|a| a.install().cloned())
    {
        Some(i) => Ok(Choice::Active {
            version: i.version,
            dir: i.dir,
        }),
        None => Err(Refusal::NoVersion),
    }
}

/// What the launcher runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub choice: Choice,
    pub node: PathBuf,
    /// The script and the arguments, for `node`.
    pub args: Vec<String>,
    /// The variables to add (only the ones the environment does not have).
    pub env: Vec<(String, String)>,
}

/// What the launcher says to a `self-update`.
pub const REFUSAL: &str = "Yarn is managed by Workbench: use \"wb yarn update\" or \"wb yarn install <version>\" to change versions.";

/// The commands the launcher refuses.
pub const REFUSED: [&str; 3] = ["self-update", "selfupdate", "self-upgrade"];

/// The first `node.exe` of `path` (a `PATH` value), else the active Node of
/// Workbench.
pub fn node_of(layout: &Layout, path: Option<&OsStr>) -> Option<PathBuf> {
    path.into_iter()
        .flat_map(std::env::split_paths)
        .map(|d| d.join("node.exe"))
        .find(|p| p.is_file())
        .or_else(|| {
            let p = layout.node_current_link().join("node.exe");
            p.is_file().then_some(p)
        })
}

/// The version of a `node.exe` of Workbench (a version folder or the
/// `current` junction); `None` for any other Node.
pub fn node_version(layout: &Layout, node: &Path) -> Option<Version> {
    let dir = node.parent()?;
    if let Some(v) = dir
        .file_name()
        .and_then(|n| Tool::Node.parse_folder(&n.to_string_lossy()))
    {
        return Some(v);
    }
    let same = |a: &Path, b: &Path| {
        crate::platform::pathvar::normalize(&a.to_string_lossy())
            == crate::platform::pathvar::normalize(&b.to_string_lossy())
    };
    if same(dir, &layout.node_current_link()) {
        let found = tools::discover(layout, Tool::Node).ok()?;
        return tools::active(layout, &found)
            .ok()?
            .install()
            .map(|i| i.version);
    }
    None
}

/// What `yarn <args>` runs in `cwd`: the error is the message to print.
/// `path` is the `PATH` of the terminal; `has` says whether a variable is
/// already in the environment.
pub fn plan_run(
    layout: &Layout,
    cwd: &Path,
    args: &[String],
    path: Option<&OsStr>,
    has: &dyn Fn(&str) -> bool,
) -> std::result::Result<Launch, String> {
    if args
        .first()
        .is_some_and(|a| REFUSED.iter().any(|r| a.eq_ignore_ascii_case(r)))
    {
        return Err(REFUSAL.to_string());
    }
    let choice = resolve(layout, cwd).map_err(|r| r.message())?;
    let node = node_of(layout, path)
        .ok_or_else(|| "Node is not installed: wb node install lts --apply".to_string())?;
    let major = choice.version().map(|v| v.major);
    if let (Some(v), Some(n)) = (choice.version(), node_version(layout, &node))
        && v.major >= 2
        && n.major < BERRY_MIN_NODE
    {
        return Err(format!(
            "Yarn {v} needs Node 18.12 or newer; this terminal runs Node {n} ({}).",
            node.display()
        ));
    }
    let env = match major {
        Some(m) => run_env(layout, m)
            .into_iter()
            .filter(|(k, _)| !has(k))
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        // A yarnPath (a Yarn 2+ of the project): the global folder of Berry.
        None => run_env(layout, 2)
            .into_iter()
            .filter(|(k, _)| !has(k))
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    };
    let mut all = vec![choice.script().display().to_string()];
    all.extend(args.iter().cloned());
    Ok(Launch {
        choice,
        node,
        args: all,
        env,
    })
}

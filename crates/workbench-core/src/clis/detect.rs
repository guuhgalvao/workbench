//! The copies of a CLI on the PC: the folders of the PATH (the system one,
//! then the user one, the order of a new terminal) and the npm globals of
//! each Node of Workbench. The version is read from a file when it can be;
//! a command runs only when the manifest says it does not go to the network,
//! and with a time limit.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use super::install;
use super::manifest::{Cli, VersionHow};
use crate::layout::Layout;
use crate::platform::env::{self, EnvKey};
use crate::platform::exec::Runner;
use crate::platform::pathvar;

/// Who put it there.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// `bin\<id>` of Workbench.
    Workbench,
    /// An npm, pnpm, Yarn or Bun global (of a Node of Workbench or not).
    Npm,
    /// A folder of the system PATH (an MSI, Program Files).
    System,
    /// A folder of the user (an installer per user, a zip).
    User,
    /// An alias of the Microsoft Store or of WinGet (`WindowsApps`, `Links`).
    Alias,
}

/// One copy found.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: String,
    pub path: PathBuf,
    pub origin: Origin,
    /// `None`: not read (unknown, or a command not run).
    pub version: Option<String>,
    /// In the PATH (a global of another Node is not).
    pub on_path: bool,
    /// The one a new terminal runs.
    pub first: bool,
}

/// What detection reads.
pub struct DetectEnv<'a> {
    pub layout: &'a Layout,
    pub user: &'a EnvKey,
    pub system: &'a EnvKey,
    pub runner: &'a dyn Runner,
    /// Runs the version commands (the ones without network).
    pub run_versions: bool,
}

/// The time a version command may take.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(8);

/// `%NAME%` replaced by `vars` (case ignored); `None` when one is unknown.
pub fn expand(raw: &str, vars: &BTreeMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        let name = &after[..end];
        out.push_str(vars.get(&name.to_uppercase())?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// The variables to expand the PATH with: the user ones, then the process.
pub(super) fn variables(user: &EnvKey) -> BTreeMap<String, String> {
    let mut vars: BTreeMap<String, String> = std::env::vars()
        .map(|(k, v)| (k.to_uppercase(), v))
        .collect();
    for (k, v) in env::list(user).unwrap_or_default() {
        if !v.contains('%') {
            vars.insert(k.to_uppercase(), v);
        }
    }
    vars
}

/// The folders of the PATH, system then user, expanded; relative entries
/// and unknown variables are left out.
pub fn path_folders(user: &EnvKey, system: &EnvKey) -> Vec<(PathBuf, bool)> {
    let vars = variables(user);
    let mut out: Vec<(PathBuf, bool)> = Vec::new();
    for (key, is_system) in [(system, true), (user, false)] {
        let Ok(value) = env::read_path(key) else {
            continue;
        };
        for entry in value.entries() {
            let Some(e) = expand(entry.trim(), &vars) else {
                continue;
            };
            let p = PathBuf::from(e.trim());
            if !p.is_absolute() {
                continue;
            }
            let n = pathvar::normalize(&p.to_string_lossy());
            if out
                .iter()
                .any(|(q, _)| pathvar::normalize(&q.to_string_lossy()) == n)
            {
                continue;
            }
            out.push((p, is_system));
        }
    }
    out
}

/// The global folders of the Node tools of Workbench (each Node version,
/// pnpm, Yarn and Bun), in or out of the PATH.
fn npm_folders(layout: &Layout) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(layout.node_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| e.file_name().to_string_lossy().starts_with("node-v"))
        .map(|e| e.path())
        .collect();
    out.sort();
    out.extend([
        layout.pnpm_global_bin(),
        layout.yarn_global_bin(),
        layout.bun_global_bin(),
    ]);
    out
}

pub(super) fn origin_of(layout: &Layout, cli: &Cli, folder: &Path, from_system: bool) -> Origin {
    let f = folder.to_string_lossy().to_lowercase();
    let npm_dirs = npm_folders(layout);
    if npm_dirs.iter().any(|d| pathvar::is_within(&f, d))
        || f.ends_with(r"\npm")
        || f.contains(r"\node_modules\")
        || folder.join("node_modules").is_dir()
    {
        return Origin::Npm;
    }
    if pathvar::is_within(&f, &install::bin_dir(layout, &cli.id)) {
        return Origin::Workbench;
    }
    if f.contains(r"\microsoft\windowsapps") || f.contains(r"\microsoft\winget\links") {
        return Origin::Alias;
    }
    if from_system {
        Origin::System
    } else {
        Origin::User
    }
}

/// The first line of a file, trimmed.
fn first_line(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let line = text.lines().next()?.trim().trim_start_matches('\u{feff}');
    (!line.is_empty() && line.len() <= 64).then(|| line.to_string())
}

/// `path` relative to `folder`, with `..` resolved by hand (no access to
/// the disk beyond the result).
fn relative(folder: &Path, path: &str) -> PathBuf {
    let mut out = folder.to_path_buf();
    for part in path.split(['\\', '/']) {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out
}

/// Reads the version of the copy `exe`; a command runs with `env` (the
/// variables of the manifest).
pub fn version_of(
    e: &DetectEnv,
    how: &VersionHow,
    exe: &Path,
    env: &[(String, String)],
) -> Option<String> {
    let folder = exe.parent()?;
    match how {
        VersionHow::FileVersion => {
            let (a, b, c, _) = e.runner.file_version(exe).ok()??;
            Some(format!("{a}.{b}.{c}"))
        }
        VersionHow::File { path } => first_line(&relative(folder, path)),
        VersionHow::DistInfo { dir, prefix } => fs::read_dir(relative(folder, dir))
            .ok()?
            .flatten()
            .find_map(|d| {
                let name = d.file_name().to_string_lossy().into_owned();
                let v = name
                    .strip_prefix(prefix.as_str())?
                    .strip_suffix(".dist-info")?;
                Some(v.to_string())
            }),
        VersionHow::Npm { package } => {
            let pj = folder
                .join("node_modules")
                .join(package)
                .join("package.json");
            let text = fs::read_to_string(pj).ok()?;
            let v: serde_json::Value = serde_json::from_str(&text).ok()?;
            v.get("version")?.as_str().map(str::to_string)
        }
        VersionHow::Run(run) => {
            if !e.run_versions {
                return None;
            }
            let out = e
                .runner
                .run_timeout(exe, &run.args, env, VERSION_TIMEOUT)
                .ok()?;
            let re = regex::Regex::new(&run.pattern).ok()?;
            let text = format!("{}\n{}", out.stdout, out.stderr);
            re.captures(&text)?.get(1).map(|m| m.as_str().to_string())
        }
    }
}

/// The copy whose account is read: the one of Workbench (checked at its
/// install), else the one a new terminal runs. The configuration is the
/// same for both.
pub fn account_exe(found: &[Found]) -> Option<PathBuf> {
    found
        .iter()
        .find(|f| f.origin == Origin::Workbench)
        .or_else(|| found.iter().find(|f| f.first))
        .map(|f| f.path.clone())
}

/// Every copy of `cli`, the one a new terminal runs first.
pub fn detect(e: &DetectEnv, cli: &Cli) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let seen = |p: &Path, out: &Vec<Found>| {
        let n = pathvar::normalize(&p.to_string_lossy());
        out.iter()
            .any(|f| pathvar::normalize(&f.path.to_string_lossy()) == n)
    };
    let push = |out: &mut Vec<Found>, folder: &Path, on_path: bool, from_system: bool| {
        for name in &cli.names {
            let exe = folder.join(name);
            // `symlink_metadata`: an alias (a reparse point) counts too.
            if fs::symlink_metadata(&exe).is_err() || seen(&exe, out) {
                continue;
            }
            let first = on_path && !out.iter().any(|f| f.on_path);
            let origin = origin_of(e.layout, cli, folder, from_system);
            let version = match origin {
                // The version of Workbench is the name of its folder.
                Origin::Workbench => install::current(e.layout, cli).map(|i| i.version.to_string()),
                _ => None,
            }
            .or_else(|| {
                cli.version
                    .as_ref()
                    .and_then(|h| version_of(e, h, &exe, cli.run_env()))
            });
            out.push(Found {
                id: cli.id.clone(),
                origin,
                version,
                path: exe,
                on_path,
                first,
            });
            // The first name found in a folder is the one Windows runs there.
            break;
        }
    };
    for (folder, from_system) in path_folders(e.user, e.system) {
        push(&mut out, &folder, true, from_system);
    }
    for folder in npm_folders(e.layout) {
        push(&mut out, &folder, false, false);
    }
    // The one of Workbench out of the PATH, unless its folder was already
    // read (`fly.exe` found there stands for `flyctl.exe`).
    if let Some(entry) = install::path_entry(e.layout, cli) {
        let n = pathvar::normalize(&entry.to_string_lossy());
        let read = out.iter().any(|f| {
            f.path
                .parent()
                .is_some_and(|p| pathvar::normalize(&p.to_string_lossy()) == n)
        });
        if !read {
            push(&mut out, &entry, false, false);
        }
    }
    out
}

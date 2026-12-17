//! The package manager of a Node project and the default one (phase 19).
//!
//! The order that says which manager a folder uses: the `packageManager` of
//! `package.json`, then the lockfiles (`pnpm-lock.yaml`, `yarn.lock`,
//! `bun.lock(b)`, `deno.lock`, and `package-lock.json` last: it is the one
//! that stays behind after an `npm install` by mistake), then a `deno.json`.

use std::path::Path;

use crate::appsettings::{self, PackageManager};
use crate::layout::Layout;
use crate::tools::{self, Tool};

/// The lockfiles of Node projects, in the order that picks the manager.
pub const NODE_LOCKFILES: [(&str, &str); 6] = [
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
    ("deno.lock", "deno"),
    ("package-lock.json", "npm"),
];

/// The manager `package.json` declares (`packageManager`, only a name
/// Workbench knows).
pub fn declared_manager(dir: &Path) -> Option<&'static str> {
    let (name, _) = crate::tools::yarn::package_manager_of(&dir.join("package.json"))?;
    ["pnpm", "yarn", "npm", "bun"]
        .into_iter()
        .find(|m| *m == name)
}

/// The lockfiles of a folder, as (file, manager), in the order of
/// [`NODE_LOCKFILES`].
pub fn lockfiles(dir: &Path) -> Vec<(&'static str, &'static str)> {
    NODE_LOCKFILES
        .iter()
        .filter(|(f, _)| dir.join(f).is_file())
        .copied()
        .collect()
}

/// The managers of more than one lockfile (`bun.lock` and `bun.lockb` are
/// one), when a folder has two or more: the issue `lockfiles-multiple`.
pub fn conflicting_lockfiles(dir: &Path) -> Option<Vec<&'static str>> {
    let found = lockfiles(dir);
    let mut managers: Vec<&str> = found.iter().map(|(_, m)| *m).collect();
    managers.dedup();
    (managers.len() > 1).then(|| found.into_iter().map(|(f, _)| f).collect())
}

/// The Node package manager of a folder: `pnpm`, `yarn`, `npm`, `bun` or
/// `deno`.
pub fn package_manager(dir: &Path) -> Option<&'static str> {
    declared_manager(dir)
        .or_else(|| lockfiles(dir).first().map(|(_, m)| *m))
        .or_else(|| {
            (dir.join("deno.json").is_file() || dir.join("deno.jsonc").is_file()).then_some("deno")
        })
}

/// True when Workbench has this manager (npm comes with Node).
pub fn installed(layout: &Layout, m: PackageManager) -> bool {
    let has = |t: Tool| tools::discover(layout, t).is_ok_and(|f| !f.installs.is_empty());
    match m {
        PackageManager::Npm => true,
        PackageManager::Pnpm => has(Tool::Pnpm),
        PackageManager::Yarn => has(Tool::Yarn),
        PackageManager::Bun => has(Tool::Bun),
    }
}

/// The default manager the user chose (`data\settings.json`), whether it
/// is installed or not; `None`: Automatic.
pub fn chosen_default(layout: &Layout) -> Option<PackageManager> {
    appsettings::load(layout).ok()?.node.package_manager
}

/// The default manager in use: the chosen one when installed, else
/// Automatic (`None`). A manager removed after being chosen is not an
/// error: Automatic takes over, and the Diagnóstico says so.
pub fn effective_default(layout: &Layout) -> Option<PackageManager> {
    chosen_default(layout).filter(|m| installed(layout, *m))
}

/// Automatic (decision of the maintainer, 15/12/2026): the first manager
/// Workbench has of pnpm, Yarn and Bun, in any project with Node; npm, which
/// comes with Node, when there is none. (Deno is not a manager of the
/// creators.)
pub fn automatic(layout: &Layout) -> PackageManager {
    [
        PackageManager::Pnpm,
        PackageManager::Yarn,
        PackageManager::Bun,
    ]
    .into_iter()
    .find(|m| installed(layout, *m))
    .unwrap_or(PackageManager::Npm)
}

/// The manager of a New project: what was asked, else the default, else
/// [`automatic`].
pub fn manager_for_new(layout: &Layout, explicit: Option<PackageManager>) -> PackageManager {
    explicit
        .or_else(|| effective_default(layout))
        .unwrap_or_else(|| automatic(layout))
}

/// The command that starts a script (`dev`, `start`) with a manager.
pub fn script_command(manager: &str, script: &str) -> String {
    match (manager, script) {
        ("npm", "dev") => "npm run dev".into(),
        ("npm", s) => format!("npm {s}"),
        ("deno", s) => format!("deno task {s}"),
        (m, s) => format!("{m} {s}"),
    }
}

/// Chooses the default manager (`None`: Automatic). A manager Workbench
/// does not have is refused.
pub fn set_default(layout: &Layout, m: Option<PackageManager>) -> crate::error::Result<()> {
    if let Some(m) = m
        && !installed(layout, m)
    {
        return Err(crate::error::Error::Service {
            name: "package manager".into(),
            message: format!("{} is not installed", m.key()),
        });
    }
    let mut s = appsettings::load(layout)?;
    s.node.package_manager = m;
    appsettings::save(layout, &s)
}

/// The managers Workbench has, in the order of the screens.
pub fn available(layout: &Layout) -> Vec<PackageManager> {
    PackageManager::ALL
        .into_iter()
        .filter(|m| installed(layout, *m))
        .collect()
}

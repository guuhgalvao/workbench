//! The Yarn checks (phase 19, in the Node group): the versions, the
//! `current` junction, the launchers, the user PATH, the Yarn of
//! `%LOCALAPPDATA%` and the shims of `corepack enable`.

use super::*;
use crate::tools::yarn::{LauncherState, launcher_state};
use crate::tools::{self, Tool};

pub(super) fn check(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    default_manager(l, out);
    corepack_shims(l, out);
    let Ok(found) = tools::discover(l, Tool::Yarn) else {
        return;
    };
    if found.installs.is_empty() {
        return;
    }
    for i in &found.installs {
        if let BuildCheck::VersionMismatch { found: v } = &i.check {
            out.push(
                Finding::new(
                    "yarn-version-mismatch",
                    Severity::Warning,
                    format!("{}: bin\\yarn.js reports version {v}", i.name),
                )
                .subject(&i.name),
            );
        }
    }
    for ig in &found.ignored {
        out.push(
            Finding::new(
                "yarn-ignored-folder",
                Severity::Info,
                format!("bin\\yarn\\{}: ignored ({})", ig.name, ig.reason),
            )
            .subject(&ig.name),
        );
    }
    let link = Tool::Yarn.current_link(l);
    match junction::read(&link) {
        Ok(LinkState::Missing) => out.push(
            Finding::new(
                "yarn-junction-missing",
                Severity::Warning,
                format!("{} does not exist", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Ok(LinkState::Junction(target)) if found.find_by_dir(&target).is_some() => {}
        Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
            Finding::new(
                "yarn-junction-broken",
                Severity::Warning,
                format!(
                    "{} points to {}, which is not a version in bin\\yarn",
                    link.display(),
                    target.display()
                ),
            )
            .subject(target.display().to_string())
            .hint("run: wb yarn use <version>"),
        ),
        Ok(LinkState::NotAJunction) => out.push(
            Finding::new(
                "yarn-junction-broken",
                Severity::Warning,
                format!("{} exists and is not a junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("move it out of the way by hand"),
        ),
        Err(err) => out.push(Finding::new(
            "yarn-junction-broken",
            Severity::Warning,
            err.to_string(),
        )),
    }
    match launcher_state(l) {
        LauncherState::Ours => {}
        LauncherState::Missing => out.push(
            Finding::new(
                "yarn-launcher-missing",
                Severity::Warning,
                format!(
                    "the Yarn launchers (yarn.cmd, yarnpkg.cmd, yarn) are missing in {}",
                    l.yarn_dir().display()
                ),
            )
            .subject(l.yarn_dir().display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        LauncherState::Other => out.push(
            Finding::new(
                "yarn-launcher-other",
                Severity::Warning,
                format!(
                    "a Yarn launcher in {} was not written by Workbench (it may not pick the version of each project)",
                    l.yarn_dir().display()
                ),
            )
            .subject(l.yarn_dir().display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
    }
    let user_path = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    for dir in [l.yarn_dir(), l.yarn_global_bin()] {
        if pathvar::position(&user_path, &dir).is_none() {
            out.push(
                Finding::new(
                    "yarn-path-missing",
                    Severity::Warning,
                    format!("user PATH does not have {}", dir.display()),
                )
                .subject(dir.display().to_string())
                .fixes(&[Fix::Integrate]),
            );
        }
    }
    // The global folder of the Yarn of the system (`yarn global add`):
    // outside Workbench, never touched; only a note.
    let ours = pathvar::normalize(&l.root.to_string_lossy());
    let appdata = user_path.iter().find(|entry| {
        let n = pathvar::normalize(entry);
        n.ends_with(r"\yarn\bin")
            && !n.starts_with(&ours)
            && (n.contains(r"\appdata\local\") || n.starts_with(r"%localappdata%\"))
    });
    if let Some(entry) = appdata {
        out.push(
            Finding::new(
                "yarn-appdata-leftover",
                Severity::Info,
                format!(
                    "user PATH has {entry}, the global folder of the Yarn of the system (the globals of Workbench are in {})",
                    l.yarn_global_bin().display()
                ),
            )
            .subject(entry),
        );
    }
}

/// Shims of `corepack enable` (yarn.cmd, pnpm.cmd) inside a Node version:
/// Workbench never creates them, and `bin\yarn` comes first anyway.
fn corepack_shims(l: &Layout, out: &mut Vec<Finding>) {
    let Ok(node) = tools::discover(l, Tool::Node) else {
        return;
    };
    for i in &node.installs {
        let shims: Vec<&str> = ["yarn.cmd", "yarnpkg.cmd", "pnpm.cmd", "pnpx.cmd"]
            .into_iter()
            .filter(|s| i.dir.join(s).is_file())
            .collect();
        if !shims.is_empty() {
            out.push(
                Finding::new(
                    "node-corepack-shims",
                    Severity::Info,
                    format!(
                        "{} has the shims of corepack enable ({}); Workbench runs its own Yarn and pnpm first",
                        i.name,
                        shims.join(", ")
                    ),
                )
                .subject(&i.name),
            );
        }
    }
}

/// The default package manager chosen (phase 19) that Workbench no longer
/// has: Automatic is used meanwhile. Only a hint: the choice is the user's.
fn default_manager(l: &Layout, out: &mut Vec<Finding>) {
    use crate::projects::manager;
    let Some(m) = manager::chosen_default(l) else {
        return;
    };
    if manager::installed(l, m) {
        return;
    }
    out.push(
        Finding::new(
            "node-manager-missing",
            Severity::Warning,
            format!(
                "the default package manager is {}, which is not installed: Automatic is used",
                m.key()
            ),
        )
        .subject(m.key())
        .hint("run: wb node manager auto --apply (or install it again)"),
    );
}

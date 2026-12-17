//! The Bun and Deno checks (phase 19, in the Node group): the versions, the
//! `current` junction, the user PATH, the user variables and a program that
//! no longer is the one that was installed (`bun upgrade`, `deno upgrade`).

use super::python::env_findings;
use super::*;
use crate::tools::seal::{self, Sealed};
use crate::tools::{self, Tool};

pub(super) fn check(e: &DoctorEnv, out: &mut Vec<Finding>) {
    for t in [Tool::Bun, Tool::Deno] {
        check_tool(e, t, out);
    }
}

fn check_tool(e: &DoctorEnv, t: Tool, out: &mut Vec<Finding>) {
    let l = e.layout;
    let key = t.key();
    let c = if t == Tool::Bun { &BUN } else { &DENO };
    let Ok(found) = tools::discover(l, t) else {
        return;
    };
    if found.installs.is_empty() {
        return;
    }
    for i in &found.installs {
        if let BuildCheck::VersionMismatch { found: v } = &i.check {
            out.push(
                Finding::new(
                    c.version_mismatch,
                    Severity::Warning,
                    format!("{}: {} reports version {v}", i.name, t.exe()),
                )
                .subject(&i.name),
            );
        }
    }
    for ig in &found.ignored {
        out.push(
            Finding::new(
                c.ignored_folder,
                Severity::Info,
                format!("bin\\{key}\\{}: ignored ({})", ig.name, ig.reason),
            )
            .subject(&ig.name),
        );
    }
    let link = t.current_link(l);
    match junction::read(&link) {
        Ok(LinkState::Missing) => out.push(
            Finding::new(
                c.junction_missing,
                Severity::Warning,
                format!("{} does not exist", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Ok(LinkState::Junction(target)) if found.find_by_dir(&target).is_some() => {}
        Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
            Finding::new(
                c.junction_broken,
                Severity::Warning,
                format!(
                    "{} points to {}, which is not a version in bin\\{key}",
                    link.display(),
                    target.display()
                ),
            )
            .subject(target.display().to_string())
            .hint(format!("run: wb {} use <version>", t.cli())),
        ),
        Ok(LinkState::NotAJunction) => out.push(
            Finding::new(
                c.junction_broken,
                Severity::Warning,
                format!("{} exists and is not a junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("move it out of the way by hand"),
        ),
        Err(err) => out.push(Finding::new(
            c.junction_broken,
            Severity::Warning,
            err.to_string(),
        )),
    }
    let user_path = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    let dirs = if t == Tool::Bun {
        [l.bun_current_link(), l.bun_global_bin()]
    } else {
        [l.deno_current_link(), l.deno_global_bin()]
    };
    for dir in dirs {
        if pathvar::position(&user_path, &dir).is_none() {
            out.push(
                Finding::new(
                    c.path_missing,
                    Severity::Warning,
                    format!("user PATH does not have {}", dir.display()),
                )
                .subject(dir.display().to_string())
                .fixes(&[Fix::Integrate]),
            );
        }
    }
    let vars = if t == Tool::Bun {
        tools::bun::env_vars(l)
    } else {
        tools::deno::env_vars(l)
    };
    let (missing, other) = if t == Tool::Bun {
        ("bun-env-missing", "bun-env-other")
    } else {
        ("deno-env-missing", "deno-env-other")
    };
    env_findings(e, vars, (missing, other), out);
    // The active version: is its program the one that was installed?
    if let Ok(active) = tools::active(l, &found)
        && let Some(i) = active.install()
        && let Sealed::Modified { .. } = seal::verify(&i.dir, t.exe())
    {
        out.push(
            Finding::new(
                c.modified,
                Severity::Warning,
                format!(
                    "{} of {} is not the program that was installed (an upgrade of its own?)",
                    t.exe(),
                    i.name
                ),
            )
            .subject(&i.name)
            .hint(format!(
                "use another version, then remove this one and install it again: wb {0} use / remove / install",
                t.cli()
            )),
        );
    }
}

/// The finding codes of a tool (they are `'static`).
struct Codes {
    version_mismatch: &'static str,
    ignored_folder: &'static str,
    junction_missing: &'static str,
    junction_broken: &'static str,
    path_missing: &'static str,
    modified: &'static str,
}

const BUN: Codes = Codes {
    version_mismatch: "bun-version-mismatch",
    ignored_folder: "bun-ignored-folder",
    junction_missing: "bun-junction-missing",
    junction_broken: "bun-junction-broken",
    path_missing: "bun-path-missing",
    modified: "bun-modified",
};

const DENO: Codes = Codes {
    version_mismatch: "deno-version-mismatch",
    ignored_folder: "deno-ignored-folder",
    junction_missing: "deno-junction-missing",
    junction_broken: "deno-junction-broken",
    path_missing: "deno-path-missing",
    modified: "deno-modified",
};

//! The Node checks: the versions, the junction, nvm and the PATH.

use super::*;

/// Node and pnpm, when installed (see [`Check::Node`]).
pub(super) fn check_node(e: &DoctorEnv, out: &mut Vec<Finding>) {
    use crate::tools::{self, Tool};
    let l = e.layout;
    let node = tools::discover(l, Tool::Node).unwrap_or_else(|_| tools::Found {
        tool: Tool::Node,
        installs: Vec::new(),
        ignored: Vec::new(),
    });
    let pnpm = tools::discover(l, Tool::Pnpm).ok();
    let has_pnpm = pnpm.as_ref().is_some_and(|f| !f.installs.is_empty());
    if node.installs.is_empty() && !has_pnpm {
        return;
    }
    // A new Windows keeps `npm.ps1` (and the `.ps1` of every global) from
    // running in PowerShell. Changing the policy is up to the person: the
    // command is in the hint; the terminals of the app run with it already.
    if l.is_real()
        && !node.installs.is_empty()
        && let Some(policy) = crate::shell::scripts_blocked()
    {
        out.push(
            Finding::new(
                "node-scripts-blocked",
                Severity::Warning,
                format!(
                    "the execution policy of PowerShell is {policy}: npm.ps1 and the .ps1 of the globals do not run"
                ),
            )
            .subject(&policy)
            .hint("Set-ExecutionPolicy -Scope CurrentUser RemoteSigned"),
        );
    }
    let user_path = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    for (t, found) in [(Tool::Node, Some(&node)), (Tool::Pnpm, pnpm.as_ref())] {
        let Some(found) = found.filter(|f| !f.installs.is_empty()) else {
            continue;
        };
        let p = t.key();
        for i in &found.installs {
            if let BuildCheck::VersionMismatch { found: v } = &i.check {
                out.push(
                    Finding::new(
                        if t == Tool::Node {
                            "node-version-mismatch"
                        } else {
                            "pnpm-version-mismatch"
                        },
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
                    if t == Tool::Node {
                        "node-ignored-folder"
                    } else {
                        "pnpm-ignored-folder"
                    },
                    Severity::Info,
                    format!("bin\\{p}\\{}: ignored ({})", ig.name, ig.reason),
                )
                .subject(&ig.name),
            );
        }
        let link = t.current_link(l);
        let use_hint = format!("run: wb {p} use <version>");
        let (missing, broken) = if t == Tool::Node {
            ("node-junction-missing", "node-junction-broken")
        } else {
            ("pnpm-junction-missing", "pnpm-junction-broken")
        };
        let sev = if t == Tool::Node {
            Severity::Error
        } else {
            Severity::Warning
        };
        match junction::read(&link) {
            Ok(LinkState::Missing) => out.push(
                Finding::new(missing, sev, format!("{} does not exist", link.display()))
                    .subject(link.display().to_string())
                    .fixes(&[Fix::Integrate]),
            ),
            Ok(LinkState::Junction(target)) if found.find_by_dir(&target).is_some() => {}
            Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
                Finding::new(
                    broken,
                    sev,
                    format!(
                        "{} points to {}, which is not a version in bin\\{p}",
                        link.display(),
                        target.display()
                    ),
                )
                .subject(target.display().to_string())
                .hint(use_hint),
            ),
            Ok(LinkState::NotAJunction) => out.push(
                Finding::new(
                    broken,
                    sev,
                    format!("{} exists and is not a junction", link.display()),
                )
                .subject(link.display().to_string())
                .hint("move it out of the way by hand"),
            ),
            Err(err) => out.push(Finding::new(broken, sev, err.to_string())),
        }
    }
    if !node.installs.is_empty() {
        let current = l.node_current_link();
        match pathvar::position(&user_path, &current) {
            None => out.push(
                Finding::new(
                    "node-path-missing",
                    Severity::Error,
                    format!("user PATH does not have {}", current.display()),
                )
                .subject(current.display().to_string())
                .fixes(&[Fix::Integrate]),
            ),
            Some(pos) => {
                for entry in &user_path[..pos] {
                    if has_node_exe(entry) {
                        out.push(
                            Finding::new(
                                "node-path-shadowed",
                                Severity::Warning,
                                format!(
                                    "user PATH has {entry} (with node.exe) before {}",
                                    current.display()
                                ),
                            )
                            .subject(entry),
                        );
                    }
                }
            }
        }
        let mut leftovers: Vec<String> = [l.nvm_dir(), l.nvm_symlink()]
            .iter()
            .filter(|p| std::fs::symlink_metadata(p).is_ok())
            .map(|p| p.display().to_string())
            .collect();
        for v in crate::tools::nvm::VARS {
            if env::read(&e.user, v).ok().flatten().is_some() {
                leftovers.push(format!("{v} (user)"));
            }
        }
        if !leftovers.is_empty() {
            out.push(
                Finding::new(
                    "node-nvm-leftover",
                    Severity::Warning,
                    format!("nvm-windows is still here: {}", leftovers.join(", ")),
                )
                .subject(leftovers.join(", "))
                .fixes(&[Fix::MigrateNvm]),
            );
        }
        let system_vars: Vec<&str> = crate::tools::nvm::VARS
            .into_iter()
            .filter(|v| env::read(&e.system, v).ok().flatten().is_some())
            .collect();
        if !system_vars.is_empty() {
            out.push(
                Finding::new(
                    "system-path-nvm-vars",
                    Severity::Warning,
                    format!(
                        "the system environment has {} of nvm-windows",
                        system_vars.join(" and ")
                    ),
                )
                .subject(system_vars.join(", "))
                .hint(format!(
                    "remove them in an elevated PowerShell (see {})",
                    crate::tools::nvm::SYSTEM_SCRIPT
                )),
            );
        }
    }
    if has_pnpm {
        for dir in [l.pnpm_current_link(), l.pnpm_global_bin()] {
            if pathvar::position(&user_path, &dir).is_none() {
                out.push(
                    Finding::new(
                        "pnpm-path-missing",
                        Severity::Warning,
                        format!("user PATH does not have {}", dir.display()),
                    )
                    .subject(dir.display().to_string())
                    .fixes(&[Fix::Integrate]),
                );
            }
        }
        for (old, _) in l.obsolete_integration_entries() {
            if pathvar::position(&user_path, &old).is_some() {
                out.push(
                    Finding::new(
                        "pnpm-path-obsolete",
                        Severity::Warning,
                        format!(
                            "user PATH has {}, which pnpm no longer uses (it wants {})",
                            old.display(),
                            l.pnpm_global_bin().display()
                        ),
                    )
                    .subject(old.display().to_string())
                    .fixes(&[Fix::Integrate]),
                );
            }
        }
        for (name, want) in crate::tools::pnpm::env_vars(l) {
            let want = want.display().to_string();
            match env::read(&e.user, name) {
                Ok(None) => out.push(
                    Finding::new(
                        "pnpm-env-missing",
                        Severity::Warning,
                        format!("{name} is not set (expected {want})"),
                    )
                    .subject(name)
                    .fixes(&[Fix::Integrate]),
                ),
                // The place of before phase 16: `layout-old` takes it.
                Ok(Some(v))
                    if crate::integration::layout_migrate::is_old_value(
                        l,
                        Path::new(&want),
                        &v.raw,
                    ) => {}
                Ok(Some(v)) if pathvar::normalize(&v.raw) != pathvar::normalize(&want) => out.push(
                    Finding::new(
                        "pnpm-env-other",
                        Severity::Warning,
                        format!("{name} is {} (expected {want})", v.raw),
                    )
                    .subject(name)
                    .fixes(&[Fix::Integrate]),
                ),
                _ => {}
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let legacy = Path::new(&local).join("pnpm");
            if pathvar::position(&user_path, &legacy).is_some()
                || pathvar::position(&user_path, Path::new(r"%LOCALAPPDATA%\pnpm")).is_some()
            {
                out.push(
                    Finding::new(
                        "pnpm-legacy-path",
                        Severity::Warning,
                        format!(
                            "user PATH still has the stand-alone pnpm folder {}",
                            legacy.display()
                        ),
                    )
                    .subject(legacy.display().to_string())
                    .fixes(&[Fix::MigrateNvm]),
                );
            }
        }
    }
}

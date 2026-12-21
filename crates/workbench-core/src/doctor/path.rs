//! The PATH checks: the user PATH and what the system PATH puts in front.

use super::*;

/// The elevated script that removes PHP and Composer from the system PATH.
pub const SYSTEM_PATH_SCRIPT: &str = "wb admin run system-path-php --apply";

pub(super) fn system_path_findings(layout: &Layout, system: &EnvKey) -> Vec<Finding> {
    let conflicts = match system_path_conflicts(layout, system) {
        Ok(c) => c,
        Err(err) => {
            return vec![Finding::new(
                "system-path-unreadable",
                Severity::Warning,
                err.to_string(),
            )];
        }
    };
    conflicts
        .into_iter()
        .map(|c| match c.kind {
            ConflictKind::Php => Finding::new(
                "system-path-php",
                Severity::Error,
                format!(
                    "system PATH has a PHP entry: {} (it wins over bin\\php\\current in the user PATH)",
                    c.entry
                ),
            )
            .subject(&c.entry)
            .hint(format!(
                "remove it from the system PATH with: {SYSTEM_PATH_SCRIPT}"
            )),
            ConflictKind::Composer => Finding::new(
                "system-path-composer",
                Severity::Error,
                format!("system PATH has the old Composer folder: {}", c.entry),
            )
            .subject(&c.entry)
            .hint(format!(
                "remove it from the system PATH with: {SYSTEM_PATH_SCRIPT}"
            )),
            ConflictKind::Node => Finding::new(
                "system-path-node",
                Severity::Error,
                format!(
                    "system PATH has a Node entry: {} (it wins over bin\\node\\current in the user PATH)",
                    c.entry
                ),
            )
            .subject(&c.entry)
            .hint(format!(
                "remove it from the system PATH with: {}",
                crate::tools::nvm::SYSTEM_SCRIPT
            )),
            ConflictKind::Git => Finding::new(
                "system-path-git",
                Severity::Warning,
                format!(
                    "system PATH has the Git of the system: {} (it wins over bin\\git\\current\\cmd in the user PATH)",
                    c.entry
                ),
            )
            .subject(&c.entry)
            .hint(format!(
                "take it out of the system PATH with: {}",
                crate::tools::git::SYSTEM_SCRIPT
            )),
            ConflictKind::Java => Finding::new(
                "system-path-java",
                Severity::Warning,
                format!(
                    "system PATH has the Java of the system: {} (it wins over bin\\java\\current\\bin in the user PATH)",
                    c.entry
                ),
            )
            .subject(&c.entry)
            .hint(format!(
                "take it out of the system PATH with: {}",
                crate::tools::java::SYSTEM_SCRIPT
            )),
            ConflictKind::Yarn => Finding::new(
                "system-path-yarn",
                Severity::Warning,
                format!(
                    "system PATH has the Yarn of the system: {} (it wins over bin\\yarn in the user PATH)",
                    c.entry
                ),
            )
            .subject(&c.entry)
            .hint(format!(
                "take it out of the system PATH with: {}",
                crate::tools::yarn::SYSTEM_SCRIPT
            )),
        })
        .collect()
}

/// The other copies of a managed CLI in the PATH (phase 25): one before the
/// entry of Workbench is the one a terminal runs (`cli-shadowed`); one after
/// it is not used, and stays as it is (`cli-other-copy`: the flyctl of
/// `.fly\bin`, the kubectl of Docker Desktop).
fn other_copies(e: &DoctorEnv, cli: &crate::clis::Cli, ours: &Path, out: &mut Vec<Finding>) {
    let folders = crate::clis::detect::path_folders(&e.user, &e.system);
    let ours_n = pathvar::normalize(&ours.to_string_lossy());
    let Some(pos) = folders
        .iter()
        .position(|(f, _)| pathvar::normalize(&f.to_string_lossy()) == ours_n)
    else {
        return;
    };
    for (i, (folder, _)) in folders.iter().enumerate() {
        if i == pos || pathvar::is_within(&folder.to_string_lossy(), &e.layout.root) {
            continue;
        }
        let Some(name) = cli.names.iter().find(|n| folder.join(n).is_file()) else {
            continue;
        };
        let place = folder.display();
        let copy = folder.join(name).display().to_string();
        out.push(if i < pos {
            Finding::new(
                "cli-shadowed",
                Severity::Warning,
                format!("{place} has {name}, found before {}", ours.display()),
            )
            .subject(copy)
            .hint("take that folder out of the PATH, or uninstall that copy")
        } else {
            Finding::new(
                "cli-other-copy",
                Severity::Info,
                format!(
                    "{place} also has {name}; the one of Workbench comes first, and this one stays as it is"
                ),
            )
            .subject(copy)
        });
    }
}

pub(super) fn check_user_path(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let value = match env::read_path(&e.user) {
        Ok(v) => v,
        Err(err) => {
            out.push(Finding::new(
                "user-path-unreadable",
                Severity::Error,
                err.to_string(),
            ));
            return;
        }
    };
    let entries = value.entries();
    let current = e.layout.current_link();
    let php = crate::php::discovery::discover(e.layout).is_ok_and(|d| !d.installs.is_empty());
    match pathvar::position(&entries, &current) {
        None if !php => {}
        None => out.push(
            Finding::new(
                "user-path-missing-current",
                Severity::Error,
                format!("user PATH does not have {}", current.display()),
            )
            .subject(current.display().to_string())
            .fixes(&[Fix::AddCurrentToUserPath, Fix::Integrate]),
        ),
        Some(pos) => {
            for entry in &entries[..pos] {
                if has_php_exe(entry) {
                    out.push(
                        Finding::new(
                            "user-path-shadowed",
                            Severity::Warning,
                            format!(
                                "user PATH has {entry} (with php.exe) before {}",
                                current.display()
                            ),
                        )
                        .subject(entry),
                    );
                }
            }
        }
    }
    for (code, dir) in [
        ("user-path-missing-composer", e.layout.composer_dir()),
        (
            "user-path-missing-composer-vendor",
            e.layout.composer_vendor_bin(),
        ),
        ("user-path-missing-wb", e.layout.wb_dir()),
    ] {
        if pathvar::position(&entries, &dir).is_none() {
            out.push(
                Finding::new(
                    code,
                    Severity::Warning,
                    format!("user PATH does not have {}", dir.display()),
                )
                .subject(dir.display().to_string())
                .fixes(&[Fix::Integrate]),
            );
        }
    }
    // An app copied without its CLI (the release zip has both).
    if e.layout.workbench_exe().is_file() && !e.layout.wb_dir().join("wb.exe").is_file() {
        out.push(
            Finding::new(
                "wb-missing",
                Severity::Warning,
                format!("{} has no wb.exe", e.layout.wb_dir().display()),
            )
            .subject(e.layout.wb_dir().display().to_string()),
        );
    }
    // The managed CLIs (phase 25): each with it installed.
    for cli in crate::clis::managed() {
        let (Some(dir), Some(m)) = (crate::clis::path_entry(e.layout, cli), &cli.managed) else {
            continue;
        };
        let installed = crate::clis::installed(e.layout, cli);
        if installed.is_empty() {
            continue;
        }
        match crate::clis::current(e.layout, cli) {
            None => out.push(
                Finding::new(
                    "cli-current-missing",
                    Severity::Warning,
                    format!(
                        "{} has no current junction to {}",
                        cli.id, installed[0].name
                    ),
                )
                .subject(cli.id.clone()),
            ),
            Some(cur) if m.seal => {
                let at = match &m.inner {
                    Some(inner) => cur.dir.join(inner),
                    None => cur.dir.clone(),
                };
                if matches!(
                    crate::tools::seal::verify(&at, &m.exe),
                    crate::tools::seal::Sealed::Modified { .. }
                ) {
                    out.push(
                        Finding::new(
                            "cli-modified",
                            Severity::Warning,
                            format!("{} of {} changed after the install", m.exe, cur.name),
                        )
                        .subject(cli.id.clone()),
                    );
                }
            }
            Some(_) => {}
        }
        if pathvar::position(&entries, &dir).is_none() {
            out.push(
                Finding::new(
                    "cli-path-missing",
                    Severity::Warning,
                    format!("user PATH does not have {}", dir.display()),
                )
                .subject(cli.id.clone())
                .fixes(&[Fix::Integrate]),
            );
        } else {
            other_copies(e, cli, &dir, out);
        }
    }
    // Git (phase 18): only when Workbench has one.
    let git = e.layout.git_cmd_dir();
    let has_git = crate::tools::discover(e.layout, crate::tools::Tool::Git)
        .is_ok_and(|f| !f.installs.is_empty());
    if has_git && pathvar::position(&entries, &git).is_none() {
        out.push(
            Finding::new(
                "user-path-missing-git",
                Severity::Warning,
                format!("user PATH does not have {}", git.display()),
            )
            .subject(git.display().to_string())
            .fixes(&[Fix::Integrate]),
        );
    }
}

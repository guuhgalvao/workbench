//! The SQLite checks (phase 21). Group "SQLite", only with a version of
//! Workbench installed: the `current` junction, the user PATH and a
//! `sqlite3` of the system PATH that wins in a new terminal (a note: the
//! Workbench runs its own by its full path). In the PHP profile group: the
//! `pdo_sqlite` and `sqlite3` extensions of each build.

use super::*;
use crate::php::overrides;
use crate::platform::pathvar;
use crate::tools::{self, Tool};

pub(super) fn check(e: &DoctorEnv, found_php: &Discovery, out: &mut Vec<Finding>) {
    check_php_extensions(e, found_php, out);
    let l = e.layout;
    let Ok(found) = tools::discover(l, Tool::Sqlite) else {
        return;
    };
    if found.installs.is_empty() {
        return;
    }
    let link = Tool::Sqlite.current_link(l);
    match junction::read(&link) {
        Ok(LinkState::Missing) => out.push(
            Finding::new(
                "sqlite-junction-missing",
                Severity::Warning,
                format!("{} does not exist", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Ok(LinkState::Junction(target)) if found.find_by_dir(&target).is_some() => {}
        Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
            Finding::new(
                "sqlite-junction-broken",
                Severity::Warning,
                format!(
                    "{} points to {}, which is not a version in bin\\sqlite",
                    link.display(),
                    target.display()
                ),
            )
            .subject(target.display().to_string())
            .hint("run: wb sqlite use <version>"),
        ),
        Ok(LinkState::NotAJunction) => out.push(
            Finding::new(
                "sqlite-junction-broken",
                Severity::Warning,
                format!("{} exists and is not a junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("move it out of the way by hand"),
        ),
        Err(err) => out.push(Finding::new(
            "sqlite-junction-broken",
            Severity::Warning,
            err.to_string(),
        )),
    }
    let user = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    if pathvar::position(&user, &link).is_none() {
        out.push(
            Finding::new(
                "sqlite-not-in-path",
                Severity::Warning,
                format!("user PATH does not have {}", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[Fix::Integrate]),
        );
    }
    check_system_path(e, out);
}

/// A `sqlite3.exe` in a folder of the system PATH comes before the user PATH
/// in a new terminal. Nothing is changed: the Android `platform-tools` also
/// holds `adb`.
fn check_system_path(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let Ok(system) = env::read_path(&e.system) else {
        return;
    };
    for entry in system.entries() {
        let folder = entry.trim();
        if folder.is_empty() || folder.contains('%') {
            continue;
        }
        let exe = std::path::Path::new(folder).join("sqlite3.exe");
        if exe.starts_with(&e.layout.root) || !exe.is_file() {
            continue;
        }
        let bits = match tools::sqlite::pe_machine(&exe) {
            Ok(Some(0x014c)) => " (32-bit)",
            Ok(Some(0x8664)) => " (64-bit)",
            _ => "",
        };
        out.push(
            Finding::new(
                "sqlite-system-shadowed",
                Severity::Info,
                format!(
                    "the system PATH has {folder} with a sqlite3.exe{bits}: it wins in a new terminal; Workbench runs its own by its full path"
                ),
            )
            .subject(folder),
        );
    }
}

/// `pdo_sqlite` and `sqlite3`, on in the effective profile and present in the
/// `ext` folder of each build.
fn check_php_extensions(e: &DoctorEnv, found: &Discovery, out: &mut Vec<Finding>) {
    let Ok(base) = profile::load(&e.layout.profile_path()) else {
        // A missing or broken profile is another finding.
        return;
    };
    for i in &found.installs {
        if !i.build.is_supported() {
            continue;
        }
        let Ok(effective) = overrides::effective_for(e.layout, base.clone(), i) else {
            continue;
        };
        let (off, missing) = crate::db::sqlite::php_extensions(&effective.profile, &i.dir);
        if !off.is_empty() {
            let command = crate::db::sqlite::turn_on_command(&base, &i.build.version, off[0]);
            out.push(
                Finding::new(
                    "php-sqlite-off",
                    Severity::Info,
                    format!(
                        "{}: the profile does not turn on {}",
                        i.name,
                        off.join(", ")
                    ),
                )
                .subject(&i.name)
                .hint(format!("run: {command}")),
            );
        }
        if !missing.is_empty() {
            out.push(
                Finding::new(
                    "php-sqlite-dll-missing",
                    Severity::Warning,
                    format!(
                        "{}: ext\\php_{}.dll not found",
                        i.name,
                        missing.join(".dll, ext\\php_")
                    ),
                )
                .subject(&i.name),
            );
        }
    }
}

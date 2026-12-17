//! Composer (phase 18), a group of its own:
//!
//! - `composer-missing` (a note: no Composer at all);
//! - `composer-unmanaged` (only the loose `composer.phar` of before phase 18;
//!   the fix is `wb composer migrate`);
//! - `composer-current-missing` (versions installed, no `current` junction)
//!   and `composer-current-broken` (the junction points nowhere);
//! - `composer-launcher-other` (the launchers in `bin\composer` are not the
//!   ones that refuse `self-update`);
//! - `composer-modified` (the phar of the active version is not the one that
//!   was verified: a `self-update` or a change behind Workbench's back).

use super::{DoctorEnv, Finding, Fix, Severity};
use crate::platform::junction::{self, LinkState};
use crate::tools::Tool;
use crate::tools::composer::{
    Integrity, LauncherState, Standing, launcher_state, standing, verify_current,
};

pub(super) fn check(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    let link = Tool::Composer.current_link(l);
    if let Ok(LinkState::NotAJunction | LinkState::Dangling(_)) = junction::read(&link) {
        out.push(
            Finding::new(
                "composer-current-broken",
                Severity::Error,
                format!("{} is not a working junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("run: wb composer use <version> --apply"),
        );
        return;
    }
    match standing(l) {
        Err(err) => out.push(Finding::new(
            "composer-current-broken",
            Severity::Warning,
            err.to_string(),
        )),
        // Composer is optional: not having it is not a finding.
        Ok(Standing::Missing) => {}
        Ok(Standing::Unmanaged) => out.push(
            Finding::new(
                "composer-unmanaged",
                Severity::Warning,
                format!(
                    "{} is a loose file: Workbench does not manage its version",
                    crate::tools::composer::legacy_phar(l).display()
                ),
            )
            .subject(crate::tools::composer::legacy_phar(l).display().to_string())
            .fixes(&[Fix::MigrateComposer]),
        ),
        Ok(Standing::NoCurrent) => out.push(
            Finding::new(
                "composer-current-missing",
                Severity::Warning,
                format!("{} is missing", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Ok(Standing::Managed) => {
            if launcher_state(l) != LauncherState::Ours {
                out.push(
                    Finding::new(
                        "composer-launcher-other",
                        Severity::Warning,
                        "the composer launchers in bin\\composer are not Workbench's (they do not refuse self-update)",
                    )
                    .subject(l.composer_dir().display().to_string())
                    .hint("run: wb composer use <version> --apply (the old launchers are saved first)"),
                );
            }
            if let Ok(Integrity::Modified { version, .. }) = verify_current(l) {
                out.push(
                    Finding::new(
                        "composer-modified",
                        Severity::Warning,
                        format!("the composer.phar of {version} is not the one that was verified"),
                    )
                    .subject(version)
                    .hint(
                        "use another version, then remove this one and install it again: wb composer use / remove / install",
                    ),
                );
            }
        }
    }
}

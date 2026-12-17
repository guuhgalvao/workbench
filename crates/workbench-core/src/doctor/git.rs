//! Git (phase 18), a group of its own:
//!
//! - `git-missing` (a note: Workbench has no Git of its own);
//! - `git-current-broken` and `git-current-missing` (the `bin\git\current`
//!   junction);
//! - `git-system-config-missing` (the `etc\git\gitconfig` or the `[include]`
//!   of it in the Git of Workbench is gone);
//! - `system-path-git` (the Git of the system comes before the one of Workbench:
//!   reported with the system PATH findings, see `integration::system_path`);
//! - `git-identity-missing` and `git-ssh-agent-off` (the user's `.gitconfig`,
//!   read only; they point to the Git page and never write there);
//! - `git-update-available` (a newer Git is in the catalog read last time;
//!   nothing is downloaded to check).
//!
//! `user-path-missing-git` comes with the user PATH findings.

use super::{DoctorEnv, Finding, Severity};
use crate::platform::junction::{self, LinkState};
use crate::tools::git;
use crate::tools::{self, Tool};

pub(super) fn check(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    let link = Tool::Git.current_link(l);
    if let Ok(LinkState::NotAJunction | LinkState::Dangling(_)) = junction::read(&link) {
        out.push(
            Finding::new(
                "git-current-broken",
                Severity::Error,
                format!("{} is not a working junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("run: wb integrate --apply (or wb git update --apply)"),
        );
        return;
    }
    let found = match tools::discover(l, Tool::Git) {
        Ok(f) => f,
        Err(err) => {
            out.push(Finding::new(
                "git-current-broken",
                Severity::Warning,
                err.to_string(),
            ));
            return;
        }
    };
    // Git is optional: not having it is not a finding.
    let Some(only) = found.installs.first() else {
        return;
    };
    if !matches!(junction::read(&link), Ok(LinkState::Junction(_))) {
        out.push(
            Finding::new(
                "git-current-missing",
                Severity::Warning,
                format!("{} is missing", link.display()),
            )
            .subject(link.display().to_string())
            .fixes(&[super::Fix::Integrate]),
        );
    }
    if !l.git_config().is_file() || !git::has_include(l, &only.dir) {
        out.push(
            Finding::new(
                "git-system-config-missing",
                Severity::Warning,
                format!(
                    "the Git of Workbench does not include {}",
                    l.git_config().display()
                ),
            )
            .subject(l.git_config().display().to_string())
            .hint("run: wb git repair --apply")
            .fixes(&[super::Fix::RepairGit]),
        );
    }
    check_user(e, out);
    if let Some(newer) = git::newer_in_cache(l, &only.version) {
        out.push(
            Finding::new(
                "git-update-available",
                Severity::Info,
                format!("Git {newer} is available (installed: {})", only.version),
            )
            .subject(newer.to_string())
            .hint("run: wb git update --apply"),
        );
    }
}

/// The identity and the SSH agent, from the user's `.gitconfig` (read only).
fn check_user(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let Some(global) = e.git_global else { return };
    let text = std::fs::read_to_string(global).unwrap_or_default();
    let entries = crate::git::entries(&text);
    let has = |key: &str| {
        entries
            .iter()
            .any(|x| x.section == "user" && x.key == key && !x.value.is_empty())
    };
    if !has("name") || !has("email") {
        out.push(
            Finding::new(
                "git-identity-missing",
                Severity::Warning,
                "Git has no user.name or user.email: commits would not have an author",
            )
            .subject(global.display().to_string())
            .hint("open the Git page, or: wb git config set user.name <name> --apply"),
        );
    }
    let windows_ssh = entries
        .iter()
        .rev()
        .find(|x| x.section == "core" && x.key == "sshcommand")
        .is_some_and(|x| crate::git::is_windows_ssh(&x.value));
    if windows_ssh && !crate::git::agent_status().running {
        out.push(
            Finding::new(
                "git-ssh-agent-off",
                Severity::Warning,
                "core.sshCommand uses the OpenSSH of Windows, but its ssh-agent service is not running",
            )
            .hint("run wb admin run ssh-agent --apply, or take core.sshCommand out in the Git page"),
        );
    }
}

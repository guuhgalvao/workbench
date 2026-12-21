//! Environment checks behind `wb doctor`. Read-only.

mod composer;
mod conflicts;
mod git;
mod java;
mod postgres;
mod python;
mod runtimes;
mod services;
mod sqlite;
mod web;
mod yarn;
pub use conflicts::{
    FileHost, Host, OwnerKind, SERVICE_SCRIPT, WindowsHost, classify, external_services, host_for,
    is_competing_service, is_conflict, scan, scan_for,
};
pub use services::laragon_ini;
pub use web::{hosts_names, hosts_path};

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::appsettings::features::{Area, Areas};
use crate::integration::root_repair;
use crate::integration::{ConflictKind, has_node_exe, has_php_exe, system_path_conflicts};
use crate::layout::Layout;
use crate::php::discovery::{self, BuildCheck, Discovery};
use crate::php::profile::{self, Deviation, ModuleProbe};
use crate::php::version::parse_dir_name;
use crate::platform::env::{self, EnvKey};
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::platform::vcredist::VcRuntime;

mod node;
mod path;
mod php;

use node::*;
pub use path::*;
use php::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        })
    }
}

/// The groups of checks, in the order the UI shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Check {
    /// PHP builds in `bin\php`.
    Builds,
    /// The `bin\php\current` junction.
    Junction,
    /// PHP or the old Composer in the system PATH.
    SystemPath,
    /// What else gets in the way (phase 22): services of Windows, Laragon,
    /// other package managers, reserved ports and shadowed commands.
    Conflicts,
    /// The integration entries in the user PATH.
    UserPath,
    /// `COMPOSER_HOME`.
    ComposerHome,
    /// Composer (phase 18): the versions, the `current` junction, the
    /// launchers and the integrity of the phar.
    Composer,
    /// Git (phase 18): the version, the `current` junction, the settings of
    /// Workbench included by it and a newer version.
    Git,
    /// The Visual C++ runtime.
    VcRuntime,
    /// php.ini of each build against the profile.
    Profile,
    /// Node and pnpm (phase 7): versions, junctions, user PATH and
    /// variables, leftovers of nvm-windows. Only when a Node or pnpm version
    /// is installed in `bin\node` / `bin\pnpm`.
    Node,
    /// Python and uv (phase 14): junctions (current and the lines), the user
    /// PATH, other Pythons first, pip, the variables, the PEP 514 keys and
    /// the venvs of the projects. Only with Python or uv installed.
    Python,
    /// Java and Android (phase 20): the JDK of Workbench, `JAVA_HOME`, the
    /// variables of every JVM and the Android SDK.
    Java,
    /// SQLite (phase 21): the `current` junction, the user PATH and another
    /// `sqlite3` of the system PATH. Only with SQLite installed.
    Sqlite,
    /// MySQL and Mailpit (phase 8): junctions, the MySQL clients in the
    /// user PATH, the data folder, ports in use, the MySQL of Laragon and
    /// the SMTP of the PHP profile. Only with MySQL or Mailpit installed.
    Services,
    /// Nginx, the sites, the `hosts` file and HTTPS (phase 9), the DNS of
    /// the local domains and the CA outside the browsers (phase 10). Only
    /// with Nginx installed or `etc\sites.json` written.
    Web,
}

impl Check {
    pub const ALL: [Check; 16] = [
        Check::Builds,
        Check::Junction,
        Check::SystemPath,
        Check::Conflicts,
        Check::UserPath,
        Check::ComposerHome,
        Check::Composer,
        Check::Git,
        Check::VcRuntime,
        Check::Profile,
        Check::Node,
        Check::Python,
        Check::Java,
        Check::Sqlite,
        Check::Services,
        Check::Web,
    ];

    /// The group of a finding code.
    pub fn of(code: &str) -> Check {
        match code {
            c if c.starts_with("node-ca-") => Check::Web,
            c if c.starts_with("node-")
                || c.starts_with("pnpm-")
                || c.starts_with("yarn-")
                || c.starts_with("bun-")
                || c.starts_with("deno-") =>
            {
                Check::Node
            }
            c if c.starts_with("python-") || c.starts_with("uv-") => Check::Python,
            c if c.starts_with("java-") || c.starts_with("android-") => Check::Java,
            c if c.starts_with("sqlite-") => Check::Sqlite,
            c if c.starts_with("php-sqlite-") => Check::Profile,
            c if c.starts_with("nginx-")
                || c.starts_with("dns-")
                || c.starts_with("php-ca-")
                || c.starts_with("web-")
                || c.starts_with("php-cgi-")
                || c.starts_with("hosts-")
                || c.starts_with("ssl-")
                || c.starts_with("share-")
                || c.starts_with("new-project-")
                || c.starts_with("site-") =>
            {
                Check::Web
            }
            c if c.starts_with("mysql-")
                || c.starts_with("postgres-")
                || c.starts_with("mailpit-")
                || c.starts_with("laragon-")
                || c.starts_with("php-smtp-") =>
            {
                Check::Services
            }
            c if c.starts_with("junction-") || c == "not-junction" => Check::Junction,
            c if c.starts_with("system-path-") => Check::SystemPath,
            c if c.starts_with("conflict-") => Check::Conflicts,
            c if c.starts_with("user-path-") || c == "layout-old" => Check::UserPath,
            // The managed CLIs (phase 25): their entry of the integration.
            c if c.starts_with("cli-") => Check::UserPath,
            "root-moved" | "root-copied" | "root-other-pc" | "root-not-integrated" => {
                Check::UserPath
            }
            c if c.starts_with("composer-home-") => Check::ComposerHome,
            c if c.starts_with("composer-") => Check::Composer,
            c if c.starts_with("git-") => Check::Git,
            c if c.starts_with("vcredist-") => Check::VcRuntime,
            c if c.starts_with("profile-")
                || c.starts_with("override-")
                || c == "ini-extra-extension" =>
            {
                Check::Profile
            }
            _ => Check::Builds,
        }
    }
}

/// One problem (or note) found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub code: &'static str,
    pub check: Check,
    pub severity: Severity,
    pub message: String,
    /// The path, entry or build the finding is about (for the UI text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// For `profile-deviation` and `ini-extra-extension`: the difference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deviation: Option<Deviation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Automatic fixes the UI can offer as actions, the most specific first
    /// (see [`Fix`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fixes: Vec<Fix>,
}

/// Automatic fixes. Each one is planned first (read-only) and applied only on
/// request, with a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fix {
    /// Add `bin\php\current` at the start of the user PATH:
    /// [`crate::platform::userpath::plan_ensure_current`] + [`crate::platform::userpath::apply`].
    AddCurrentToUserPath,
    /// Integrate this PC (user PATH entries, `COMPOSER_HOME`, junction):
    /// [`crate::integration::plan_integrate`] + [`crate::integration::apply_integrate`].
    Integrate,
    /// Move nvm-windows to `_archive` and clean the user environment:
    /// [`crate::tools::nvm::plan`] + [`crate::tools::nvm::apply`].
    MigrateNvm,
    /// Move the caches, temporaries and logs to the layout of phase 16:
    /// [`crate::integration::layout_migrate::plan`] + [`crate::integration::layout_migrate::apply`].
    MigrateLayout,
    /// Move the loose `composer.phar` into a version folder (phase 18):
    /// [`crate::tools::composer::plan_migrate`] + [`crate::tools::composer::apply_migrate`].
    MigrateComposer,
    /// Write the `[include]` and the `etc\git\gitconfig` of the Git of
    /// Workbench (phase 18): [`crate::tools::git::plan_repair`] +
    /// [`crate::tools::git::apply_repair`].
    RepairGit,
    /// Point a moved or copied root at where it is now (phase 23):
    /// [`crate::integration::root_repair::plan_repair`] +
    /// [`crate::integration::root_repair::apply`].
    RepairRoot,
    /// Make this root the integrated one (phase 23):
    /// [`crate::integration::root_repair::plan_integrate_here`].
    IntegrateRootHere,
}

impl Fix {
    /// The `wb` command that applies the fix.
    pub fn command(self) -> &'static str {
        match self {
            Fix::AddCurrentToUserPath => "wb path ensure --apply",
            Fix::Integrate => "wb integrate --apply",
            Fix::MigrateNvm => "wb node migrate-nvm --apply",
            Fix::MigrateLayout => "wb layout migrate --apply",
            Fix::RepairRoot => "wb root repair --apply",
            Fix::IntegrateRootHere => "wb root integrate-here --apply",
            Fix::MigrateComposer => "wb composer migrate --apply",
            Fix::RepairGit => "wb git repair --apply",
        }
    }
}

impl Finding {
    fn new(code: &'static str, severity: Severity, message: impl Into<String>) -> Self {
        Finding {
            code,
            check: Check::of(code),
            severity,
            message: message.into(),
            subject: None,
            deviation: None,
            hint: None,
            fixes: Vec::new(),
        }
    }

    fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// Sets the fixes (most specific first) and a hint with their commands.
    fn fixes(mut self, fixes: &[Fix]) -> Self {
        let cmds: Vec<&str> = fixes.iter().map(|f| f.command()).collect();
        self.hint = Some(format!("run: {}", cmds.join("  or: ")));
        self.fixes = fixes.to_vec();
        self
    }

    fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// Inputs of the checks. Tests pass fake keys, a fake root and a fake probe.
pub struct DoctorEnv<'a> {
    pub layout: &'a Layout,
    pub user: EnvKey,
    pub system: EnvKey,
    pub vc: Option<VcRuntime>,
    pub probe: &'a dyn ModuleProbe,
    /// The user's global .gitconfig, to look for the identity (read only;
    /// none in a test).
    pub git_global: Option<&'a std::path::Path>,
}

/// Runs every check. Findings are sorted by severity (errors first). Without
/// the checks of the machine of phase 22 ([`run_with`]).
pub fn run(e: &DoctorEnv) -> Vec<Finding> {
    run_on(e, &WindowsHost::default(), false, &Areas::all())
}

/// [`run`] plus the `conflict-*` checks, reading the machine through `host`.
pub fn run_with(e: &DoctorEnv, host: &dyn Host) -> Vec<Finding> {
    run_on(e, host, true, &Areas::all())
}

/// [`run_with`] for the areas in use only (phase 25, the window): the checks
/// of an area that is off do not run, and its findings are left out.
pub fn run_for(e: &DoctorEnv, host: &dyn Host, areas: &Areas) -> Vec<Finding> {
    run_on(e, host, true, areas)
}

fn run_on(e: &DoctorEnv, host: &dyn Host, machine: bool, areas: &Areas) -> Vec<Finding> {
    let on = |a: Area| areas.is_on(a);
    let mut out = Vec::new();
    let found = match discovery::discover(e.layout) {
        Ok(d) => d,
        Err(err) => {
            out.push(Finding::new(
                "discovery-failed",
                Severity::Error,
                err.to_string(),
            ));
            Discovery::default()
        }
    };
    if on(Area::Php) {
        check_builds(e, &found, &mut out);
        check_junction(e, &found, &mut out);
    }
    check_root(e, &mut out);
    out.extend(system_path_findings(e.layout, &e.system));
    check_user_path(e, &mut out);
    if on(Area::Php) {
        check_composer_home(e, &mut out);
    }
    // A root that names another place is repaired before it is integrated.
    if out.iter().any(|f| f.code.starts_with("root-")) {
        for f in &mut out {
            f.fixes.retain(|x| *x != Fix::Integrate);
        }
    }
    if on(Area::Php) {
        composer::check(e, &mut out);
    }
    if on(Area::Git) {
        git::check(e, &mut out);
    }
    check_layout(e, &mut out);
    if on(Area::Php) {
        check_vcredist(e, &found, &mut out);
        check_profile(e, &found, &mut out);
    }
    if on(Area::Node) {
        check_node(e, &mut out);
        yarn::check(e, &mut out);
        runtimes::check(e, &mut out);
    }
    if on(Area::Python) {
        python::check(e, &mut out);
    }
    if on(Area::Java) {
        java::check(e, &mut out);
    }
    if on(Area::Sqlite) {
        sqlite::check(e, &found, &mut out);
    }
    if on(Area::Mysql) || on(Area::Mailpit) {
        services::check(e, host, &mut out);
    }
    if on(Area::Postgresql) {
        postgres::check(e, host, &mut out);
    }
    if on(Area::Web) {
        web::check(e, host, &mut out);
    }
    if on(Area::Share) {
        web::check_share(e, &mut out);
    }
    if machine {
        conflicts::check(e, host, &mut out);
    }
    check_not_integrated(e, &mut out);
    out.retain(|f| areas.finding_on(f.code));
    out.sort_by_key(|f| f.severity);
    out
}

/// Another root is the integrated one: this root does not write the user
/// environment, so each missing entry and variable of it is expected. One
/// finding says so, in place of them, with the switch.
fn check_not_integrated(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let Some(other) = root_repair::integrated_root(&e.user) else {
        return;
    };
    let norm = |p: &std::path::Path| {
        p.display()
            .to_string()
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    if norm(&other) == norm(&e.layout.root) {
        return;
    }
    out.retain(|f| {
        !f.fixes
            .iter()
            .any(|x| matches!(x, Fix::Integrate | Fix::AddCurrentToUserPath))
    });
    out.push(
        Finding::new(
            "root-not-integrated",
            Severity::Warning,
            format!(
                "the integrated root is {}: the user PATH and variables point there, not here",
                other.display()
            ),
        )
        .subject(other.display().to_string())
        .fixes(&[Fix::IntegrateRootHere]),
    );
}

/// A root that is not where, or on the PC, its `data\root.json` says.
fn check_root(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let (code, severity, message, subject, fixes): (_, _, _, String, &[Fix]) =
        match root_repair::status(e.layout, &root_repair::Identity::current()) {
            root_repair::Status::Moved { from } => (
                "root-moved",
                Severity::Error,
                format!("the root was moved from {}", from.display()),
                from.display().to_string(),
                &[Fix::RepairRoot],
            ),
            root_repair::Status::Copied { from } => (
                "root-copied",
                Severity::Warning,
                format!("this root is a copy of {}", from.display()),
                from.display().to_string(),
                &[Fix::RepairRoot],
            ),
            root_repair::Status::OtherPc { .. } => (
                "root-other-pc",
                Severity::Warning,
                "this root comes from another PC or user".to_string(),
                String::new(),
                &[Fix::RepairRoot],
            ),
            root_repair::Status::Unknown | root_repair::Status::Same => return,
        };
    out.push(
        Finding::new(code, severity, message)
            .subject(subject)
            .fixes(fixes),
    );
}

/// Caches, temporaries or logs still in the places of before phase 16.
fn check_layout(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let Ok(p) = crate::integration::layout_migrate::pending(e.layout, &e.user) else {
        return;
    };
    if p.is_noop() {
        return;
    }
    let rel = |path: &std::path::Path| {
        path.strip_prefix(&e.layout.root)
            .unwrap_or(path)
            .display()
            .to_string()
    };
    let mut what: Vec<String> = p
        .moves
        .iter()
        .chain(&p.conflicts)
        .map(|m| rel(&m.from))
        .collect();
    what.extend(p.vars.iter().map(|v| v.name.clone()));
    what.extend(p.npmrc.iter().map(|c| rel(&c.path)));
    what.extend(p.profile.iter().map(|k| format!("profile: {}", k.key)));
    let f = Finding::new(
        "layout-old",
        Severity::Warning,
        format!(
            "still in the layout of before phase 16: {}",
            what.join(", ")
        ),
    )
    .subject(what.join(", "));
    out.push(match p.conflicts.first() {
        None => f.fixes(&[Fix::MigrateLayout]),
        Some(c) => f.hint(format!(
            "{} and {} both exist: move one aside by hand, then run: wb layout migrate --apply",
            rel(&c.from),
            rel(&c.to)
        )),
    });
}

/// True when any finding is an error.
pub fn has_errors(findings: &[Finding]) -> bool {
    findings.iter().any(|f| f.severity == Severity::Error)
}

/// State of one group of checks: the worst of its findings (notes do not count).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckState {
    Ok,
    Warning,
    Error,
}

/// One group of checks with its findings. The UI lists every group,
/// including the ones that are ok.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckStatus {
    pub check: Check,
    pub state: CheckState,
    /// What was found, for the summary line: the number of builds
    /// (`builds`, `profile`), the active version (`junction`), the
    /// `COMPOSER_HOME` value or the VC++ runtime version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub findings: Vec<Finding>,
}

/// Runs every check and groups the findings by [`Check`], in [`Check::ALL`] order.
pub fn report(e: &DoctorEnv) -> Vec<CheckStatus> {
    group(e, run(e), &Areas::all())
}

/// [`report`] with the `conflict-*` checks of [`run_with`].
pub fn report_with(e: &DoctorEnv, host: &dyn Host) -> Vec<CheckStatus> {
    group(e, run_with(e, host), &Areas::all())
}

/// [`report_with`] for the areas in use (phase 25): the groups of an area
/// that is off are not listed.
pub fn report_for(e: &DoctorEnv, host: &dyn Host, areas: &Areas) -> Vec<CheckStatus> {
    group(e, run_for(e, host, areas), areas)
}

fn group(e: &DoctorEnv, findings: Vec<Finding>, areas: &Areas) -> Vec<CheckStatus> {
    let found = discovery::discover(e.layout).unwrap_or_default();
    Check::ALL
        .iter()
        // The group of an area that is off stays when a finding of no area
        // is in it (a stopped New project of an app, with the Web off).
        .filter(|&&check| areas.check_on(check) || findings.iter().any(|f| f.check == check))
        .map(|&check| {
            let mine: Vec<Finding> = findings
                .iter()
                .filter(|f| f.check == check)
                .cloned()
                .collect();
            let state = if mine.iter().any(|f| f.severity == Severity::Error) {
                CheckState::Error
            } else if mine.iter().any(|f| f.severity == Severity::Warning) {
                CheckState::Warning
            } else {
                CheckState::Ok
            };
            CheckStatus {
                check,
                state,
                detail: detail(e, &found, check),
                findings: mine,
            }
        })
        .collect()
}

fn detail(e: &DoctorEnv, found: &Discovery, check: Check) -> Option<String> {
    match check {
        Check::Builds | Check::Profile => Some(found.installs.len().to_string()),
        Check::Junction => match junction::read(&e.layout.current_link()) {
            Ok(LinkState::Junction(t)) => {
                found.find_by_dir(&t).map(|i| i.build.version.to_string())
            }
            _ => None,
        },
        Check::ComposerHome => env::read(&e.user, crate::integration::COMPOSER_HOME)
            .ok()
            .flatten()
            .map(|v| v.raw),
        Check::VcRuntime => e.vc.map(|v| v.to_string()),
        Check::Node => crate::tools::discover(e.layout, crate::tools::Tool::Node)
            .and_then(|f| crate::tools::active(e.layout, &f))
            .ok()
            .and_then(|a| a.install().map(|i| i.version.to_string())),
        Check::Python => crate::tools::discover(e.layout, crate::tools::Tool::Python)
            .and_then(|f| crate::tools::active(e.layout, &f))
            .ok()
            .and_then(|a| a.install().map(|i| i.version.to_string())),
        Check::Java => crate::tools::discover(e.layout, crate::tools::Tool::Java)
            .and_then(|f| crate::tools::active(e.layout, &f))
            .ok()
            .and_then(|a| a.install().map(|i| i.version.to_string())),
        Check::Sqlite => crate::tools::discover(e.layout, crate::tools::Tool::Sqlite)
            .and_then(|f| crate::tools::active(e.layout, &f))
            .ok()
            .and_then(|a| a.install().map(|i| i.version.to_string())),
        Check::Services => {
            let v = |t| {
                crate::tools::discover(e.layout, t)
                    .and_then(|f| crate::tools::active(e.layout, &f))
                    .ok()
                    .and_then(|a| a.install().map(|i| format!("{} {}", t.label(), i.version)))
            };
            let parts: Vec<String> = [crate::tools::Tool::Mysql, crate::tools::Tool::Mailpit]
                .into_iter()
                .filter_map(v)
                .collect();
            (!parts.is_empty()).then(|| parts.join(" · "))
        }
        Check::Web => web::detail(e.layout),
        Check::Composer => crate::tools::discover(e.layout, crate::tools::Tool::Composer)
            .and_then(|f| crate::tools::active(e.layout, &f))
            .ok()
            .and_then(|a| a.install().map(|i| i.version.to_string())),
        Check::Git => crate::tools::discover(e.layout, crate::tools::Tool::Git)
            .ok()
            .and_then(|f| f.installs.first().map(|i| i.version.to_string())),
        Check::SystemPath | Check::UserPath | Check::Conflicts => None,
    }
}

#[cfg(test)]
mod tests;

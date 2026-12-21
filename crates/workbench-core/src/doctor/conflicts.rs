//! Conflicts (phase 22): what comes before the Workbench or holds its ports.
//! Read only: nothing is stopped or changed.
//!
//! - `conflict-windows-service` (IIS, Apache, MySQL, MariaDB and Nginx
//!   services; PostgreSQL has `postgres-windows-service-auto`);
//! - `conflict-laragon-running` / `conflict-laragon-autostart`;
//! - `conflict-chocolatey` / `conflict-scoop`;
//! - `conflict-port-reserved` (a free port that Windows refuses);
//! - `conflict-path-shadowed` (a command without a code of its own).
//!
//! The ports in use keep their codes (`web-port-conflict`...); here their
//! owner is only classified, for the hint.

use std::path::PathBuf;

use super::*;
use crate::appsettings;
use crate::platform::winproc::{self, WinService};
use crate::services::supervisor::{PortOwner, port_owners};
use crate::services::{ExternalService, WorkbenchServices, windows_postgres};
use crate::tools::{self, Tool};

/// The elevated script that sets a Windows service to manual and stops it.
pub const SERVICE_SCRIPT: &str = "wb admin run windows-service";

/// What the checks read of the machine. Tests and fake roots fake it.
pub trait Host: Send {
    /// Every Win32 service.
    fn services(&self) -> Vec<WinService>;
    /// The PostgreSQL services of Windows, with what they listen on.
    fn postgres_services(&self) -> Vec<ExternalService>;
    /// What a process listens on (`0.0.0.0:80`).
    fn listens(&self, pid: u32) -> Vec<String>;
    /// Processes by executable name.
    fn processes(&self, name: &str) -> Vec<(u32, Option<PathBuf>)>;
    /// Who listens on a TCP port.
    fn tcp_owners(&self, port: u16) -> Vec<PortOwner>;
    /// The port is free but Windows refuses to bind it (a range reserved by
    /// Hyper-V or WinNAT).
    fn port_reserved(&self, port: u16) -> bool;
    /// The `Run` values of the user (name, command).
    fn startup(&self) -> Vec<(String, String)>;
}

/// The real machine.
#[derive(Default)]
pub struct WindowsHost {
    /// The `Run` key; `None` skips the startup entries.
    pub run: Option<EnvKey>,
}

/// `WSAEACCES`.
const ACCESS_DENIED: i32 = 10013;

impl Host for WindowsHost {
    fn services(&self) -> Vec<WinService> {
        winproc::all_windows_services(is_competing_service).unwrap_or_default()
    }

    fn postgres_services(&self) -> Vec<ExternalService> {
        windows_postgres()
    }

    fn listens(&self, pid: u32) -> Vec<String> {
        let mut out: Vec<String> = winproc::tcp_listeners()
            .unwrap_or_default()
            .iter()
            .filter(|l| l.pid == pid)
            .map(|l| match l.addr {
                std::net::IpAddr::V6(a) => format!("[{a}]:{}", l.port),
                std::net::IpAddr::V4(a) => format!("{a}:{}", l.port),
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn processes(&self, name: &str) -> Vec<(u32, Option<PathBuf>)> {
        winproc::processes_named(name).unwrap_or_default()
    }

    fn tcp_owners(&self, port: u16) -> Vec<PortOwner> {
        port_owners(port, None).unwrap_or_default()
    }

    fn port_reserved(&self, port: u16) -> bool {
        // Bound and dropped at once: nothing is left listening.
        matches!(
            std::net::TcpListener::bind(("127.0.0.1", port)),
            Err(e) if e.raw_os_error() == Some(ACCESS_DENIED)
        )
    }

    fn startup(&self) -> Vec<(String, String)> {
        let Some(key) = &self.run else {
            return Vec::new();
        };
        env::list(key).unwrap_or_default()
    }
}

/// A machine described by a file: `<root>\tmp\conflicts.json` of a fake root
/// (the test scenarios; never the real root).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct FileHost {
    pub services: Vec<FileService>,
    pub processes: Vec<FileProcess>,
    pub ports: Vec<PortOwner>,
    pub reserved: Vec<u16>,
    pub startup: Vec<(String, String)>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct FileService {
    pub name: String,
    pub display: String,
    pub running: bool,
    pub automatic: bool,
    pub pid: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct FileProcess {
    pub pid: u32,
    pub exe: PathBuf,
}

impl Host for FileHost {
    fn services(&self) -> Vec<WinService> {
        self.services
            .iter()
            .map(|s| WinService {
                name: s.name.clone(),
                display: s.display.clone(),
                running: s.running,
                pid: s.pid,
                automatic: s.automatic,
            })
            .collect()
    }

    fn postgres_services(&self) -> Vec<ExternalService> {
        self.services
            .iter()
            .filter(|s| s.name.to_ascii_lowercase().starts_with("postgresql"))
            .map(|s| ExternalService {
                name: s.name.clone(),
                display: s.display.clone(),
                running: s.running,
                automatic: s.automatic,
                pid: s.pid,
                listens: s.pid.map(|p| self.listens(p)).unwrap_or_default(),
            })
            .collect()
    }

    fn listens(&self, pid: u32) -> Vec<String> {
        self.ports
            .iter()
            .filter(|p| p.pid == pid)
            .map(|p| p.addr.clone())
            .collect()
    }

    fn processes(&self, name: &str) -> Vec<(u32, Option<PathBuf>)> {
        self.processes
            .iter()
            .filter(|p| {
                p.exe
                    .file_name()
                    .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(name))
            })
            .map(|p| (p.pid, Some(p.exe.clone())))
            .collect()
    }

    fn tcp_owners(&self, port: u16) -> Vec<PortOwner> {
        self.ports
            .iter()
            .filter(|p| p.port == port)
            .cloned()
            .collect()
    }

    fn port_reserved(&self, port: u16) -> bool {
        self.reserved.contains(&port)
    }

    fn startup(&self) -> Vec<(String, String)> {
        self.startup.clone()
    }
}

/// The host of a root: the real machine, or the file of a fake root.
pub fn host_for(layout: &Layout, run: EnvKey) -> Box<dyn Host> {
    if !layout.is_real()
        && let Ok(text) = std::fs::read_to_string(layout.tmp_dir().join("conflicts.json"))
    {
        // A broken file gives an empty machine, never the real one.
        let file: FileHost =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
        return Box::new(file);
    }
    Box::new(WindowsHost { run: Some(run) })
}

/// The Windows services the dashboard lists: PostgreSQL and the ones of
/// `conflict-windows-service`.
pub fn external_services(host: &dyn Host) -> Vec<ExternalService> {
    let mut out = host.postgres_services();
    out.extend(
        host.services()
            .into_iter()
            .filter(|s| is_competing_service(&s.name))
            .map(|s| ExternalService {
                listens: s.pid.map(|p| host.listens(p)).unwrap_or_default(),
                name: s.name,
                display: s.display,
                running: s.running,
                automatic: s.automatic,
                pid: s.pid,
            }),
    );
    out
}

// ------------------------------------------------------------------ owners

/// Who a program holding a port of the Workbench is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerKind {
    /// Docker Desktop publishing the port of a container (or WSL).
    Docker,
    /// Windows itself (`System`): IIS or another user of `http.sys`.
    HttpSys,
    Laragon,
    /// A Windows service, by name.
    Service(String),
    Other,
}

const DOCKER: [&str; 4] = [
    "com.docker.backend.exe",
    "wslrelay.exe",
    "vpnkit.exe",
    "docker-proxy.exe",
];

pub fn classify(o: &PortOwner, services: &[WinService]) -> OwnerKind {
    if DOCKER.iter().any(|d| o.name.eq_ignore_ascii_case(d)) {
        return OwnerKind::Docker;
    }
    if o.pid == 4 {
        return OwnerKind::HttpSys;
    }
    if o.exe
        .as_deref()
        .is_some_and(|e| e.to_ascii_lowercase().contains(r"\laragon\"))
    {
        return OwnerKind::Laragon;
    }
    match services.iter().find(|s| s.running && s.pid == Some(o.pid)) {
        Some(s) => OwnerKind::Service(s.name.clone()),
        None => OwnerKind::Other,
    }
}

/// The hint for the first recognised owner of `port`; `None` for programs
/// with nothing special to say.
pub(super) fn owner_hint(host: &dyn Host, port: u16, owners: &[PortOwner]) -> Option<String> {
    if owners.is_empty() {
        return None;
    }
    let services = host.services();
    owners.iter().find_map(|o| match classify(o, &services) {
        OwnerKind::Docker => Some(format!(
            "Docker publishes the port: docker ps --filter publish={port}"
        )),
        OwnerKind::HttpSys => Some(
            "Windows holds the port (http.sys): IIS (service W3SVC) or another program that uses it"
                .into(),
        ),
        OwnerKind::Laragon => Some("Laragon is using the port: stop it in Laragon (Stop All)".into()),
        OwnerKind::Service(name) => Some(format!(
            "the Windows service {name} holds the port; to stop it: {SERVICE_SCRIPT} --service {name} --apply (Windows asks for administrator)"
        )),
        OwnerKind::Other => None,
    })
}

// ------------------------------------------------------------------ checks

pub(super) fn check(e: &DoctorEnv, host: &dyn Host, out: &mut Vec<Finding>) {
    check_services(host, out);
    check_laragon(host, out);
    check_package_managers(e, out);
    check_reserved_ports(e.layout, host, out);
    check_shadowed(e, out);
}

/// True for the services that take ports or commands of the Workbench.
pub fn is_competing_service(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "w3svc"
        || ["apache", "httpd", "mysql", "mariadb", "nginx"]
            .iter()
            .any(|p| n.starts_with(p))
}

fn check_services(host: &dyn Host, out: &mut Vec<Finding>) {
    for s in host.services() {
        if !is_competing_service(&s.name) {
            continue;
        }
        let (severity, state) = if s.running {
            (Severity::Warning, "running")
        } else if s.automatic {
            (Severity::Warning, "set to start with Windows")
        } else {
            (Severity::Info, "stopped, started by hand")
        };
        let mut f = Finding::new(
            "conflict-windows-service",
            severity,
            format!(
                "the Windows service {} ({}) is {state}: it can take the ports of the Workbench",
                s.name, s.display
            ),
        )
        .subject(&s.name);
        if s.running || s.automatic {
            f = f.hint(format!(
                "run: {SERVICE_SCRIPT} --service {} --apply (Windows asks for administrator)",
                s.name
            ));
        }
        out.push(f);
    }
}

fn check_laragon(host: &dyn Host, out: &mut Vec<Finding>) {
    if let Some((pid, exe)) = host.processes("laragon.exe").into_iter().next() {
        let exe = exe
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "laragon.exe".into());
        out.push(
            Finding::new(
                "conflict-laragon-running",
                Severity::Warning,
                format!("Laragon is open (PID {pid}, {exe}): it starts its own Nginx and MySQL"),
            )
            .subject(exe)
            .hint("close Laragon (Quit) before starting the services of the Workbench"),
        );
    }
    let laragon = host.startup().into_iter().find(|(n, c)| {
        n.to_ascii_lowercase().contains("laragon") || c.to_ascii_lowercase().contains("laragon")
    });
    if let Some((name, _)) = laragon {
        out.push(
            Finding::new(
                "conflict-laragon-autostart",
                Severity::Info,
                format!("Laragon still starts with Windows (Run value {name})"),
            )
            .subject(name)
            .hint("turn it off in Laragon: Preferences > General"),
        );
    }
}

/// The commands the Workbench provides: a shim of one of them wins over it.
const SHIMS: [&str; 18] = [
    "php.exe",
    "composer.bat",
    "composer.exe",
    "node.exe",
    "npm.cmd",
    "pnpm.exe",
    "yarn.cmd",
    "bun.exe",
    "deno.exe",
    "python.exe",
    "uv.exe",
    "java.exe",
    "git.exe",
    "mysql.exe",
    "psql.exe",
    "nginx.exe",
    "sqlite3.exe",
    "cloudflared.exe",
];

/// A value of the system or user environment, trimmed and not empty.
fn variable(e: &DoctorEnv, name: &str) -> Option<String> {
    [&e.system, &e.user].iter().find_map(|k| {
        env::read(k, name)
            .ok()
            .flatten()
            .map(|v| v.raw.trim().to_string())
            .filter(|v| !v.is_empty())
    })
}

fn path_entries(key: &EnvKey) -> Vec<String> {
    env::read_path(key).map(|v| v.entries()).unwrap_or_default()
}

fn check_package_managers(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let entries: Vec<String> = path_entries(&e.system)
        .into_iter()
        .chain(path_entries(&e.user))
        .collect();
    for (code, name, tail, var, sub) in [
        (
            "conflict-chocolatey",
            "Chocolatey",
            r"\chocolatey\bin",
            "ChocolateyInstall",
            "bin",
        ),
        ("conflict-scoop", "Scoop", r"\scoop\shims", "SCOOP", "shims"),
    ] {
        let in_path = entries
            .iter()
            .find(|x| pathvar::normalize(x).ends_with(tail))
            .cloned();
        let shims: Vec<&str> = match &in_path {
            Some(dir) if !dir.contains('%') => SHIMS
                .iter()
                .copied()
                .filter(|s| Path::new(dir.trim()).join(s).is_file())
                .collect(),
            _ => Vec::new(),
        };
        let place = in_path
            .or_else(|| variable(e, var).map(|v| Path::new(&v).join(sub).display().to_string()));
        let Some(place) = place else {
            continue;
        };
        let (severity, message) = if shims.is_empty() {
            (
                Severity::Info,
                format!(
                    "{name} is on this PC ({place}); nothing of it is in front of the Workbench"
                ),
            )
        } else {
            (
                Severity::Warning,
                format!(
                    "{name} puts {} in front of the Workbench ({place})",
                    shims.join(", ")
                ),
            )
        };
        out.push(Finding::new(code, severity, message).subject(place));
    }
}

fn check_reserved_ports(l: &Layout, host: &dyn Host, out: &mut Vec<Finding>) {
    let settings = appsettings::load(l).unwrap_or_default();
    let services = WorkbenchServices::new(l.clone());
    let installed = |t| tools::discover(l, t).is_ok_and(|f| !f.installs.is_empty());
    let mut ports: Vec<(&str, u16)> = Vec::new();
    if installed(Tool::Nginx) {
        ports.push(("Nginx", settings.web.http_port));
        ports.push(("Nginx", settings.web.https_port));
    }
    if installed(Tool::Mysql) {
        ports.push(("MySQL", services.mysql_port()));
    }
    if installed(Tool::Postgres) {
        ports.push(("PostgreSQL", services.postgres_port()));
    }
    if installed(Tool::Mailpit) {
        ports.push(("Mailpit", settings.services.mailpit.smtp_port));
        ports.push(("Mailpit", settings.services.mailpit.http_port));
    }
    for (who, port) in ports {
        if !host.tcp_owners(port).is_empty() || !host.port_reserved(port) {
            continue;
        }
        out.push(
            Finding::new(
                "conflict-port-reserved",
                Severity::Warning,
                format!(
                    "port {port} of {who} is free, but Windows refuses it (a range reserved by Hyper-V or WinNAT)"
                ),
            )
            .subject(port.to_string())
            .hint("see: netsh int ipv4 show excludedportrange protocol=tcp; restarting WinNAT as administrator usually frees it: net stop winnat; net start winnat"),
        );
    }
}

/// `pnpm`, `bun`, `deno`, `uv` and `composer` found before the Workbench:
/// the other commands have their own codes.
fn check_shadowed(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    let system = path_entries(&e.system);
    let user = path_entries(&e.user);
    // Entries already reported by `system-path-*`.
    let known: Vec<String> = system_path_conflicts(l, &e.system)
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.entry)
        .collect();
    let commands: [(Tool, &[&str], PathBuf); 5] = [
        (
            Tool::Pnpm,
            &["pnpm.exe", "pnpm.cmd"],
            Tool::Pnpm.current_link(l),
        ),
        (Tool::Bun, &["bun.exe"], Tool::Bun.current_link(l)),
        (Tool::Deno, &["deno.exe"], Tool::Deno.current_link(l)),
        (Tool::Uv, &["uv.exe"], Tool::Uv.current_link(l)),
        (
            Tool::Composer,
            &["composer.bat", "composer.exe"],
            l.composer_dir(),
        ),
    ];
    for (tool, names, ours) in commands {
        if !tools::discover(l, tool).is_ok_and(|f| !f.installs.is_empty()) {
            continue;
        }
        let Some(pos) = pathvar::position(&user, &ours) else {
            continue;
        };
        for entry in system.iter().chain(&user[..pos]) {
            let dir = entry.trim();
            if dir.is_empty()
                || dir.contains('%')
                || known.contains(entry)
                || pathvar::is_within(entry, &l.root)
            {
                continue;
            }
            let Some(name) = names.iter().find(|n| Path::new(dir).join(n).is_file()) else {
                continue;
            };
            out.push(
                Finding::new(
                    "conflict-path-shadowed",
                    Severity::Warning,
                    format!("{entry} has {name}, found before {}", ours.display()),
                )
                .subject(entry)
                .hint("take it out of the PATH, or use the terminal hook: wb shell hook install"),
            );
        }
    }
}

// ------------------------------------------------------------------ the scan

/// The codes the card of the dashboard and `wb conflicts` show, besides the
/// `conflict-*` ones.
const OTHERS: [&str; 26] = [
    "system-path-php",
    "system-path-composer",
    "system-path-node",
    "system-path-git",
    "system-path-java",
    "system-path-yarn",
    "system-path-nvm-vars",
    "user-path-shadowed",
    "node-path-shadowed",
    "node-nvm-leftover",
    "python-path-shadowed",
    "python-store-alias",
    "mysql-path-shadowed",
    "postgres-path-shadowed",
    "mysql-port-conflict",
    "mailpit-port-conflict",
    "postgres-port-conflict",
    "web-port-conflict",
    "php-cgi-port-conflict",
    "dns-port-conflict",
    "postgres-windows-service-auto",
    "laragon-mysql-enabled",
    "web-laragon-nginx",
    "sqlite-system-shadowed",
    "cli-shadowed",
    "cli-other-copy",
];

pub fn is_conflict(code: &str) -> bool {
    code.starts_with("conflict-") || OTHERS.contains(&code)
}

/// The cheap pass: only the conflicts, without running PHP, Nginx or a
/// network lookup. Errors first.
pub fn scan(e: &DoctorEnv, host: &dyn Host) -> Vec<Finding> {
    scan_for(e, host, &Areas::all())
}

/// [`scan`] for the areas in use (phase 25, the window): the checks of an
/// area that is off do not run, and its findings are left out. The
/// conflicts of the machine (`conflict-*`) stay.
pub fn scan_for(e: &DoctorEnv, host: &dyn Host, areas: &Areas) -> Vec<Finding> {
    let on = |a: Area| areas.is_on(a);
    let mut out = system_path_findings(e.layout, &e.system);
    check_user_path(e, &mut out);
    if on(Area::Node) {
        check_node(e, &mut out);
    }
    if on(Area::Python) {
        python::check(e, &mut out);
    }
    if on(Area::Sqlite) {
        sqlite::check(e, &Discovery::default(), &mut out);
    }
    if on(Area::Mysql) || on(Area::Mailpit) {
        services::check(e, host, &mut out);
    }
    if on(Area::Postgresql) {
        postgres::check(e, host, &mut out);
    }
    if on(Area::Web) {
        web::port_findings(e.layout, host, &mut out);
        web::dns_port_conflict(e.layout, &mut out);
        web::laragon_nginx(e.layout, &mut out);
    }
    check(e, host, &mut out);
    out.retain(|f| is_conflict(f.code) && areas.finding_on(f.code));
    out.sort_by_key(|f| f.severity);
    out
}

#[cfg(test)]
mod tests;

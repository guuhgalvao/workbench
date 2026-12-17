//! `wb service …` and `wb mailpit …` (phase 8), and the requests to the tray.
//!
//! - The services belong to the tray (`Workbench.exe`): `wb service start`
//!   asks it through its pipe and, when it is closed, opens it first.
//!   `list` and `logs` work with the tray closed.

use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use clap::Subcommand;
use workbench_core::platform::{winapi, winproc};
use workbench_core::services::ipc::{Request, Response};
use workbench_core::services::supervisor::{ServiceStatus, State};
use workbench_core::services::{WorkbenchServices, ipc, supervisor};
use workbench_core::tools::{Tool, mailpit};
use workbench_core::{Error, Layout, appsettings, services, tools};

use super::OnOff;
use super::tools::{ToolCommand, tool_command};
use crate::Global;
use crate::ctx::{Ctx, print_json, simulation, tray_args};

#[derive(Subcommand)]
pub enum ServiceCommand {
    /// State, PID and ports of each service (works with the tray closed).
    List {
        #[arg(long)]
        json: bool,
    },
    /// Start a service (opens the tray when it is closed).
    Start {
        name: Option<String>,
        /// Every installed service.
        #[arg(long, conflicts_with = "name")]
        all: bool,
    },
    /// Stop a service cleanly (MySQL: its shutdown event).
    Stop {
        name: Option<String>,
        #[arg(long, conflicts_with = "name")]
        all: bool,
    },
    /// Stop and start a service.
    Restart { name: String },
    /// The last lines of data\logs\<service>.log.
    Logs {
        name: String,
        #[arg(long, default_value_t = 40)]
        lines: usize,
        /// Keep printing new lines (Ctrl+C stops).
        #[arg(long)]
        follow: bool,
    },
    /// "Start with Workbench" of a service (data\settings.json).
    Autostart {
        name: String,
        #[arg(value_enum)]
        action: OnOff,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand)]
pub enum MailpitCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// Open the mailbox in the browser.
    Open,
    /// How many messages there are, and how many are new.
    Count {
        #[arg(long)]
        json: bool,
    },
}

pub fn io_err(path: &Path, e: std::io::Error) -> Error {
    Error::Io {
        path: path.to_path_buf(),
        source: e,
    }
}

/// How `wb` reaches the tray of its root.
pub struct TrayCtx<'a> {
    pub layout: &'a Layout,
    /// The hidden test flags, passed on when `wb` opens the tray.
    pub tray_args: Vec<String>,
}

pub fn state_text(s: &ServiceStatus) -> String {
    match &s.state {
        State::Stopped => "stopped".into(),
        State::Starting => "starting".into(),
        State::Running => "running".into(),
        State::Stopping => "stopping".into(),
        State::Restarting { attempt, of } => format!("restarting ({attempt} of {of})"),
        State::Failed { message } => format!("failed: {message}"),
    }
}

fn uptime(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

pub fn print_status(list: &[ServiceStatus]) {
    for s in list {
        let pid = s.pid.map(|p| format!("  PID {p}")).unwrap_or_default();
        let ports = if s.ports.is_empty() {
            String::new()
        } else {
            format!(
                "  ports {}",
                s.ports
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let up = s
            .uptime_secs
            .map(|u| format!("  up {}", uptime(u)))
            .unwrap_or_default();
        println!(
            "{:<10} {:<22} {}{pid}{ports}{up}",
            s.key,
            s.label,
            state_text(s)
        );
        for c in &s.conflicts {
            println!("           conflict: {c} also listens on port {}", c.port);
        }
        if s.restarts > 0 {
            println!(
                "           restarted {} time(s) in the last 10 min",
                s.restarts
            );
        }
    }
}

/// Opens the tray of this root and waits for its pipe.
fn open_tray(t: &TrayCtx<'_>) -> Result<(), Error> {
    let exe = t.layout.workbench_exe();
    if !exe.is_file() {
        return Err(Error::TrayUnavailable {
            message: format!("{} not found; open the Workbench first", exe.display()),
        });
    }
    eprintln!("Opening the Workbench tray ({})...", exe.display());
    // The tray outlives this command: no handle of the caller goes to it
    // (a script reading the output would wait for the tray to exit).
    winproc::spawn_detached(&exe, &t.tray_args)?;
    let name = ipc::pipe_name(t.layout);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if ipc::is_served(&name) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(Error::TrayUnavailable {
        message: "the tray did not answer in 20 s; only one Workbench runs at a time: close the one of another root first".into(),
    })
}

/// Sends `req` to the tray; opens it first when `open` and it is closed.
pub fn call(t: &TrayCtx<'_>, req: &Request, open: bool) -> Result<Option<Response>, Error> {
    let name = ipc::pipe_name(t.layout);
    match ipc::call(&name, req, Duration::from_secs(5)) {
        Ok(r) => Ok(Some(r)),
        Err(Error::TrayUnavailable { .. }) if open => {
            open_tray(t)?;
            ipc::call(&name, req, Duration::from_secs(5)).map(Some)
        }
        Err(Error::TrayUnavailable { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `wb nginx use|update|remove` only with Nginx stopped (it keeps its
/// folder open).
pub fn guard_nginx_change(t: &TrayCtx<'_>) -> Result<(), Error> {
    let running = match call(t, &Request::List, false)? {
        Some(r) => answer(r)?
            .services
            .iter()
            .any(|s| s.key == "nginx" && s.state.is_active()),
        None => false,
    };
    if running {
        return Err(Error::Service {
            name: "Nginx".into(),
            message: "is running: stop it first (wb service stop nginx)".into(),
        });
    }
    Ok(())
}

/// The PHP groups of the sites running in the tray (none when it is closed).
pub fn running_groups(t: &TrayCtx<'_>) -> Result<Vec<String>, Error> {
    Ok(match call(t, &Request::List, false)? {
        Some(r) => answer(r)?
            .services
            .into_iter()
            .filter(|s| services::group_line(&s.key).is_some() && s.state == State::Running)
            .map(|s| s.key)
            .collect(),
        None => Vec::new(),
    })
}

/// Before a PHP folder changes (update, remove): `php-cgi.exe` keeps the
/// builds of the running groups open.
pub fn guard_php_folders(t: &TrayCtx<'_>) -> Result<(), Error> {
    let g = running_groups(t)?;
    if g.is_empty() {
        return Ok(());
    }
    Err(Error::Service {
        name: "PHP".into(),
        message: format!(
            "the sites run {} now: stop Nginx first (wb service stop nginx), or do it in the window (it stops and starts the groups by itself)",
            g.join(", ")
        ),
    })
}

/// After a php.ini changed: the running PHP groups restart (php-cgi.exe
/// reads php.ini only when it starts).
pub fn restart_php_groups(t: &TrayCtx<'_>) -> Result<(), Error> {
    for k in running_groups(t)? {
        let r = call(t, &Request::Restart { service: k.clone() }, false)?;
        match r.map(answer) {
            Some(Ok(_)) => println!("Restarted {k} (it reads the new php.ini)."),
            Some(Err(e)) => eprintln!("warning: {k} did not restart: {e}"),
            None => {}
        }
    }
    Ok(())
}

/// After the PHP builds or the active version changed: with the tray open,
/// the sites follow (configuration, groups, reload).
pub fn php_versions_changed(t: &TrayCtx<'_>) -> Result<(), Error> {
    if let Some(lines) = web_apply(t)? {
        for l in lines.iter().filter(|l| !l.starts_with("nginx -t")) {
            println!("{l}");
        }
    }
    Ok(())
}

/// Asks the tray, when it is open, to apply the configuration of the sites,
/// start and stop the PHP groups and reload Nginx. `None`: the tray is closed.
pub fn web_apply(t: &TrayCtx<'_>) -> Result<Option<Vec<String>>, Error> {
    match call(t, &Request::WebApply, false)? {
        Some(r) => Ok(Some(answer(r)?.lines)),
        None => Ok(None),
    }
}

/// Nginx runs in the tray of this root (false when the tray is closed).
pub fn nginx_running(t: &TrayCtx<'_>) -> bool {
    match call(t, &Request::List, false) {
        Ok(Some(r)) => answer(r).is_ok_and(|r| {
            r.services
                .iter()
                .any(|s| s.key == "nginx" && s.state == State::Running)
        }),
        _ => false,
    }
}

/// Asks the tray, when it is open, to apply the DNS settings again.
/// `Ok(false)`: the tray is closed; `Err`: it could not start the DNS.
pub fn tray_dns_reload(layout: &Layout) -> Result<bool, Error> {
    let t = TrayCtx {
        layout,
        tray_args: Vec::new(),
    };
    match call(&t, &Request::DnsReload, false)? {
        Some(r) => answer(r).map(|_| true),
        None => Ok(false),
    }
}

pub fn answer(r: Response) -> Result<Response, Error> {
    if r.ok {
        Ok(r)
    } else {
        Err(Error::Service {
            name: "Workbench".into(),
            message: r.error.unwrap_or_else(|| "failed".into()),
        })
    }
}

/// The status of the services without the tray: everything stopped, with
/// the processes that hold their ports.
pub fn offline_status(layout: &Layout) -> Vec<ServiceStatus> {
    let p = WorkbenchServices::new(layout.clone());
    services::KEYS
        .iter()
        .map(|k| {
            let def = workbench_core::services::supervisor::Provider::def(&p, k).ok();
            let ports = def.as_ref().map(|d| d.ports.clone()).unwrap_or_default();
            let conflicts = ports
                .iter()
                .flat_map(|port| supervisor::port_owners(*port, None).unwrap_or_default())
                .collect();
            ServiceStatus {
                key: k.to_string(),
                label: def.map(|d| d.label).unwrap_or_else(|| {
                    workbench_core::services::supervisor::Provider::label(&p, k)
                }),
                state: State::Stopped,
                pid: None,
                ports,
                since: None,
                uptime_secs: None,
                restarts: 0,
                conflicts,
                log: layout.logs_dir().join(format!("{k}.log")),
                found: None,
            }
        })
        .collect()
}

/// The status of the services: from the tray when it is open, else every
/// one stopped (with the processes that hold their ports).
pub fn tray_services(t: &TrayCtx<'_>, req: &Request) -> Result<Vec<ServiceStatus>, Error> {
    Ok(match call(t, req, false)? {
        Some(r) => answer(r)?.services,
        None => offline_status(t.layout),
    })
}

/// Prints the status line of the service `key`.
pub fn print_status_of(list: &[ServiceStatus], key: &str) {
    print_status(
        &list
            .iter()
            .filter(|s| s.key == key)
            .cloned()
            .collect::<Vec<_>>(),
    );
}

pub fn list(t: &TrayCtx<'_>, json: bool) -> Result<ExitCode, Error> {
    let (list, tray) = match call(t, &Request::List, false)? {
        Some(r) => (answer(r)?.services, true),
        None => (offline_status(t.layout), false),
    };
    let pg = services::windows_postgres();
    if json {
        print_json(&serde_json::json!({
            "tray": tray,
            "services": list,
            "windows": pg,
        }));
        return Ok(ExitCode::SUCCESS);
    }
    print_status(&list);
    for s in &pg {
        println!(
            "{:<10} {:<22} {} (Windows service{}; not managed by Workbench){}",
            "postgres",
            s.display,
            if s.running { "running" } else { "stopped" },
            if s.automatic { ", automatic" } else { "" },
            if s.listens.is_empty() {
                String::new()
            } else {
                format!("  {}", s.listens.join(", "))
            }
        );
    }
    if !tray {
        println!();
        println!("The Workbench tray is not running: every service is stopped.");
    }
    Ok(ExitCode::SUCCESS)
}

fn keys_for(name: Option<&str>, all: bool) -> Result<Vec<String>, Error> {
    match (name, all) {
        (_, true) => Ok(services::KEYS.iter().map(|k| k.to_string()).collect()),
        (Some(n), false) => Ok(vec![n.to_ascii_lowercase()]),
        (None, false) => Err(Error::Service {
            name: "wb".into(),
            message: "name a service (mysql, mailpit, nginx, php-<x.y>) or pass --all".into(),
        }),
    }
}

pub fn start(t: &TrayCtx<'_>, name: Option<&str>, all: bool) -> Result<ExitCode, Error> {
    let mut failed = false;
    for k in keys_for(name, all)? {
        if all && !installed(t.layout, &k) {
            continue;
        }
        eprintln!("Starting {k}...");
        let r = call(t, &Request::Start { service: k.clone() }, true)?.expect("tray opened");
        match answer(r) {
            Ok(r) => print_status(&r.services),
            Err(e) => {
                eprintln!("error: {e}");
                failed = true;
            }
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn installed(layout: &Layout, key: &str) -> bool {
    let Some(t) = services::tool_of(key) else {
        return false;
    };
    tools::discover(layout, t).is_ok_and(|f| !f.installs.is_empty())
}

pub fn stop(t: &TrayCtx<'_>, name: Option<&str>, all: bool) -> Result<ExitCode, Error> {
    for k in keys_for(name, all)? {
        let Some(r) = call(t, &Request::Stop { service: k.clone() }, false)? else {
            println!("The tray is not running: {k} is not running.");
            continue;
        };
        let r = answer(r)?;
        match r.stop {
            Some(o) if o.forced => println!("{k}: ended (it did not stop cleanly in time)."),
            Some(o) if o.was_running => println!("{k}: stopped."),
            _ => println!("{k}: was not running."),
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn restart(t: &TrayCtx<'_>, name: &str) -> Result<ExitCode, Error> {
    let r = call(
        t,
        &Request::Restart {
            service: name.to_ascii_lowercase(),
        },
        true,
    )?
    .expect("tray opened");
    print_status(&answer(r)?.services);
    Ok(ExitCode::SUCCESS)
}

pub fn logs(layout: &Layout, name: &str, lines: usize, follow: bool) -> Result<ExitCode, Error> {
    let path = layout
        .logs_dir()
        .join(format!("{}.log", name.to_ascii_lowercase()));
    if !path.is_file() {
        println!("No log yet: {}", path.display());
        return Ok(ExitCode::SUCCESS);
    }
    for l in supervisor::tail(&path, lines) {
        println!("{l}");
    }
    if !follow {
        return Ok(ExitCode::SUCCESS);
    }
    let stop = winapi::catch_ctrl_c();
    let mut seen = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    eprintln!("(following {}; Ctrl+C stops)", path.display());
    while !stop.load(std::sync::atomic::Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(500));
        let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if len < seen {
            seen = 0; // rotated
        }
        if len > seen {
            use std::io::{Read, Seek, SeekFrom};
            if let Ok(mut f) = std::fs::File::open(&path) {
                let _ = f.seek(SeekFrom::Start(seen));
                let mut buf = String::new();
                let _ = f.read_to_string(&mut buf);
                print!("{buf}");
            }
            seen = len;
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn autostart(layout: &Layout, name: &str, on: bool, apply: bool) -> Result<ExitCode, Error> {
    let mut s = appsettings::load(layout)?;
    let key = name.to_ascii_lowercase();
    let now = s.services.autostart(&key);
    if !s.services.set_autostart(&key, on) {
        return Err(Error::UnknownService {
            name: key,
            known: services::KEYS.iter().map(|k| k.to_string()).collect(),
        });
    }
    let word = |b: bool| if b { "on" } else { "off" };
    println!(
        "\"Start with Workbench\" of {key}: {} -> {}",
        word(now),
        word(on)
    );
    if now == on {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("change it");
        return Ok(ExitCode::SUCCESS);
    }
    appsettings::save(layout, &s)?;
    println!("Saved in {}.", layout.settings_path().display());
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------------ mailpit

fn mailpit_port(layout: &Layout) -> u16 {
    appsettings::load(layout)
        .map(|s| s.services.mailpit.http_port)
        .unwrap_or(8025)
}

pub fn mailpit_open(layout: &Layout) -> Result<ExitCode, Error> {
    let url = mailpit::web_url(mailpit_port(layout));
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map_err(|e| io_err(Path::new("rundll32.exe"), e))?;
    println!("Opened {url}");
    Ok(ExitCode::SUCCESS)
}

pub fn mailpit_count(layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let c = mailpit::counter(mailpit_port(layout))?;
    if json {
        print_json(&c);
    } else {
        println!("{} message(s), {} new.", c.total, c.unread);
    }
    Ok(ExitCode::SUCCESS)
}

pub fn service_command(ctx: &Ctx, g: &Global, cmd: &ServiceCommand) -> Result<ExitCode, Error> {
    let t = TrayCtx {
        layout: &ctx.layout,
        tray_args: tray_args(g),
    };
    match cmd {
        ServiceCommand::List { json } => list(&t, *json),
        ServiceCommand::Start { name, all } => start(&t, name.as_deref(), *all),
        ServiceCommand::Stop { name, all } => stop(&t, name.as_deref(), *all),
        ServiceCommand::Restart { name } => restart(&t, name),
        ServiceCommand::Logs {
            name,
            lines,
            follow,
        } => logs(&ctx.layout, name, *lines, *follow),
        ServiceCommand::Autostart {
            name,
            action,
            apply,
        } => autostart(&ctx.layout, name, *action == OnOff::On, *apply),
    }
}

pub fn mailpit_command(ctx: &Ctx, cmd: &MailpitCommand) -> Result<ExitCode, Error> {
    match cmd {
        MailpitCommand::Common(c) => tool_command(ctx, Tool::Mailpit, c),
        MailpitCommand::Open => mailpit_open(&ctx.layout),
        MailpitCommand::Count { json } => mailpit_count(&ctx.layout, *json),
    }
}

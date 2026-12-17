//! `wb dns …` (phase 10): the DNS of `*.test` and `*.localhost`, run by the
//! tray, and the Windows rule (NRPT) that sends those names to it.
//!
//! Only `wb dns config` changes something, and only with `--apply`.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use clap::Subcommand;
use workbench_core::appsettings::Dns;
use workbench_core::web::dns;
use workbench_core::web::dns::{Answer, Rcode, Status};
use workbench_core::{Error, Layout, appsettings};

use super::{OnOff, service};
use crate::ctx::simulation;

#[derive(Subcommand)]
pub enum DnsCommand {
    /// The setting, whether it answers, who holds the port, the Windows
    /// rule and what Windows resolves.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Ask the DNS of the Workbench (or --server) and Windows for a name.
    Test {
        name: String,
        #[arg(long = "type", value_enum, default_value = "any")]
        qtype: QType,
        /// Another server (ip:port), for the fake root's high port.
        #[arg(long)]
        server: Option<std::net::SocketAddr>,
    },
    /// Change the DNS settings (data\settings.json); the tray applies them.
    Config {
        #[arg(long, value_enum)]
        enabled: Option<OnOff>,
        /// A loopback address (127.0.0.0/8 or ::1).
        #[arg(long)]
        address: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        apply: bool,
    },
    /// Run the responder in the foreground until Ctrl+C (tests).
    #[command(hide = true)]
    Serve {
        #[arg(long)]
        address: Option<String>,
        #[arg(long)]
        port: Option<u16>,
    },
}

/// Whether `layout` is the real `C:\workbench` (the Windows rule points to
/// its DNS only).
pub fn is_real_root(layout: &Layout) -> bool {
    layout.is_real()
}

fn mark(ok: bool) -> &'static str {
    if ok { "ok" } else { "--" }
}

fn addrs_text(a: &Answer) -> String {
    if a.addrs.is_empty() {
        format!("{} (no address)", a.rcode)
    } else {
        a.addrs
            .iter()
            .map(|a| a.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// `wb dns status [--json]`.
pub fn status(layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let settings = appsettings::load(layout)?.dns;
    let s = dns::status(&settings, is_real_root(layout));
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&s).expect("the status is serializable")
        );
        return Ok(ExitCode::SUCCESS);
    }
    print_status(&s);
    Ok(ExitCode::SUCCESS)
}

fn print_status(s: &Status) {
    println!("DNS of the local domains (*.test and *.localhost; never forwards)");
    println!(
        "  Setting:    {}, {}",
        if s.enabled { "on" } else { "off" },
        s.address
    );
    if let Some(e) = &s.invalid {
        println!("  Invalid address: {e}");
    }
    println!(
        "  Answering:  {}",
        if s.responding {
            "yes (wb-check.test -> 127.0.0.1)"
        } else if s.enabled {
            "no (is the Workbench tray open?)"
        } else {
            "no (turned off)"
        }
    );
    if s.owners.is_empty() {
        println!("  Port:       nothing else on it");
    } else {
        println!("  Port:");
        for o in &s.owners {
            let wildcard =
                o.owner.addr.starts_with("0.0.0.0:") || o.owner.addr.starts_with("[::]:");
            println!(
                "    {o}{}",
                if wildcard {
                    "  (all addresses: does not block the DNS)"
                } else {
                    ""
                }
            );
        }
    }
    if let Some(n) = &s.nrpt {
        println!("  Windows rule (NRPT):");
        if n.policy {
            println!("    A group policy has NRPT rules: Windows ignores the local ones.");
        }
        for z in &n.zones {
            let to = if z.servers.is_empty() {
                "no rule".to_string()
            } else {
                z.servers.join(", ")
            };
            println!("    {} {} -> {to}", mark(z.ok), z.namespace);
        }
        if !n.port_ok {
            println!("    -- a rule only reaches port 53; the DNS is on another port");
        }
        if !n.ok() {
            println!("    In an elevated PowerShell:");
            println!("      {}", s.command);
        }
    }
    if !s.windows.is_empty() {
        println!("  Windows resolves:");
        for p in &s.windows {
            let got = match &p.error {
                Some(e) => e.clone(),
                None => p
                    .addrs
                    .iter()
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            println!("    {} {} -> {got}", mark(p.ok), p.name);
        }
    }
}

/// The record types of `wb dns test`.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum QType {
    A,
    Aaaa,
    Any,
}

/// `wb dns test <name> [--type] [--server]`: what the DNS of the Workbench
/// (or `--server`) answers, next to what Windows answers.
pub fn test(
    layout: &Layout,
    name: &str,
    qtype: QType,
    server: Option<SocketAddr>,
) -> Result<ExitCode, Error> {
    let server = match server {
        Some(s) => s,
        None => appsettings::load(layout)?.dns.socket_addr()?,
    };
    let t = Duration::from_secs(2);
    let types: &[(u16, &str)] = match qtype {
        QType::A => &[(dns::TYPE_A, "A")],
        QType::Aaaa => &[(dns::TYPE_AAAA, "AAAA")],
        QType::Any => &[(dns::TYPE_A, "A"), (dns::TYPE_AAAA, "AAAA")],
    };
    let mut ok = true;
    println!("{name}");
    for (t_code, t_name) in types {
        match dns::query(server, name, *t_code, t) {
            Ok(a) => {
                ok &= a.rcode == Rcode::NoError && !a.addrs.is_empty();
                println!("  Workbench DNS ({server}) {t_name}: {}", addrs_text(&a));
            }
            Err(e) => {
                ok = false;
                println!("  Workbench DNS ({server}) {t_name}: {e}");
            }
        }
    }
    let p = dns::probe(name);
    match &p.error {
        Some(e) => println!("  Windows (getaddrinfo): {e}"),
        None => println!(
            "  Windows (getaddrinfo): {}",
            p.addrs
                .iter()
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
    if !dns::in_zone(name) {
        println!("  (not a .test or .localhost name: the Workbench DNS refuses it)");
    }
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// `wb dns config [--enabled on|off] [--address] [--port] [--apply]`.
pub fn config(
    layout: &Layout,
    enabled: Option<bool>,
    address: Option<String>,
    port: Option<u16>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let mut s = appsettings::load(layout)?;
    let before = s.dns.clone();
    if let Some(e) = enabled {
        s.dns.enabled = e;
    }
    if let Some(a) = address {
        s.dns.address = a;
    }
    if let Some(p) = port {
        s.dns.port = p;
    }
    s.dns.socket_addr()?;
    let show = |d: &Dns| {
        format!(
            "{}, {}:{}",
            if d.enabled { "on" } else { "off" },
            d.address,
            d.port
        )
    };
    println!("DNS: {} -> {}", show(&before), show(&s.dns));
    if before == s.dns {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("save it (the tray applies it)");
        return Ok(ExitCode::SUCCESS);
    }
    appsettings::save(layout, &s)?;
    println!("Saved in {}.", layout.settings_path().display());
    match service::tray_dns_reload(layout) {
        Ok(true) => println!("The tray applied it."),
        Ok(false) => println!("The tray is not open: it applies it when it starts."),
        Err(e) => {
            println!("The tray could not start the DNS: {e}");
            return Ok(ExitCode::FAILURE);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `wb dns serve` (hidden): the responder in the foreground until Ctrl+C,
/// for tests without the tray.
pub fn serve(
    layout: &Layout,
    address: Option<String>,
    port: Option<u16>,
) -> Result<ExitCode, Error> {
    let mut d = appsettings::load(layout)?.dns;
    if let Some(a) = address {
        d.address = a;
    }
    if let Some(p) = port {
        d.port = p;
    }
    let server = dns::Server::start(d.socket_addr()?)?;
    println!(
        "Answering *.test and *.localhost on {} (UDP and TCP). Ctrl+C stops it.",
        server.addr()
    );
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

pub fn dns_command(layout: &Layout, cmd: &DnsCommand) -> Result<ExitCode, Error> {
    match cmd {
        DnsCommand::Status { json } => status(layout, *json),
        DnsCommand::Test {
            name,
            qtype,
            server,
        } => test(layout, name, *qtype, *server),
        DnsCommand::Config {
            enabled,
            address,
            port,
            apply,
        } => config(
            layout,
            enabled.map(|o| o == OnOff::On),
            address.clone(),
            *port,
            *apply,
        ),
        DnsCommand::Serve { address, port } => serve(layout, address.clone(), *port),
    }
}

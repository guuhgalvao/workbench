//! `wb nginx test|config|reload`, `wb ssl …` and `wb hosts show` (phases 9
//! and 10).

use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::Tool;
use workbench_core::web::{nginxconf, sites, ssl};
use workbench_core::{Error, Layout, web};

use super::service::TrayCtx;
use super::site::{after_apply, find, print_change, run_change, tell_tray};
use super::tools::ToolCommand;
use super::{service, tools};
use crate::Global;
use crate::ctx::{Ctx, print_json, simulation, tray_ctx};

/// `wb nginx reload`: the tray applies the configuration (nginx -t first),
/// follows the PHP groups and reloads Nginx.
pub fn reload(t: &TrayCtx<'_>) -> Result<ExitCode, Error> {
    tell_tray(t)?;
    Ok(ExitCode::SUCCESS)
}

/// `wb nginx config [--apply]`: the configuration the sites give.
pub fn config(t: &TrayCtx<'_>, apply: bool) -> Result<ExitCode, Error> {
    let f = sites::load(t.layout)?;
    run_change(t, &f, apply, "write etc\\nginx")
}

/// `wb nginx test`: generates in `tmp\nginx\next` and runs `nginx -t`.
pub fn test(layout: &Layout) -> Result<ExitCode, Error> {
    let p = nginxconf::plan(layout)?;
    let r = nginxconf::test(layout, &RealRunner, &p)?;
    println!("{}", r.output);
    if !r.tested {
        return Ok(ExitCode::SUCCESS);
    }
    Ok(if r.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

// ------------------------------------------------------------------ wb ssl

fn cert_text(s: &ssl::CertState) -> String {
    match s {
        ssl::CertState::Missing => "missing".into(),
        ssl::CertState::Ok { not_after, days } => format!("ok until {not_after} ({days} days)"),
        ssl::CertState::Expiring { not_after, days } => {
            format!("ends on {not_after} ({days} days): renewed at the next apply")
        }
        ssl::CertState::Expired { not_after } => format!("expired on {not_after}"),
        ssl::CertState::Names { missing } => format!("lacks {}", missing.join(", ")),
        ssl::CertState::OtherCa => "signed by another CA".into(),
    }
}

/// `wb ssl status`.
pub fn ssl_status(layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let sites = sites::list(layout)?;
    let st = ssl::status(layout, &sites, &ssl::UserRoot);
    if json {
        print_json(&st);
        return Ok(ExitCode::SUCCESS);
    }
    match &st.ca {
        ssl::CaState::Missing => println!("CA: none yet (wb ssl init --apply)"),
        ssl::CaState::Ready { meta } => println!(
            "CA: {} (until {}), {}",
            meta.name,
            meta.not_after,
            ssl::ca_crt(layout).display()
        ),
        ssl::CaState::Foreign { meta } => println!(
            "CA: {} was made on another PC or user: its key does not open here (wb ssl init --replace --apply)",
            meta.name
        ),
    }
    match st.trusted {
        Some(true) => println!("Trusted by this Windows user (Chrome, Edge, Firefox)."),
        Some(false) => println!("Not trusted yet: wb ssl trust --apply (Windows asks first)."),
        None => {}
    }
    for c in &st.sites {
        println!("  {:<32} {}", c.name, cert_text(&c.state));
    }
    Ok(ExitCode::SUCCESS)
}

/// `wb ssl init [--replace]`: the CA, then the certificates and the config.
pub fn ssl_init(t: &TrayCtx<'_>, replace: bool, apply: bool) -> Result<ExitCode, Error> {
    let l = t.layout;
    let state = ssl::ca_state(l);
    if !apply {
        match (&state, replace) {
            (ssl::CaState::Ready { meta }, false) => {
                println!("CA {} already here: nothing to do.", meta.name)
            }
            (ssl::CaState::Foreign { meta }, false) => println!(
                "CA {} cannot be used here (its key does not open): run with --replace",
                meta.name
            ),
            _ => {
                println!(
                    "Make a new CA \"Workbench Local CA\" (ECDSA P-256, 10 years, only .test and .localhost):"
                );
                println!("  certificate: {}", ssl::ca_crt(l).display());
                println!(
                    "  key:         {} (DPAPI of this Windows user)",
                    ssl::ca_key_path(l).display()
                );
                if replace {
                    println!(
                        r"  the current CA goes to data\backup; the sites get new certificates"
                    );
                }
                println!(
                    r"  then one certificate per site with HTTPS, and etc\nginx (nginx -t first)"
                );
                simulation("make the CA");
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    let out = ssl::init(l, replace)?;
    if out.created {
        println!("CA made: {} (until {})", out.meta.name, out.meta.not_after);
    } else {
        println!("CA already here: {}", out.meta.name);
    }
    if let Some(b) = &out.backup {
        println!("Previous CA in {}", b.display());
    }
    let f = sites::load(l)?;
    let c = web::change_sites(l, &RealRunner, &f, true)?;
    print_change(&c);
    after_apply(t.layout, &c);
    tell_tray(t)?;
    if out.created {
        println!("Next: wb ssl trust --apply (Windows asks before trusting the CA).");
    }
    Ok(ExitCode::SUCCESS)
}

/// `wb ssl trust|untrust`: the CA in the Root store of this Windows user.
pub fn ssl_trust(layout: &Layout, on: bool, apply: bool) -> Result<ExitCode, Error> {
    let ssl::CaState::Ready { meta } = ssl::ca_state(layout) else {
        return Err(Error::Service {
            name: "HTTPS".into(),
            message: "no CA of this PC yet: wb ssl init --apply".into(),
        });
    };
    if !apply {
        println!(
            "{} {} {} the \"Trusted Root Certification Authorities\" of this Windows user (no administrator).",
            if on { "Add" } else { "Remove" },
            meta.name,
            if on { "to" } else { "from" }
        );
        println!("Windows shows a confirmation: answer Yes.");
        simulation(if on { "trust the CA" } else { "remove the CA" });
        return Ok(ExitCode::SUCCESS);
    }
    if on {
        eprintln!("Windows asks for a confirmation now...");
        if ssl::trust_ca(layout, &ssl::UserRoot)? {
            println!(
                "Trusted: {} (Chrome, Edge and Firefox read it; reopen the browser).",
                meta.name
            );
        } else {
            println!("Already trusted: {}", meta.name);
        }
    } else if ssl::untrust_ca(layout, &ssl::UserRoot)? {
        println!("Removed: {}", meta.name);
    } else {
        println!("It was not trusted: nothing to do.");
    }
    Ok(ExitCode::SUCCESS)
}

/// `wb ssl renew [<site>|--all]`: the certificates made again.
pub fn ssl_renew(
    t: &TrayCtx<'_>,
    name: Option<&str>,
    all: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let l = t.layout;
    let list = sites::list(l)?;
    let targets: Vec<(String, Vec<String>)> = match (name, all) {
        (_, true) => ssl::wanted(&list),
        (Some(n), false) => {
            let s = find(&list, n)?;
            vec![(s.name.clone(), s.domains.clone())]
        }
        (None, false) => {
            let st = ssl::status(l, &list, &ssl::UserRoot);
            st.sites
                .into_iter()
                .filter(|c| c.state.needs_issue())
                .map(|c| (c.name, c.domains))
                .collect()
        }
    };
    if targets.is_empty() {
        println!("Every certificate is up to date.");
        return Ok(ExitCode::SUCCESS);
    }
    for (n, d) in &targets {
        println!("  {n}: {}", ssl::names_for(d).join(" "));
    }
    if !apply {
        simulation("make them");
        return Ok(ExitCode::SUCCESS);
    }
    for (n, d) in &targets {
        ssl::issue(l, n, d)?;
    }
    println!("{} certificate(s) made.", targets.len());
    let f = sites::load(l)?;
    let c = web::change_sites(l, &RealRunner, &f, true)?;
    after_apply(t.layout, &c);
    tell_tray(t)?;
    Ok(ExitCode::SUCCESS)
}

/// `wb ssl bundle [--apply]`: the bundle of PHP, `cacert.pem` plus the CA.
pub fn ssl_bundle(layout: &Layout, apply: bool) -> Result<ExitCode, Error> {
    let path = layout.ca_bundle_path();
    println!("Bundle of PHP: {}", path.display());
    println!(
        "  from {} and {}",
        layout.cacert_path().display(),
        ssl::ca_crt(layout).display()
    );
    let state = ssl::bundle_state(layout);
    match state {
        ssl::BundleState::Ok => {
            println!("Up to date.");
            return Ok(ExitCode::SUCCESS);
        }
        ssl::BundleState::NoCacert => {
            println!("There is no cacert.pem to start from: nothing to write.");
            return Ok(ExitCode::FAILURE);
        }
        ssl::BundleState::Missing => println!("Not written yet."),
        ssl::BundleState::Outdated => println!("Outdated (cacert.pem or the CA changed)."),
    }
    if ssl::ca_pem(layout).is_none() {
        println!("(no CA yet: only cacert.pem; wb ssl init adds the CA)");
    }
    if !apply {
        simulation("write it");
        return Ok(ExitCode::SUCCESS);
    }
    ssl::write_bundle(layout)?;
    println!("Written. PHP reads it on the next request (curl.cainfo, openssl.cafile).");
    Ok(ExitCode::SUCCESS)
}

/// `wb hosts show`: the names the sites need, the ones missing in the
/// hosts file, and the command of the elevated script.
pub fn hosts_show(layout: &Layout) -> Result<ExitCode, Error> {
    let list = sites::list(layout)?;
    let want = sites::hosts_names(&list);
    let path = workbench_core::doctor::hosts_path(layout);
    let text = std::fs::read(&path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let (names, block) = workbench_core::doctor::hosts_names(&text);
    println!("hosts file: {}", path.display());
    println!(
        "Block of the Workbench: {}",
        if block { "present" } else { "not there yet" }
    );
    let mut missing = 0;
    for n in &want {
        let ok = names.contains(n);
        if !ok {
            missing += 1;
        }
        println!("  {} {n}", if ok { "=" } else { "+" });
    }
    println!();
    if missing == 0 {
        println!("Every name is there ({}).", want.len());
    } else {
        println!("{missing} name(s) missing. In an elevated PowerShell, in the repository:");
        println!("  wb admin run hosts           (shows the change)");
        println!("  wb admin run hosts --apply   (writes it, with a backup)");
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Subcommand)]
pub enum NginxCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// Generate the configuration in tmp\nginx\next and run nginx -t (nothing changes).
    Test,
    /// The configuration the sites give, against etc\nginx; --apply writes it
    /// (after nginx -t).
    Config {
        #[arg(long)]
        apply: bool,
    },
    /// Ask the tray to apply the configuration, follow the PHP groups and
    /// reload Nginx (without stopping it).
    Reload,
}

#[derive(Subcommand)]
pub enum HostsCommand {
    /// The names the sites need and the ones missing in the hosts file.
    Show,
}

#[derive(Subcommand)]
pub enum SslCommand {
    /// The CA, whether Windows trusts it, and the certificate of each site.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Make the CA (key protected by DPAPI), then the certificates.
    Init {
        /// Make a new CA even if there is one (another PC's, for example).
        #[arg(long)]
        replace: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Put the CA in the trusted roots of this Windows user (Windows asks).
    Trust {
        #[arg(long)]
        apply: bool,
    },
    /// Take the CA out of the trusted roots of this Windows user.
    Untrust {
        #[arg(long)]
        apply: bool,
    },
    /// Make certificates again: the ones that need it, one site, or all.
    Renew {
        site: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        apply: bool,
    },
    /// The bundle of PHP (etc\ssl\cacert-workbench.pem): cacert.pem plus
    /// the CA, for curl.cainfo and openssl.cafile.
    Bundle {
        #[arg(long)]
        apply: bool,
    },
}

pub fn nginx_command(ctx: &Ctx, g: &Global, cmd: &NginxCommand) -> Result<ExitCode, Error> {
    match cmd {
        NginxCommand::Common(c) => {
            if matches!(
                c,
                ToolCommand::Use { .. }
                    | ToolCommand::Update { apply: true, .. }
                    | ToolCommand::Remove { apply: true, .. }
            ) {
                service::guard_nginx_change(&tray_ctx(ctx, g))?;
            }
            tools::tool_command(ctx, Tool::Nginx, c)
        }
        NginxCommand::Test => test(&ctx.layout),
        NginxCommand::Config { apply } => config(&tray_ctx(ctx, g), *apply),
        NginxCommand::Reload => reload(&tray_ctx(ctx, g)),
    }
}

pub fn hosts_command(layout: &Layout, cmd: &HostsCommand) -> Result<ExitCode, Error> {
    match cmd {
        HostsCommand::Show => hosts_show(layout),
    }
}

pub fn ssl_command(ctx: &Ctx, g: &Global, cmd: &SslCommand) -> Result<ExitCode, Error> {
    let t = tray_ctx(ctx, g);
    match cmd {
        SslCommand::Status { json } => ssl_status(&ctx.layout, *json),
        SslCommand::Init { replace, apply } => ssl_init(&t, *replace, *apply),
        SslCommand::Trust { apply } => ssl_trust(&ctx.layout, true, *apply),
        SslCommand::Untrust { apply } => ssl_trust(&ctx.layout, false, *apply),
        SslCommand::Renew { site, all, apply } => ssl_renew(&t, site.as_deref(), *all, *apply),
        SslCommand::Bundle { apply } => ssl_bundle(&ctx.layout, *apply),
    }
}

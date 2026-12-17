//! `wb setup`: "Começar do zero" in the terminal (phase 23).

use std::process::ExitCode;

use clap::Args;
use workbench_core::Error;
use workbench_core::php::install::RealPhp;
use workbench_core::platform::exec::RealRunner;
use workbench_core::setup::{self, Host, Item, Request, Step};
use workbench_core::web::ssl;

use crate::Global;
use crate::ctx::{CliProgress, Ctx, VersionCtx, print_json, tray_ctx};

#[derive(Args)]
pub struct SetupArgs {
    /// What to install: php,composer,node@22,… (default: what is on this PC,
    /// or the suggestion).
    #[arg(long, value_delimiter = ',', conflicts_with_all = ["suggested", "resume", "discard"])]
    stack: Vec<String>,
    /// The suggested stack, whatever is on this PC.
    #[arg(long, conflicts_with_all = ["resume", "discard"])]
    suggested: bool,
    /// Do not change the user PATH and variables.
    #[arg(long)]
    no_integrate: bool,
    /// No .test domains (the DNS and the Windows rule).
    #[arg(long)]
    no_dns: bool,
    /// No local certificate authority.
    #[arg(long)]
    no_https: bool,
    /// Start Workbench with Windows.
    #[arg(long)]
    autostart: bool,
    /// Go on with the setup that stopped.
    #[arg(long, conflicts_with = "discard")]
    resume: bool,
    /// Forget the setup that stopped (what was installed stays).
    #[arg(long)]
    discard: bool,
    /// Do it (without this, only show what would be done).
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    json: bool,
}

struct CliHost<'a> {
    system: setup::System<'a>,
}

impl Host for CliHost<'_> {
    fn step(&self, step: Step, request: &Request) -> Result<(), Error> {
        self.system.step(step, request)
    }

    fn progress(&self, step: Step, done: usize, total: usize) {
        println!("[{}/{total}] {}", done + 1, step_text(step));
    }
}

fn step_text(step: Step) -> String {
    match step {
        Step::Prepare => "folders, PHP profile and cacert.pem".into(),
        Step::Admin => "Windows asks for administrator (Visual C++, .test rule)".into(),
        Step::Install { item } => format!("install {}", item.key()),
        Step::Integrate => "user PATH and variables".into(),
        Step::Autostart => "start with Windows".into(),
        Step::Https => "local certificate authority".into(),
        Step::Database { item } => format!("data folder of {}", item.key()),
        Step::Services => "start the services".into(),
        Step::MysqlRoot => "set the password of root (MySQL)".into(),
    }
}

fn bad(message: impl Into<String>) -> Error {
    Error::BadData {
        what: "wb setup".into(),
        message: message.into(),
    }
}

pub fn setup_command(ctx: &Ctx, g: &Global, args: &SetupArgs) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    if args.discard {
        if args.apply {
            setup::discard(layout)?;
            println!("The stopped setup was forgotten.");
        } else {
            println!(
                "Would forget the stopped setup; what was installed stays.\nSimulation: add --apply."
            );
        }
        return Ok(ExitCode::SUCCESS);
    }

    let found = setup::detect(layout, &ctx.user, &ctx.system, &RealRunner);
    let request = if args.resume {
        setup::journal(layout)
            .filter(|j| !j.finished)
            .map(|j| j.request)
            .ok_or_else(|| bad("there is no stopped setup to resume"))?
    } else {
        let picks = if !args.stack.is_empty() {
            setup::parse_stack(&args.stack.join(",")).map_err(bad)?
        } else if args.suggested {
            setup::suggested(&[])
        } else {
            setup::suggested(&found)
        };
        Request {
            picks,
            integrate: !args.no_integrate,
            autostart: args.autostart,
            dns: !args.no_dns,
            https: !args.no_https,
        }
    };
    let (picks, added) = setup::resolve(&request.picks);
    let request = Request { picks, ..request };
    let facts = setup::facts(layout);
    let steps = request.steps(facts);
    let v = VersionCtx::new(layout, ctx.catalog_dir.as_deref(), ctx.trash_dir.as_deref())?;
    let downloads = setup::downloads(layout, &request.picks, v.fetcher.as_ref());

    if args.json && !args.apply {
        print_json(&serde_json::json!({
            "detected": found,
            "request": request,
            "added": added,
            "steps": steps,
            "downloads": downloads,
        }));
        return Ok(ExitCode::SUCCESS);
    }

    if !found.is_empty() {
        println!("On this PC (kept as it is):");
        for d in &found {
            println!(
                "  {:<11} {:<12} {}",
                d.item.key(),
                d.version.as_deref().unwrap_or("?"),
                d.folder.display()
            );
        }
    }
    println!("\nStack:");
    for d in &downloads {
        let what = match (&d.version, d.installed) {
            (Some(v), true) => format!("{v} (installed)"),
            (Some(v), false) => format!("{v} (to download)"),
            (None, _) => format!("? ({})", d.problem.as_deref().unwrap_or("unknown")),
        };
        println!("  {:<11} {what}", d.item.key());
    }
    if request.picks.iter().any(|p| p.item == Item::Postgis) {
        println!("  {:<11} the newest package", "postgis");
    }
    for a in &added {
        println!(
            "  + {} was added: {} needs it",
            a.item.key(),
            a.needed_by.key()
        );
    }
    println!("\nSteps:");
    for (i, s) in steps.iter().enumerate() {
        println!("  {}. {}", i + 1, step_text(*s));
    }
    let (vc, dns) = request.admin(facts);
    if vc || dns {
        println!("\nAdministrator: asked once by Windows.");
    } else if !facts.real {
        println!("\nAdministrator: never asked on a test root.");
    }

    if !args.apply {
        println!("\nSimulation: nothing was changed; add --apply.");
        return Ok(ExitCode::SUCCESS);
    }

    let password = if request.needs_password() {
        Some(super::postgres::new_password(
            "Password of the databases (root of MySQL and postgres)",
        )?)
    } else {
        None
    };
    let exe = layout.workbench_exe();
    let progress = CliProgress::new();
    let t = tray_ctx(ctx, g);
    let start = |keys: &[&str]| -> Result<(), Error> {
        for k in keys {
            if super::service::start(&t, Some(k), false)? != ExitCode::SUCCESS {
                return Err(bad(format!("the service {k} did not start")));
            }
        }
        Ok(())
    };
    let host = CliHost {
        system: setup::System {
            layout,
            tools: v.tools(&progress),
            runner: &RealRunner,
            php: &RealPhp,
            user: &ctx.user,
            system: &ctx.system,
            run_key: &ctx.run,
            exe: &exe,
            trust: &ssl::UserRoot,
            password: password.as_ref(),
            start_services: &start,
        },
    };
    println!();
    setup::run(layout, &request, facts, &host)?;
    progress.finish();
    println!("\nDone. Open a new terminal to use the tools.");
    Ok(ExitCode::SUCCESS)
}

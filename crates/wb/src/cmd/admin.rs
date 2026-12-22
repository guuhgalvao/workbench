//! `wb admin`: the closed list of actions that need administrator (phase 23).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Subcommand};
use workbench_core::Error;
use workbench_core::admin::{self, Action, Step};

use crate::ctx::{CliProgress, Ctx, VersionCtx, print_json};

#[derive(Subcommand)]
pub enum AdminCommand {
    /// List the actions that may ask for administrator.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Write the script of an action to a folder, to run it by hand.
    Script {
        /// The action (see `wb admin list`).
        action: String,
        /// The folder to write to; a file that is there is never replaced.
        #[arg(long)]
        out: PathBuf,
    },
    /// Show what an action would change; with --apply, ask for administrator.
    Run {
        /// The action (see `wb admin list`).
        action: String,
        #[command(flatten)]
        options: RunOptions,
        /// Ask Windows for administrator and apply.
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Args)]
pub struct RunOptions {
    /// Undo: the name of a folder of data\backup.
    #[arg(long)]
    undo: Option<String>,
    /// dns-rule: the address of the DNS of Workbench.
    #[arg(long)]
    address: Option<String>,
    /// dns-rule: remove the rule.
    #[arg(long)]
    remove: bool,
    /// hosts: also remove the lines of Laragon.
    #[arg(long)]
    remove_laragon: bool,
    /// hosts: put the permissions of the file back.
    #[arg(long)]
    restore_acl: bool,
    /// system-path-php and cli-system: a PATH entry to remove (repeat it).
    #[arg(long)]
    entry: Vec<String>,
    /// ssh-agent: Automatic or Manual.
    #[arg(long)]
    start_type: Option<String>,
    /// java-system: keep the JAVA_HOME of the system.
    #[arg(long)]
    keep_java_home: bool,
    /// windows-service and pg-service: the service.
    #[arg(long)]
    service: Option<String>,
    /// cli-system: the managed CLI (gh, flyctl or kubectl); its entries go
    /// in --entry.
    #[arg(long)]
    cli: Option<String>,
}

fn action_of(id: &str) -> Result<Action, Error> {
    Action::parse(id).ok_or_else(|| Error::Admin {
        message: format!("'{id}' is not an action; see `wb admin list`"),
    })
}

pub fn admin_command(ctx: &Ctx, c: &AdminCommand) -> Result<ExitCode, Error> {
    match c {
        AdminCommand::List { json } => {
            if *json {
                let ids: Vec<_> = Action::ALL.iter().map(|a| a.id()).collect();
                print_json(&ids);
                return Ok(ExitCode::SUCCESS);
            }
            for a in Action::ALL {
                match a.script() {
                    Some(s) => println!("{:<16} {}", a.id(), s.file),
                    None => println!("{:<16} the VC++ installer of Microsoft", a.id()),
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        AdminCommand::Script { action, out } => {
            let a = action_of(action)?;
            let s = a.script().ok_or_else(|| Error::Admin {
                message: format!("'{}' has no script", a.id()),
            })?;
            let path = admin::save_script(s, out)?;
            println!("Written: {}", path.display());
            println!("Run it without -Apply first; -Apply needs an elevated PowerShell.");
            Ok(ExitCode::SUCCESS)
        }
        AdminCommand::Run {
            action,
            options,
            apply,
        } => run(ctx, action_of(action)?, options, *apply),
    }
}

fn run(ctx: &Ctx, action: Action, o: &RunOptions, apply: bool) -> Result<ExitCode, Error> {
    let mut step = Step::new(action);
    step.undo = o.undo.clone();
    step.options.address = o.address.clone();
    step.options.remove = o.remove;
    step.options.remove_laragon = o.remove_laragon;
    step.options.restore_acl = o.restore_acl;
    step.options.entries = o.entry.clone();
    step.options.start_type = o.start_type.clone();
    step.options.keep_java_home = o.keep_java_home;
    step.options.service = o.service.clone();
    step.options.cli = o.cli.clone();
    if action.reads_user_env() {
        step.options.user_env = admin::user_env(&ctx.user)?;
    }
    let simulated = admin::simulate(&ctx.layout, &step)?;
    print!("{}", simulated.output);
    if !apply {
        println!("\nNothing changed. Add --apply to ask for administrator.");
        return Ok(ExitCode::from(u8::from(!simulated.ok())));
    }
    if !simulated.ok() {
        println!("\nThe simulation stopped; nothing was asked.");
        return Ok(ExitCode::from(1));
    }
    if !ctx.layout.is_real() {
        println!("\nA test root never asks for administrator.");
        return Ok(ExitCode::from(1));
    }
    if action == Action::Vcredist {
        let v = VersionCtx::new(
            &ctx.layout,
            ctx.catalog_dir.as_deref(),
            ctx.trash_dir.as_deref(),
        )?;
        let progress = CliProgress::new();
        admin::download_vcredist(&ctx.layout, &v.tools(&progress))?;
        progress.finish();
    }
    match admin::request(&ctx.layout, &ctx.layout.workbench_exe(), vec![step])? {
        None => {
            println!("The request was refused; nothing changed.");
            Ok(ExitCode::from(1))
        }
        Some(report) => {
            let mut ok = true;
            for s in &report.steps {
                print!("{}", s.output);
                ok &= s.ok();
            }
            Ok(ExitCode::from(u8::from(!ok)))
        }
    }
}

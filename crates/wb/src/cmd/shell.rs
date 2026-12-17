//! `wb shell`: the terminal hook of PowerShell (phase 22).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Subcommand, ValueEnum};
use workbench_core::Error;
use workbench_core::shell::{self, HookPlan, ShellEnv, ShellHost};
use workbench_core::util::textdiff;

use crate::ctx::{Ctx, print_json, simulation};

#[derive(Subcommand)]
pub enum ShellCommand {
    /// The PATH and JAVA_HOME the hook sets in a folder (read only).
    Env {
        /// The folder (default: the current one).
        folder: Option<PathBuf>,
        /// The contract the hook reads.
        #[arg(long)]
        json: bool,
    },
    /// The hook in the PowerShell profile: show (the default), install,
    /// remove or undo.
    Hook {
        #[command(subcommand)]
        action: Option<HookCommand>,
    },
}

#[derive(Subcommand)]
pub enum HookCommand {
    /// The profile of each PowerShell, the execution policy and the script.
    Show {
        /// Print the state as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Adds a marked block to the profile, showing the diff; --apply writes it.
    Install {
        /// Which profile.
        #[arg(long, value_enum, default_value = "all")]
        host: HostChoice,
        /// Write it; without it, only the diff.
        #[arg(long)]
        apply: bool,
    },
    /// Takes the block out of the profiles.
    Remove {
        /// Write it; without it, only the diff.
        #[arg(long)]
        apply: bool,
    },
    /// Puts the profiles back as a backup of data\backup kept them.
    Undo {
        /// The data\backup\<ts>-shell-hook folder.
        backup: PathBuf,
        /// Write it; without it, only the diff.
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum HostChoice {
    Powershell,
    Pwsh,
    /// Every PowerShell on the PC.
    All,
}

pub fn shell_command(ctx: &Ctx, command: &ShellCommand) -> Result<ExitCode, Error> {
    match command {
        ShellCommand::Env { folder, json } => env(ctx, folder.as_deref(), *json),
        ShellCommand::Hook { action } => {
            let env = ShellEnv::for_layout(&ctx.layout, ctx.home.as_deref())?;
            match action {
                None => show(ctx, &env, false),
                Some(HookCommand::Show { json }) => show(ctx, &env, *json),
                Some(HookCommand::Install { host, apply }) => {
                    let hosts: Vec<ShellHost> = match host {
                        HostChoice::Powershell => vec![ShellHost::Powershell],
                        HostChoice::Pwsh => vec![ShellHost::Pwsh],
                        HostChoice::All => {
                            ShellHost::ALL.into_iter().filter(|h| env.has(*h)).collect()
                        }
                    };
                    let plan = shell::plan_install(&ctx.layout, &env, &hosts)?;
                    write(ctx, &env, &plan, *apply, "install the hook")
                }
                Some(HookCommand::Remove { apply }) => {
                    let plan = shell::plan_remove(&ctx.layout, &env, &ShellHost::ALL)?;
                    write(ctx, &env, &plan, *apply, "remove the hook")
                }
                Some(HookCommand::Undo { backup, apply }) => {
                    let plan = shell::plan_undo(&ctx.layout, &env, backup)?;
                    write(ctx, &env, &plan, *apply, "put the profiles back")
                }
            }
        }
    }
}

fn env(ctx: &Ctx, folder: Option<&std::path::Path>, json: bool) -> Result<ExitCode, Error> {
    let failed = |path: &std::path::Path, source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    let dir = match folder {
        Some(f) => std::path::absolute(f).map_err(|e| failed(f, e))?,
        None => std::env::current_dir().map_err(|e| failed(".".as_ref(), e))?,
    };
    let path = std::env::var("PATH").unwrap_or_default();
    let got = shell::env_for(&ctx.layout, &dir, &path)?;
    if json {
        println!("{}", got.to_json());
        return Ok(ExitCode::SUCCESS);
    }
    println!("{}", got.dir.display());
    for p in &got.paths {
        println!("  PATH       {}", p.display());
    }
    if let Some(j) = &got.java_home {
        println!("  JAVA_HOME  {}", j.display());
    }
    if let Some(b) = &got.base {
        for entry in &b.entries {
            println!("  moved      {entry} (before {})", b.before);
        }
    }
    for n in &got.notes {
        println!("  note       {n}");
    }
    if got.paths.is_empty() && got.base.is_none() && got.notes.is_empty() {
        println!("  nothing to change");
    }
    if !got.paths.is_empty() {
        let joined: Vec<String> = got.paths.iter().map(|p| p.display().to_string()).collect();
        println!();
        println!("Without the hook, in this PowerShell:");
        println!(
            "  $env:Path = '{};' + $env:Path",
            joined.join(";").replace('\'', "''")
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn show(ctx: &Ctx, env: &ShellEnv, json: bool) -> Result<ExitCode, Error> {
    let status = shell::hook_status(&ctx.layout, env)?;
    if json {
        print_json(&status);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "Script  {} ({})",
        status.script.display(),
        status.script_state
    );
    for h in &status.hosts {
        println!();
        if !h.found && !h.exists {
            println!("{}: not installed", h.name);
            continue;
        }
        println!("{}", h.name);
        println!(
            "  profile  {}{}",
            h.profile.display(),
            if h.exists { "" } else { " (does not exist)" }
        );
        let hook = match (h.installed, h.current) {
            (false, _) => "not installed",
            (true, true) => "installed",
            (true, false) => "installed, out of date (wb shell hook install)",
        };
        println!("  hook     {hook}");
        println!("  policy   {}", h.policy);
        if h.blocked {
            println!(
                "  warning: with this execution policy the profile does not load; changing it is up to you"
            );
        }
        if h.prompt_after {
            println!(
                "  warning: the prompt is set again after the block, so the hook does not run; move the block to the end"
            );
        }
    }
    println!();
    println!("cmd and Git Bash have no hook: use \"wb shell env\" or the terminal of the project.");
    Ok(ExitCode::SUCCESS)
}

fn write(
    ctx: &Ctx,
    env: &ShellEnv,
    plan: &HookPlan,
    apply: bool,
    what: &str,
) -> Result<ExitCode, Error> {
    if !plan.changed {
        println!("nothing to change");
        return Ok(ExitCode::SUCCESS);
    }
    if plan.writes_script {
        let when = if apply { "written" } else { "to be written" };
        println!("{} ({when})", plan.script.display());
    }
    for p in plan.profiles.iter().filter(|p| p.changed) {
        println!("{} ({})", p.path.display(), p.name);
        print!("{}", textdiff::to_text(&p.hunks));
    }
    if !apply {
        simulation(what);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(backup) = shell::apply_hook(&ctx.layout, env, plan)? {
        println!("backup: {}", backup.display());
    }
    println!("done; open a new terminal");
    Ok(ExitCode::SUCCESS)
}

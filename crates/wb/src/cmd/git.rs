//! `wb git` (phase 18): the Git of Workbench (bin\git), one version only.

use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::tools::Tool;
use workbench_core::tools::git::{self, system, system::SystemConfigPlan};
use workbench_core::util::textdiff;
use workbench_core::{Error, Layout};

use super::git_user::{
    ConfigCommand, IgnoreCommand, SshCommand, config_command, ignore_command, ssh_command,
    status_command,
};
use super::tools::{
    available, current, delete_package_cmd, install_cmd, list, remove_cmd, update_cmd,
};
use crate::ctx::{Ctx, VersionCtx, simulation};

#[derive(Subcommand)]
pub enum GitCommand {
    /// The version installed (there is only one, and it is the active one).
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show the active version (the target of the bin\git\current junction).
    Current {
        #[arg(long)]
        json: bool,
    },
    /// The newest stable Git for Windows (PortableGit) that can be downloaded.
    Available {
        /// Download the list again (it is cached for 12 hours).
        #[arg(long)]
        refresh: bool,
        #[arg(long)]
        json: bool,
    },
    /// Download (SHA-256 and Authenticode signature checked) and install the
    /// newest Git. Refused when one is already installed: use update.
    Install {
        #[arg(long)]
        apply: bool,
    },
    /// Install the newest Git, make it the active one and move the old one
    /// to the Recycle Bin (there is only one version at a time).
    Update {
        #[arg(long)]
        apply: bool,
    },
    /// Move the installed Git to the Recycle Bin (and remove the junction).
    Remove {
        #[arg(long)]
        apply: bool,
        /// Keep the downloaded package in data\downloads.
        #[arg(long)]
        keep_package: bool,
    },
    /// Delete for good a downloaded package of Git.
    DeletePackage {
        version: String,
        #[arg(long)]
        apply: bool,
    },
    /// Write the settings of Workbench for the installed Git: the [include]
    /// in its etc\gitconfig and the etc\git\gitconfig (seeded from the Git of
    /// the system, with the diff shown first; an existing file is kept).
    Repair {
        #[arg(long)]
        apply: bool,
    },
    /// The version, the newest one, where `git` comes from in the PATH, the
    /// identity, the SSH keys and the agent of Windows.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// The user's Git config: show, set, unset (diff and backup first).
    #[command(subcommand)]
    Config(ConfigCommand),
    /// The global ignore file.
    #[command(subcommand)]
    Ignore(IgnoreCommand),
    /// SSH keys: list, generate, print the public key, add to the agent.
    #[command(subcommand)]
    Ssh(SshCommand),
}

pub fn git_command(ctx: &Ctx, cmd: &GitCommand) -> Result<ExitCode, Error> {
    match cmd {
        GitCommand::List { json } => return list(&ctx.layout, Tool::Git, *json),
        GitCommand::Current { json } => return current(&ctx.layout, Tool::Git, *json),
        GitCommand::Status { json } => return status_command(ctx, &ctx.layout, *json),
        GitCommand::Config(c) => return config_command(ctx, c),
        GitCommand::Ignore(c) => return ignore_command(ctx, c),
        GitCommand::Ssh(c) => return ssh_command(ctx, c),
        _ => {}
    }
    let v = VersionCtx::new(
        &ctx.layout,
        ctx.catalog_dir.as_deref(),
        ctx.trash_dir.as_deref(),
    )?;
    match cmd {
        GitCommand::Available { refresh, json } => available(&v, Tool::Git, *refresh, false, *json),
        GitCommand::Install { apply } => {
            let seed = system::plan(&ctx.layout, system::system_git_config().as_deref())?;
            print_system_plan(&seed);
            let code = install_cmd(&v, Tool::Git, "latest", *apply)?;
            if *apply && code == ExitCode::SUCCESS {
                git::apply_repair(
                    &ctx.layout,
                    &git::plan_repair(&ctx.layout, system::system_git_config().as_deref())?,
                )?;
                println!(
                    "Settings of Workbench: {}",
                    ctx.layout.git_config().display()
                );
            }
            Ok(code)
        }
        GitCommand::Repair { apply } => repair(&ctx.layout, *apply),
        GitCommand::Update { apply } => update_cmd(&v, Tool::Git, None, true, false, false, *apply),
        GitCommand::DeletePackage { version, apply } => {
            delete_package_cmd(&ctx.layout, Tool::Git.key(), version, *apply)
        }
        GitCommand::Remove {
            apply,
            keep_package,
        } => remove_cmd(
            &v,
            Tool::Git,
            &installed_name(&ctx.layout)?,
            *apply,
            *keep_package,
            &ctx.user,
        ),
        GitCommand::List { .. }
        | GitCommand::Current { .. }
        | GitCommand::Status { .. }
        | GitCommand::Config(_)
        | GitCommand::Ignore(_)
        | GitCommand::Ssh(_) => unreachable!("handled above"),
    }
}

fn print_system_plan(p: &SystemConfigPlan) {
    println!("Settings of Workbench: {}", p.path.display());
    if p.exists {
        println!("  already there: kept as it is.");
        return;
    }
    match &p.from {
        Some(from) => println!("  seeded from the choices in {}", from.display()),
        None => println!("  no Git of the system found: only the defaults"),
    }
    for (k, v) in &p.migrated {
        println!("  keeps {k} = {v}");
    }
    println!("  (http.sslCAInfo is not kept: Git uses the Windows certificate store, schannel)");
    print!("{}", textdiff::to_text(&p.hunks));
}

fn repair(layout: &Layout, apply: bool) -> Result<ExitCode, Error> {
    let found = workbench_core::tools::discover(layout, Tool::Git)?;
    if found.installs.is_empty() {
        println!("Git is not installed in bin\\git: run wb git install first.");
        return Ok(ExitCode::SUCCESS);
    }
    let plan = git::plan_repair(layout, system::system_git_config().as_deref())?;
    print_system_plan(&plan.system);
    match &plan.include_in {
        Some(dir) => println!(
            "  {}: gets an [include] of the settings of Workbench",
            dir.join(r"etc\gitconfig").display()
        ),
        None => println!("  the Git installed already includes the settings of Workbench"),
    }
    if plan.is_noop() {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("write it");
        return Ok(ExitCode::SUCCESS);
    }
    git::apply_repair(layout, &plan)?;
    println!("Done.");
    Ok(ExitCode::SUCCESS)
}

/// The folder name of the one Git installed (the query `remove` takes).
fn installed_name(layout: &Layout) -> Result<String, Error> {
    let found = workbench_core::tools::discover(layout, Tool::Git)?;
    match found.installs.first() {
        Some(i) => Ok(i.name.clone()),
        None => Err(Error::ToolVersionNotFound {
            tool: "Git",
            query: "the installed version".into(),
            available: Vec::new(),
        }),
    }
}

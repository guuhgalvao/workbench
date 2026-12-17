//! `wb composer migrate|info` (phase 18) and the dispatch of the other
//! `wb composer` commands (the version commands every tool shares).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::Tool;
use workbench_core::tools::composer::{self, LauncherState, Standing};
use workbench_core::{Error, Layout};

use super::tools::{ToolCommand, tool_command};
use crate::ctx::{Ctx, VersionCtx, print_json, simulation};

#[derive(Subcommand)]
pub enum ComposerCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// Move the loose bin\composer\composer.phar into a version folder
    /// (bin\composer\composer-<v>) with the current junction and the fixed
    /// launchers. The phar is checked against the SHA-256 getcomposer.org
    /// publishes; nothing is downloaded or deleted, and the old launchers
    /// are saved in data\backup\<ts>-composer (--undo <that folder> goes back).
    Migrate {
        #[arg(long)]
        apply: bool,
        /// Go back to the state before a migration: the backup folder it made.
        #[arg(long, value_name = "FOLDER")]
        undo: Option<PathBuf>,
    },
    /// The global packages, the cache and the kinds and hosts of auth.json
    /// (never a token or a password).
    Info {
        #[arg(long)]
        json: bool,
    },
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

pub fn migrate(v: &VersionCtx<'_>, undo: Option<&Path>, apply: bool) -> Result<ExitCode, Error> {
    if let Some(backup) = undo {
        let plan = composer::plan_undo(backup)?;
        println!("Undo the migration of {}:", backup.display());
        println!(
            "  {} goes back to {}",
            plan.phar_from.display(),
            plan.phar_to.display()
        );
        println!("  bin\\composer\\current is removed (the junction only)");
        for l in &plan.launchers {
            println!("  launcher {l}: the saved one comes back");
        }
        if !apply {
            simulation("undo it");
            return Ok(ExitCode::SUCCESS);
        }
        composer::apply_undo(v.layout, &plan)?;
        println!("Done.");
        return Ok(ExitCode::SUCCESS);
    }
    let Some(plan) = composer::plan_migrate(v.layout, &RealRunner, v.fetcher.as_ref())? else {
        println!(
            "Nothing to migrate: there is no loose {}.",
            composer::legacy_phar(v.layout).display()
        );
        return Ok(ExitCode::SUCCESS);
    };
    println!("Composer {} ({})", plan.version, plan.phar.display());
    println!(
        "  sha256 {} (the one getcomposer.org publishes)",
        plan.sha256
    );
    println!("  moves to {}", plan.dest.join("composer.phar").display());
    println!(
        "  bin\\composer\\current will point to {}",
        plan.dest.display()
    );
    for l in &plan.launchers {
        println!(
            "  launcher {} is replaced; the old one is saved first",
            l.display()
        );
    }
    println!("  backup:  {}", plan.backup.display());
    if !apply {
        simulation("move it");
        return Ok(ExitCode::SUCCESS);
    }
    let out = composer::apply_migrate(v.layout, &plan)?;
    println!(
        "Done: Composer {} is in {}.",
        out.version,
        out.dir.display()
    );
    println!("  Saved: {}", out.backup.display());
    println!(
        "  Undo with: wb composer migrate --undo {} --apply",
        out.backup.display()
    );
    Ok(ExitCode::SUCCESS)
}

pub fn info(layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let i = composer::info(layout)?;
    if json {
        print_json(&i);
        return Ok(ExitCode::SUCCESS);
    }
    let standing = match i.standing {
        Standing::Missing => "not installed",
        Standing::Unmanaged => "a loose composer.phar (wb composer migrate)",
        Standing::Managed => "managed by Workbench",
        Standing::NoCurrent => "versions installed, none active (wb composer use <version>)",
    };
    let launchers = match i.launchers {
        LauncherState::Ours => "Workbench's",
        LauncherState::Missing => "missing",
        LauncherState::Other => "not Workbench's",
    };
    println!("Composer: {standing}; launchers {launchers}");
    println!("home:     {}", i.home.display());
    println!(
        "cache:    {} ({})",
        i.cache_dir.display(),
        mb(i.cache_bytes)
    );
    println!("global packages: {}", i.globals.len());
    for g in &i.globals {
        println!("  {} {}", g.name, g.constraint);
    }
    if !i.bins.is_empty() {
        println!("vendor\\bin: {}", i.bins.join(", "));
    }
    if i.auth_file {
        println!(
            "auth.json: {} entries (tokens are never shown)",
            i.auth.len()
        );
        for a in &i.auth {
            println!("  {} {}", a.kind, a.host);
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn composer_command(ctx: &Ctx, cmd: &ComposerCommand) -> Result<ExitCode, Error> {
    match cmd {
        ComposerCommand::Common(c) => tool_command(ctx, Tool::Composer, c),
        ComposerCommand::Migrate { apply, undo } => {
            let v = VersionCtx::new(
                &ctx.layout,
                ctx.catalog_dir.as_deref(),
                ctx.trash_dir.as_deref(),
            )?;
            migrate(&v, undo.as_deref(), *apply)
        }
        ComposerCommand::Info { json } => info(&ctx.layout, *json),
    }
}

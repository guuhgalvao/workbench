//! `wb layout migrate`: a root from before phase 16 goes to the new layout
//! of `data\` and `tmp\` (one folder per tool, `tmp\php`, the logs in
//! `data\logs`).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::integration::layout_migrate::{self, LayoutPlan, Move, UndoPlan};
use workbench_core::integration::{VarPlan, VarState};
use workbench_core::layout::Layout;
use workbench_core::php::install::RealPhp;
use workbench_core::{Error, install::download::Tools};

use super::{php_profile, service, system};
use crate::Global;
use crate::ctx::{CliProgress, Ctx, VersionCtx, simulation, tray_ctx};

#[derive(Subcommand)]
pub enum LayoutCommand {
    /// Move the caches (data\npm\cache, data\pnpm\cache, data\uv\cache,
    /// data\python\pip-cache and data\python\user), the PHP temporaries
    /// (tmp\php) and the logs (data\logs) out of the places of before, and
    /// point the user variables, the npmrc of each Node version and the PHP
    /// profile at them (every php.ini is written again, with its diff). A
    /// backup goes to data\backup\<ts>-layout first. Simulated unless
    /// --apply is given.
    Migrate {
        /// Do it.
        #[arg(long)]
        apply: bool,
        /// Undo the migration saved in this folder (data\backup\<ts>-layout).
        #[arg(long, value_name = "FOLDER")]
        undo: Option<PathBuf>,
    },
}

pub fn layout_command(ctx: &Ctx, g: &Global, c: &LayoutCommand) -> Result<ExitCode, Error> {
    match c {
        LayoutCommand::Migrate { apply, undo: None } => migrate(ctx, g, *apply),
        LayoutCommand::Migrate {
            apply,
            undo: Some(dir),
        } => undo(ctx, g, dir, *apply),
    }
}

fn rel(layout: &Layout, p: &Path) -> String {
    p.strip_prefix(&layout.root)
        .unwrap_or(p)
        .display()
        .to_string()
}

fn print_moves(layout: &Layout, title: &str, moves: &[Move]) {
    if moves.is_empty() {
        return;
    }
    println!("{title}");
    for m in moves {
        println!("  {} -> {}", rel(layout, &m.from), rel(layout, &m.to));
    }
}

fn print_vars(vars: &[VarPlan]) {
    if vars.is_empty() {
        return;
    }
    println!("User variables:");
    for v in vars {
        if let VarState::Obsolete { value } = &v.state {
            println!("  {}: {} -> {}", v.name, value.raw, v.ours);
        }
    }
}

fn print_plan(layout: &Layout, plan: &LayoutPlan) {
    let p = &plan.pending;
    print_moves(layout, "Folders and logs:", &p.moves);
    for c in &p.conflicts {
        println!(
            "  ! {} and {} both exist: move one aside by hand",
            rel(layout, &c.from),
            rel(layout, &c.to)
        );
    }
    if !p.temp_files.is_empty() {
        println!(
            "PHP temporaries: {} file(s) in tmp -> tmp\\php (the ones in use stay)",
            p.temp_files.len()
        );
    }
    print_vars(&p.vars);
    if !p.npmrc.is_empty() {
        println!("npmrc (cache={}):", layout.npm_cache().display());
        for c in &p.npmrc {
            println!("  {}", rel(layout, &c.path));
        }
    }
    if !p.profile.is_empty() || !p.profile_kept.is_empty() {
        println!("PHP profile ({}):", layout.profile_path().display());
        for k in &p.profile {
            println!("  {}: {} -> {}", k.key, k.value, k.new);
        }
        for k in &p.profile_kept {
            println!(
                "  {}: {} (changed by hand: it stays; the new default is {})",
                k.key, k.value, k.new
            );
        }
    }
    if let Some(a) = &plan.apply_all {
        println!();
        php_profile::print_apply_all(a);
    }
}

fn tools<'a>(v: &'a VersionCtx<'a>, progress: &'a CliProgress) -> Tools<'a> {
    Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress,
    }
}

fn migrate(ctx: &Ctx, g: &Global, apply: bool) -> Result<ExitCode, Error> {
    let v = VersionCtx::new(
        &ctx.layout,
        ctx.catalog_dir.as_deref(),
        ctx.trash_dir.as_deref(),
    )?;
    let progress = CliProgress::new();
    let t = tools(&v, &progress);
    let plan = layout_migrate::plan(&ctx.layout, &ctx.user, &t, &RealPhp, apply)?;
    progress.finish();
    print_plan(&ctx.layout, &plan);
    if plan.is_noop() {
        println!("Nothing to do: this root already uses the new layout.");
        return Ok(ExitCode::SUCCESS);
    }
    if !plan.pending.conflicts.is_empty() {
        return Ok(ExitCode::FAILURE);
    }
    if plan.apply_all.as_ref().is_some_and(|a| a.save.has_errors()) {
        return Ok(ExitCode::FAILURE);
    }
    if !apply {
        simulation("move them (with a backup in data\\backup\\<ts>-layout)");
        return Ok(ExitCode::SUCCESS);
    }
    let out = layout_migrate::apply(&ctx.layout, &t, &RealPhp, &plan)?;
    progress.finish();
    println!();
    println!("Moved {} folder(s) or log(s).", out.moved.len());
    if out.temp_moved > 0 {
        println!(
            "Moved {} PHP temporary file(s) to tmp\\php.",
            out.temp_moved
        );
    }
    println!("Backup: {}", out.backup.display());
    let mut code = ExitCode::SUCCESS;
    if let Some(a) = &out.apply_all {
        code = php_profile::print_apply_all_outcome(a);
        service::restart_php_groups(&tray_ctx(ctx, g))?;
    }
    if out.changed_environment() {
        system::broadcast(&ctx.user)?;
    }
    println!(
        "To undo: wb layout migrate --undo \"{}\" --apply",
        out.backup.display()
    );
    Ok(code)
}

fn print_undo(layout: &Layout, plan: &UndoPlan) {
    print_moves(layout, "Back to the old places:", &plan.moves);
    for m in &plan.skipped {
        println!(
            "  ! {} stays: {} is gone or {} exists again",
            rel(layout, &m.from),
            rel(layout, &m.from),
            rel(layout, &m.to)
        );
    }
    if !plan.vars.is_empty() {
        println!("User variables:");
        for v in &plan.vars {
            let show = |x: &Option<workbench_core::platform::env::EnvValue>| {
                x.as_ref()
                    .map(|v| v.raw.clone())
                    .unwrap_or_else(|| "(not set)".into())
            };
            println!("  {}: {} -> {}", v.name, show(&v.now), show(&v.before));
        }
    }
    if !plan.npmrc.is_empty() {
        println!("npmrc, from the backup:");
        for m in &plan.npmrc {
            println!("  {}", rel(layout, &m.from));
        }
    }
    if let Some(a) = &plan.apply_all {
        println!();
        php_profile::print_apply_all(a);
    }
}

fn undo(ctx: &Ctx, g: &Global, dir: &Path, apply: bool) -> Result<ExitCode, Error> {
    let v = VersionCtx::new(
        &ctx.layout,
        ctx.catalog_dir.as_deref(),
        ctx.trash_dir.as_deref(),
    )?;
    let progress = CliProgress::new();
    let t = tools(&v, &progress);
    let plan = layout_migrate::plan_undo(&ctx.layout, &ctx.user, dir, &t, &RealPhp, apply)?;
    progress.finish();
    print_undo(&ctx.layout, &plan);
    if plan.is_noop() {
        println!("Nothing to undo.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("undo it");
        return Ok(ExitCode::SUCCESS);
    }
    let out = layout_migrate::apply_undo(&ctx.layout, &t, &RealPhp, &plan)?;
    progress.finish();
    println!();
    println!("Moved back {} item(s).", out.moved.len());
    let mut code = ExitCode::SUCCESS;
    if let Some(a) = &out.apply_all {
        code = php_profile::print_apply_all_outcome(a);
        service::restart_php_groups(&tray_ctx(ctx, g))?;
    }
    if out.changed_environment() {
        system::broadcast(&ctx.user)?;
    }
    Ok(code)
}

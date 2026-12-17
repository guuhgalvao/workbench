//! `wb path`, `wb integrate`, `wb disconnect` and `wb autostart`: the user
//! environment of this PC.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Subcommand, ValueEnum};
use workbench_core::integration::{
    ComposerHome, ConflictKind, IntegrateOptions, IntegratePlan, JunctionPlan, VarState,
};
use workbench_core::platform::autostart::Autostart;
use workbench_core::platform::backup::RestorePlan;
use workbench_core::platform::env::{EnvKey, Scope};
use workbench_core::platform::{autostart, backup, env, pathvar, userpath, winapi};
use workbench_core::tools::Tool;
use workbench_core::{Error, doctor, integration};

use super::OnOff;
use crate::ctx::Ctx;

#[derive(Clone, Copy, ValueEnum)]
pub enum ScopeArg {
    User,
    System,
}

impl From<ScopeArg> for Scope {
    fn from(s: ScopeArg) -> Self {
        match s {
            ScopeArg::User => Scope::User,
            ScopeArg::System => Scope::System,
        }
    }
}

#[derive(Subcommand)]
pub enum PathCommand {
    /// Save the PATH to data\backup (does not change the registry).
    Backup {
        #[arg(long, value_enum, default_value = "user")]
        scope: ScopeArg,
    },
    /// Show what restoring a backup would change; --apply writes it.
    Restore {
        /// Backup folder (default with --latest: the newest one).
        #[arg(required_unless_present = "latest", conflicts_with = "latest")]
        dir: Option<PathBuf>,
        /// Use the newest backup of the scope.
        #[arg(long)]
        latest: bool,
        #[arg(long, value_enum, default_value = "user")]
        scope: ScopeArg,
        /// Write the backup value to the registry (user PATH only).
        #[arg(long)]
        apply: bool,
    },
    /// Add bin\php\current at the start of the user PATH if it is missing;
    /// --apply writes it (with a backup first).
    Ensure {
        /// Write the change to the registry.
        #[arg(long)]
        apply: bool,
    },
}

pub fn path_backup(ctx: &Ctx, scope: Scope) -> Result<ExitCode, Error> {
    let dir = backup::backup_path(&ctx.layout, scope, ctx.key(scope))?;
    let b = backup::read_backup(&dir)?;
    println!(
        "Backed up the {scope} PATH ({}, {} entries) from {}",
        b.kind,
        pathvar::split(&b.raw).len(),
        b.key
    );
    println!("  {}", dir.display());
    Ok(ExitCode::SUCCESS)
}

pub fn print_plan(plan: &RestorePlan) {
    println!("Backup:  {} ({})", plan.dir.display(), plan.backup.created);
    println!("Key:     {}", plan.backup.key);
    if plan.current.kind != plan.backup.kind {
        println!("Kind:    {} -> {}", plan.current.kind, plan.backup.kind);
    } else {
        println!("Kind:    {} (kept)", plan.current.kind);
    }
    for e in &plan.removed {
        println!("  - {e}");
    }
    for e in &plan.added {
        println!("  + {e}");
    }
    if plan.added.is_empty() && plan.removed.is_empty() && !plan.is_noop() {
        println!("  ~ same entries, different order or spelling");
    }
}

pub fn path_restore(
    ctx: &Ctx,
    dir: Option<&std::path::Path>,
    scope: Scope,
    apply: bool,
) -> Result<ExitCode, Error> {
    let dir = match dir {
        Some(d) => d.to_path_buf(),
        None => backup::latest_backup(&ctx.layout, scope)?,
    };
    let key = ctx.key(scope);
    let plan = backup::plan_restore(&dir, scope, key)?;
    print_plan(&plan);
    if plan.is_noop() {
        println!("No changes: the {scope} PATH already matches the backup.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        println!("Simulation: nothing was written. Run again with --apply to restore.");
        return Ok(ExitCode::SUCCESS);
    }
    if scope == Scope::System {
        println!(
            "The system PATH is never written by wb. Import path.reg from the backup in an elevated session."
        );
        return Ok(ExitCode::FAILURE);
    }
    let before = backup::apply_restore(&ctx.layout, &plan, key)?;
    println!("Restored the {scope} PATH. The previous value was saved to:");
    println!("  {}", before.display());
    if key.is_test() {
        println!("(test key: no WM_SETTINGCHANGE broadcast)");
    } else {
        winapi::broadcast_environment_change()?;
        println!("Broadcast WM_SETTINGCHANGE. New terminals see the change.");
    }
    Ok(ExitCode::SUCCESS)
}

pub fn path_ensure(ctx: &Ctx, apply: bool) -> Result<ExitCode, Error> {
    let edit = userpath::plan_ensure_current(&ctx.layout, &ctx.user)?;
    println!("Key:     {}", edit.key);
    println!("Kind:    {} (kept)", edit.current.kind);
    if edit.is_noop() {
        println!(
            "No changes: the user PATH already has {}.",
            ctx.layout.current_link().display()
        );
        return Ok(ExitCode::SUCCESS);
    }
    for e in &edit.added {
        println!("  + {e}  (at the start)");
    }
    if !apply {
        println!("Simulation: nothing was written. Run again with --apply to add it.");
        return Ok(ExitCode::SUCCESS);
    }
    let backup = userpath::apply(&ctx.layout, &edit)?;
    println!("Updated the user PATH. The previous value was saved to:");
    if let Some(dir) = backup {
        println!("  {}", dir.display());
    }
    broadcast(&edit.key)?;
    Ok(ExitCode::SUCCESS)
}

/// One `WM_SETTINGCHANGE` after a write (skipped for test keys).
pub(crate) fn broadcast(key: &EnvKey) -> Result<(), Error> {
    if key.is_test() {
        println!("(test key: no WM_SETTINGCHANGE broadcast)");
    } else {
        winapi::broadcast_environment_change()?;
        println!("Broadcast WM_SETTINGCHANGE. Terminals opened from now on see the change.");
    }
    Ok(())
}

pub fn print_key_kind(key: &EnvKey, exists: bool, kind: env::ValueKind) {
    println!("Key:     {key}");
    if exists {
        println!("Kind:    {kind} (kept)");
    } else {
        println!("Kind:    {kind} (the Path value does not exist and is created)");
    }
}

pub fn print_integrate_plan(ctx: &Ctx, plan: &IntegratePlan, opts: &IntegrateOptions) {
    print_key_kind(&plan.path.key, plan.path_exists, plan.path.current.kind);
    if plan.path.is_noop() {
        println!("PATH:    already has the Workbench entries");
    }
    for e in &plan.path.added {
        println!("  + {e}  (at the start)");
    }
    for (old, new) in &plan.path.replaced {
        println!("  ~ {old} -> {new}  (no longer used; replaced in place)");
    }
    let want = ctx.layout.composer_home();
    match &plan.composer_home {
        _ if !plan.composer => {}
        ComposerHome::Missing => println!("COMPOSER_HOME: set to {}", want.display()),
        ComposerHome::Ours { value } => println!("COMPOSER_HOME: already {}", value.raw),
        ComposerHome::Other { value } if opts.replace_composer_home => println!(
            "COMPOSER_HOME: replaced: {} -> {}",
            value.raw,
            want.display()
        ),
        ComposerHome::Other { value } => println!(
            "COMPOSER_HOME: is {} (kept; pass --replace-composer-home to set {})",
            value.raw,
            want.display()
        ),
    }
    let link = ctx.layout.current_link();
    match &plan.junction {
        JunctionPlan::Present { target } => {
            println!("Junction: {} -> {}", link.display(), target.display())
        }
        JunctionPlan::Create { default, .. } => {
            let name = opts.version.as_deref().unwrap_or(default);
            println!(
                "Junction: {} is missing; created for {name}",
                link.display()
            );
        }
        JunctionPlan::NoBuilds => println!(
            "Junction: {} is missing and there is no build in {}",
            link.display(),
            ctx.layout.php_dir().display()
        ),
        JunctionPlan::Broken { .. } => println!(
            "Junction: {} is broken; not repaired here (see: wb doctor)",
            link.display()
        ),
    }
    for v in &plan.vars {
        match &v.state {
            VarState::Missing => println!("{}: set to {}", v.name, v.ours),
            VarState::Ours { value } => println!("{}: already {}", v.name, value.raw),
            VarState::Obsolete { value } => {
                println!("{}: moved: {} -> {}", v.name, value.raw, v.ours)
            }
            VarState::Other { value }
                if opts.replace.iter().any(|r| r.eq_ignore_ascii_case(&v.name)) =>
            {
                println!("{}: replaced: {} -> {}", v.name, value.raw, v.ours)
            }
            VarState::Other { value } => println!(
                "{}: is {} (kept; pass --replace {} to set {})",
                v.name, value.raw, v.name, v.ours
            ),
        }
    }
    for (t, j, chosen) in [
        (Tool::Node, &plan.node_junction, &opts.node_version),
        (Tool::Pnpm, &plan.pnpm_junction, &opts.pnpm_version),
        (Tool::Python, &plan.python_junction, &opts.python_version),
        (Tool::Uv, &plan.uv_junction, &opts.uv_version),
        (
            Tool::Composer,
            &plan.composer_junction,
            &opts.composer_version,
        ),
        (Tool::Git, &plan.git_junction, &opts.git_version),
        (Tool::Yarn, &plan.yarn_junction, &opts.yarn_version),
        (Tool::Bun, &plan.bun_junction, &opts.bun_version),
        (Tool::Deno, &plan.deno_junction, &opts.deno_version),
        (Tool::Java, &plan.java_junction, &opts.java_version),
        (Tool::Sqlite, &plan.sqlite_junction, &opts.sqlite_version),
        (Tool::Mysql, &plan.mysql_junction, &opts.mysql_version),
        (Tool::Mailpit, &plan.mailpit_junction, &opts.mailpit_version),
        (Tool::Nginx, &plan.nginx_junction, &opts.nginx_version),
        (
            Tool::Postgres,
            &plan.postgres_junction,
            &opts.postgres_version,
        ),
    ] {
        let link = t.current_link(&ctx.layout);
        match j {
            JunctionPlan::Present { target } => {
                println!("Junction: {} -> {}", link.display(), target.display())
            }
            JunctionPlan::Create { default, .. } => println!(
                "Junction: {} is missing; created for {}",
                link.display(),
                chosen.as_deref().unwrap_or(default)
            ),
            // Nothing installed: the junction is not needed.
            JunctionPlan::NoBuilds => {}
            JunctionPlan::Broken { .. } => println!(
                "Junction: {} is broken; not repaired here (see: wb doctor)",
                link.display()
            ),
        }
    }
    if plan.yarn_launchers {
        println!(
            "Yarn launchers: yarn.cmd, yarnpkg.cmd and yarn in {} are written (a file of someone else is backed up first)",
            ctx.layout.yarn_dir().display()
        );
    }
    for c in &plan.system_path {
        let (what, script) = match c.kind {
            ConflictKind::Php => (
                "a PHP entry (it wins over bin\\php\\current)",
                doctor::SYSTEM_PATH_SCRIPT,
            ),
            ConflictKind::Composer => ("the old Composer folder", doctor::SYSTEM_PATH_SCRIPT),
            ConflictKind::Node => (
                "a Node entry (it wins over bin\\node\\current)",
                workbench_core::tools::nvm::SYSTEM_SCRIPT,
            ),
            ConflictKind::Java => (
                "the Java of the system (it wins over bin\\java\\current\\bin)",
                workbench_core::tools::java::SYSTEM_SCRIPT,
            ),
            ConflictKind::Yarn => (
                "the Yarn of the system (it wins over bin\\yarn)",
                workbench_core::tools::yarn::SYSTEM_SCRIPT,
            ),
            ConflictKind::Git => (
                "the Git of the system (it wins over bin\\git\\current\\cmd)",
                workbench_core::tools::git::SYSTEM_SCRIPT,
            ),
        };
        println!("System PATH has {what}: {}", c.entry);
        println!(
            "  wb never changes the system PATH; remove it in an elevated PowerShell (see {script})"
        );
    }
}

pub fn integrate(ctx: &Ctx, apply: bool, opts: &IntegrateOptions) -> Result<ExitCode, Error> {
    let plan = integration::plan_integrate(&ctx.layout, &ctx.user, &ctx.system)?;
    print_integrate_plan(ctx, &plan, opts);
    if plan.is_noop() {
        println!("Nothing to do: this PC is already integrated.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        println!("Simulation: nothing was written. Run again with --apply to integrate.");
        return Ok(ExitCode::SUCCESS);
    }
    let out = integration::apply_integrate(&ctx.layout, &plan, opts)?;
    if !out.changed_environment()
        && out.junction_created.is_none()
        && out.node_junction_created.is_none()
        && out.pnpm_junction_created.is_none()
        && out.mysql_junction_created.is_none()
        && out.mailpit_junction_created.is_none()
        && out.nginx_junction_created.is_none()
        && out.postgres_junction_created.is_none()
        && out.yarn_junction_created.is_none()
        && out.bun_junction_created.is_none()
        && out.deno_junction_created.is_none()
        && out.java_junction_created.is_none()
        && out.sqlite_junction_created.is_none()
        && out.yarn_launchers_written.is_empty()
    {
        println!("Nothing was written.");
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(dir) = &out.backup {
        println!("Integrated. The previous values were saved to:");
        println!("  {}", dir.display());
    } else {
        println!("Integrated.");
    }
    for (link, t) in [
        (ctx.layout.current_link(), &out.junction_created),
        (ctx.layout.node_current_link(), &out.node_junction_created),
        (ctx.layout.pnpm_current_link(), &out.pnpm_junction_created),
        (ctx.layout.mysql_current_link(), &out.mysql_junction_created),
        (
            ctx.layout.mailpit_current_link(),
            &out.mailpit_junction_created,
        ),
        (ctx.layout.nginx_current_link(), &out.nginx_junction_created),
        (
            ctx.layout.postgres_current_link(),
            &out.postgres_junction_created,
        ),
        (
            Tool::Yarn.current_link(&ctx.layout),
            &out.yarn_junction_created,
        ),
        (ctx.layout.bun_current_link(), &out.bun_junction_created),
        (ctx.layout.deno_current_link(), &out.deno_junction_created),
        (ctx.layout.java_current_link(), &out.java_junction_created),
        (
            ctx.layout.sqlite_current_link(),
            &out.sqlite_junction_created,
        ),
    ] {
        if let Some(t) = t {
            println!("Created {} -> {}", link.display(), t.display());
        }
    }
    if !out.yarn_launchers_written.is_empty() {
        println!(
            "Wrote the Yarn launchers in {}: {}",
            ctx.layout.yarn_dir().display(),
            out.yarn_launchers_written.join(", ")
        );
    }
    for (name, value) in &out.vars_kept {
        println!("Kept {name} = {value} (pass --replace {name} to change it).");
    }
    if out.changed_environment() {
        broadcast(&plan.path.key)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn disconnect(ctx: &Ctx, apply: bool) -> Result<ExitCode, Error> {
    let plan = integration::plan_disconnect(&ctx.layout, &ctx.user)?;
    print_key_kind(&plan.path.key, plan.path_exists, plan.path.current.kind);
    for e in &plan.path.removed {
        println!("  - {e}");
    }
    match &plan.composer_home {
        ComposerHome::Missing => println!("COMPOSER_HOME: not set"),
        ComposerHome::Ours { value } => println!("COMPOSER_HOME: removed ({})", value.raw),
        ComposerHome::Other { value } => {
            println!("COMPOSER_HOME: kept ({} is not ours)", value.raw)
        }
    }
    for v in &plan.vars {
        match &v.state {
            VarState::Missing => {}
            VarState::Ours { value } | VarState::Obsolete { value } => {
                println!("{}: removed ({})", v.name, value.raw)
            }
            VarState::Other { value } => println!("{}: kept ({} is not ours)", v.name, value.raw),
        }
    }
    println!(
        "The junctions and the files in {} are not touched.",
        ctx.layout.root.display()
    );
    if plan.is_noop() {
        println!("Nothing to do: this PC is not integrated.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        println!("Simulation: nothing was written. Run again with --apply to disconnect.");
        return Ok(ExitCode::SUCCESS);
    }
    let out = integration::apply_disconnect(&ctx.layout, &plan)?;
    println!("Disconnected. The previous values were saved to:");
    if let Some(dir) = &out.backup {
        println!("  {}", dir.display());
    }
    broadcast(&plan.path.key)?;
    Ok(ExitCode::SUCCESS)
}

pub fn autostart_cmd(
    ctx: &Ctx,
    action: Option<OnOff>,
    apply: bool,
    replace: bool,
) -> Result<ExitCode, Error> {
    let exe = ctx.layout.workbench_exe();
    let state = autostart::status(&ctx.run, &exe)?;
    println!(r"{}\{}:", ctx.run, autostart::VALUE);
    match &state {
        Autostart::Off => println!("  off (no value)"),
        Autostart::On => println!("  on: {}", autostart::command_for(&exe)),
        Autostart::Other { command } => println!("  starts another path: {command}"),
    }
    let Some(action) = action else {
        return Ok(ExitCode::SUCCESS);
    };
    let other = matches!(state, Autostart::Other { .. });
    let noop = match action {
        OnOff::On => state == Autostart::On,
        OnOff::Off => state == Autostart::Off,
    };
    if noop {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if other && !replace {
        println!("Refusing to change it without --replace.");
        return Ok(ExitCode::FAILURE);
    }
    match action {
        OnOff::On => println!("  -> {}", autostart::command_for(&exe)),
        OnOff::Off => println!("  -> value removed (other values of the key are kept)"),
    }
    if !apply {
        println!("Simulation: nothing was written. Run again with --apply.");
        return Ok(ExitCode::SUCCESS);
    }
    match action {
        OnOff::On => autostart::enable(&ctx.run, &exe, replace)?,
        OnOff::Off => autostart::disable(&ctx.run, &exe, replace)?,
    };
    println!("Done.");
    Ok(ExitCode::SUCCESS)
}

pub fn path_command(ctx: &Ctx, cmd: &PathCommand) -> Result<ExitCode, Error> {
    match cmd {
        PathCommand::Backup { scope } => path_backup(ctx, (*scope).into()),
        PathCommand::Restore {
            dir,
            latest: _,
            scope,
            apply,
        } => path_restore(ctx, dir.as_deref(), (*scope).into(), *apply),
        PathCommand::Ensure { apply } => path_ensure(ctx, *apply),
    }
}

//! `wb node which|migrate-nvm` (phase 7) and the dispatch of the other `wb node`
//! commands.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::php::catalog::Refresh;
use workbench_core::platform::env::EnvKey;
use workbench_core::projects::node_project;
use workbench_core::projects::node_project::Source;
use workbench_core::tools::{Tool, nvm};
use workbench_core::{Error, Layout, tools};

use super::system;
use super::tools::{ToolCommand, tool_command};
use crate::ctx::{Ctx, VersionCtx, print_json, simulation};

#[derive(Subcommand)]
pub enum NodeCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// The Node version a project asks for (.nvmrc, .node-version or
    /// engines.node), in the folder or its parents.
    Which {
        /// Project folder (default: the current folder).
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// The default package manager (phase 19): what a new app, a kit of
    /// Laravel and a project without a lockfile use. Without a value,
    /// shows it. `auto` is the behavior before: pnpm for the apps, npm for
    /// the kits and for the projects without a lockfile.
    Manager {
        /// auto, pnpm, npm, yarn or bun (only one Workbench has).
        choice: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Leave nvm-windows: move nvm and nodejs to _archive\nvm and remove
    /// NVM_HOME, NVM_SYMLINK and the stand-alone pnpm from the user
    /// environment (after the elevated script cleaned the system one).
    MigrateNvm {
        #[arg(long)]
        apply: bool,
    },
}

// ------------------------------------------------------------- which (project)

pub fn which(v: &VersionCtx<'_>, dir: Option<&Path>, json: bool) -> Result<ExitCode, Error> {
    let dir: PathBuf = match dir {
        Some(d) => d.to_path_buf(),
        None => std::env::current_dir().map_err(|e| Error::Io {
            path: PathBuf::from("."),
            source: e,
        })?,
    };
    let Some(spec) = node_project::detect(&dir) else {
        if json {
            print_json(&serde_json::Value::Null);
        } else {
            println!(
                "No .nvmrc, .node-version or engines.node in {} or its parents: the active version is used.",
                dir.display()
            );
        }
        return Ok(ExitCode::SUCCESS);
    };
    let found = tools::discover(v.layout, Tool::Node)?;
    let cat = tools::load_catalog(v.layout, Tool::Node, v.fetcher.as_ref(), Refresh::Never).ok();
    let r = node_project::resolve(spec, &found, cat.as_ref());
    if json {
        print_json(&r);
        return Ok(ExitCode::SUCCESS);
    }
    let from = match r.spec.source {
        Source::Workbench => ".workbench.json",
        Source::Nvmrc => ".nvmrc",
        Source::NodeVersion => ".node-version",
        Source::Engines => "package.json engines.node",
    };
    println!("{}: {} ({from})", r.spec.file.display(), r.spec.raw);
    if !r.understood {
        println!("  ! not understood; the active version is used");
        return Ok(ExitCode::FAILURE);
    }
    match (&r.installed, &r.suggestion) {
        (Some(i), _) => {
            println!("  uses Node {} ({})", i.version, i.dir.display());
            Ok(ExitCode::SUCCESS)
        }
        (None, Some(s)) => {
            println!(
                "  no installed version fits; install it with: wb node install {}",
                s.version
            );
            Ok(ExitCode::FAILURE)
        }
        (None, None) => {
            println!("  no installed version fits (and none in the cached list)");
            Ok(ExitCode::FAILURE)
        }
    }
}

// ------------------------------------------------------------- migrate-nvm

pub fn migrate_nvm(
    layout: &Layout,
    user: &EnvKey,
    system: &EnvKey,
    apply: bool,
) -> Result<ExitCode, Error> {
    let legacy = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("pnpm"));
    let plan = nvm::plan(layout, user, system, legacy.as_deref())?;
    println!("Key:     {user}");
    for m in &plan.moves {
        let what = if m.link { " (the link itself)" } else { "" };
        println!("  move {} -> {}{what}", m.from.display(), m.to.display());
    }
    for (n, val) in &plan.user_vars {
        println!("  - user variable {n} ({})", val.raw);
    }
    for e in &plan.path.removed {
        println!("  - user PATH: {e}");
    }
    if let Some(p) = &plan.pnpm_kept {
        println!(
            "  user PATH keeps {p}: the managed pnpm is not installed yet (wb pnpm install latest)"
        );
    }
    for s in &plan.system_left {
        println!("  ! {s}");
    }
    for b in &plan.blocked {
        println!("  ! cannot run now: {b}");
    }
    if plan.is_noop() {
        println!("Nothing to do: nvm-windows is not here.");
        return Ok(ExitCode::SUCCESS);
    }
    if !plan.blocked.is_empty() {
        return Ok(ExitCode::FAILURE);
    }
    println!("Nothing is deleted: the folders go to _archive; the variables are backed up.");
    if !apply {
        simulation("migrate");
        return Ok(ExitCode::SUCCESS);
    }
    let out = nvm::apply(layout, &plan)?;
    if let Some(b) = &out.backup {
        println!("Done. The previous values were saved to:");
        println!("  {}", b.display());
    } else {
        println!("Done.");
    }
    for m in &out.moved {
        println!("  moved {} -> {}", m.from.display(), m.to.display());
    }
    if out.changed_environment() {
        system::broadcast(&plan.path.key)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn manager(layout: &Layout, choice: Option<&str>, apply: bool) -> Result<ExitCode, Error> {
    use workbench_core::appsettings::PackageManager;
    use workbench_core::projects::manager;
    let bad = |message: String| Error::Service {
        name: "wb node manager".into(),
        message,
    };
    let chosen = manager::chosen_default(layout);
    let show =
        |m: Option<PackageManager>| m.map_or("Automatic".to_string(), |m| m.key().to_string());
    let Some(choice) = choice else {
        println!("Default package manager: {}", show(chosen));
        if let Some(m) = chosen
            && !manager::installed(layout, m)
        {
            println!(
                "  ! {} is not installed: Automatic is used (wb node manager auto --apply)",
                m.key()
            );
        }
        println!(
            "  Automatic: pnpm, Yarn or Bun, the first installed (npm without them); now {}.",
            manager::automatic(layout).key()
        );
        let have: Vec<&str> = manager::available(layout).iter().map(|m| m.key()).collect();
        println!("  Installed: {}", have.join(", "));
        return Ok(ExitCode::SUCCESS);
    };
    let new = if choice.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(
            PackageManager::parse(choice)
                .ok_or_else(|| bad(format!("{choice:?} is not auto, pnpm, npm, yarn or bun")))?,
        )
    };
    if let Some(m) = new
        && !manager::installed(layout, m)
    {
        return Err(bad(format!(
            "{} is not installed (wb {} install --apply)",
            m.key(),
            m.key()
        )));
    }
    println!("Default package manager: {} -> {}", show(chosen), show(new));
    if new == chosen {
        println!("Nothing to change.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("change the default package manager");
        return Ok(ExitCode::SUCCESS);
    }
    manager::set_default(layout, new)?;
    println!("Written to data\\settings.json.");
    Ok(ExitCode::SUCCESS)
}

pub fn node_command(ctx: &Ctx, cmd: &NodeCommand) -> Result<ExitCode, Error> {
    match cmd {
        NodeCommand::Which { dir, json } => {
            let v = VersionCtx::new(
                &ctx.layout,
                ctx.catalog_dir.as_deref(),
                ctx.trash_dir.as_deref(),
            )?;
            which(&v, dir.as_deref(), *json)
        }
        NodeCommand::Manager { choice, apply } => manager(&ctx.layout, choice.as_deref(), *apply),
        NodeCommand::MigrateNvm { apply } => {
            migrate_nvm(&ctx.layout, &ctx.user, &ctx.system, *apply)
        }
        NodeCommand::Common(c) => tool_command(ctx, Tool::Node, c),
    }
}

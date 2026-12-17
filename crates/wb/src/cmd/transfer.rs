//! `wb export` and `wb import`: the settings in a file (phase 23).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use workbench_core::Error;
use workbench_core::php::install::RealPhp;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::winapi;
use workbench_core::setup;
use workbench_core::shell::ShellEnv;
use workbench_core::transfer::{self, Action, Choices, ImportPlan, Note, Part};
use workbench_core::util::textdiff;
use workbench_core::web::ssl;

use crate::ctx::{CliProgress, Ctx, VersionCtx, print_json};

#[derive(Args)]
pub struct ExportArgs {
    /// The new file (without it, the settings are printed). An existing file
    /// is never overwritten.
    file: Option<PathBuf>,
    /// Print the file as it is, without the summary of what is left out.
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
pub struct ImportArgs {
    /// A file written by `wb export`.
    file: PathBuf,
    /// Only these parts: tools, php, sites, app, integration.
    #[arg(long, value_delimiter = ',')]
    part: Vec<String>,
    /// Take this conflict from the file (the id shown by the simulation).
    #[arg(long)]
    replace: Vec<String>,
    /// Do it (without this, only show what would be done).
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    json: bool,
}

fn left_out_text(kind: &str) -> &'static str {
    match kind {
        "secrets" => "passwords, keys, certificates, databases, .env files and projects",
        "nginx-extra" => "files of etc\\nginx\\extra (rules written by hand)",
        "site-outside" => "sites in folders outside the root",
        "path-outside" => "folders outside the root",
        "app-setting" => "settings of the app that are not accepted by an import",
        "profile-setting" => "php.ini settings of this PC (paths, personal or unsafe to import)",
        _ => "something else",
    }
}

fn note_text(n: &Note) -> String {
    let s = &n.subject;
    match n.code {
        "import-unknown-key" => format!("{s}: unknown to this version, ignored"),
        "import-path-outside" => format!("{s}: a folder outside the root, ignored"),
        "import-version-replaced" => format!("{s}: the version of the file is gone"),
        "import-version-missing" => format!("{s}: not in the catalog, left out"),
        "import-catalog-unavailable" => format!("{s}: the catalog could not be read, left out"),
        "import-override-later" => {
            format!("adjustments of PHP {s}: no build of that line, import again after installing")
        }
        "import-restart" => format!("{s}: the port changes, restart the service"),
        "import-other-root" => {
            "another root is integrated on this PC: the integration is not switched".into()
        }
        "import-vcredist" => {
            "PHP needs the Visual C++ runtime, missing here: wb admin run vcredist".into()
        }
        "import-php-ini" => {
            "the installed PHP versions keep their php.ini until the profile is applied".into()
        }
        "import-shell-hook" => {
            "the terminal hook is not installed by an import: wb shell hook install".into()
        }
        code => format!("{code} {s}"),
    }
}

pub fn export_command(ctx: &Ctx, args: &ExportArgs) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let env = ShellEnv::for_layout(layout, ctx.home.as_deref()).ok();
    let integration = transfer::read_integration(layout, &ctx.user, &ctx.run, env.as_ref());
    let doc = transfer::export(
        layout,
        integration,
        env!("CARGO_PKG_VERSION"),
        &winapi::local_iso(),
    )?;
    let Some(file) = &args.file else {
        print!("{}", transfer::to_text(&doc));
        return Ok(ExitCode::SUCCESS);
    };
    transfer::write_new(file, &doc)?;
    if args.json {
        print!("{}", transfer::to_text(&doc));
        return Ok(ExitCode::SUCCESS);
    }
    println!("Written: {}", file.display());
    println!("Left out:");
    for l in &doc.left_out {
        match l.count {
            0 => println!("  {}", left_out_text(&l.kind)),
            n => println!("  {n} {}", left_out_text(&l.kind)),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn print_plan(plan: &ImportPlan) {
    if !plan.tools.is_empty() {
        println!("Tools:");
        for s in &plan.tools {
            let what = match s.action {
                Action::Install => "install",
                Action::Keep => "already here",
                Action::Skip => "left out",
            };
            let version = s.version.as_deref().unwrap_or(&s.asked);
            let active = if s.activate { ", make active" } else { "" };
            println!("  {:<11} {version:<16} {what}{active}", s.item.key());
        }
    }
    for f in &plan.files {
        println!("\n{}:", f.name);
        print!("{}", textdiff::to_text(&f.hunks));
    }
    for o in &plan.overrides {
        println!("\netc\\php\\overrides\\{}.json:", o.build);
        print!("{}", textdiff::to_text(&o.hunks));
    }
    if plan.integration.user_path {
        println!("\nIntegration: the user PATH and variables.");
    }
    if plan.integration.autostart {
        println!("Integration: start with Windows.");
    }
    if !plan.conflicts.is_empty() {
        println!("\nKept as it is here (take the one of the file with --replace <id>):");
        for c in &plan.conflicts {
            let mark = if c.replace { "replaced" } else { "kept" };
            println!("  {:<32} {mark}: {} (file: {})", c.id, c.here, c.there);
        }
    }
    for n in &plan.notes {
        println!("Note: {}", note_text(n));
    }
}

fn read(path: &Path, args: &ImportArgs) -> Result<(transfer::Document, Vec<Note>, Choices), Error> {
    let (doc, notes) = transfer::read_file(path)?;
    let mut choices = Choices {
        replace: args.replace.iter().cloned().collect(),
        ..Choices::default()
    };
    for p in &args.part {
        choices
            .parts
            .insert(Part::parse(p).ok_or_else(|| Error::BadData {
                what: "--part".into(),
                message: format!("{p}: use tools, php, sites, app or integration"),
            })?);
    }
    Ok((doc, notes, choices))
}

pub fn import_command(ctx: &Ctx, args: &ImportArgs) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let (doc, notes, choices) = read(&args.file, args)?;
    let v = VersionCtx::new(layout, ctx.catalog_dir.as_deref(), ctx.trash_dir.as_deref())?;
    let here = transfer::read_here(layout, &ctx.user, &ctx.run);
    let plan = transfer::plan_import(layout, &doc, notes, &choices, &here, v.fetcher.as_ref())?;
    if args.json && !args.apply {
        print_json(&plan);
        return Ok(ExitCode::SUCCESS);
    }
    print_plan(&plan);
    if plan.is_noop() {
        println!("\nNothing to change.");
        return Ok(ExitCode::SUCCESS);
    }
    if !args.apply {
        println!("\nSimulation: nothing was changed; add --apply.");
        return Ok(ExitCode::SUCCESS);
    }

    let exe = layout.workbench_exe();
    let progress = CliProgress::new();
    let system = setup::System {
        layout,
        tools: v.tools(&progress),
        runner: &RealRunner,
        php: &RealPhp,
        user: &ctx.user,
        system: &ctx.system,
        run_key: &ctx.run,
        exe: &exe,
        trust: &ssl::UserRoot,
        password: None,
        start_services: &|_| Ok(()),
    };
    println!();
    let out = transfer::apply_import(layout, &plan, &system)?;
    progress.finish();
    if let Some(dir) = &out.backup_dir {
        println!("Backup: {}", dir.display());
    }
    for i in &out.installed {
        println!("Installed: {i}");
    }
    for item in &plan.databases {
        match item {
            setup::Item::Mysql => println!("MySQL has no data yet: wb mysql init --apply"),
            _ => println!("PostgreSQL has no data yet: wb postgres init --apply"),
        }
    }
    if plan.effects.web {
        println!("For Nginx to follow: wb nginx config --apply, then wb nginx reload.");
    }
    if plan.effects.dns {
        println!("For the DNS to follow: quit Workbench and open it again.");
    }
    for s in &plan.effects.restart {
        println!("For the new port: wb service restart {s}");
    }
    if !plan.overrides.is_empty() || plan.files.iter().any(|f| f.name.ends_with("profile.json")) {
        println!("PHP already installed keeps its php.ini until `wb php apply-profile <version>`.");
    }
    for f in &out.failed {
        eprintln!("Failed: {} {}: {}", f.item.key(), f.version, f.message);
    }
    Ok(if out.failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

//! `wb cli`: the CLIs (phase 25). The managed ones (one version each, in
//! bin\<id>) are installed, updated and removed here; the others are only
//! detected (the version, where, who installed them and the official link).

use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::clis::{self, Cli, account::AccountState, detect::DetectEnv};
use workbench_core::install::download::{DirFetcher, Tools};
use workbench_core::integration;
use workbench_core::php::catalog::Refresh;
use workbench_core::platform::env::EnvKey;
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::ToolInstaller;
use workbench_core::{Error, Result};

use super::tools::delete_package_cmd;
use crate::ctx::{CliProgress, Ctx, VersionCtx, mb, print_json, simulation};

#[derive(Subcommand)]
pub enum CliCommand {
    /// Every CLI: the version of Workbench, the copies in the PATH (and the
    /// npm globals of each Node) and the official link. Nothing goes to the
    /// network.
    List {
        /// Also run the version commands that do not go to the network
        /// (each with a time limit).
        #[arg(long)]
        run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Docker, only detected: the context, whether the engine runs (asked
    /// only through a local pipe) and the version of Compose.
    Docker {
        #[arg(long)]
        json: bool,
    },
    /// The versions of a managed CLI, or the newest version of one only
    /// detected (from the official source of the vendor).
    Available {
        id: String,
        #[arg(long)]
        refresh: bool,
        #[arg(long)]
        json: bool,
    },
    /// Installs a managed CLI (one version only; default: the newest).
    Install {
        id: String,
        version: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Updates a managed CLI; the old version goes to the Recycle Bin.
    Update {
        id: String,
        version: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Sends the version of a managed CLI to the Recycle Bin, with the
    /// current junction.
    Remove {
        id: String,
        /// Keep the downloaded package in data\downloads.
        #[arg(long)]
        keep_package: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Deletes for good the downloaded package of a version.
    DeletePackage {
        id: String,
        version: String,
        #[arg(long)]
        apply: bool,
    },
    /// Takes another copy of a managed CLI out of the PATH (its folder's
    /// entry; the program stays where it is). The user PATH changes here,
    /// with a backup; the system PATH needs administrator: the command to
    /// run is shown. Only with the CLI of Workbench installed, and never a
    /// folder with other programs.
    Unpath {
        id: String,
        /// The other copy, as `wb cli list` shows it.
        copy: std::path::PathBuf,
        #[arg(long)]
        apply: bool,
    },
    /// The account connected to a CLI: only the identity, never a token.
    Account {
        id: String,
        /// Run it also when it asks a server.
        #[arg(long)]
        network: bool,
        #[arg(long)]
        json: bool,
    },
}

fn find(id: &str) -> Result<&'static Cli> {
    clis::find(id).ok_or_else(|| Error::BadData {
        what: id.to_string(),
        message: format!(
            "not a CLI Workbench knows ({})",
            clis::all()
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    })
}

fn catalog(v: &VersionCtx<'_>, c: &Cli, refresh: bool) -> Result<clis::Catalog> {
    let r = if refresh {
        Refresh::Always
    } else {
        Refresh::IfOlder(std::time::Duration::from_secs(12 * 3600))
    };
    let cat = clis::catalog::load(v.layout, c, v.fetcher.as_ref(), r)?;
    if let Some(e) = &cat.refresh_error {
        eprintln!(
            "warning: could not refresh the list ({e}); using the one from {}",
            cat.fetched_at.as_deref().unwrap_or("?")
        );
    }
    Ok(cat)
}

/// The newest version of a CLI only detected: the cache of 12 hours, or the
/// network with `refresh`.
fn newest(v: &VersionCtx<'_>, c: &Cli, refresh: bool, json: bool) -> Result<ExitCode> {
    if c.latest.is_none() {
        println!(
            "{}: Workbench does not look for its newest version (it updates itself); {}",
            c.label, c.link
        );
        return Ok(ExitCode::SUCCESS);
    }
    let r = if refresh {
        Refresh::Always
    } else {
        Refresh::IfOlder(std::time::Duration::from_secs(12 * 3600))
    };
    let view = clis::latest::load(v.layout, c, v.fetcher.as_ref(), r)?;
    if json {
        print_json(&view);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(e) = &view.refresh_error {
        eprintln!(
            "warning: could not look for it again ({e}); using the answer from {}",
            view.fetched_at.as_deref().unwrap_or("?")
        );
    }
    match &view.version {
        Some(n) => println!(
            "{}: the newest is {n} (looked for at {})",
            c.label,
            view.fetched_at.as_deref().unwrap_or("?")
        ),
        None => println!("{}: the newest version is not known", c.label),
    }
    Ok(ExitCode::SUCCESS)
}

/// `wb cli docker`: nothing goes to the network.
fn docker_status(ctx: &Ctx, json: bool) -> Result<ExitCode> {
    use clis::docker::{self, Endpoint, Engine};
    let de = DetectEnv {
        layout: &ctx.layout,
        user: &ctx.user,
        system: &ctx.system,
        runner: &RealRunner,
        run_versions: false,
    };
    let c = find("docker")?;
    let Some(exe) = clis::account_exe(&clis::detect(&de, c)) else {
        if json {
            print_json(&serde_json::Value::Null);
        } else {
            println!("Docker: not found; {}", c.link);
        }
        return Ok(ExitCode::SUCCESS);
    };
    let s = docker::status(&RealRunner, &exe, &docker::pipe_exists);
    if json {
        print_json(&s);
        return Ok(ExitCode::SUCCESS);
    }
    println!("Docker: {}", exe.display());
    println!("  context: {}", s.context.as_deref().unwrap_or("?"));
    let engine = match (&s.endpoint, &s.engine) {
        (_, Engine::Running { version: Some(v) }) => format!("running ({v})"),
        (_, Engine::Running { version: None }) => "starting (it did not answer in time)".into(),
        (_, Engine::Stopped) => "stopped (Docker Desktop is closed)".into(),
        (Endpoint::Remote { scheme }, _) => {
            format!("on another machine ({scheme}): not asked")
        }
        _ => "unknown".into(),
    };
    println!("  engine: {engine}");
    println!("  Compose: {}", s.compose.as_deref().unwrap_or("not found"));
    Ok(ExitCode::SUCCESS)
}

/// The progress of the install of `c`.
fn progress_of(c: &Cli) -> CliProgress {
    let exe = c.managed.as_ref().map_or("", |m| m.exe.as_str());
    CliProgress::for_cli(&c.id, exe)
}

fn installer<'a>(v: &'a VersionCtx<'a>, progress: &'a CliProgress) -> ToolInstaller<'a> {
    ToolInstaller {
        layout: v.layout,
        tools: Tools {
            fetcher: v.fetcher.as_ref(),
            trash: v.trash.as_ref(),
            progress,
        },
        runner: &RealRunner,
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'a> {
    id: &'a str,
    label: &'a str,
    link: &'a str,
    managed: bool,
    installed: Option<String>,
    found: Vec<clis::Found>,
    /// The newest version of one only detected, from the cache (never the
    /// network here).
    newest: Option<String>,
}

/// The newest version of `c` in the cache, without going to the network.
fn cached_newest(ctx: &Ctx, c: &Cli) -> Option<String> {
    c.latest.as_ref()?;
    let none = DirFetcher {
        dir: std::path::PathBuf::new(),
    };
    clis::latest::load(&ctx.layout, c, &none, Refresh::Never)
        .ok()?
        .version
}

fn list(ctx: &Ctx, run: bool, json: bool) -> Result<ExitCode> {
    let de = DetectEnv {
        layout: &ctx.layout,
        user: &ctx.user,
        system: &ctx.system,
        runner: &RealRunner,
        run_versions: run,
    };
    let rows: Vec<Row> = clis::all()
        .iter()
        .map(|c| Row {
            id: &c.id,
            label: &c.label,
            link: &c.link,
            managed: c.managed.is_some(),
            installed: clis::current(&ctx.layout, c).map(|i| i.version.to_string()),
            found: clis::detect(&de, c),
            newest: cached_newest(ctx, c),
        })
        .collect();
    if json {
        print_json(&rows);
        return Ok(ExitCode::SUCCESS);
    }
    for r in &rows {
        let ours = match (&r.installed, r.managed) {
            (Some(v), _) => format!("Workbench {v}"),
            (None, true) => "not installed by Workbench".into(),
            (None, false) => "detected only".into(),
        };
        let newest = r
            .newest
            .as_ref()
            .map(|v| format!("; the newest is {v}"))
            .unwrap_or_default();
        println!("{} ({}): {ours}{newest}", r.label, r.id);
        if r.found.is_empty() {
            println!("  not found; {}", r.link);
        }
        for f in &r.found {
            let mark = if f.first {
                "*"
            } else if f.on_path {
                " "
            } else {
                "-"
            };
            let origin = serde_json::to_value(f.origin)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            println!(
                "  {mark} {} [{origin}] {}",
                f.version.as_deref().unwrap_or("?"),
                f.path.display()
            );
        }
    }
    println!();
    println!("* runs in a new terminal; - is out of the PATH (a global of another Node).");
    Ok(ExitCode::SUCCESS)
}

fn print_plan(p: &clis::InstallPlan) {
    let r = &p.release;
    println!("  version: {} ({})", r.version, r.file);
    println!("  from:    {}", r.url);
    println!(
        "  package: {}{}",
        p.download.display(),
        if p.downloaded {
            " (already downloaded)"
        } else {
            ""
        }
    );
    println!("  into:    {}", p.dest.display());
}

fn after_install(ctx: &Ctx, c: &Cli, out: &clis::InstallOutcome) {
    println!("Installed: {}", out.name);
    for n in &out.notes {
        println!("note: {n}");
    }
    if let Some(entry) = clis::path_entry(&ctx.layout, c) {
        let in_path = workbench_core::platform::env::read_path(&ctx.user)
            .map(|v| workbench_core::platform::pathvar::position(&v.entries(), &entry).is_some())
            .unwrap_or(false);
        if !in_path {
            println!(
                "The user PATH does not have {} yet; run: wb integrate --apply",
                entry.display()
            );
        }
    }
}

fn install(
    ctx: &Ctx,
    v: &VersionCtx<'_>,
    c: &Cli,
    query: Option<&str>,
    apply: bool,
) -> Result<ExitCode> {
    let cat = catalog(v, c, false)?;
    let plan = clis::plan_install(v.layout, c, &cat, query)?;
    println!("Install {}", c.label);
    print_plan(&plan);
    if !apply {
        simulation("install it");
        return Ok(ExitCode::SUCCESS);
    }
    let progress = progress_of(c);
    let out = clis::install(&installer(v, &progress), c, &plan);
    progress.finish();
    after_install(ctx, c, &out?);
    Ok(ExitCode::SUCCESS)
}

fn update(
    ctx: &Ctx,
    v: &VersionCtx<'_>,
    c: &Cli,
    query: Option<&str>,
    apply: bool,
) -> Result<ExitCode> {
    let cat = catalog(v, c, false)?;
    let Some(plan) = clis::plan_update(v.layout, c, &cat, query)? else {
        println!("{} is already the newest version.", c.label);
        return Ok(ExitCode::SUCCESS);
    };
    let from = plan
        .replaces
        .as_ref()
        .map(|i| i.name.as_str())
        .unwrap_or("?");
    println!("Update {} {from} -> {}", c.label, plan.release.version);
    println!("  old version: goes to the Recycle Bin after the update");
    print_plan(&plan);
    if !apply {
        simulation("update it");
        return Ok(ExitCode::SUCCESS);
    }
    let progress = progress_of(c);
    let out = clis::install(&installer(v, &progress), c, &plan);
    progress.finish();
    after_install(ctx, c, &out?);
    Ok(ExitCode::SUCCESS)
}

fn remove(
    v: &VersionCtx<'_>,
    c: &Cli,
    keep_package: bool,
    apply: bool,
    key: &EnvKey,
) -> Result<ExitCode> {
    let plan = clis::plan_remove(v.layout, c)?;
    let vars = integration::cli_vars(v.layout, c, key)?;
    println!("Remove {} {}", c.label, plan.installed.version);
    println!("  to the Recycle Bin: {}", plan.installed.dir.display());
    for old in &plan.leftovers {
        println!(
            "  to the Recycle Bin: {} (left by an update)",
            old.dir.display()
        );
    }
    println!("  the junction:       {}", plan.link.display());
    for name in &vars {
        println!("  user variable:      {name} (with a backup)");
    }
    if !keep_package {
        for p in &plan.packages {
            let bytes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            println!("  deleted for good:   {} ({})", p.display(), mb(bytes));
        }
    }
    println!("  the PATH entry stays (wb disconnect --apply takes it out)");
    if !apply {
        simulation("remove it");
        return Ok(ExitCode::SUCCESS);
    }
    let notes = clis::apply_remove(v.layout, c, &plan, v.trash.as_ref(), !keep_package)?;
    integration::remove_cli_vars(v.layout, key, &vars)?;
    println!("Removed: {}", plan.installed.name);
    for n in notes {
        println!("  ! {n}");
    }
    if !vars.is_empty() {
        println!("  open a new terminal: the variables changed");
    }
    Ok(ExitCode::SUCCESS)
}

fn account(ctx: &Ctx, c: &Cli, network: bool, json: bool) -> Result<ExitCode> {
    let de = DetectEnv {
        layout: &ctx.layout,
        user: &ctx.user,
        system: &ctx.system,
        runner: &RealRunner,
        run_versions: false,
    };
    let exe = clis::account_exe(&clis::detect(&de, c));
    let view = clis::account(&RealRunner, c, exe.as_deref(), network);
    if json {
        print_json(&view);
        return Ok(ExitCode::SUCCESS);
    }
    match view.state {
        AccountState::SignedIn => println!("{}: {}", c.label, view.identity.unwrap_or_default()),
        AccountState::SignedOut => println!("{}: not signed in", c.label),
        AccountState::NotAsked => {
            println!("{}: it asks a server; run again with --network", c.label)
        }
        AccountState::None => println!("{}: no account to read (or not found)", c.label),
        AccountState::Failed => println!("{}: it did not answer", c.label),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn cli_command(ctx: &Ctx, cmd: &CliCommand) -> Result<ExitCode> {
    if let CliCommand::List { run, json } = cmd {
        return list(ctx, *run, *json);
    }
    if let CliCommand::Account { id, network, json } = cmd {
        return account(ctx, find(id)?, *network, *json);
    }
    if let CliCommand::Docker { json } = cmd {
        return docker_status(ctx, *json);
    }
    if let CliCommand::Unpath { id, copy, apply } = cmd {
        return unpath(ctx, find(id)?, copy, *apply);
    }
    let v = VersionCtx::new(
        &ctx.layout,
        ctx.catalog_dir.as_deref(),
        ctx.trash_dir.as_deref(),
    )?;
    match cmd {
        CliCommand::Available { id, refresh, json } if find(id)?.managed.is_none() => {
            newest(&v, find(id)?, *refresh, *json)
        }
        CliCommand::Available { id, refresh, json } => {
            let cat = catalog(&v, find(id)?, *refresh)?;
            if *json {
                print_json(&cat);
            } else {
                for r in &cat.releases {
                    println!("{}  {}", r.version, r.date);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        CliCommand::Install { id, version, apply } => {
            install(ctx, &v, find(id)?, version.as_deref(), *apply)
        }
        CliCommand::Update { id, version, apply } => {
            update(ctx, &v, find(id)?, version.as_deref(), *apply)
        }
        CliCommand::Remove {
            id,
            keep_package,
            apply,
        } => remove(&v, find(id)?, *keep_package, *apply, &ctx.user),
        CliCommand::DeletePackage { id, version, apply } => {
            let c = find(id)?;
            delete_package_cmd(v.layout, &c.id, version, *apply)
        }
        CliCommand::List { .. }
        | CliCommand::Account { .. }
        | CliCommand::Docker { .. }
        | CliCommand::Unpath { .. } => {
            unreachable!("handled above")
        }
    }
}

/// `wb cli unpath`: the plan, then the user PATH (with `--apply`).
fn unpath(ctx: &Ctx, cli: &Cli, copy: &std::path::Path, apply: bool) -> Result<ExitCode> {
    use workbench_core::clis::unpath::{self, Refusal};
    let p = unpath::plan(&ctx.layout, &ctx.user, &ctx.system, cli, copy)?;
    println!("{} ({}): {}", cli.label, cli.id, p.copy.display());
    if let Some(r) = p.refusal {
        let why = match r {
            Refusal::NotManaged => "Workbench only detects this CLI: without this copy there would be none".to_string(),
            Refusal::NotInstalled => format!("the {} of Workbench is not installed: wb cli install {} --apply", cli.id, cli.id),
            Refusal::NotACopy => "not a program of this CLI found on this PC".to_string(),
            Refusal::OfWorkbench => "this is the copy of Workbench".to_string(),
            Refusal::Alias => "a folder of aliases (WindowsApps, WinGet Links), shared with other programs: uninstall that copy instead".to_string(),
            Refusal::Npm => "a global of npm, pnpm, Yarn or Bun: uninstall it with its package manager".to_string(),
            Refusal::NotOnPath => "its folder is not in the PATH".to_string(),
            Refusal::Shared => format!(
                "{} also has {}, which would leave the PATH with it: uninstall that copy instead",
                p.folder.display(),
                p.others.join(", ")
            ),
        };
        println!("Refused: {why}.");
        return Ok(ExitCode::FAILURE);
    }
    for e in &p.user.removed {
        println!("  - user PATH: {e}");
    }
    for e in &p.system {
        println!("  - system PATH: {e} (needs administrator)");
    }
    println!("The program stays where it is; nothing is uninstalled.");
    if !apply {
        if !p.user.is_noop() {
            simulation("take it out of the user PATH");
        }
    } else if let Some(dir) = unpath::apply(&ctx.layout, &p)? {
        println!("Done. The user PATH was saved to {}", dir.display());
        if ctx.user.is_test() {
            println!("(test key: no WM_SETTINGCHANGE broadcast)");
        } else {
            workbench_core::platform::winapi::broadcast_environment_change()?;
        }
    }
    if let Some(cmd) = p.system_command() {
        println!();
        println!(
            "The system PATH needs administrator. Run (it shows the plan first without --apply):"
        );
        println!("  {cmd}");
    }
    Ok(ExitCode::SUCCESS)
}

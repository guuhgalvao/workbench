//! `wb project list [--json]` (02/12/2026): the projects of www and apps;
//! `wb project delete <name> [--apply]`: a project and what belongs to it;
//! `wb project compose <name> up|stop [--apply]` (phase 25): its Compose.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::install::download;
use workbench_core::install::download::{FolderTrash, NoProgress, RecycleBin, Trash};
use workbench_core::projects::delete::{DeleteDb, DeleteHost, DeleteOptions};
use workbench_core::projects::versions::{self, Entry, Runtime};
use workbench_core::projects::{Location, delete};
use workbench_core::util::textdiff;
use workbench_core::{Error, Layout, db, projects};

use super::db::with_admin;
use super::service::TrayCtx;
use super::{service, share};
use crate::Global;
use crate::ctx::{Ctx, print_json, simulation, tray_ctx};

#[derive(Subcommand)]
pub enum ProjectCommand {
    /// Every project of the roots of the sites and of apps.
    List {
        #[arg(long)]
        json: bool,
    },
    /// The versions a folder asks for, tool by tool, with the file that says
    /// so and the installed version that answers (read only).
    Versions {
        /// A folder or the name of a project (default: the current folder).
        target: Option<String>,
        /// Print the versions as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Fixes versions in the .workbench.json of a folder (only installed
    /// ones), showing the diff; --apply writes it.
    Pin {
        /// A folder or the name of a project.
        target: String,
        /// The PHP version or line (installed).
        #[arg(long)]
        php: Option<String>,
        /// The Node version or line (installed).
        #[arg(long)]
        node: Option<String>,
        /// The Python version or line (installed).
        #[arg(long)]
        python: Option<String>,
        /// The Java version or line (installed).
        #[arg(long)]
        java: Option<String>,
        /// The Bun version or line (installed).
        #[arg(long)]
        bun: Option<String>,
        /// The Deno version or line (installed).
        #[arg(long)]
        deno: Option<String>,
        /// Free a tool: php, node, python, java, bun or deno.
        #[arg(long, value_name = "TOOL")]
        unset: Vec<String>,
        /// Write the file; without it, only the diff.
        #[arg(long)]
        apply: bool,
    },
    /// Deletes a project: the folder to the Recycle Bin (node_modules and
    /// vendor for good), and, for a site, its local database of Workbench
    /// (after a backup), its site configuration and its logs.
    Delete {
        name: String,
        /// The database stays.
        #[arg(long)]
        keep_db: bool,
        /// No backup of the database before it is dropped.
        #[arg(long)]
        no_backup: bool,
        /// The own user of the database stays.
        #[arg(long)]
        keep_db_user: bool,
        /// The entry of etc\sites.json, the certificates and the rules stay.
        #[arg(long)]
        keep_site_config: bool,
        /// The logs of the project stay.
        #[arg(long)]
        keep_logs: bool,
        /// Ask the superuser password even when one is remembered.
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Runs Compose in a project with a compose.yaml: up (docker compose up
    /// -d) or stop (docker compose stop, which removes nothing). Docker is
    /// only detected: Workbench never removes containers, images or volumes.
    Compose {
        /// A folder or the name of a project.
        target: String,
        #[arg(value_enum)]
        action: ComposeArg,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum ComposeArg {
    Up,
    Stop,
}

/// `docker compose up -d|stop` in the folder of a project, with the
/// `docker.exe` a new terminal runs.
fn compose(ctx: &Ctx, target: &str, action: ComposeArg, apply: bool) -> Result<ExitCode, Error> {
    use workbench_core::clis::{self, detect::DetectEnv, docker};
    let folder = folder_of(&ctx.layout, Some(target))?;
    let refuse = |message: String| Error::Service {
        name: "docker".into(),
        message,
    };
    let Some(file) = docker::compose_file(&folder) else {
        return Err(refuse(format!(
            "no Compose file in {} ({})",
            folder.display(),
            docker::COMPOSE_FILES.join(", ")
        )));
    };
    let de = DetectEnv {
        layout: &ctx.layout,
        user: &ctx.user,
        system: &ctx.system,
        runner: &workbench_core::platform::exec::RealRunner,
        run_versions: false,
    };
    let cli = clis::find("docker").ok_or_else(|| refuse("no manifest".into()))?;
    let Some(exe) = clis::account_exe(&clis::detect(&de, cli)) else {
        return Err(refuse(format!(
            "docker.exe is not in the PATH: install Docker Desktop ({})",
            cli.link
        )));
    };
    let action = match action {
        ComposeArg::Up => docker::ComposeAction::Up,
        ComposeArg::Stop => docker::ComposeAction::Stop,
    };
    println!("In {} ({file}):", folder.display());
    println!("  {}", action.command_line());
    println!("  with {}", exe.display());
    if action == docker::ComposeAction::Up {
        println!("  (Compose pulls the images the file names from their registries)");
    }
    if !apply {
        simulation("run it");
        return Ok(ExitCode::SUCCESS);
    }
    let status = std::process::Command::new(&exe)
        .args(action.args())
        .current_dir(&folder)
        .status()
        .map_err(|e| Error::Io {
            path: exe.clone(),
            source: e,
        })?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub fn list(layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let all = projects::list(layout)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&all).expect("serializable")
        );
        return Ok(ExitCode::SUCCESS);
    }
    for (title, loc) in [("www (sites)", Location::Www), ("apps", Location::Apps)] {
        let here: Vec<_> = all.iter().filter(|p| p.location == loc).collect();
        println!("{title}: {} project(s)", here.len());
        for p in here {
            let kind = match &p.version {
                Some(v) => format!("{} {v}", p.kind),
                None => p.kind.clone(),
            };
            let mut extra = Vec::new();
            if let Some(s) = &p.site {
                extra.push(s.url.clone());
            }
            if let Some(n) = &p.node {
                extra.push(format!(
                    "Node {} ({}{})",
                    n.wants,
                    n.file,
                    n.installed
                        .as_ref()
                        .map(|v| format!(" -> {v}"))
                        .unwrap_or_else(|| ", not installed".into())
                ));
            }
            if let Some(py) = &p.python {
                let wants = match (&py.wants, &py.file) {
                    (Some(w), Some(f)) => format!("{w} ({f}"),
                    _ => "(any".into(),
                };
                let installed = py
                    .installed
                    .as_ref()
                    .map(|v| format!(" -> {v}"))
                    .unwrap_or_else(|| ", not installed".into());
                let venvs = match py.venvs.len() {
                    0 => String::new(),
                    n => format!(", {n} venv(s)"),
                };
                extra.push(format!("Python {wants}{installed}{venvs})"));
            }
            if let Some(j) = &p.java {
                let mut text = match (&j.wants, &j.unknown) {
                    (Some(w), _) => format!(
                        "Java {w} ({}{})",
                        j.file.as_deref().unwrap_or_default(),
                        j.installed
                            .as_ref()
                            .map(|v| format!(" -> {v}"))
                            .unwrap_or_else(|| ", not installed".into())
                    ),
                    (None, Some(raw)) => format!("Java {raw:?}"),
                    _ => "Java".to_string(),
                };
                if let Some(g) = &j.gradle {
                    text.push_str(&format!(", Gradle {g}"));
                }
                extra.push(text);
            }
            if let Some(d) = &p.database {
                extra.push(d.clone());
            }
            if let Some(g) = &p.git {
                extra.push(format!("git {} ({} changed)", g.branch, g.changed));
            }
            if let Some(c) = &p.dev_command {
                extra.push(format!("dev: {c}"));
            }
            println!("  {:<30} {:<22} {}", p.name, kind, extra.join(" | "));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// What to keep (`wb project delete`): every item goes by default.
pub struct DeleteArgs {
    pub keep_db: bool,
    pub no_backup: bool,
    pub keep_db_user: bool,
    pub keep_site_config: bool,
    pub keep_logs: bool,
    pub ask: bool,
    pub apply: bool,
}

/// The tray (or nothing) for a deletion from `wb`.
struct CliHost<'a> {
    t: &'a TrayCtx<'a>,
    ask: bool,
}

impl DeleteHost for CliHost<'_> {
    fn stop_share(&self, site: &str) -> Result<(), Error> {
        share::share(self.t, site, true, &[], false).map(|_| ())
    }

    fn drop_database(
        &self,
        db: &DeleteDb,
        backup: bool,
        user: bool,
        line: &dyn Fn(&str),
    ) -> Result<Option<PathBuf>, Error> {
        with_admin(self.t.layout, db.engine, self.ask, |admin| {
            let dir = if backup {
                Some(db::backup_one(admin, self.t.layout, &db.name, line)?)
            } else {
                None
            };
            db::drop_database(admin, &db.name)?;
            if user && let Some(u) = &db.user {
                db::drop_user(admin, u)?;
            }
            Ok(dir)
        })
    }

    fn apply_sites(&self) -> Result<(), Error> {
        match service::web_apply(self.t)? {
            Some(lines) => lines.iter().for_each(|l| println!("  {l}")),
            None => println!("  the tray is closed: Nginx follows when it starts"),
        }
        Ok(())
    }
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

/// `wb project delete <name>`: simulated without `--apply`.
pub fn delete(
    t: &TrayCtx<'_>,
    name: &str,
    a: &DeleteArgs,
    trash_dir: Option<&Path>,
) -> Result<ExitCode, Error> {
    let layout = t.layout;
    let found: Vec<_> = projects::list(layout)?
        .into_iter()
        .filter(|p| p.name.eq_ignore_ascii_case(name))
        .collect();
    let p = match found.as_slice() {
        [p] => p,
        [] => {
            return Err(Error::Site {
                name: name.into(),
                message: "is not a project of www or apps (wb project list)".into(),
            });
        }
        _ => {
            return Err(Error::Site {
                name: name.into(),
                message: "is both in www and in apps; delete one of them by hand".into(),
            });
        }
    };
    let limit = |p: &Path| match trash_dir {
        Some(_) => Ok(u64::MAX),
        None => download::recycle_bin_limit(p),
    };
    let plan = delete::plan(layout, &p.folder, &limit)?;
    let opts = DeleteOptions {
        database: !a.keep_db,
        backup: !a.no_backup,
        db_user: !a.keep_db_user,
        site_config: !a.keep_site_config,
        logs: !a.keep_logs,
    };
    println!("Delete {} ({})", plan.name, plan.folder.display());
    println!("  the folder to the Recycle Bin ({})", mb(plan.bytes));
    for d in &plan.deps {
        println!(
            "  {} removed for good (made again by its package manager)",
            d.display()
        );
    }
    if plan.deps_bytes > 0 {
        println!("    {} in the dependencies", mb(plan.deps_bytes));
    }
    if plan.shared {
        println!("  its tunnel stops first");
    }
    match (&plan.database, &plan.database_kept) {
        (Some(db), _) if opts.database => {
            println!(
                "  the {} database {} dropped{}",
                db.engine.label(),
                db.name,
                if opts.backup {
                    r", after a backup in data\backup"
                } else {
                    ", no backup (--no-backup)"
                }
            );
            match (&db.user, &db.user_shared_with) {
                (Some(u), _) if opts.db_user => println!("  its user {u} dropped"),
                (Some(u), _) => println!("  its user {u} stays (--keep-db-user)"),
                (None, Some(o)) => println!("  its user stays: the project {o} uses it too"),
                _ => {}
            }
        }
        (Some(db), _) => println!(
            "  the {} database {} stays (--keep-db)",
            db.engine.label(),
            db.name
        ),
        (None, Some(k)) if k.reason == "sqlite-file" => println!(
            "  SQLite: {} goes with the folder, to the Recycle Bin",
            k.detail
        ),
        (None, Some(k)) => println!(
            "  the database {} stays: it is not a database of Workbench ({}{})",
            k.label,
            k.reason,
            if k.detail.is_empty() {
                String::new()
            } else {
                format!(": {}", k.detail)
            }
        ),
        (None, None) => {}
    }
    if let Some(s) = &plan.site {
        println!("  the site {s} leaves Nginx");
        if opts.site_config {
            if plan.site_entry {
                println!(r"  its entry of etc\sites.json removed");
            }
            for f in &plan.site_files {
                println!("  {} to the Recycle Bin", f.display());
            }
        }
    }
    if opts.logs {
        for f in &plan.logs {
            println!("  {} to the Recycle Bin", f.display());
        }
    }
    if !plan.ready() {
        return Err(Error::Site {
            name: plan.name.clone(),
            message: plan.problems.join("; "),
        });
    }
    if !a.apply {
        simulation("delete it");
        return Ok(ExitCode::SUCCESS);
    }
    let trash: Box<dyn Trash> = match trash_dir {
        Some(d) => Box::new(FolderTrash {
            dir: d.to_path_buf(),
        }),
        None => Box::new(RecycleBin),
    };
    let host = CliHost { t, ask: a.ask };
    let o = delete::apply(layout, &plan, opts, &host, trash.as_ref(), &NoProgress)?;
    println!();
    if let Some(b) = &o.backup {
        println!("Backup of the database: {}", b.display());
    }
    println!(
        "Deleted: {} item(s) in the Recycle Bin, {} removed for good.",
        o.trashed.len(),
        o.removed.len()
    );
    for n in &o.notes {
        println!("  note: {n}");
    }
    Ok(ExitCode::SUCCESS)
}

pub fn project_command(ctx: &Ctx, g: &Global, cmd: &ProjectCommand) -> Result<ExitCode, Error> {
    match cmd {
        ProjectCommand::List { json } => list(&ctx.layout, *json),
        ProjectCommand::Versions { target, json } => show_versions(ctx, target.as_deref(), *json),
        ProjectCommand::Pin {
            target,
            php,
            node,
            python,
            java,
            bun,
            deno,
            unset,
            apply,
        } => {
            let values = [
                (Runtime::Php, php),
                (Runtime::Node, node),
                (Runtime::Python, python),
                (Runtime::Java, java),
                (Runtime::Bun, bun),
                (Runtime::Deno, deno),
            ];
            pin(ctx, target, &values, unset, *apply)
        }
        ProjectCommand::Delete {
            name,
            keep_db,
            no_backup,
            keep_db_user,
            keep_site_config,
            keep_logs,
            ask,
            apply,
        } => delete(
            &tray_ctx(ctx, g),
            name,
            &DeleteArgs {
                keep_db: *keep_db,
                no_backup: *no_backup,
                keep_db_user: *keep_db_user,
                keep_site_config: *keep_site_config,
                keep_logs: *keep_logs,
                ask: *ask,
                apply: *apply,
            },
            ctx.trash_dir.as_deref(),
        ),
        ProjectCommand::Compose {
            target,
            action,
            apply,
        } => compose(ctx, target, *action, *apply),
    }
}

/// A folder, or the name of a project of www or apps.
fn folder_of(layout: &Layout, target: Option<&str>) -> Result<PathBuf, Error> {
    let here = || {
        std::env::current_dir().map_err(|e| Error::Io {
            path: PathBuf::from("."),
            source: e,
        })
    };
    let Some(t) = target else { return here() };
    let path = Path::new(t);
    if path.is_dir() {
        return std::path::absolute(path).map_err(|e| Error::Io {
            path: path.to_path_buf(),
            source: e,
        });
    }
    projects::list(layout)?
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(t))
        .map(|p| p.folder)
        .ok_or_else(|| Error::Site {
            name: t.to_string(),
            message: "is not a folder nor a project of www or apps".into(),
        })
}

/// What a source is called in a sentence.
fn source_text(e: &Entry) -> String {
    let name = || {
        e.file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    match e.source {
        "site" => "the site settings".into(),
        "require-php" => "composer.json require.php".into(),
        "engines" => "package.json engines.node".into(),
        "requires-python" => "pyproject.toml requires-python".into(),
        "package-manager" => "package.json packageManager".into(),
        "agp" => "the Android Gradle plugin, inferred".into(),
        "react-native" => "react-native, inferred".into(),
        _ => name(),
    }
}

fn entry_line(runtime: Runtime, e: Option<&Entry>) -> String {
    let label = format!("{:<7}", runtime.label());
    let Some(e) = e else {
        return format!("  {label} (nothing asks: the active version)");
    };
    let asked = format!("{label} {} ({})", e.raw, source_text(e));
    match (&e.version, &e.dir) {
        _ if !e.understood => format!("  {asked}: ! not understood"),
        (Some(v), Some(d)) => format!("  {asked}: {v}  {}", d.display()),
        _ => format!(
            "  {asked}: ! not installed: {}",
            runtime.install_command(&e.raw)
        ),
    }
}

fn show_versions(ctx: &Ctx, target: Option<&str>, json: bool) -> Result<ExitCode, Error> {
    let dir = folder_of(&ctx.layout, target)?;
    let v = versions::resolve(&ctx.layout, &dir)?;
    if json {
        print_json(&v);
        return Ok(ExitCode::SUCCESS);
    }
    match &v.site {
        Some(s) => println!("{} (site {s})", v.dir.display()),
        None => println!("{}", v.dir.display()),
    }
    for r in Runtime::ALL {
        println!("{}", entry_line(r, v.entry(r)));
    }
    for n in &v.notes {
        println!("  ! {}: {}", n.code, n.detail.replace('|', ", "));
    }
    Ok(ExitCode::SUCCESS)
}

/// `wb php|bun|deno which`.
pub fn which(
    ctx: &Ctx,
    runtime: Runtime,
    folder: Option<&Path>,
    json: bool,
) -> Result<ExitCode, Error> {
    let target = folder.map(|f| f.to_string_lossy().into_owned());
    let dir = folder_of(&ctx.layout, target.as_deref())?;
    let v = versions::resolve(&ctx.layout, &dir)?;
    let e = v.entry(runtime);
    if json {
        print_json(&e);
    } else {
        println!("{}", entry_line(runtime, e).trim_start());
    }
    let answered = e.is_none_or(|e| e.dir.is_some());
    Ok(if answered {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn pin(
    ctx: &Ctx,
    target: &str,
    values: &[(Runtime, &Option<String>)],
    unset: &[String],
    apply: bool,
) -> Result<ExitCode, Error> {
    let dir = folder_of(&ctx.layout, Some(target))?;
    let refuse = |message: String| Error::Site {
        name: target.to_string(),
        message,
    };
    let mut changes: BTreeMap<Runtime, Option<String>> = values
        .iter()
        .filter_map(|(r, v)| v.as_ref().map(|v| (*r, Some(v.clone()))))
        .collect();
    for name in unset {
        let r = Runtime::ALL
            .into_iter()
            .find(|r| r.key().eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                refuse(format!(
                    "{name:?} is not php, node, python, java, bun or deno"
                ))
            })?;
        if changes.insert(r, None).is_some() {
            return Err(refuse(format!("{name} is both fixed and freed")));
        }
    }
    if changes.is_empty() {
        return Err(refuse(
            "say what to fix (--node 22) or free (--unset node)".into(),
        ));
    }
    let plan = versions::plan_pin(&ctx.layout, &dir, &changes)?;
    println!("{}", plan.file.display());
    if plan.noop {
        println!("nothing to change");
        return Ok(ExitCode::SUCCESS);
    }
    print!("{}", textdiff::to_text(&plan.diff));
    if !apply {
        simulation("write the file");
        return Ok(ExitCode::SUCCESS);
    }
    match versions::apply_pin(&ctx.layout, &plan)? {
        Some(backup) => println!("written; the one before is in {}", backup.display()),
        None => println!("written"),
    }
    Ok(ExitCode::SUCCESS)
}

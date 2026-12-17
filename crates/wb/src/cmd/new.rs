//! `wb new laravel|wordpress|blank <name>` and `wb new resume|discard
//! <name>` (phase 13): a project in `www` with its site, its database and
//! its `.env` (or `wp-config.php`). Simulated without `--apply`.

use std::process::ExitCode;

use clap::{Args, Subcommand};
use workbench_core::appsettings::PackageManager;
use workbench_core::db::{CreatePlan, CreateRequest, Engine};
use workbench_core::install::download::Tools;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::Password;
use workbench_core::projects::manager::manager_for_new;
use workbench_core::projects::newproject;
use workbench_core::projects::newproject::{Host, Plan, Request};
use workbench_core::{Error, Layout, appsettings, db, web};

use super::db::{engine_arg, with_admin};
use super::service;
use super::service::TrayCtx;
use crate::Global;
use crate::ctx::{CliProgress, Ctx, VersionCtx, simulation, tray_ctx};

/// The options of a new app (in apps, no site).
#[derive(Args)]
pub struct NewAppArgs {
    /// The folder in apps.
    name: String,
    /// npm instead of pnpm.
    #[arg(long, conflicts_with = "manager")]
    npm: bool,
    /// The package manager: pnpm, npm, yarn or bun (default: the one chosen
    /// in wb node manager; else pnpm).
    #[arg(long)]
    manager: Option<String>,
    /// The Node of the app (24); default: the newest installed, 20+.
    #[arg(long)]
    node: Option<String>,
    #[arg(long)]
    apply: bool,
}

/// The options every kind of new project takes.
#[derive(Args)]
pub struct NewArgs {
    /// The folder in www and the site (<name>.test).
    name: String,
    /// The PHP line of the site (8.4); default: the active one.
    #[arg(long)]
    php: Option<String>,
    /// The database: mysql, postgres, sqlite (Laravel only, with pdo_sqlite)
    /// or none (Laravel keeps SQLite).
    #[arg(long, default_value = "none")]
    db: String,
    #[arg(long)]
    apply: bool,
}

#[derive(Subcommand)]
pub enum NewCommand {
    /// Laravel by composer create-project (the skeleton, or a starter kit).
    Laravel {
        #[command(flatten)]
        args: NewArgs,
        /// A starter kit: react, vue, svelte or livewire (built with Node).
        #[arg(long)]
        kit: Option<String>,
        /// The Node of the build (24); default: the newest installed, 20+.
        #[arg(long)]
        node: Option<String>,
        /// pnpm instead of npm for the kit.
        #[arg(long, conflicts_with = "manager")]
        pnpm: bool,
        /// The package manager of the kit: pnpm, npm, yarn or bun (default:
        /// the one chosen in wb node manager; else npm).
        #[arg(long)]
        manager: Option<String>,
        /// Ignore ext-pcntl and ext-posix (they do not exist on Windows).
        #[arg(long)]
        ignore_pcntl: bool,
    },
    /// WordPress from the official zip (MySQL).
    Wordpress {
        #[command(flatten)]
        args: NewArgs,
        /// pt_BR (default) or en_US.
        #[arg(long, default_value = "pt_BR")]
        lang: String,
    },
    /// Next.js in apps (create-next-app: TypeScript, Tailwind, App Router).
    Next {
        #[command(flatten)]
        app: NewAppArgs,
    },
    /// Expo (React Native) in apps (create-expo-app).
    Expo {
        #[command(flatten)]
        app: NewAppArgs,
        /// default (default), blank-typescript or tabs.
        #[arg(long)]
        template: Option<String>,
    },
    /// Vite in apps (create-vite): React, Vue or Svelte with TypeScript.
    Vite {
        #[command(flatten)]
        app: NewAppArgs,
        /// react-ts (default), vue-ts or svelte-ts.
        #[arg(long)]
        template: Option<String>,
    },
    /// A folder with an index.php (or --html, an index.html).
    Blank {
        #[command(flatten)]
        args: NewArgs,
        #[arg(long)]
        html: bool,
    },
    /// Resume a new project that failed, from the step that failed.
    Resume {
        name: String,
        #[arg(long)]
        apply: bool,
    },
    /// Give up a new project that failed (its folder to the Recycle Bin;
    /// the database it made stays).
    Discard {
        name: String,
        #[arg(long)]
        apply: bool,
    },
}

struct CliHost<'a> {
    t: &'a TrayCtx<'a>,
}

impl Host for CliHost<'_> {
    fn create_database(
        &self,
        engine: Engine,
        database: &str,
    ) -> workbench_core::Result<(CreatePlan, Password)> {
        let layout = self.t.layout;
        let per_database = appsettings::load(layout)
            .map(|s| s.databases.user_per_database)
            .unwrap_or(false);
        with_admin(layout, engine, false, |admin| {
            let plan = db::plan_create(
                admin,
                layout,
                &CreateRequest {
                    project: None,
                    database: Some(database),
                    user: None,
                    per_database,
                },
            )?;
            if !plan.ready() {
                return Err(Error::Service {
                    name: engine.label().into(),
                    message: plan.problems.join("; "),
                });
            }
            let pw = db::apply_create(admin, layout, &plan)?;
            Ok((plan, pw))
        })
    }

    fn apply_sites(&self) -> workbench_core::Result<()> {
        match service::web_apply(self.t)? {
            Some(lines) => {
                for l in lines {
                    println!("    {l}");
                }
            }
            // The tray is closed: the configuration is written for the next
            // start of Nginx.
            None => {
                web::apply_and_reload(self.t.layout, &RealRunner, None)?;
            }
        }
        Ok(())
    }

    fn nginx_running(&self) -> bool {
        service::nginx_running(self.t)
    }
}

fn print_plan(l: &Layout, p: &Plan) {
    let r = &p.request;
    println!(
        "New {} project {} -> {}",
        match r.kind {
            newproject::Kind::Blank => "blank",
            newproject::Kind::Laravel => "Laravel",
            newproject::Kind::Wordpress => "WordPress",
            newproject::Kind::Next => "Next.js",
            newproject::Kind::Expo => "Expo",
            newproject::Kind::Vite => "Vite",
        },
        r.name,
        p.folder.display()
    );
    if r.kind.is_app() {
        println!(
            "  app:      no site, no database (built in {})",
            p.staging.display()
        );
        if let Some(c) = &p.command {
            println!("  command:  {c} (packages from the npm registry, by the package manager)");
        }
        if let Some(n) = &p.node_version {
            println!("  Node:     {n} (written to .nvmrc)");
        }
    } else {
        println!("  site:     {} (built in {})", p.url, p.staging.display());
    }
    match &p.php {
        Some(php) => println!(
            "  PHP:      {} ({})",
            php.version,
            if p.php_choice == "active" {
                "the active one".to_string()
            } else {
                format!("set for the site: {}", p.php_choice)
            }
        ),
        None => println!("  PHP:      none"),
    }
    if let Some(pkg) = &p.package {
        println!("  Composer: create-project {pkg} (Packagist, by Composer itself)");
    }
    if let Some(n) = &p.node_version {
        println!(
            "  front:    Node {n} with {} (written to .nvmrc)",
            r.manager().key()
        );
    }
    match (&r.db, &p.database) {
        (Some(e), Some(d)) => println!(
            "  database: {} {d}, user {} (as in the Bancos screen)",
            e.label(),
            db::SHARED_USER
        ),
        _ if r.kind == newproject::Kind::Laravel => {
            println!("  database: SQLite (database\\database.sqlite)")
        }
        _ => {}
    }
    for (k, v) in &p.env {
        println!("  .env:     {k}={v}");
    }
    if r.kind == newproject::Kind::Wordpress {
        println!(
            "  WordPress: {} from wordpress.org (.md5 checked), wp-config.php with new keys, Mailpit by a must-use plugin",
            r.lang.as_deref().unwrap_or("pt_BR")
        );
    }
    println!(
        "  steps:    {}",
        p.steps
            .iter()
            .map(|s| {
                if p.done.contains(s) {
                    format!("({} done)", s.label())
                } else {
                    s.label().to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "  log:      {}",
        l.logs_dir().join(format!("new-{}.log", r.name)).display()
    );
    for x in &p.problems {
        println!("  refused:  {x}");
    }
}

fn run_plan(v: &VersionCtx<'_>, t: &TrayCtx<'_>, p: &Plan, apply: bool) -> Result<ExitCode, Error> {
    print_plan(v.layout, p);
    if !p.ready() {
        return Ok(ExitCode::FAILURE);
    }
    if !apply {
        simulation("make it");
        return Ok(ExitCode::SUCCESS);
    }
    let progress = CliProgress::new();
    let host = CliHost { t };
    let ctx = newproject::Ctx {
        layout: v.layout,
        runner: &RealRunner,
        tools: Tools {
            fetcher: v.fetcher.as_ref(),
            trash: v.trash.as_ref(),
            progress: &progress,
        },
        host: &host,
    };
    match newproject::run(&ctx, p) {
        Ok(o) => {
            println!();
            println!("Made {} in {}.", o.name, o.folder.display());
            if let Some(d) = &o.database {
                println!(
                    "  database {} ({}), user {}; the password is in the .env only",
                    d.database,
                    d.engine.label(),
                    d.user
                );
            }
            match &o.check {
                Some(c) => println!(
                    "  {}: {}",
                    c.url,
                    match (c.status, &c.error) {
                        (Some(s), None) => format!("answered {s}"),
                        (_, Some(e)) => e.clone(),
                        (None, None) => "no answer".into(),
                    }
                ),
                None if o.url.is_empty() => println!(
                    "  An app: open a terminal there and run its dev script ({}).",
                    if p.request.pnpm {
                        "pnpm dev"
                    } else {
                        "npm run dev"
                    }
                ),
                None => println!(
                    "  {} opens once Nginx runs (wb service start nginx).",
                    o.url
                ),
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            eprintln!();
            eprintln!("error: {e}");
            if let Some(j) = newproject::journal(v.layout, &p.request.name) {
                if let Some(d) = &j.database {
                    eprintln!(
                        "The database {} ({}) was made and stays: drop it in Bancos if you give up.",
                        d.database,
                        d.engine.label()
                    );
                }
                eprintln!(
                    "Kept in {}. Resume: wb new resume {name} --apply. Give up: wb new discard {name} --apply.",
                    p.staging.display(),
                    name = p.request.name
                );
            }
            Ok(ExitCode::FAILURE)
        }
    }
}

pub fn new(
    v: &VersionCtx<'_>,
    t: &TrayCtx<'_>,
    req: &Request,
    sqlite: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let mut p = newproject::plan(v.layout, req)?;
    if sqlite {
        newproject::require_sqlite(v.layout, &mut p)?;
    }
    run_plan(v, t, &p, apply)
}

pub fn resume(
    v: &VersionCtx<'_>,
    t: &TrayCtx<'_>,
    name: &str,
    apply: bool,
) -> Result<ExitCode, Error> {
    let p = newproject::plan_resume(v.layout, name)?;
    if let Some(f) = newproject::journal(v.layout, name).and_then(|j| j.failed) {
        println!("It failed at \"{}\": {}", f.step.label(), f.message);
    }
    run_plan(v, t, &p, apply)
}

pub fn discard(v: &VersionCtx<'_>, name: &str, apply: bool) -> Result<ExitCode, Error> {
    let Some(j) = newproject::journal(v.layout, name) else {
        println!("No job of a new project {name} was left.");
        return Ok(ExitCode::SUCCESS);
    };
    println!(
        "Discard the new project {name}: {} and its journal go to the Recycle Bin.",
        newproject::staging_dir(v.layout, name).display()
    );
    if let Some(d) = &j.database {
        println!(
            "  The database {} ({}) stays: drop it in Bancos (or wb db drop) if you want.",
            d.database,
            d.engine.label()
        );
    }
    if !apply {
        simulation("discard it");
        return Ok(ExitCode::SUCCESS);
    }
    newproject::discard(v.layout, v.trash.as_ref(), name)?;
    println!("Discarded.");
    Ok(ExitCode::SUCCESS)
}

pub fn new_command(ctx: &Ctx, g: &Global, cmd: &NewCommand) -> Result<ExitCode, Error> {
    use workbench_core::projects::newproject::{Kind, Kit, Request};
    let v = VersionCtx::new(
        &ctx.layout,
        ctx.catalog_dir.as_deref(),
        ctx.trash_dir.as_deref(),
    )?;
    let t = tray_ctx(ctx, g);
    let bad = |message: String| Error::Service {
        name: "wb new".into(),
        message,
    };
    let base = |a: &NewArgs, kind: Kind| -> Result<Request, Error> {
        let db = match a.db.as_str() {
            "none" | "sqlite" => None,
            s => Some(engine_arg(s)?),
        };
        Ok(Request {
            name: a.name.clone(),
            kind,
            kit: None,
            php: a.php.clone(),
            db,
            node: None,
            pnpm: false,
            manager: None,
            lang: None,
            ignore_pcntl: false,
            html: false,
            template: None,
        })
    };
    // What was asked (--manager, --npm, --pnpm), else the default chosen,
    // else Automatic (pnpm, Yarn or Bun when installed; npm).
    let pick =
        |asked: &Option<String>, flag: Option<PackageManager>| -> Result<PackageManager, Error> {
            let explicit = match asked {
                Some(m) => Some(
                    PackageManager::parse(m)
                        .ok_or_else(|| bad(format!("{m:?} is not pnpm, npm, yarn or bun")))?,
                ),
                None => flag,
            };
            Ok(manager_for_new(&ctx.layout, explicit))
        };
    let app = |a: &NewAppArgs, kind: Kind, template: &Option<String>| -> Result<Request, Error> {
        let m = pick(&a.manager, a.npm.then_some(PackageManager::Npm))?;
        Ok(Request {
            name: a.name.clone(),
            kind,
            kit: None,
            php: None,
            db: None,
            node: a.node.clone(),
            pnpm: m == PackageManager::Pnpm,
            manager: Some(m),
            lang: None,
            ignore_pcntl: false,
            html: false,
            template: template.clone(),
        })
    };
    match cmd {
        NewCommand::Laravel {
            args,
            kit,
            node,
            pnpm,
            manager,
            ignore_pcntl,
        } => {
            let mut r = base(args, Kind::Laravel)?;
            r.kit =
                match kit {
                    Some(k) => Some(Kit::parse(k).ok_or_else(|| {
                        bad(format!("{k:?} is not react, vue, svelte or livewire"))
                    })?),
                    None => None,
                };
            r.node = node.clone();
            if r.kit.is_some() {
                let m = pick(manager, pnpm.then_some(PackageManager::Pnpm))?;
                r.pnpm = m == PackageManager::Pnpm;
                r.manager = Some(m);
            }
            r.ignore_pcntl = *ignore_pcntl;
            new(&v, &t, &r, args.db == "sqlite", args.apply)
        }
        NewCommand::Wordpress { args, lang } => {
            let mut r = base(args, Kind::Wordpress)?;
            if r.db.is_none() {
                r.db = Some(workbench_core::db::Engine::Mysql);
            }
            r.lang = Some(lang.clone());
            new(&v, &t, &r, args.db == "sqlite", args.apply)
        }
        NewCommand::Blank { args, html } => {
            let mut r = base(args, Kind::Blank)?;
            r.html = *html;
            new(&v, &t, &r, args.db == "sqlite", args.apply)
        }
        NewCommand::Next { app: a } => new(&v, &t, &app(a, Kind::Next, &None)?, false, a.apply),
        NewCommand::Expo { app: a, template } => {
            new(&v, &t, &app(a, Kind::Expo, template)?, false, a.apply)
        }
        NewCommand::Vite { app: a, template } => {
            new(&v, &t, &app(a, Kind::Vite, template)?, false, a.apply)
        }
        NewCommand::Resume { name, apply } => resume(&v, &t, name, *apply),
        NewCommand::Discard { name, apply } => discard(&v, name, *apply),
    }
}

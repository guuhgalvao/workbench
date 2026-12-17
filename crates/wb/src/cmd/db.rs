//! `wb db …` (phase 12): the databases of the MySQL and the PostgreSQL of
//! Workbench, the same operations as the screen "Bancos".
//!
//! The superuser passwords are the remembered ones (DPAPI) or are asked
//! without echo; a generated password is shown only with
//! `--show-password` (or written into the `.env` with `--write-env`).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::db::{Admin, Engine, mysql_client, postgres_client};
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::{Password, Secret};
use workbench_core::platform::{secret, winapi};
use workbench_core::services::WorkbenchServices;
use workbench_core::util::textdiff;
use workbench_core::web::sites;
use workbench_core::{Error, Layout, appsettings, db};

use crate::cmd::sqlite;
use crate::ctx::{Ctx, print_json, simulation};

#[derive(Subcommand)]
pub enum DbCommand {
    /// The databases, their size and tables.
    List {
        /// Only this server (mysql or postgres), or sqlite: the files of the
        /// projects.
        #[arg(long)]
        engine: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// A database, for the user of Workbench (created the first time) or a
    /// user of its own; for a project or alone.
    Create {
        /// mysql or postgres.
        engine: String,
        /// The project folder (the default name, and its .env).
        #[arg(long)]
        project: Option<PathBuf>,
        /// The database (default: from the folder of the project).
        #[arg(long)]
        name: Option<String>,
        /// A user of its own for this database (default: the setting of
        /// the screen Bancos, else the user of Workbench).
        #[arg(long)]
        own_user: bool,
        /// The user of its own (default: the database).
        #[arg(long)]
        user: Option<String>,
        /// Write the keys into the .env of the project (diff first, backup).
        #[arg(long)]
        write_env: bool,
        /// Print the generated password.
        #[arg(long)]
        show_password: bool,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Import a .sql (or a pg_dump custom file) into a database. With sqlite,
    /// the database is a file of a project.
    Import {
        engine: String,
        database: String,
        file: PathBuf,
        /// sqlite only: do not back the file up first.
        #[arg(long)]
        no_backup: bool,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Export a database into a .sql (never overwrites).
    Export {
        engine: String,
        database: String,
        /// The file (default: <database>-<date>.sql in this folder).
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        ask: bool,
    },
    /// Whether the database keys of the .env of each site connect (no
    /// value is shown).
    Check {
        /// Only this site.
        site: Option<String>,
    },
    /// Drop a database (a backup first, unless --no-backup). Its users stay.
    Drop {
        engine: String,
        database: String,
        #[arg(long)]
        no_backup: bool,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Empty a database: every table, view, sequence, function and type
    /// (a backup first, unless --no-backup). The database, its owner and
    /// its privileges stay; PostgreSQL keeps its extensions.
    Empty {
        engine: String,
        database: String,
        #[arg(long)]
        no_backup: bool,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// The user of Workbench of a server (one user for all the databases).
    User {
        engine: String,
        /// Print its password.
        #[arg(long)]
        show_password: bool,
        /// Give it a new generated password (the .env files with the old one
        /// stop connecting).
        #[arg(long)]
        reset: bool,
        /// Give it every database, the existing and the future ones (MySQL:
        /// ALL PRIVILEGES on *.*; PostgreSQL: SUPERUSER).
        #[arg(long)]
        all_databases: bool,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Drop another user (a user of a database, or one from before). On
    /// PostgreSQL, what it owns goes to the user of Workbench first.
    DropUser {
        engine: String,
        name: String,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// One user of Workbench for all the databases (default), or a user for
    /// each new database.
    Config {
        #[arg(long, value_parser = ["on", "off"])]
        user_per_database: Option<String>,
        #[arg(long)]
        apply: bool,
    },
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

const SQLITE: &str = "sqlite";

pub fn engine_arg(s: &str) -> Result<Engine, Error> {
    Engine::parse(s).ok_or_else(|| Error::Service {
        name: "wb db".into(),
        message: format!("{s:?} is not mysql or postgres"),
    })
}

/// The superuser password of `engine`: the remembered one, else asked.
fn admin_password(layout: &Layout, engine: Engine, ask: bool) -> Result<Option<Password>, Error> {
    let which = match engine {
        Engine::Mysql => Secret::MysqlRoot,
        Engine::Postgres => Secret::Postgres,
    };
    if !ask && let Some(p) = secret::recall_for(layout, which)? {
        eprintln!(
            "(using the {} password remembered on this PC)",
            engine.label()
        );
        return Ok(Some(p));
    }
    eprint!(
        "Password of {} ({}) (empty for none): ",
        match engine {
            Engine::Mysql => "root",
            Engine::Postgres => "postgres",
        },
        engine.label()
    );
    let p = Password::new(winapi::read_hidden_line()?);
    eprintln!();
    Ok((!p.is_empty()).then_some(p))
}

/// Runs `f` with a superuser connection to `engine`.
pub(crate) fn with_admin<T>(
    layout: &Layout,
    engine: Engine,
    ask: bool,
    f: impl FnOnce(&Admin<'_>) -> Result<T, Error>,
) -> Result<T, Error> {
    let pw = admin_password(layout, engine, ask)?;
    let svc = WorkbenchServices::new(layout.clone());
    match engine {
        Engine::Mysql => {
            let c = mysql_client::Client {
                bin: layout.mysql_client_bin(),
                port: svc.mysql_port(),
                user: "root".into(),
                password: pw.as_ref(),
                runner: &RealRunner,
            };
            f(&Admin::Mysql(&c))
        }
        Engine::Postgres => {
            let c = postgres_client::Client {
                bin: layout.postgres_client_bin(),
                host: "127.0.0.1".into(),
                port: svc.postgres_port(),
                user: "postgres".into(),
                password: pw.as_ref(),
                runner: &RealRunner,
            };
            f(&Admin::Postgres(&c))
        }
    }
}

pub fn list(layout: &Layout, engines: &[Engine], json: bool) -> Result<ExitCode, Error> {
    let mut all = serde_json::Map::new();
    for e in engines {
        match with_admin(layout, *e, false, db::list) {
            Ok(dbs) => {
                if json {
                    all.insert(
                        e.laravel().into(),
                        serde_json::to_value(&dbs).unwrap_or_default(),
                    );
                    continue;
                }
                let total: u64 = dbs.iter().map(|d| d.bytes).sum();
                println!("{}: {} databases, {}", e.label(), dbs.len(), mb(total));
                for d in &dbs {
                    println!(
                        "  {:<40} {:>5} tables {:>10}{}",
                        d.name,
                        d.tables,
                        mb(d.bytes),
                        d.owner
                            .as_ref()
                            .map(|o| format!("  owner {o}"))
                            .unwrap_or_default()
                    );
                }
            }
            Err(err) => {
                if json {
                    all.insert(
                        e.laravel().into(),
                        serde_json::json!({ "error": err.to_string() }),
                    );
                } else {
                    println!("{}: {err}", e.label());
                }
            }
        }
    }
    if json {
        print_json(&serde_json::Value::Object(all));
    }
    Ok(ExitCode::SUCCESS)
}

pub struct CreateArgs<'a> {
    pub engine: Engine,
    pub project: Option<&'a Path>,
    pub name: Option<&'a str>,
    pub user: Option<&'a str>,
    /// A user for this database (default: `data\settings.json`).
    pub own_user: bool,
    pub write_env: bool,
    pub show_password: bool,
    pub ask: bool,
    pub apply: bool,
}

fn fail(message: String) -> Error {
    Error::Service {
        name: "wb db".into(),
        message,
    }
}

pub fn create(layout: &Layout, a: &CreateArgs<'_>) -> Result<ExitCode, Error> {
    if let Some(p) = a.project
        && !p.is_dir()
    {
        return Err(fail(format!("{} is not a folder", p.display())));
    }
    if a.write_env && a.project.is_none() {
        return Err(fail("--write-env needs --project".into()));
    }
    let per_database = a.own_user
        || appsettings::load(layout)
            .map(|s| s.databases.user_per_database)
            .unwrap_or(false);
    with_admin(layout, a.engine, a.ask, |admin| {
        let req = db::CreateRequest {
            project: a.project,
            database: a.name,
            user: a.user,
            per_database,
        };
        let plan = db::plan_create(admin, layout, &req)?;
        let who = match (plan.shared, plan.new_user) {
            (true, true) => format!(
                "the user of Workbench {} (created now, a generated password remembered on this PC)",
                plan.user
            ),
            (true, false) => format!("the user of Workbench {}", plan.user),
            (false, _) => format!(
                "a user of its own {} (a generated password of 24 letters and digits)",
                plan.user
            ),
        };
        println!(
            "{}: database {} for {who}{}",
            a.engine.label(),
            plan.database,
            plan.project
                .as_ref()
                .map(|p| format!(", project {}", p.display()))
                .unwrap_or_default()
        );
        if !plan.ready() {
            for p in &plan.problems {
                println!("  refused: {p}");
            }
            return Ok(ExitCode::FAILURE);
        }
        let masked = Password::new("********".into());
        if a.write_env
            && let Some(project) = a.project
        {
            let env = db::plan_env(project, &db::env_keys(&plan, &masked))?;
            println!(
                "{} {}:",
                if env.exists { "Then" } else { "Then create" },
                env.path.display()
            );
            print!("{}", textdiff::to_text(&env.hunks));
        }
        if !a.apply {
            simulation("create it");
            return Ok(ExitCode::SUCCESS);
        }
        let pw = db::apply_create(admin, layout, &plan)?;
        println!("Created.");
        let keys = db::env_keys(&plan, &pw);
        if a.write_env
            && let Some(project) = a.project
        {
            let env = db::plan_env(project, &keys)?;
            match db::apply_env(layout, &env)? {
                Some(b) => println!(
                    "Written {} (the old one is in {}).",
                    env.path.display(),
                    b.display()
                ),
                None => println!("Written {}.", env.path.display()),
            }
        }
        println!("Keys of the .env:");
        for (k, v) in &keys {
            if k == "DB_PASSWORD" && !a.show_password {
                println!("  {k}=******** (shown with --show-password; written with --write-env)");
            } else {
                println!("  {k}={v}");
            }
        }
        Ok(ExitCode::SUCCESS)
    })
}

/// Progress of an import on the console.
struct Console;

impl db::Progress for Console {
    fn bytes(&self, done: u64, total: Option<u64>) {
        match total {
            Some(t) if t > 0 => eprint!("\r  {} of {} ({}%)   ", mb(done), mb(t), done * 100 / t),
            _ => eprint!("\r  {}   ", mb(done)),
        }
    }
}

pub fn import(
    layout: &Layout,
    engine: Engine,
    db: &str,
    file: &Path,
    ask: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let kind = db::dump_kind(file)?;
    println!(
        "Import {} ({}, {}) into the {} database {db} (it must exist; the first error stops it)",
        file.display(),
        match kind {
            db::DumpKind::Sql => "SQL",
            db::DumpKind::PgCustom => "pg_dump custom format, through pg_restore",
        },
        mb(std::fs::metadata(file).map(|m| m.len()).unwrap_or(0)),
        engine.label()
    );
    if !apply {
        simulation("import it");
        return Ok(ExitCode::SUCCESS);
    }
    let t = with_admin(layout, engine, ask, |a| db::import(a, db, file, &Console))?;
    eprintln!();
    for m in &t.messages {
        println!("  {m}");
    }
    println!("Imported {} into {db}.", mb(t.bytes));
    Ok(ExitCode::SUCCESS)
}

pub fn export(
    layout: &Layout,
    engine: Engine,
    db: &str,
    out: Option<&Path>,
    ask: bool,
) -> Result<ExitCode, Error> {
    let out: PathBuf = match out {
        Some(o) => o.to_path_buf(),
        None => db::export_name(
            &std::env::current_dir().map_err(|e| Error::Io {
                path: PathBuf::from("."),
                source: e,
            })?,
            db,
        ),
    };
    let t = with_admin(layout, engine, ask, |a| db::export(a, db, &out, &Console))?;
    eprintln!();
    println!("Exported {db} into {} ({}).", t.file.display(), mb(t.bytes));
    Ok(ExitCode::SUCCESS)
}

pub fn check(layout: &Layout, only: Option<&str>) -> Result<ExitCode, Error> {
    let projects: Vec<(String, PathBuf)> = sites::list(layout)?
        .into_iter()
        .filter(|s| only.is_none_or(|o| o.eq_ignore_ascii_case(&s.name)))
        .map(|s| (s.name, s.folder))
        .collect();
    let svc = WorkbenchServices::new(layout.clone());
    let servers = db::Servers {
        mysql: layout
            .mysql_client_bin()
            .join("mysql.exe")
            .is_file()
            .then(|| (layout.mysql_client_bin(), svc.mysql_port())),
        postgres: layout
            .postgres_client_bin()
            .join("psql.exe")
            .is_file()
            .then(|| (layout.postgres_client_bin(), svc.postgres_port())),
    };
    let checks = db::check_projects(&projects, &servers, &RealRunner);
    let mut bad = 0;
    for c in &checks {
        let what = match c.result.as_str() {
            "ok" => "connects",
            "refused" => {
                bad += 1;
                "REFUSED (user or password of the .env)"
            }
            "no-database" => {
                bad += 1;
                "NO DATABASE (the one of the .env does not exist)"
            }
            "remote" => "another server (not tried)",
            "other-port" => "another port (not tried)",
            "no-env" => "no .env",
            "incomplete" => "no local database in the .env",
            _ => {
                bad += 1;
                "ERROR"
            }
        };
        println!(
            "  {:<40} {:<6} {what}{}",
            c.project,
            c.connection,
            c.detail
                .as_ref()
                .filter(|_| c.result != "ok")
                .map(|d| format!(": {d}"))
                .unwrap_or_default()
        );
    }
    Ok(if bad == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// What [`drop_or_empty`] does to a database.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wipe {
    Drop,
    Empty,
}

pub fn drop_or_empty(
    layout: &Layout,
    engine: Engine,
    db: &str,
    wipe: Wipe,
    backup: bool,
    ask: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    match wipe {
        Wipe::Drop => println!(
            "Drop the {} database {db} (its users stay; PostgreSQL closes its connections)",
            engine.label()
        ),
        Wipe::Empty => println!(
            "Empty the {} database {db}: every table, view, sequence, function and type; the database, its owner and privileges stay{}",
            engine.label(),
            match engine {
                Engine::Postgres => ", and its extensions are created again",
                Engine::Mysql => " (dropped and created again with its charset)",
            }
        ),
    }
    println!(
        "  {}",
        if backup {
            r"a backup first, in data\backup"
        } else {
            "no backup (--no-backup)"
        }
    );
    if db::is_system_database(engine, db) {
        return Err(fail(format!("{db} is a database of the server itself")));
    }
    if !apply {
        simulation(match wipe {
            Wipe::Drop => "drop it",
            Wipe::Empty => "empty it",
        });
        return Ok(ExitCode::SUCCESS);
    }
    with_admin(layout, engine, ask, |admin| {
        if backup {
            let dir = db::backup_one(admin, layout, db, &|what| eprintln!("  backup {what}"))?;
            println!("Backup: {}", dir.display());
        }
        match wipe {
            Wipe::Drop => {
                db::drop_database(admin, db)?;
                println!("Dropped.");
            }
            Wipe::Empty => {
                db::empty_database(admin, db)?;
                println!("Emptied.");
            }
        }
        Ok(ExitCode::SUCCESS)
    })
}

pub struct UserArgs {
    pub show_password: bool,
    pub reset: bool,
    pub all_databases: bool,
    pub ask: bool,
    pub apply: bool,
}

pub fn user(layout: &Layout, engine: Engine, a: &UserArgs) -> Result<ExitCode, Error> {
    let (show_password, reset, apply) = (a.show_password, a.reset, a.apply);
    with_admin(layout, engine, a.ask, |admin| {
        let u = db::shared_user(admin, layout)?;
        println!(
            "User of Workbench of the {}: {} ({}; password {})",
            engine.label(),
            u.name,
            if !u.exists {
                "not created yet: the first new database creates it"
            } else if u.all_databases {
                "exists, every database"
            } else {
                "exists, only its databases (--all-databases gives it every one)"
            },
            if u.remembered {
                "remembered on this PC"
            } else {
                "not remembered"
            }
        );
        let others = db::other_users(admin)?;
        if others.is_empty() {
            println!("Other users: none");
        } else {
            println!(
                "Other users (wb db drop-user {} <name>):",
                engine_word(engine)
            );
            for o in &others {
                let mut what = Vec::new();
                if !o.hosts.is_empty() {
                    what.push(format!("hosts {}", o.hosts.join(", ")));
                }
                if o.superuser {
                    what.push("superuser".into());
                }
                if !o.owns.is_empty() {
                    what.push(format!("owner of {}", o.owns.join(", ")));
                }
                println!("  {} ({})", o.name, what.join("; "));
            }
        }
        if a.all_databases && u.exists && !u.all_databases {
            println!(
                "Give {} every database: {}",
                u.name,
                match engine {
                    Engine::Mysql =>
                        "ALL PRIVILEGES on *.* (without GRANT OPTION), on its three hosts",
                    Engine::Postgres => "SUPERUSER",
                }
            );
            if !apply {
                simulation("grant it");
                return Ok(ExitCode::SUCCESS);
            }
            db::grant_all_databases(admin)?;
            println!("Granted.");
        }
        if reset {
            println!(
                "Give it a new generated password{} and remember it; the .env files with the old one stop connecting.",
                if u.exists { " on the server" } else { "" }
            );
            if !apply {
                simulation("change it");
                return Ok(ExitCode::SUCCESS);
            }
            db::reset_shared_password(admin, layout)?;
            println!("Changed and remembered.");
        }
        if show_password {
            match secret::recall_for(layout, db::shared_secret(engine))? {
                Some(p) => println!("Password: {}", p.as_str()),
                None => println!("Password: not remembered (--reset --apply gives it a new one)"),
            }
        }
        Ok(ExitCode::SUCCESS)
    })
}

fn engine_word(engine: Engine) -> &'static str {
    match engine {
        Engine::Mysql => "mysql",
        Engine::Postgres => "postgres",
    }
}

pub fn drop_user(
    layout: &Layout,
    engine: Engine,
    name: &str,
    ask: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    with_admin(layout, engine, ask, |admin| {
        let Some(u) = db::other_users(admin)?.into_iter().find(|u| u.name == name) else {
            return Err(fail(format!(
                "{name} is not one of the other users of the {} (wb db user {})",
                engine.label(),
                engine_word(engine)
            )));
        };
        match engine {
            Engine::Mysql => println!("Drop the MySQL user {name} on {}", u.hosts.join(", ")),
            Engine::Postgres => println!(
                "Drop the PostgreSQL role {name}{}: what it owns in each database goes to {} first (REASSIGN OWNED), then its privileges (DROP OWNED)",
                if u.owns.is_empty() {
                    String::new()
                } else {
                    format!(" (owner of {})", u.owns.join(", "))
                },
                db::SHARED_USER
            ),
        }
        if !apply {
            simulation("drop it");
            return Ok(ExitCode::SUCCESS);
        }
        db::drop_user(admin, name)?;
        println!("Dropped.");
        Ok(ExitCode::SUCCESS)
    })
}

pub fn config(layout: &Layout, per_database: Option<bool>, apply: bool) -> Result<ExitCode, Error> {
    let mut s = appsettings::load(layout)?;
    let now = s.databases.user_per_database;
    let text = |b: bool| {
        if b {
            "a user for each new database"
        } else {
            "the user of Workbench for all the databases"
        }
    };
    match per_database {
        None => println!("New databases: {}", text(now)),
        Some(v) if v == now => println!("New databases: {} (already)", text(now)),
        Some(v) => {
            println!("New databases: {} -> {}", text(now), text(v));
            if !apply {
                simulation("write it");
                return Ok(ExitCode::SUCCESS);
            }
            s.databases.user_per_database = v;
            appsettings::save(layout, &s)?;
            println!(r"Written (data\settings.json).");
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn db_command(ctx: &Ctx, cmd: &DbCommand) -> Result<ExitCode, Error> {
    use workbench_core::db::Engine;
    let l = &ctx.layout;
    // SQLite is not a server: its files are apart (`cmd::sqlite`).
    match cmd {
        DbCommand::List {
            engine: Some(e),
            json,
        } if e == SQLITE => sqlite::list(l, *json),
        DbCommand::Import {
            engine,
            database,
            file,
            no_backup,
            apply,
            ..
        } if engine == SQLITE => sqlite::import(ctx, database, file, !*no_backup, *apply),
        DbCommand::Export {
            engine,
            database,
            out,
            ..
        } if engine == SQLITE => sqlite::export(ctx, database, out.as_deref()),
        DbCommand::Drop {
            engine,
            database,
            no_backup,
            apply,
            ..
        } if engine == SQLITE => sqlite::drop_or_empty(ctx, database, false, !*no_backup, *apply),
        DbCommand::Empty {
            engine,
            database,
            no_backup,
            apply,
            ..
        } if engine == SQLITE => sqlite::drop_or_empty(ctx, database, true, !*no_backup, *apply),
        DbCommand::Import {
            no_backup: true, ..
        } => Err(fail(
            "--no-backup is for sqlite: the import of a server makes no backup".into(),
        )),
        DbCommand::List { engine, json } => {
            let engines = match engine {
                Some(e) => vec![engine_arg(e)?],
                None => vec![Engine::Mysql, Engine::Postgres],
            };
            list(l, &engines, *json)
        }
        DbCommand::Create {
            engine,
            project,
            name,
            own_user,
            user,
            write_env,
            show_password,
            ask,
            apply,
        } => create(
            l,
            &CreateArgs {
                engine: engine_arg(engine)?,
                project: project.as_deref(),
                name: name.as_deref(),
                user: user.as_deref(),
                own_user: *own_user || user.is_some(),
                write_env: *write_env,
                show_password: *show_password,
                ask: *ask,
                apply: *apply,
            },
        ),
        DbCommand::Import {
            engine,
            database,
            file,
            ask,
            apply,
            ..
        } => import(l, engine_arg(engine)?, database, file, *ask, *apply),
        DbCommand::Export {
            engine,
            database,
            out,
            ask,
        } => export(l, engine_arg(engine)?, database, out.as_deref(), *ask),
        DbCommand::Check { site } => check(l, site.as_deref()),
        DbCommand::Drop {
            engine,
            database,
            no_backup,
            ask,
            apply,
        } => drop_or_empty(
            l,
            engine_arg(engine)?,
            database,
            Wipe::Drop,
            !*no_backup,
            *ask,
            *apply,
        ),
        DbCommand::Empty {
            engine,
            database,
            no_backup,
            ask,
            apply,
        } => drop_or_empty(
            l,
            engine_arg(engine)?,
            database,
            Wipe::Empty,
            !*no_backup,
            *ask,
            *apply,
        ),
        DbCommand::User {
            engine,
            show_password,
            reset,
            all_databases,
            ask,
            apply,
        } => user(
            l,
            engine_arg(engine)?,
            &UserArgs {
                show_password: *show_password,
                reset: *reset,
                all_databases: *all_databases,
                ask: *ask,
                apply: *apply,
            },
        ),
        DbCommand::DropUser {
            engine,
            name,
            ask,
            apply,
        } => drop_user(l, engine_arg(engine)?, name, *ask, *apply),
        DbCommand::Config {
            user_per_database,
            apply,
        } => config(l, user_per_database.as_deref().map(|s| s == "on"), *apply),
    }
}

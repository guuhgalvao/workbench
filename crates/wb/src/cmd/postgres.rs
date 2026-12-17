//! `wb postgres …` (phase 12): the PostgreSQL of Workbench.
//!
//! - The server belongs to the tray, like MySQL (`wb service start
//!   postgresql`); these commands read and change its cluster.
//! - The password of `postgres` is read in the console without echo (or the
//!   one remembered with DPAPI) and goes to `psql`/`pg_dump` only in their
//!   environment (`PGPASSWORD`). A new password reaches the server only as
//!   a SCRAM verifier.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Args, Subcommand};
use workbench_core::db::postgres_client::Client;
use workbench_core::db::postgres_data::SUPERUSER;
use workbench_core::db::{postgres_client as pgc, postgres_data, scram};
use workbench_core::install::download::{NoProgress, Tools};
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::{Password, Secret};
use workbench_core::platform::{secret, winapi};
use workbench_core::services::WorkbenchServices;
use workbench_core::services::ipc::Request;
use workbench_core::tools::{Tool, postgres};
use workbench_core::{Error, Layout, tools};

use super::mysql::PasswordCommand;
use super::service;
use super::service::TrayCtx;
use super::tools::{ToolCommand, tool_command};
use crate::Global;
use crate::ctx::{Ctx, VersionCtx, print_json, simulation, tray_args};

#[derive(Subcommand)]
pub enum PgPasswordCommand {
    #[command(flatten)]
    Common(PasswordCommand),
    /// A new password for postgres without the current one: in single-user
    /// mode, with the PostgreSQL of Workbench stopped.
    Reset {
        /// Remember the new one on this PC.
        #[arg(long)]
        remember: bool,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand)]
pub enum PostgresCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// Version, cluster, port, password and the state of the service (and of
    /// a PostgreSQL service of Windows).
    Status,
    /// The psql client, connected as postgres to the PostgreSQL of Workbench.
    Shell {
        #[arg(long)]
        port: Option<u16>,
        /// The database (default: postgres).
        #[arg(long)]
        db: Option<String>,
    },
    /// The port of the server (data\settings.json).
    Config {
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        apply: bool,
    },
    /// Create the cluster (data\postgresql\<major>) with a password for
    /// postgres, typed twice.
    Init {
        /// The locale of the new cluster (default: pt-BR).
        #[arg(long)]
        locale: Option<String>,
        /// Remember the password on this PC (DPAPI).
        #[arg(long)]
        remember: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Bring the data of another PostgreSQL (the service of Windows): dump
    /// it, then restore it here, with an inventory before and after.
    #[command(subcommand)]
    Migrate(PgMigrateCommand),
    /// Roles, databases, extensions, tables with exact rows and a hash of
    /// their content, sequences; saved as inventory.json.
    Inventory {
        #[command(flatten)]
        server: PgServerArgs,
        /// Added to the name of the folder (pg17-before, after).
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Compare two inventories (each an inventory.json or its folder).
    Compare { before: PathBuf, after: PathBuf },
    /// pg_dump into data\backup\postgresql\<date> (with the roles).
    Backup {
        /// Only these databases (default: every one).
        #[arg(long = "db")]
        dbs: Vec<String>,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// The password of postgres: remember it on this PC (DPAPI), forget
    /// it, set it, or reset it without the current one.
    #[command(subcommand)]
    Password(PgPasswordCommand),
    /// PostGIS: the Windows bundles of download.osgeo.org, installed into
    /// the active version.
    #[command(subcommand)]
    Postgis(PostgisCommand),
}

#[derive(Subcommand)]
pub enum PostgisCommand {
    /// The bundles for the active major.
    Available,
    /// Download (checked) and install a bundle into the active version
    /// (only with PostgreSQL stopped).
    Install {
        /// The version (default: the newest).
        version: Option<String>,
        #[arg(long)]
        apply: bool,
    },
}

/// Another PostgreSQL server (default: the one of Workbench).
#[derive(Args)]
pub struct PgServerArgs {
    #[arg(long)]
    port: Option<u16>,
    #[arg(long)]
    host: Option<String>,
    /// The superuser (default: postgres).
    #[arg(long)]
    user: Option<String>,
    /// Ask the password (another server: none by default).
    #[arg(long)]
    ask: bool,
}

impl PgServerArgs {
    fn server(&self) -> Server<'_> {
        Server {
            port: self.port,
            host: self.host.as_deref(),
            user: self.user.as_deref(),
            ask: self.ask,
        }
    }
}

#[derive(Subcommand)]
pub enum PgMigrateCommand {
    /// Read the other server (only read): its inventory and its dump into
    /// data\backup\postgresql\<date>-migrate.
    Dump {
        /// The port of the other server.
        #[arg(long = "from-port")]
        port: u16,
        #[arg(long = "from-host")]
        host: Option<String>,
        #[arg(long = "from-user")]
        user: Option<String>,
        /// Ask its password (the PostgreSQL 17 of this PC accepts the
        /// loopback without one).
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Restore a dump folder into the PostgreSQL of Workbench and compare
    /// the inventories.
    Restore {
        dir: PathBuf,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
}

fn io_err(path: &Path, e: std::io::Error) -> Error {
    Error::Io {
        path: path.to_path_buf(),
        source: e,
    }
}

fn pg_err(message: impl Into<String>) -> Error {
    Error::Service {
        name: "PostgreSQL".into(),
        message: message.into(),
    }
}

/// The port of the Workbench server.
fn our_port(layout: &Layout) -> u16 {
    WorkbenchServices::new(layout.clone()).postgres_port()
}

/// Reads a password in the console, without echo (empty: none).
fn ask(prompt: &str) -> Result<Option<Password>, Error> {
    eprint!("{prompt} (empty for none): ");
    let p = Password::new(winapi::read_hidden_line()?);
    eprintln!();
    Ok((!p.is_empty()).then_some(p))
}

/// The password of `postgres` of Workbench: the remembered one unless
/// `force_ask`, else asked.
fn our_password(layout: &Layout, force_ask: bool) -> Result<Option<Password>, Error> {
    if !force_ask && let Some(p) = secret::recall_for(layout, Secret::Postgres)? {
        eprintln!("(using the password remembered on this PC)");
        return Ok(Some(p));
    }
    ask("Password of postgres (PostgreSQL of Workbench)")
}

/// A new password, typed twice and checked.
pub(super) fn new_password(what: &str) -> Result<Password, Error> {
    eprint!("{what}: ");
    let new = Password::new(winapi::read_hidden_line()?);
    eprintln!();
    eprint!("{what} again: ");
    let again = Password::new(winapi::read_hidden_line()?);
    eprintln!();
    if new != again {
        return Err(pg_err("the two passwords are different; nothing changed"));
    }
    scram::check_password(new.as_str())?;
    Ok(new)
}

fn client<'a>(layout: &Layout, port: u16, user: &str, pw: Option<&'a Password>) -> Client<'a> {
    Client {
        bin: layout.postgres_client_bin(),
        host: "127.0.0.1".into(),
        port,
        user: user.into(),
        password: pw,
        runner: &RealRunner,
    }
}

/// True when the tray reports PostgreSQL as running (or starting).
fn running(t: &TrayCtx<'_>) -> Result<bool, Error> {
    Ok(service::tray_services(t, &Request::List)?
        .iter()
        .any(|s| s.key == "postgresql" && s.state.is_active()))
}

/// `wb postgres use` / `update` / `remove` change the binaries: only with
/// the server stopped. A version of another major has a cluster of its own
/// (`data\postgresql\<major>`): the data does not follow it.
pub fn guard_change(t: &TrayCtx<'_>, to: Option<&str>) -> Result<(), Error> {
    if running(t)? {
        return Err(pg_err(
            "is running: stop it first (wb service stop postgresql)",
        ));
    }
    if let Some(q) = to {
        let found = tools::discover(t.layout, Tool::Postgres)?;
        let target = found.resolve(q)?;
        let active = tools::active(t.layout, &found)?;
        if let Some(a) = active.install()
            && a.version.major != target.version.major
            && postgres::data_major(&t.layout.postgres_data_dir(a.version.major)).is_some()
        {
            eprintln!(
                "note: PostgreSQL {} uses its own cluster ({}); the data of {} stays in {} (moving it is a dump and a restore)",
                target.version.major,
                t.layout.postgres_data_dir(target.version.major).display(),
                a.version.major,
                t.layout.postgres_data_dir(a.version.major).display()
            );
        }
    }
    Ok(())
}

pub fn status(t: &TrayCtx<'_>) -> Result<ExitCode, Error> {
    let l = t.layout;
    let found = tools::discover(l, Tool::Postgres)?;
    let active = tools::active(l, &found)?;
    let major = match active.install() {
        Some(i) => {
            println!("Version:  {} ({})", i.version, i.dir.display());
            println!(
                "PostGIS:  {}",
                workbench_core::tools::postgis::installed(&i.dir)
                    .unwrap_or_else(|| "not installed (wb postgres postgis install)".into())
            );
            Some(i.version.major)
        }
        None => {
            println!("Version:  none in bin\\postgresql\\current (wb postgres install)");
            None
        }
    };
    if let Some(m) = major {
        let d = l.postgres_data_dir(m);
        println!(
            "Cluster:  {}{}",
            d.display(),
            match postgres::data_major(&d) {
                Some(_) => String::new(),
                None => "  (none yet: wb postgres init)".into(),
            }
        );
    }
    let port = our_port(l);
    println!("Port:     127.0.0.1:{port} and [::1]:{port} (data\\settings.json)");
    println!(
        "Password: {}",
        if secret::is_remembered_for(l, Secret::Postgres) {
            "remembered on this PC (DPAPI)"
        } else {
            "asked at each use"
        }
    );
    let svc = service::tray_services(t, &Request::List)?;
    service::print_status_of(&svc, "postgresql");
    for w in workbench_core::services::windows_postgres() {
        println!(
            "Windows service {} ({}): {}, {}{}",
            w.name,
            w.display,
            if w.running { "running" } else { "stopped" },
            if w.automatic { "automatic" } else { "manual" },
            if w.listens.is_empty() {
                String::new()
            } else {
                format!(", listening on {}", w.listens.join(", "))
            }
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub fn shell(layout: &Layout, port: Option<u16>, db: Option<&str>) -> Result<ExitCode, Error> {
    let exe = layout.postgres_client_bin().join("psql.exe");
    let c = client(
        layout,
        port.unwrap_or_else(|| our_port(layout)),
        SUPERUSER,
        None,
    );
    let mut cmd = Command::new(&exe);
    cmd.args(c.conn_args().into_iter().filter(|a| a != "-w"))
        .args(["-d", db.unwrap_or("postgres")]);
    for (k, v) in c.env() {
        if k != "PGPASSFILE" {
            cmd.env(k, v);
        }
    }
    // psql asks itself, without echo, when there is none.
    if let Some(p) = secret::recall_for(layout, Secret::Postgres)? {
        cmd.env("PGPASSWORD", p.as_str());
    }
    let status = cmd.status().map_err(|e| io_err(&exe, e))?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub fn config(layout: &Layout, port: Option<u16>, apply: bool) -> Result<ExitCode, Error> {
    let plan = postgres_data::plan_port(layout, port)?;
    if plan.is_noop() {
        println!("Nothing to do: the port is {}.", plan.from);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "Port of the PostgreSQL of Workbench: {} -> {} (data\\settings.json)",
        plan.from, plan.to
    );
    if !apply {
        simulation("write it");
        return Ok(ExitCode::SUCCESS);
    }
    postgres_data::apply_port(layout, &plan)?;
    println!("Written. It takes effect on the next start (wb service restart postgresql).");
    Ok(ExitCode::SUCCESS)
}

pub fn init(
    v: &VersionCtx<'_>,
    locale: Option<&str>,
    remember: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let plan = postgres_data::plan_init(v.layout, locale)?;
    println!(
        "Create the cluster {} (PostgreSQL {}, UTF-8, locale {}, messages in English)",
        plan.dest.display(),
        plan.version,
        plan.locale
    );
    println!(
        "  superuser postgres with a password (SCRAM-SHA-256, set without the network); pg_hba.conf: the loopback only, always with a password"
    );
    if !plan.ready() {
        for p in &plan.problems {
            println!("  refused: {p}");
        }
        return Ok(ExitCode::FAILURE);
    }
    if !apply {
        simulation("create it");
        return Ok(ExitCode::SUCCESS);
    }
    let pw = new_password("New password of postgres")?;
    let tools = Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress: &NoProgress,
    };
    let dir = postgres_data::apply_init(v.layout, &plan, &pw, &tools, &RealRunner)?;
    println!("Created {}.", dir.display());
    if remember {
        secret::remember_for(v.layout, Secret::Postgres, &pw)?;
        println!("The password is remembered on this PC (DPAPI).");
    }
    println!("Next: wb service start postgresql");
    Ok(ExitCode::SUCCESS)
}

/// The server an inventory or a dump reads: the Workbench one, or another.
pub struct Server<'a> {
    pub port: Option<u16>,
    pub host: Option<&'a str>,
    pub user: Option<&'a str>,
    pub ask: bool,
}

impl Server<'_> {
    fn port(&self, layout: &Layout) -> u16 {
        self.port.unwrap_or_else(|| our_port(layout))
    }

    fn is_ours(&self, layout: &Layout) -> bool {
        self.host.is_none_or(|h| h == "127.0.0.1") && self.port(layout) == our_port(layout)
    }

    /// The password: for the Workbench server, the remembered one (or
    /// asked); for another, asked only with `--ask` (the PostgreSQL 17 of
    /// this PC accepts the loopback without one).
    fn password(&self, layout: &Layout) -> Result<Option<Password>, Error> {
        if self.is_ours(layout) {
            our_password(layout, self.ask)
        } else if self.ask {
            ask("Password of the other server")
        } else {
            Ok(None)
        }
    }

    fn client<'p>(&self, layout: &Layout, pw: Option<&'p Password>) -> Client<'p> {
        Client {
            host: self.host.unwrap_or("127.0.0.1").to_string(),
            ..client(
                layout,
                self.port(layout),
                self.user.unwrap_or(SUPERUSER),
                pw,
            )
        }
    }
}

fn print_inventory(inv: &pgc::Inventory) {
    println!(
        "PostgreSQL {} on {}:{}",
        inv.server
            .get("server_version")
            .map(String::as_str)
            .unwrap_or("?"),
        inv.host,
        inv.port
    );
    for k in [
        "server_encoding",
        "data_checksums",
        "password_encryption",
        "listen_addresses",
    ] {
        if let Some(v) = inv.server.get(k) {
            println!("  {k}: {v}");
        }
    }
    println!("  roles:");
    for r in &inv.roles {
        println!(
            "    {:<30} {:<40} {}",
            r.name,
            r.attributes.join(", "),
            if r.password.is_empty() {
                "no password".to_string()
            } else {
                format!("password ({})", r.password)
            }
        );
    }
    println!(
        "  {} databases, {} tables, {} rows",
        inv.databases.len(),
        inv.table_count(),
        inv.row_count()
    );
    for d in &inv.databases {
        let rows: u64 = d.tables.iter().map(|t| t.rows).sum();
        println!(
            "    {:<30} {:>4} tables {:>10} rows  {:>8.1} MB  {} {} (owner {})",
            d.name,
            d.tables.len(),
            rows,
            d.bytes as f64 / 1_048_576.0,
            d.encoding,
            d.collate,
            d.owner
        );
        let ext: Vec<String> = d
            .extensions
            .iter()
            .filter(|(n, _)| n.as_str() != "plpgsql")
            .map(|(n, v)| format!("{n} {v}"))
            .collect();
        if !ext.is_empty() {
            println!("      extensions: {}", ext.join(", "));
        }
    }
}

pub fn inventory(
    layout: &Layout,
    server: &Server<'_>,
    label: Option<&str>,
    json: bool,
) -> Result<ExitCode, Error> {
    let pw = server.password(layout)?;
    let c = server.client(layout, pw.as_ref());
    let inv = pgc::inventory(&c, &|db| eprint!("\r  reading {db:<50}"))?;
    eprintln!();
    let dir = pgc::new_dir(
        layout,
        &format!(
            "inventory{}",
            label.map(|l| format!("-{l}")).unwrap_or_default()
        ),
    )?;
    let path = pgc::save_inventory(&inv, &dir)?;
    if json {
        print_json(&inv);
        return Ok(ExitCode::SUCCESS);
    }
    print_inventory(&inv);
    println!("Saved: {}", path.display());
    Ok(ExitCode::SUCCESS)
}

fn print_comparison(c: &pgc::Comparison) -> bool {
    for n in &c.notes {
        println!("note: {n}");
    }
    if c.differences.is_empty() {
        println!(
            "The same data: {} databases, {} tables, {} rows, every table hash and sequence.",
            c.databases, c.tables, c.rows
        );
        return true;
    }
    for d in &c.differences {
        println!("DIFFERENT: {d}");
    }
    println!("{} difference(s).", c.differences.len());
    false
}

pub fn compare(a: &Path, b: &Path) -> Result<ExitCode, Error> {
    let before = pgc::load_inventory(a)?;
    let after = pgc::load_inventory(b)?;
    Ok(if print_comparison(&pgc::compare(&before, &after)) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub fn backup(layout: &Layout, dbs: &[String], ask: bool, apply: bool) -> Result<ExitCode, Error> {
    println!(
        "pg_dump of {} into {}\\<date>\\ (the roles in globals.sql, one .dump per database, and inventory.json)",
        if dbs.is_empty() {
            "every database".to_string()
        } else {
            dbs.join(", ")
        },
        pgc::backups_dir(layout).display()
    );
    if !apply {
        simulation("back up");
        return Ok(ExitCode::SUCCESS);
    }
    let pw = our_password(layout, ask)?;
    let c = client(layout, our_port(layout), SUPERUSER, pw.as_ref());
    let out = pgc::backup(&c, layout, dbs, &|db| eprintln!("  {db}"))?;
    let total: u64 = out.set.dumps.iter().map(|d| d.bytes).sum();
    println!(
        "Backed up {} database(s), {:.1} MB, in {}",
        out.set.dumps.len(),
        total as f64 / 1_048_576.0,
        out.dir.display()
    );
    Ok(ExitCode::SUCCESS)
}

pub fn migrate_dump(layout: &Layout, from: &Server<'_>, apply: bool) -> Result<ExitCode, Error> {
    if from.is_ours(layout) {
        return Err(pg_err(
            "that is the PostgreSQL of Workbench: name the other server with --from-port",
        ));
    }
    println!(
        "Read {}:{} (only read): its inventory, its roles (pg_dumpall --globals-only) and each database (pg_dump -Fc), with the clients of bin\\postgresql\\current",
        from.host.unwrap_or("127.0.0.1"),
        from.port(layout)
    );
    println!(
        "  into {}\\<date>-migrate\\ (before\\inventory.json, globals.sql, <database>.dump, dumps.json)",
        pgc::backups_dir(layout).display()
    );
    if !apply {
        simulation("dump it");
        return Ok(ExitCode::SUCCESS);
    }
    let pw = from.password(layout)?;
    let c = from.client(layout, pw.as_ref());
    let (dir, set) = pgc::migrate_dump(&c, layout, &|what| eprintln!("  {what}"))?;
    let inv = pgc::load_inventory(&dir.join("before"))?;
    print_inventory(&inv);
    let total: u64 = set.dumps.iter().map(|d| d.bytes).sum();
    println!(
        "Dumped the roles and {} database(s), {:.1} MB, in {}",
        set.dumps.len(),
        total as f64 / 1_048_576.0,
        dir.display()
    );
    let ext: Vec<String> = inv
        .extensions()
        .into_iter()
        .filter(|(_, n, _)| n != "plpgsql")
        .map(|(d, n, v)| format!("{d}: {n} {v}"))
        .collect();
    if !ext.is_empty() {
        println!(
            "Extensions to have in the PostgreSQL of Workbench before the restore: {}",
            ext.join("; ")
        );
    }
    println!(
        "Next: wb postgres migrate restore \"{}\" --apply",
        dir.display()
    );
    Ok(ExitCode::SUCCESS)
}

pub fn migrate_restore(
    layout: &Layout,
    dir: &Path,
    ask: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let set = pgc::load_set(dir)?;
    println!(
        "Restore {} (from {}, {}) into the PostgreSQL of Workbench (127.0.0.1:{}):",
        dir.display(),
        set.source,
        set.taken_at,
        our_port(layout)
    );
    if set.globals.is_some() {
        println!("  the roles (globals.sql; postgres keeps the password of Workbench)");
    }
    for d in &set.dumps {
        println!(
            "  {} ({:.1} MB; {})",
            d.database,
            d.bytes as f64 / 1_048_576.0,
            if d.database == "postgres" {
                "its objects go into the existing one"
            } else {
                "refused if it exists"
            }
        );
    }
    println!("  then the inventory after, compared with the one before.");
    if !apply {
        simulation("restore it");
        return Ok(ExitCode::SUCCESS);
    }
    let pw = our_password(layout, ask)?;
    let c = client(layout, our_port(layout), SUPERUSER, pw.as_ref());
    let out = pgc::migrate_restore(&c, dir, &|what| eprintln!("  {what}"))?;
    println!("Restored: {}", out.restored.join(", "));
    for e in &out.errors {
        println!("ERROR: {e}");
    }
    let same = match &out.comparison {
        Some(cmp) => print_comparison(cmp),
        None => true,
    };
    if let Some(a) = &out.after {
        println!("Inventory after: {}", a.display());
    }
    Ok(if same && out.errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

// ------------------------------------------------------------------ PostGIS

fn active_dir(layout: &Layout) -> Result<(u32, std::path::PathBuf), Error> {
    let i = postgres_data::active_install(layout)?;
    Ok((i.version.major, i.dir))
}

pub fn postgis_available(v: &VersionCtx<'_>) -> Result<ExitCode, Error> {
    let (major, dir) = active_dir(v.layout)?;
    let list = workbench_core::tools::postgis::available(v.fetcher.as_ref(), major)?;
    let have = workbench_core::tools::postgis::installed(&dir);
    println!("PostGIS bundles for PostgreSQL {major} (download.osgeo.org):");
    for b in &list {
        let mark = if have.as_deref() == Some(b.version.to_string().as_str()) {
            "* installed"
        } else {
            "+ available"
        };
        println!("  {mark}  {}  {}", b.version, b.file);
    }
    Ok(ExitCode::SUCCESS)
}

pub fn postgis_install(
    t: &TrayCtx<'_>,
    v: &VersionCtx<'_>,
    version: Option<&str>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let (major, dir) = active_dir(v.layout)?;
    let list = workbench_core::tools::postgis::available(v.fetcher.as_ref(), major)?;
    let b = match version {
        None => list.first(),
        Some(q) => list.iter().find(|b| b.version.matches(q)),
    }
    .cloned()
    .ok_or_else(|| {
        pg_err(format!(
            "no PostGIS {} for PostgreSQL {major}",
            version.unwrap_or("")
        ))
    })?;
    println!(
        "Install PostGIS {} into {} ({}; the .md5 of download.osgeo.org, the SHA-256 recorded in the manifest)",
        b.version,
        dir.display(),
        b.url
    );
    println!(
        "  files it replaces are copied first to data\\backup\\<date>-postgis; the list goes to {}",
        workbench_core::tools::postgis::RECORD
    );
    if let Some(have) = workbench_core::tools::postgis::installed(&dir) {
        println!("  now: PostGIS {have}");
    }
    if !apply {
        simulation("install it");
        return Ok(ExitCode::SUCCESS);
    }
    if running(t)? {
        return Err(pg_err(
            "is running: stop it first (wb service stop postgresql); its DLLs are in use",
        ));
    }
    let tools = Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress: &NoProgress,
    };
    let r = workbench_core::tools::postgis::install(v.layout, &tools, &b, &dir)?;
    println!(
        "Installed PostGIS {} ({} files; sha256 {}).",
        r.version,
        r.files.len(),
        r.sha256
    );
    if let Some(bk) = &r.backup {
        println!(
            "  {} file(s) of PostgreSQL replaced; the old ones are in {}",
            r.replaced.len(),
            bk.display()
        );
    }
    println!("In each database: CREATE EXTENSION postgis; (a migration restores it by itself)");
    Ok(ExitCode::SUCCESS)
}

pub enum PasswordAction {
    Remember,
    Forget,
    Set { remember: bool },
    Reset { remember: bool },
}

pub fn password_cmd(
    layout: &Layout,
    action: PasswordAction,
    apply: bool,
) -> Result<ExitCode, Error> {
    let path = Secret::Postgres.path(layout);
    match action {
        PasswordAction::Forget => {
            if secret::forget_for(layout, Secret::Postgres)? {
                println!("Forgotten: {} is empty now.", path.display());
            } else {
                println!("No password was remembered.");
            }
        }
        PasswordAction::Remember => {
            let pw = our_password(layout, true)?
                .ok_or_else(|| pg_err("an empty password is not remembered"))?;
            let c = client(layout, our_port(layout), SUPERUSER, Some(&pw));
            match pgc::can_connect(&c) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(pg_err(
                        "the server refused this password; nothing remembered",
                    ));
                }
                Err(e) => eprintln!("warning: not checked ({e})"),
            }
            secret::remember_for(layout, Secret::Postgres, &pw)?;
            println!(
                "Remembered on this PC (DPAPI of your Windows user): {}",
                path.display()
            );
        }
        PasswordAction::Set { remember } => {
            println!(
                "Set the password of postgres (ALTER ROLE with its SCRAM verifier, on the standard input of psql)."
            );
            if !apply {
                simulation("change the password");
                return Ok(ExitCode::SUCCESS);
            }
            let current = our_password(layout, true)?;
            let new = new_password("New password of postgres")?;
            let c = client(layout, our_port(layout), SUPERUSER, current.as_ref());
            pgc::set_password(&c, SUPERUSER, &new)?;
            println!("Changed.");
            after_change(layout, &new, remember)?;
        }
        PasswordAction::Reset { remember } => {
            println!(
                "Reset the password of postgres without the current one: postgres --single on the cluster (its standard input, no network), only with the PostgreSQL of Workbench stopped."
            );
            if !apply {
                simulation("reset the password");
                return Ok(ExitCode::SUCCESS);
            }
            let new = new_password("New password of postgres")?;
            let dir = postgres_data::reset_password(layout, &new, &RealRunner)?;
            println!("Changed in {}.", dir.display());
            after_change(layout, &new, remember)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The remembered password after a change: the new one, or none.
fn after_change(layout: &Layout, new: &Password, remember: bool) -> Result<(), Error> {
    if remember {
        secret::remember_for(layout, Secret::Postgres, new)?;
        println!("Remembered on this PC (DPAPI).");
    } else if secret::is_remembered_for(layout, Secret::Postgres) {
        secret::forget_for(layout, Secret::Postgres)?;
        println!("The old remembered password was forgotten.");
    }
    Ok(())
}

pub fn postgres_command(ctx: &Ctx, g: &Global, cmd: &PostgresCommand) -> Result<ExitCode, Error> {
    let t = service::TrayCtx {
        layout: &ctx.layout,
        tray_args: tray_args(g),
    };
    let l = &ctx.layout;
    match cmd {
        PostgresCommand::Common(c) => {
            match c {
                ToolCommand::Use { version } => guard_change(&t, Some(version))?,
                ToolCommand::Update { apply: true, .. }
                | ToolCommand::Remove { apply: true, .. } => guard_change(&t, None)?,
                _ => {}
            }
            tool_command(ctx, Tool::Postgres, c)
        }
        PostgresCommand::Status => status(&t),
        PostgresCommand::Shell { port, db } => shell(l, *port, db.as_deref()),
        PostgresCommand::Config { port, apply } => config(l, *port, *apply),
        PostgresCommand::Init {
            locale,
            remember,
            apply,
        } => {
            let v = VersionCtx::new(l, ctx.catalog_dir.as_deref(), ctx.trash_dir.as_deref())?;
            init(&v, locale.as_deref(), *remember, *apply)
        }
        PostgresCommand::Migrate(PgMigrateCommand::Dump {
            port,
            host,
            user,
            ask,
            apply,
        }) => migrate_dump(
            l,
            &Server {
                port: Some(*port),
                host: host.as_deref(),
                user: user.as_deref(),
                ask: *ask,
            },
            *apply,
        ),
        PostgresCommand::Migrate(PgMigrateCommand::Restore { dir, ask, apply }) => {
            migrate_restore(l, dir, *ask, *apply)
        }
        PostgresCommand::Inventory {
            server,
            label,
            json,
        } => inventory(l, &server.server(), label.as_deref(), *json),
        PostgresCommand::Compare { before, after } => compare(before, after),
        PostgresCommand::Backup { dbs, ask, apply } => backup(l, dbs, *ask, *apply),
        PostgresCommand::Postgis(c) => {
            let v = VersionCtx::new(l, ctx.catalog_dir.as_deref(), ctx.trash_dir.as_deref())?;
            match c {
                PostgisCommand::Available => postgis_available(&v),
                PostgisCommand::Install { version, apply } => {
                    postgis_install(&t, &v, version.as_deref(), *apply)
                }
            }
        }
        PostgresCommand::Password(p) => {
            let (action, apply) = match p {
                PgPasswordCommand::Common(PasswordCommand::Remember) => {
                    (PasswordAction::Remember, true)
                }
                PgPasswordCommand::Common(PasswordCommand::Forget) => {
                    (PasswordAction::Forget, true)
                }
                PgPasswordCommand::Common(PasswordCommand::Set { remember, apply }) => (
                    PasswordAction::Set {
                        remember: *remember,
                    },
                    *apply,
                ),
                PgPasswordCommand::Reset { remember, apply } => (
                    PasswordAction::Reset {
                        remember: *remember,
                    },
                    *apply,
                ),
            };
            password_cmd(l, action, apply)
        }
    }
}

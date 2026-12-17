//! `wb mysql …` (phase 8): the server, the data, the inventory, the backups
//! and the password of `root`.
//!
//! - The MySQL root password is read in the console without echo (or the
//!   one remembered with DPAPI) and goes to `mysql.exe`/`mysqldump.exe`
//!   only in their environment.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use clap::Subcommand;
use workbench_core::db::mysql_client::Client;
use workbench_core::db::{mysql_client, mysql_data};
use workbench_core::install::download::{NoProgress, Tools};
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::Password;
use workbench_core::platform::{secret, winapi};
use workbench_core::services::WorkbenchServices;
use workbench_core::services::ipc::Request;
use workbench_core::tools::mysql::SERIES;
use workbench_core::tools::{Tool, mysql};
use workbench_core::util::textdiff;
use workbench_core::{Error, Layout, services, tools};

use super::service;
use super::service::{TrayCtx, answer, call, io_err, offline_status, print_status};
use super::tools::{ToolCommand, tool_command};
use crate::Global;
use crate::ctx::{Ctx, VersionCtx, print_json, simulation, tray_args};

// ------------------------------------------------------------------ mysql

/// Asks the root password in the console (empty: none), or uses the
/// remembered one unless `ask`.
fn password(layout: &Layout, ask: bool, what: &str) -> Result<Option<Password>, Error> {
    if !ask && let Some(p) = secret::recall(layout)? {
        eprintln!("(using the password remembered on this PC)");
        return Ok(Some(p));
    }
    eprint!("{what} (empty for none): ");
    let p = Password::new(winapi::read_hidden_line()?);
    eprintln!();
    Ok((!p.is_empty()).then_some(p))
}

fn client_bin(layout: &Layout, client: Option<&Path>) -> PathBuf {
    client
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.mysql_client_bin())
}

fn port_of(layout: &Layout, port: Option<u16>) -> u16 {
    port.unwrap_or_else(|| WorkbenchServices::new(layout.clone()).mysql_port())
}

/// True when the tray reports MySQL as running (or starting).
fn mysql_running(t: &TrayCtx<'_>) -> Result<bool, Error> {
    Ok(match call(t, &Request::List, false)? {
        Some(r) => answer(r)?
            .services
            .iter()
            .any(|s| s.key == "mysql" && s.state.is_active()),
        None => false,
    })
}

/// `wb mysql use` / `update` / `remove` change the binaries: only with
/// MySQL stopped, and never to a version older than the data.
pub fn guard_mysql_change(t: &TrayCtx<'_>, to: Option<&str>) -> Result<(), Error> {
    if mysql_running(t)? {
        return Err(Error::Service {
            name: "MySQL".into(),
            message: "is running: stop it first (wb service stop mysql)".into(),
        });
    }
    if let Some(q) = to {
        let found = tools::discover(t.layout, Tool::Mysql)?;
        let target = found.resolve(q)?;
        if let Some(d) = mysql::data_version(&t.layout.mysql_data_dir(SERIES))
            && target.version < d
        {
            return Err(Error::Service {
                name: "MySQL".into(),
                message: format!(
                    "the data was last used by MySQL {d}: {} is older (an upgraded data folder does not go back)",
                    target.version
                ),
            });
        }
    }
    Ok(())
}

pub fn mysql_status(t: &TrayCtx<'_>) -> Result<ExitCode, Error> {
    let l = t.layout;
    let found = tools::discover(l, Tool::Mysql)?;
    let active = tools::active(l, &found)?;
    match active.install() {
        Some(i) => println!("Version:  {} ({})", i.version, i.dir.display()),
        None => println!("Version:  none in bin\\mysql\\current (wb mysql install)"),
    }
    let d = mysql::data_state(l);
    println!(
        "Data:     {}{}",
        d.dir.display(),
        match (&d.exists, &d.version) {
            (false, _) => "  (none yet: wb mysql migrate-laragon or wb mysql init)".to_string(),
            (true, Some(v)) => format!("  (last used by {v})"),
            (true, None) => String::new(),
        }
    );
    let port = port_of(l, None);
    println!("Port:     127.0.0.1:{port} and [::1]:{port}");
    println!(
        "my.ini:   {}{}",
        l.mysql_ini().display(),
        match mysql_data::plan_config(l, Some(port)) {
            Ok(p) if !p.exists => "  (created on the first start)",
            Ok(p) if p.is_noop() => "",
            Ok(_) => "  (differs from the generated one: wb mysql config)",
            Err(_) => "",
        }
    );
    println!(
        "Password: {}",
        if secret::is_remembered(l) {
            "remembered on this PC (DPAPI)"
        } else {
            "asked at each use"
        }
    );
    let svc = match call(t, &Request::List, false)? {
        Some(r) => answer(r)?.services,
        None => offline_status(l),
    };
    print_status(
        &svc.into_iter()
            .filter(|s| s.key == "mysql")
            .collect::<Vec<_>>(),
    );
    let other = services::foreign_mysqld(l);
    if !other.is_empty() {
        println!("Another MySQL is running: {}", other.join("; "));
    }
    Ok(ExitCode::SUCCESS)
}

pub fn shell(layout: &Layout, port: Option<u16>) -> Result<ExitCode, Error> {
    let bin = layout.mysql_client_bin();
    let exe = bin.join("mysql.exe");
    let mut cmd = Command::new(&exe);
    cmd.args([
        "--host=127.0.0.1".to_string(),
        format!("--port={}", port_of(layout, port)),
        "--protocol=TCP".into(),
        "--user=root".into(),
        "--default-character-set=utf8mb4".into(),
    ]);
    match secret::recall(layout)? {
        Some(p) => {
            cmd.env("MYSQL_PWD", p.as_str());
        }
        // mysql.exe asks itself, without echo.
        None => {
            cmd.arg("--password");
        }
    }
    let status = cmd.status().map_err(|e| io_err(&exe, e))?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub fn config(layout: &Layout, port: Option<u16>, apply: bool) -> Result<ExitCode, Error> {
    let plan = mysql_data::plan_config(layout, port)?;
    if plan.is_noop() {
        println!(
            "Nothing to do: {} is the generated one.",
            plan.path.display()
        );
        return Ok(ExitCode::SUCCESS);
    }
    if plan.exists {
        println!("{} (port {}):", plan.path.display(), plan.port);
        print!("{}", textdiff::to_text(&plan.hunks));
    } else {
        println!("{} does not exist; it will be:", plan.path.display());
        print!("{}", plan.text.replace("\r\n", "\n"));
    }
    if !apply {
        simulation("write it");
        return Ok(ExitCode::SUCCESS);
    }
    match mysql_data::apply_config(layout, &plan)? {
        Some(b) => println!("Written; the old one is in {}.", b.display()),
        None => println!("Written."),
    }
    println!("It takes effect on the next start of MySQL (wb service restart mysql).");
    Ok(ExitCode::SUCCESS)
}

pub fn init(v: &VersionCtx<'_>, apply: bool) -> Result<ExitCode, Error> {
    let plan = mysql_data::plan_init(v.layout)?;
    println!(
        "Create an empty data folder: {} (MySQL {}, root without a password)",
        plan.dest.display(),
        plan.version
    );
    if !plan.problems.is_empty() {
        for p in &plan.problems {
            println!("  refused: {p}");
        }
        return Ok(ExitCode::FAILURE);
    }
    if !apply {
        simulation("create it");
        return Ok(ExitCode::SUCCESS);
    }
    let tools = Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress: &NoProgress,
    };
    let dir = mysql_data::apply_init(v.layout, &plan, &tools, &RealRunner)?;
    println!("Created {}.", dir.display());
    println!("Next: wb service start mysql, then wb mysql password set --apply.");
    Ok(ExitCode::SUCCESS)
}

pub fn migrate(v: &VersionCtx<'_>, from: Option<&Path>, apply: bool) -> Result<ExitCode, Error> {
    let source = from
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(mysql_data::LARAGON_DATA));
    let plan = mysql_data::plan_migrate(v.layout, &source)?;
    println!(
        "Copy (not move) {} -> {}",
        plan.source.display(),
        plan.dest.display()
    );
    println!(
        "  {} files, {:.1} MB; {:.1} GB free",
        plan.files,
        plan.bytes as f64 / 1_048_576.0,
        plan.free_bytes as f64 / 1_073_741_824.0
    );
    println!(
        "  data of MySQL {}; it will run on MySQL {}",
        plan.source_version.as_deref().unwrap_or("?"),
        plan.target_version.as_deref().unwrap_or("?")
    );
    println!(
        "  last stop: {}",
        if plan.shutdown.clean {
            "clean"
        } else {
            "NOT clean"
        }
    );
    if !plan.ready() {
        for p in &plan.problems {
            println!("  refused: {p}");
        }
        return Ok(ExitCode::FAILURE);
    }
    if !apply {
        println!(
            "  Every file is checked (SHA-256) at the source and in the copy; the source is only read."
        );
        simulation("copy the data");
        return Ok(ExitCode::SUCCESS);
    }
    let tools = Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress: &NoProgress,
    };
    let last = std::cell::Cell::new(0u64);
    let out = mysql_data::apply_migrate(v.layout, &plan, &tools, &|done, total| {
        let pct = (done * 100).checked_div(total).unwrap_or(100);
        if pct != last.get() {
            last.set(pct);
            eprint!("\r  copying: {pct}%   ");
        }
    })?;
    eprintln!();
    println!(
        "Copied {} files ({:.1} MB) to {}.",
        out.files,
        out.bytes as f64 / 1_048_576.0,
        out.dest.display()
    );
    println!(
        "  The list with the SHA-256 of each file: {}",
        out.record.display()
    );
    println!(
        "Next: wb service start mysql, then wb mysql inventory --label after and wb mysql compare <before> <after>."
    );
    Ok(ExitCode::SUCCESS)
}

pub struct InventoryArgs<'a> {
    pub port: Option<u16>,
    pub client: Option<&'a Path>,
    pub label: Option<&'a str>,
    pub json: bool,
    pub ask: bool,
}

pub fn inventory(layout: &Layout, a: &InventoryArgs<'_>) -> Result<ExitCode, Error> {
    let pw = password(layout, a.ask, "MySQL root password")?;
    let c = Client {
        bin: client_bin(layout, a.client),
        port: port_of(layout, a.port),
        user: "root".into(),
        password: pw.as_ref(),
        runner: &RealRunner,
    };
    let inv = mysql_client::inventory(&c, &|db| eprint!("\r  reading {db:<50}"))?;
    eprintln!();
    let dir = mysql_client::new_dir(
        layout,
        &format!(
            "inventory{}",
            a.label.map(|l| format!("-{l}")).unwrap_or_default()
        ),
    )?;
    let path = mysql_client::save_inventory(&inv, &dir)?;
    if a.json {
        print_json(&inv);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "MySQL {} on 127.0.0.1:{}",
        inv.server
            .get("version_with_update")
            .or(inv.server.get("version"))
            .map(String::as_str)
            .unwrap_or("?"),
        inv.port
    );
    for k in [
        "datadir",
        "lower_case_table_names",
        "character_set_server",
        "collation_server",
        "sql_mode",
        "authentication_policy",
    ] {
        println!(
            "  {k}: {}",
            inv.server.get(k).map(String::as_str).unwrap_or("")
        );
    }
    println!("  users:");
    for u in &inv.users {
        println!("    {}@{} ({})", u.user, u.host, u.plugin);
    }
    println!(
        "  {} databases, {} tables, {} rows",
        inv.schemas.len(),
        inv.table_count(),
        inv.row_count()
    );
    for s in &inv.schemas {
        let rows: u64 = s.tables.iter().map(|t| t.rows).sum();
        println!(
            "    {:<40} {:>4} tables {:>10} rows{}",
            s.name,
            s.tables.len(),
            rows,
            if s.views.is_empty() && s.routines + s.triggers + s.events == 0 {
                String::new()
            } else {
                format!(
                    "  ({} views, {} routines, {} triggers, {} events)",
                    s.views.len(),
                    s.routines,
                    s.triggers,
                    s.events
                )
            }
        );
    }
    if !inv.spatial_indexes.is_empty() {
        println!(
            "  SPATIAL indexes (recreate them after the upgrade, see the 8.4.4 notes): {}",
            inv.spatial_indexes.join(", ")
        );
    }
    println!("Saved: {}", path.display());
    Ok(ExitCode::SUCCESS)
}

pub fn compare(a: &Path, b: &Path) -> Result<ExitCode, Error> {
    let before = mysql_client::load_inventory(a)?;
    let after = mysql_client::load_inventory(b)?;
    let c = mysql_client::compare(&before, &after);
    for n in &c.notes {
        println!("note: {n}");
    }
    if c.differences.is_empty() {
        println!(
            "The same data: {} databases, {} tables, {} rows, every checksum.",
            c.schemas, c.tables, c.rows
        );
        return Ok(ExitCode::SUCCESS);
    }
    for d in &c.differences {
        println!("DIFFERENT: {d}");
    }
    println!("{} difference(s).", c.differences.len());
    Ok(ExitCode::FAILURE)
}

pub fn backup(layout: &Layout, dbs: &[String], apply: bool, ask: bool) -> Result<ExitCode, Error> {
    println!(
        "mysqldump of {} into {}\\<date>\\ (one .sql per database, with routines, triggers and events, and inventory.json)",
        if dbs.is_empty() {
            "every database (not mysql, sys, performance_schema)".to_string()
        } else {
            dbs.join(", ")
        },
        layout.backup_dir().join("mysql").display()
    );
    if !apply {
        simulation("back up");
        return Ok(ExitCode::SUCCESS);
    }
    let pw = password(layout, ask, "MySQL root password")?;
    let c = Client {
        bin: layout.mysql_client_bin(),
        port: port_of(layout, None),
        user: "root".into(),
        password: pw.as_ref(),
        runner: &RealRunner,
    };
    let out = mysql_client::backup(&c, layout, dbs, &|db| eprintln!("  {db}"))?;
    let total: u64 = out.dumps.iter().map(|d| d.bytes).sum();
    println!(
        "Backed up {} database(s), {:.1} MB, in {}",
        out.dumps.len(),
        total as f64 / 1_048_576.0,
        out.dir.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// Stops the MySQL of Laragon cleanly (slow shutdown) before the copy, and
/// checks the signs of a clean stop in its data folder.
pub fn shutdown_external(
    layout: &Layout,
    datadir: &Path,
    port: u16,
    client: Option<&Path>,
    apply: bool,
) -> Result<ExitCode, Error> {
    println!(
        "Stop the MySQL on 127.0.0.1:{port} cleanly: SET GLOBAL innodb_fast_shutdown = 0, then SHUTDOWN; then check {}",
        datadir.display()
    );
    if !apply {
        simulation("stop that server");
        return Ok(ExitCode::SUCCESS);
    }
    let pw = password(layout, true, "MySQL root password of that server")?;
    let c = Client {
        bin: client_bin(layout, client),
        port,
        user: "root".into(),
        password: pw.as_ref(),
        runner: &RealRunner,
    };
    // The server says where its data and its error log are: the stop is
    // refused when it is not the server of `datadir`, and the log read is
    // the one it writes (not an older one left in the folder).
    let row = c
        .query("SELECT @@datadir, @@log_error")?
        .into_iter()
        .next()
        .unwrap_or_default();
    let (served, log_error) = match row.as_slice() {
        [d, l, ..] => (PathBuf::from(d), l.clone()),
        _ => {
            return Err(Error::Service {
                name: "MySQL".into(),
                message: "no answer to SELECT @@datadir, @@log_error".into(),
            });
        }
    };
    if !same_dir(&served, datadir) {
        println!(
            "Refused: the MySQL on {port} serves {}, not {}.",
            served.display(),
            datadir.display()
        );
        return Ok(ExitCode::FAILURE);
    }
    let log = server_log(datadir, &log_error);
    match &log {
        Some(l) => println!("Error log: {}", l.display()),
        None => {
            println!("Error log: {log_error} (not a file: only the .pid and the port are checked)")
        }
    }
    c.query("SET GLOBAL innodb_fast_shutdown = 0")?;
    let _ = c.query("SHUTDOWN");
    let start = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
        if start.elapsed() > Duration::from_secs(120) {
            return Err(Error::Service {
                name: "MySQL".into(),
                message: format!("still answering on {port} after 120 s"),
            });
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    // The process writes the last lines and removes the .pid at the end.
    let read = || {
        let mut c = mysql::shutdown_check(datadir, log.as_deref());
        if log.is_none() {
            // Without a log file only the .pid tells.
            c.log = None;
            c.log_says_running = false;
            c.clean = c.pid_files.is_empty();
        }
        c
    };
    let mut check = read();
    while !check.clean && start.elapsed() < Duration::from_secs(150) {
        std::thread::sleep(Duration::from_millis(500));
        check = read();
    }
    if check.clean {
        println!(
            "Stopped cleanly: no .pid{}.",
            if log.is_some() {
                ", and the log ends with \"Shutdown complete\""
            } else {
                ""
            }
        );
        Ok(ExitCode::SUCCESS)
    } else {
        println!(
            "The stop is not confirmed: pid files {:?}, log says running: {}",
            check.pid_files, check.log_says_running
        );
        Ok(ExitCode::FAILURE)
    }
}

/// The same folder, whatever the case, the slashes or a trailing separator.
fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let p = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_start_matches(r"\\?\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// The file of `@@log_error`: relative to the data folder (`.\mysqld.log`)
/// or absolute; `None` for `stderr` (the server runs with `--console`).
fn server_log(datadir: &Path, log_error: &str) -> Option<PathBuf> {
    let l = log_error.trim();
    if l.is_empty() || l.eq_ignore_ascii_case("stderr") {
        return None;
    }
    let p = Path::new(l);
    Some(if p.is_absolute() {
        p.to_path_buf()
    } else {
        datadir.join(l.trim_start_matches(".\\").trim_start_matches("./"))
    })
}

pub enum PasswordAction {
    Remember,
    Forget,
    Set { remember: bool },
}

pub fn password_cmd(
    layout: &Layout,
    action: PasswordAction,
    apply: bool,
) -> Result<ExitCode, Error> {
    match action {
        PasswordAction::Forget => {
            if secret::forget(layout)? {
                println!(
                    "Forgotten: {} is empty now.",
                    secret::mysql_root_path(layout).display()
                );
            } else {
                println!("No password was remembered.");
            }
        }
        PasswordAction::Remember => {
            let pw =
                password(layout, true, "MySQL root password")?.ok_or_else(|| Error::Service {
                    name: "MySQL".into(),
                    message: "an empty password is not remembered".into(),
                })?;
            let c = Client {
                bin: layout.mysql_client_bin(),
                port: port_of(layout, None),
                user: "root".into(),
                password: Some(&pw),
                runner: &RealRunner,
            };
            match mysql_client::can_connect(&c) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(Error::Service {
                        name: "MySQL".into(),
                        message: "the server refused this password; nothing remembered".into(),
                    });
                }
                Err(e) => eprintln!("warning: not checked ({e})"),
            }
            secret::remember(layout, &pw)?;
            println!(
                "Remembered on this PC (DPAPI of your Windows user): {}",
                secret::mysql_root_path(layout).display()
            );
        }
        PasswordAction::Set { remember } => {
            println!(
                "Set the password of root@localhost (ALTER USER, on the standard input of mysql.exe)."
            );
            if !apply {
                simulation("change the password");
                return Ok(ExitCode::SUCCESS);
            }
            let current = password(layout, true, "Current root password")?;
            eprint!("New root password: ");
            let new = Password::new(winapi::read_hidden_line()?);
            eprintln!();
            eprint!("New root password again: ");
            let again = Password::new(winapi::read_hidden_line()?);
            eprintln!();
            if new != again || new.is_empty() {
                return Err(Error::Service {
                    name: "MySQL".into(),
                    message: "the two passwords are different (or empty); nothing changed".into(),
                });
            }
            let c = Client {
                bin: layout.mysql_client_bin(),
                port: port_of(layout, None),
                user: "root".into(),
                password: current.as_ref(),
                runner: &RealRunner,
            };
            mysql_client::set_root_password(&c, &new)?;
            println!("Changed.");
            if remember {
                secret::remember(layout, &new)?;
                println!("Remembered on this PC (DPAPI).");
            } else if secret::is_remembered(layout) {
                secret::forget(layout)?;
                println!("The old remembered password was forgotten.");
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn mysql_command(ctx: &Ctx, g: &Global, cmd: &MysqlCommand) -> Result<ExitCode, Error> {
    let t = service::TrayCtx {
        layout: &ctx.layout,
        tray_args: tray_args(g),
    };
    let l = &ctx.layout;
    match cmd {
        MysqlCommand::Common(c) => {
            match c {
                ToolCommand::Use { version } => guard_mysql_change(&t, Some(version))?,
                ToolCommand::Update { apply: true, .. }
                | ToolCommand::Remove { apply: true, .. } => guard_mysql_change(&t, None)?,
                _ => {}
            }
            tool_command(ctx, Tool::Mysql, c)
        }
        MysqlCommand::Status => mysql_status(&t),
        MysqlCommand::Shell { port } => shell(l, *port),
        MysqlCommand::Config { port, apply } => config(l, *port, *apply),
        MysqlCommand::Init { apply } => {
            let v = VersionCtx::new(l, ctx.catalog_dir.as_deref(), ctx.trash_dir.as_deref())?;
            init(&v, *apply)
        }
        MysqlCommand::MigrateLaragon { from, apply } => {
            let v = VersionCtx::new(l, ctx.catalog_dir.as_deref(), ctx.trash_dir.as_deref())?;
            migrate(&v, from.as_deref(), *apply)
        }
        MysqlCommand::ShutdownOther {
            datadir,
            port,
            client,
            apply,
        } => shutdown_external(l, datadir, *port, client.as_deref(), *apply),
        MysqlCommand::Inventory {
            port,
            client,
            label,
            ask,
            json,
        } => inventory(
            l,
            &InventoryArgs {
                port: *port,
                client: client.as_deref(),
                label: label.as_deref(),
                json: *json,
                ask: *ask,
            },
        ),
        MysqlCommand::Compare { before, after } => compare(before, after),
        MysqlCommand::Backup { dbs, ask, apply } => backup(l, dbs, *apply, *ask),
        MysqlCommand::Password(p) => {
            let (action, apply) = match p {
                PasswordCommand::Remember => (PasswordAction::Remember, true),
                PasswordCommand::Forget => (PasswordAction::Forget, true),
                PasswordCommand::Set { remember, apply } => (
                    PasswordAction::Set {
                        remember: *remember,
                    },
                    *apply,
                ),
            };
            password_cmd(l, action, apply)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_log_the_server_names() {
        let d = Path::new(r"C:\x\data\mysql-8.4");
        assert_eq!(server_log(d, "stderr"), None);
        assert_eq!(server_log(d, ""), None);
        assert_eq!(server_log(d, r".\mysqld.log"), Some(d.join("mysqld.log")));
        assert_eq!(server_log(d, "./WB.err"), Some(d.join("WB.err")));
        assert_eq!(
            server_log(d, r"C:\logs\m.log"),
            Some(PathBuf::from(r"C:\logs\m.log"))
        );
    }

    #[test]
    fn compares_folders_as_windows_does() {
        assert!(same_dir(
            Path::new(r"C:\Y\Data\mysql-8.4\"),
            Path::new("c:/y/data/MYSQL-8.4")
        ));
        assert!(!same_dir(Path::new(r"C:\y\a"), Path::new(r"C:\y\b")));
    }
}

#[derive(Subcommand)]
pub enum MysqlCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// Version, data folder, port, my.ini and the state of the service.
    Status,
    /// The mysql client, connected as root to the MySQL of Workbench.
    Shell {
        #[arg(long)]
        port: Option<u16>,
    },
    /// Write etc\mysql\my.ini again (diff first, dated backup).
    Config {
        /// The port (default: the one in data\settings.json).
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        apply: bool,
    },
    /// Create an empty data folder (--initialize-insecure).
    Init {
        #[arg(long)]
        apply: bool,
    },
    /// Copy (not move) the data of Laragon to data\mysql\8.4, checked file by file.
    MigrateLaragon {
        /// The data folder to copy (default: C:\laragon\data\mysql-8.4).
        #[arg(long)]
        from: Option<PathBuf>,
        #[arg(long)]
        apply: bool,
    },
    /// Stop another MySQL (Laragon's) cleanly before the copy (slow shutdown).
    ShutdownOther {
        /// Its data folder, checked afterwards.
        #[arg(long, default_value = r"C:\laragon\data\mysql-8.4")]
        datadir: PathBuf,
        #[arg(long, default_value_t = 3306)]
        port: u16,
        /// The bin folder of the client to use (default: bin\mysql\current\bin).
        #[arg(long)]
        client: Option<PathBuf>,
        #[arg(long)]
        apply: bool,
    },
    /// Databases, tables, exact rows and checksums, saved as inventory.json.
    Inventory {
        #[arg(long)]
        port: Option<u16>,
        /// The bin folder of the client to use (default: bin\mysql\current\bin).
        #[arg(long)]
        client: Option<PathBuf>,
        /// Added to the name of the folder (laragon-before, after).
        #[arg(long)]
        label: Option<String>,
        /// Ask the password even when one is remembered.
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        json: bool,
    },
    /// Compare two inventories (each an inventory.json or its folder).
    Compare { before: PathBuf, after: PathBuf },
    /// mysqldump into data\backup\mysql\<date>.
    Backup {
        /// Only these databases (default: every one).
        #[arg(long = "db")]
        dbs: Vec<String>,
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        apply: bool,
    },
    /// The root password: remember it on this PC (DPAPI), forget it, or set it.
    #[command(subcommand)]
    Password(PasswordCommand),
}

#[derive(Subcommand)]
pub enum PasswordCommand {
    /// Ask it and keep it protected by the DPAPI of your Windows user.
    Remember,
    /// Forget the remembered password.
    Forget,
    /// Change the password of root@localhost.
    Set {
        /// Remember the new one on this PC.
        #[arg(long)]
        remember: bool,
        #[arg(long)]
        apply: bool,
    },
}

//! What Workbench asks a running MySQL, through its own `mysql.exe` and
//! `mysqldump.exe` (no MySQL crate):
//!
//! - [`inventory`]: the facts of the server, the users (user, host and
//!   plugin, never the hash), and per database the tables with their
//!   engine, exact row count and `CHECKSUM TABLE`, the views, routines,
//!   triggers and events, and the `SPATIAL` indexes (the note of 8.4.4).
//!   Taken before the copy (on the MySQL of Laragon) and after (on the
//!   Workbench one), and compared by [`compare`].
//! - [`backup`]: `mysqldump` of each database into `data\backup\mysql\<ts>\`.
//! - [`set_root_password`]: `ALTER USER` on the standard input.
//!
//! The password goes to the child only in its environment (`MYSQL_PWD`) or
//! on its standard input: never on the command line, in a file or in a log.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::platform::secret::Password;
use crate::platform::winapi;

/// Databases of MySQL itself, left out of the inventory and the backups.
pub const SYSTEM_SCHEMAS: [&str; 4] = ["mysql", "sys", "performance_schema", "information_schema"];

/// A connection to `127.0.0.1:<port>` as `root`.
pub struct Client<'a> {
    /// The `bin` folder with `mysql.exe` and `mysqldump.exe`.
    pub bin: PathBuf,
    pub port: u16,
    pub user: String,
    pub password: Option<&'a Password>,
    pub runner: &'a dyn Runner,
}

fn not_system() -> String {
    SYSTEM_SCHEMAS
        .iter()
        .map(|s| format!("'{s}'"))
        .collect::<Vec<_>>()
        .join(",")
}

/// `` `name` `` with backticks doubled.
pub fn ident(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// `'text'` with quotes and backslashes escaped.
fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "''"))
}

/// Undoes the escapes of `mysql --batch` (`\t`, `\n`, `\\`, `\0`).
fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut it = field.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('0') => out.push('\0'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

impl Client<'_> {
    /// The environment of a child: the password only there (`MYSQL_PWD`).
    pub fn env(&self) -> Vec<(String, String)> {
        match self.password {
            Some(p) => vec![("MYSQL_PWD".into(), p.as_str().to_string())],
            None => Vec::new(),
        }
    }

    /// Host, port, protocol, user and character set.
    pub fn base_args(&self) -> Vec<String> {
        let mut a = vec![
            "--host=127.0.0.1".to_string(),
            format!("--port={}", self.port),
            "--protocol=TCP".into(),
            format!("--user={}", self.user),
            "--default-character-set=utf8mb4".into(),
        ];
        if self.password.is_none() {
            a.push("--skip-password".into());
        }
        a
    }

    fn fail(&self, what: &str, stderr: &str) -> Error {
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.contains("[Warning]"))
            .unwrap_or("no message");
        Error::Service {
            name: "MySQL".into(),
            message: format!("{what}: {first}"),
        }
    }

    /// Runs `sql` and returns the rows (tab-separated fields).
    pub fn query(&self, sql: &str) -> Result<Vec<Vec<String>>> {
        let mut args = self.base_args();
        args.extend([
            "--batch".to_string(),
            "--skip-column-names".into(),
            format!("--execute={sql}"),
        ]);
        let out = self
            .runner
            .run(&self.bin.join("mysql.exe"), &args, &self.env())?;
        if out.code != 0 {
            return Err(self.fail("mysql", &out.stderr));
        }
        Ok(out
            .stdout
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| l.split('\t').map(unescape).collect())
            .collect())
    }

    /// Runs the statements of `sql`, given on the standard input.
    pub fn execute_input(&self, sql: &str) -> Result<()> {
        let mut args = self.base_args();
        args.push("--batch".into());
        let out = self
            .runner
            .run_input(&self.bin.join("mysql.exe"), &args, &self.env(), sql)?;
        if out.code != 0 {
            return Err(self.fail("mysql", &out.stderr));
        }
        Ok(())
    }

    /// The user databases, sorted.
    pub fn schemas(&self) -> Result<Vec<String>> {
        Ok(self
            .query(&format!(
                "SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT IN ({}) ORDER BY 1",
                not_system()
            ))?
            .into_iter()
            .filter_map(|r| r.into_iter().next())
            .collect())
    }
}

// ------------------------------------------------------------------ inventory

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserRow {
    pub user: String,
    pub host: String,
    pub plugin: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInv {
    pub name: String,
    pub engine: String,
    pub rows: u64,
    pub checksum: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaInv {
    pub name: String,
    pub tables: Vec<TableInv>,
    pub views: Vec<String>,
    pub routines: u64,
    pub triggers: u64,
    pub events: u64,
}

/// What a server holds (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub taken_at: String,
    pub port: u16,
    pub server: BTreeMap<String, String>,
    pub users: Vec<UserRow>,
    pub schemas: Vec<SchemaInv>,
    pub spatial_indexes: Vec<String>,
}

impl Inventory {
    pub fn table_count(&self) -> usize {
        self.schemas.iter().map(|s| s.tables.len()).sum()
    }

    pub fn row_count(&self) -> u64 {
        self.schemas
            .iter()
            .flat_map(|s| s.tables.iter())
            .map(|t| t.rows)
            .sum()
    }
}

const SERVER_VARS: [&str; 11] = [
    "version",
    "version_comment",
    "datadir",
    "lower_case_table_names",
    "character_set_server",
    "collation_server",
    "sql_mode",
    "authentication_policy",
    "port",
    "bind_address",
    "innodb_fast_shutdown",
];

fn counts(c: &Client<'_>, table: &str, column: &str) -> Result<BTreeMap<String, u64>> {
    Ok(c.query(&format!(
        "SELECT {column}, COUNT(*) FROM information_schema.{table} WHERE {column} NOT IN ({}) GROUP BY 1",
        not_system()
    ))?
    .into_iter()
    .filter_map(|r| Some((r.first()?.clone(), r.get(1)?.parse().ok()?)))
    .collect())
}

/// Takes the inventory of the server `c` connects to. `progress` gets the
/// name of each database as it is read.
pub fn inventory(c: &Client<'_>, progress: &dyn Fn(&str)) -> Result<Inventory> {
    let vars = SERVER_VARS
        .iter()
        .map(|v| format!("@@{v}"))
        .collect::<Vec<_>>()
        .join(", ");
    let row = c
        .query(&format!("SELECT {vars}"))?
        .into_iter()
        .next()
        .unwrap_or_default();
    let mut server: BTreeMap<String, String> = SERVER_VARS
        .iter()
        .zip(row)
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    // Only from 8.4.13 on.
    if let Ok(r) = c.query("SELECT @@version_with_update")
        && let Some(v) = r.into_iter().next().and_then(|r| r.into_iter().next())
    {
        server.insert("version_with_update".into(), v);
    }
    let users = c
        .query("SELECT user, host, plugin FROM mysql.user ORDER BY user, host")?
        .into_iter()
        .filter_map(|r| {
            Some(UserRow {
                user: r.first()?.clone(),
                host: r.get(1)?.clone(),
                plugin: r.get(2)?.clone(),
            })
        })
        .collect();
    let names = c.schemas()?;
    let tables = c.query(&format!(
        "SELECT table_schema, table_name, table_type, IFNULL(engine, '') FROM information_schema.tables WHERE table_schema NOT IN ({}) ORDER BY 1, 2",
        not_system()
    ))?;
    let routines = counts(c, "routines", "routine_schema")?;
    let triggers = counts(c, "triggers", "trigger_schema")?;
    let events = counts(c, "events", "event_schema")?;
    let mut schemas = Vec::new();
    for name in names {
        progress(&name);
        let mut base = Vec::new();
        let mut views = Vec::new();
        for r in tables.iter().filter(|r| r.first() == Some(&name)) {
            let (Some(t), Some(kind)) = (r.get(1), r.get(2)) else {
                continue;
            };
            if kind == "VIEW" {
                views.push(t.clone());
            } else {
                base.push(TableInv {
                    name: t.clone(),
                    engine: r.get(3).cloned().unwrap_or_default(),
                    rows: 0,
                    checksum: None,
                });
            }
        }
        if !base.is_empty() {
            let full = |t: &TableInv| format!("{}.{}", ident(&name), ident(&t.name));
            let sql = base
                .iter()
                .enumerate()
                .map(|(i, t)| format!("SELECT {i}, COUNT(*) FROM {}", full(t)))
                .collect::<Vec<_>>()
                .join(" UNION ALL ");
            for r in c.query(&sql)? {
                if let (Some(i), Some(n)) = (
                    r.first().and_then(|i| i.parse::<usize>().ok()),
                    r.get(1).and_then(|n| n.parse::<u64>().ok()),
                ) && let Some(t) = base.get_mut(i)
                {
                    t.rows = n;
                }
            }
            let sql = format!(
                "CHECKSUM TABLE {}",
                base.iter().map(full).collect::<Vec<_>>().join(", ")
            );
            let sums = c.query(&sql)?;
            if sums.len() == base.len() {
                for (t, r) in base.iter_mut().zip(sums) {
                    t.checksum = r.get(1).cloned().filter(|s| s != "NULL");
                }
            }
        }
        schemas.push(SchemaInv {
            routines: routines.get(&name).copied().unwrap_or(0),
            triggers: triggers.get(&name).copied().unwrap_or(0),
            events: events.get(&name).copied().unwrap_or(0),
            name,
            tables: base,
            views,
        });
    }
    let spatial_indexes = c
        .query(&format!(
            "SELECT CONCAT(table_schema, '.', table_name, '.', index_name) FROM information_schema.statistics WHERE index_type = 'SPATIAL' AND table_schema NOT IN ({}) GROUP BY 1 ORDER BY 1",
            not_system()
        ))?
        .into_iter()
        .filter_map(|r| r.into_iter().next())
        .collect();
    Ok(Inventory {
        taken_at: winapi::local_iso(),
        port: c.port,
        server,
        users,
        schemas,
        spatial_indexes,
    })
}

/// Writes an inventory as `inventory.json` in `dir`.
pub fn save_inventory(inv: &Inventory, dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let path = dir.join("inventory.json");
    let text = serde_json::to_string_pretty(inv).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    crate::install::download::write_replace(&path, text.as_bytes())?;
    Ok(path)
}

/// Reads an inventory: `inventory.json` itself or the folder holding it
/// (the one `inventory` and `backup` print).
pub fn load_inventory(path: &Path) -> Result<Inventory> {
    let file;
    let path = if path.is_dir() {
        file = path.join("inventory.json");
        file.as_path()
    } else {
        path
    };
    let text = fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Error::Json {
        path: path.to_path_buf(),
        source: e,
    })
}

/// `data\backup\mysql\<ts>-<label>` (a new folder).
pub fn new_dir(layout: &Layout, label: &str) -> Result<PathBuf> {
    let base = layout.backup_dir().join("mysql");
    let ts = winapi::local_timestamp();
    let mut dir = base.join(if label.is_empty() {
        ts.clone()
    } else {
        format!("{ts}-{label}")
    });
    let mut n = 2;
    while dir.exists() {
        dir = base.join(format!("{ts}-{label}-{n}"));
        n += 1;
    }
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok(dir)
}

// ------------------------------------------------------------------ compare

/// What changed from `before` to `after`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// Databases, tables, rows or checksums that differ: none means the
    /// data is the same.
    pub differences: Vec<String>,
    /// Facts of the server that changed (the version): expected.
    pub notes: Vec<String>,
    pub schemas: usize,
    pub tables: usize,
    pub rows: u64,
}

pub fn compare(before: &Inventory, after: &Inventory) -> Comparison {
    let mut d = Vec::new();
    let mut notes = Vec::new();
    for (k, v) in &before.server {
        let now = after.server.get(k);
        if now != Some(v) {
            notes.push(format!(
                "{k}: {v} -> {}",
                now.map(String::as_str).unwrap_or("(none)")
            ));
        }
    }
    let users = |i: &Inventory| -> Vec<String> {
        i.users
            .iter()
            .map(|u| format!("{}@{} ({})", u.user, u.host, u.plugin))
            .collect()
    };
    let (ub, ua) = (users(before), users(after));
    for u in ub.iter().filter(|u| !ua.contains(u)) {
        d.push(format!("user {u} is missing"));
    }
    for u in ua.iter().filter(|u| !ub.contains(u)) {
        notes.push(format!("user {u} is new"));
    }
    for s in &before.schemas {
        let Some(a) = after.schemas.iter().find(|x| x.name == s.name) else {
            d.push(format!("database {} is missing", s.name));
            continue;
        };
        for t in &s.tables {
            let Some(at) = a.tables.iter().find(|x| x.name == t.name) else {
                d.push(format!("table {}.{} is missing", s.name, t.name));
                continue;
            };
            if at.rows != t.rows {
                d.push(format!(
                    "{}.{}: {} rows before, {} after",
                    s.name, t.name, t.rows, at.rows
                ));
            }
            if at.checksum != t.checksum {
                d.push(format!(
                    "{}.{}: checksum {} before, {} after",
                    s.name,
                    t.name,
                    t.checksum.as_deref().unwrap_or("none"),
                    at.checksum.as_deref().unwrap_or("none")
                ));
            }
            if at.engine != t.engine {
                d.push(format!(
                    "{}.{}: engine {} before, {} after",
                    s.name, t.name, t.engine, at.engine
                ));
            }
        }
        for t in a
            .tables
            .iter()
            .filter(|x| !s.tables.iter().any(|t| t.name == x.name))
        {
            d.push(format!("table {}.{} is new", s.name, t.name));
        }
        for (what, b, n) in [
            ("routines", s.routines, a.routines),
            ("triggers", s.triggers, a.triggers),
            ("events", s.events, a.events),
            ("views", s.views.len() as u64, a.views.len() as u64),
        ] {
            if b != n {
                d.push(format!("{}: {b} {what} before, {n} after", s.name));
            }
        }
    }
    for a in after
        .schemas
        .iter()
        .filter(|a| !before.schemas.iter().any(|s| s.name == a.name))
    {
        d.push(format!("database {} is new", a.name));
    }
    Comparison {
        differences: d,
        notes,
        schemas: before.schemas.len(),
        tables: before.table_count(),
        rows: before.row_count(),
    }
}

// ------------------------------------------------------------------ backup

/// One database dumped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dumped {
    pub database: String,
    pub file: PathBuf,
    pub bytes: u64,
}

/// Result of [`backup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupOutcome {
    pub dir: PathBuf,
    pub dumps: Vec<Dumped>,
    pub inventory: Option<PathBuf>,
}

/// A file name for a database (Windows-safe).
fn dump_name(db: &str) -> String {
    let safe: String = db
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{safe}.sql")
}

/// `mysqldump` of `databases` (every user database when empty) into a new
/// `data\backup\mysql\<ts>\`, one `<database>.sql` each (with `CREATE
/// DATABASE`, routines, triggers and events), plus `inventory.json`.
pub fn backup(
    c: &Client<'_>,
    layout: &Layout,
    databases: &[String],
    progress: &dyn Fn(&str),
) -> Result<BackupOutcome> {
    let all = c.schemas()?;
    let wanted: Vec<String> = if databases.is_empty() {
        all
    } else {
        for d in databases {
            if !all.contains(d) {
                return Err(Error::Service {
                    name: "MySQL".into(),
                    message: format!("there is no database {d}"),
                });
            }
        }
        databases.to_vec()
    };
    let dir = new_dir(layout, "")?;
    let mut dumps = Vec::new();
    for db in &wanted {
        progress(db);
        let file = dir.join(dump_name(db));
        let mut args = c.base_args();
        args.extend([
            "--single-transaction".to_string(),
            "--routines".into(),
            "--triggers".into(),
            "--events".into(),
            "--hex-blob".into(),
            "--set-gtid-purged=OFF".into(),
            format!("--result-file={}", file.display()),
            "--databases".into(),
            db.clone(),
        ]);
        let out = c
            .runner
            .run(&c.bin.join("mysqldump.exe"), &args, &c.env())?;
        if out.code != 0 {
            return Err(c.fail(&format!("mysqldump {db}"), &out.stderr));
        }
        let bytes = fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        dumps.push(Dumped {
            database: db.clone(),
            file,
            bytes,
        });
    }
    let inv = inventory(c, &|_| {})
        .ok()
        .and_then(|i| save_inventory(&i, &dir).ok());
    Ok(BackupOutcome {
        dir,
        dumps,
        inventory: inv,
    })
}

/// The backups in `data\backup\mysql`, newest first.
pub fn list_backups(layout: &Layout) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(layout.backup_dir().join("mysql"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

// ------------------------------------------------------------------ root

/// Sets the password of `root@localhost` (through the standard input).
pub fn set_root_password(c: &Client<'_>, new: &Password) -> Result<()> {
    let sql = format!(
        "ALTER USER 'root'@'localhost' IDENTIFIED BY {};\n",
        literal(new.as_str())
    );
    c.execute_input(&sql)
}

/// True when the credentials of `c` are accepted.
pub fn can_connect(c: &Client<'_>) -> Result<bool> {
    match c.query("SELECT 1") {
        Ok(_) => Ok(true),
        Err(Error::Service { message, .. }) if message.contains("Access denied") => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests;

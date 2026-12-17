//! Backups: `globals.sql` and one `pg_dump` per database.

use super::*;

// ------------------------------------------------------------------ dumps

/// A file name for a database (Windows-safe).
pub fn dump_name(db: &str) -> String {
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
    format!("{safe}.dump")
}

/// One database dumped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dumped {
    pub database: String,
    pub file: PathBuf,
    pub bytes: u64,
}

/// The list of a dump folder (`dumps.json`): the roles and each database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DumpSet {
    pub taken_at: String,
    pub source: String,
    /// `globals.sql`, when the roles were dumped.
    pub globals: Option<PathBuf>,
    pub dumps: Vec<Dumped>,
    pub inventory: Option<PathBuf>,
}

/// `pg_dumpall --globals-only` into `dir\globals.sql`.
fn dump_globals(c: &Client<'_>, dir: &Path) -> Result<PathBuf> {
    let file = dir.join("globals.sql");
    let mut args = c.conn_args();
    args.extend([
        "--globals-only".to_string(),
        "--no-tablespaces".into(),
        "-f".into(),
        file.to_string_lossy().into_owned(),
    ]);
    let out = c.runner.run(&c.exe("pg_dumpall.exe"), &args, &c.env())?;
    if out.code != 0 {
        return Err(c.fail("pg_dumpall --globals-only", &out.stderr));
    }
    Ok(file)
}

/// `pg_dump -Fc` of `db` into `dir\<db>.dump` (with `CREATE DATABASE`, its
/// settings and privileges, used by `pg_restore --create`).
fn dump_database(c: &Client<'_>, db: &str, dir: &Path) -> Result<Dumped> {
    let file = dir.join(dump_name(db));
    let mut args = c.conn_args();
    args.extend([
        "-Fc".to_string(),
        "--create".into(),
        "-f".into(),
        file.to_string_lossy().into_owned(),
        "-d".into(),
        db.to_string(),
    ]);
    let out = c.runner.run(&c.exe("pg_dump.exe"), &args, &c.env())?;
    if out.code != 0 {
        return Err(c.fail(&format!("pg_dump {db}"), &out.stderr));
    }
    Ok(Dumped {
        database: db.to_string(),
        bytes: fs::metadata(&file).map(|m| m.len()).unwrap_or(0),
        file,
    })
}

/// Dumps the roles (when `globals`) and `databases` (every one when empty)
/// of the server `c` connects to into `dir`, with `dumps.json`. `progress`
/// gets the name of each database.
pub fn dump(
    c: &Client<'_>,
    dir: &Path,
    databases: &[String],
    globals: bool,
    progress: &dyn Fn(&str),
) -> Result<DumpSet> {
    let all = c.databases()?;
    let wanted: Vec<String> = if databases.is_empty() {
        all
    } else {
        for d in databases {
            if !all.contains(d) {
                return Err(Error::Service {
                    name: "PostgreSQL".into(),
                    message: format!("there is no database {d}"),
                });
            }
        }
        databases.to_vec()
    };
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let globals = if globals {
        progress("(roles)");
        Some(dump_globals(c, dir)?)
    } else {
        None
    };
    let mut dumps = Vec::new();
    for db in &wanted {
        progress(db);
        dumps.push(dump_database(c, db, dir)?);
    }
    let set = DumpSet {
        taken_at: winapi::local_iso(),
        source: format!("{}:{}", c.host, c.port),
        globals,
        dumps,
        inventory: None,
    };
    save_set(&set, dir)?;
    Ok(set)
}

pub(super) fn save_set(set: &DumpSet, dir: &Path) -> Result<()> {
    let path = dir.join("dumps.json");
    let text = serde_json::to_string_pretty(set).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    crate::install::download::write_replace(&path, text.as_bytes())
}

/// Reads the `dumps.json` of a dump folder.
pub fn load_set(dir: &Path) -> Result<DumpSet> {
    let path = dir.join("dumps.json");
    let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    serde_json::from_str(&text).map_err(|e| Error::Json { path, source: e })
}

/// Result of [`backup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupOutcome {
    pub dir: PathBuf,
    pub set: DumpSet,
}

/// A backup of the Workbench server: the roles, `databases` (every one
/// when empty) and the inventory, into a new `data\backup\postgresql\<ts>\`.
pub fn backup(
    c: &Client<'_>,
    layout: &Layout,
    databases: &[String],
    progress: &dyn Fn(&str),
) -> Result<BackupOutcome> {
    let dir = new_dir(layout, "")?;
    let mut set = dump(c, &dir, databases, true, progress)?;
    set.inventory = inventory(c, &|_| {})
        .ok()
        .and_then(|i| save_inventory(&i, &dir).ok());
    save_set(&set, &dir)?;
    Ok(BackupOutcome { dir, set })
}

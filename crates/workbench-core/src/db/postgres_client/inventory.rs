//! The inventory of a server: roles, databases, extensions and a hash of
//! the content of each table; and the folders of the backups.

use super::*;

// ------------------------------------------------------------------ inventory

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleInv {
    pub name: String,
    /// `superuser`, `login`, `createdb`, `createrole`, `replication`, `bypassrls`.
    pub attributes: Vec<String>,
    /// `scram`, `md5`, `other`, or empty (no password).
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInv {
    /// `schema.table`.
    pub name: String,
    pub rows: u64,
    /// The sum of a hash of each row (`md5(row::text)`): the order of the
    /// rows does not matter, their content does.
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseInv {
    pub name: String,
    pub owner: String,
    pub encoding: String,
    /// `c` (libc), `i` (ICU), `b` (builtin).
    pub provider: String,
    pub collate: String,
    pub ctype: String,
    pub bytes: u64,
    pub extensions: BTreeMap<String, String>,
    pub tables: Vec<TableInv>,
    pub views: Vec<String>,
    pub matviews: Vec<String>,
    /// `schema.sequence` -> last value (empty when never used).
    pub sequences: BTreeMap<String, String>,
    pub functions: u64,
    pub triggers: u64,
}

/// What a server holds (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub taken_at: String,
    pub host: String,
    pub port: u16,
    pub server: BTreeMap<String, String>,
    pub roles: Vec<RoleInv>,
    pub databases: Vec<DatabaseInv>,
}

impl Inventory {
    pub fn table_count(&self) -> usize {
        self.databases.iter().map(|d| d.tables.len()).sum()
    }

    pub fn row_count(&self) -> u64 {
        self.databases
            .iter()
            .flat_map(|d| d.tables.iter())
            .map(|t| t.rows)
            .sum()
    }

    /// The extensions of every database (`postgis` in `geo`).
    pub fn extensions(&self) -> Vec<(String, String, String)> {
        self.databases
            .iter()
            .flat_map(|d| {
                d.extensions
                    .iter()
                    .map(|(n, v)| (d.name.clone(), n.clone(), v.clone()))
            })
            .collect()
    }
}

const SERVER_SETTINGS: [&str; 8] = [
    "server_version",
    "server_encoding",
    "data_checksums",
    "port",
    "listen_addresses",
    "password_encryption",
    "lc_collate",
    "TimeZone",
];

/// The objects of the user: not in the system schemas, and not members of
/// an extension (the `spatial_ref_sys` of PostGIS comes with it).
const USER_OBJECT: &str = "n.nspname NOT IN ('pg_catalog', 'information_schema') \
     AND n.nspname NOT LIKE 'pg\\_toast%' AND n.nspname NOT LIKE 'pg\\_temp%' \
     AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass \
     AND d.objid = c.oid AND d.deptype = 'e')";

fn num(s: Option<&String>) -> u64 {
    s.and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn database_inv(c: &Client<'_>, row: &[String]) -> Result<DatabaseInv> {
    let name = row.first().cloned().unwrap_or_default();
    let mut d = DatabaseInv {
        owner: row.get(1).cloned().unwrap_or_default(),
        encoding: row.get(2).cloned().unwrap_or_default(),
        provider: row.get(3).cloned().unwrap_or_default(),
        collate: row.get(4).cloned().unwrap_or_default(),
        ctype: row.get(5).cloned().unwrap_or_default(),
        bytes: num(row.get(6)),
        name: name.clone(),
        extensions: BTreeMap::new(),
        tables: Vec::new(),
        views: Vec::new(),
        matviews: Vec::new(),
        sequences: BTreeMap::new(),
        functions: 0,
        triggers: 0,
    };
    for r in c.query_in(
        &name,
        "SELECT extname, extversion FROM pg_extension ORDER BY 1",
    )? {
        if let (Some(n), Some(v)) = (r.first(), r.get(1)) {
            d.extensions.insert(n.clone(), v.clone());
        }
    }
    let rels = c.query_in(
        &name,
        &format!(
            "SELECT n.nspname || '.' || c.relname, c.relkind, quote_ident(n.nspname) || '.' || quote_ident(c.relname) \
             FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE c.relkind IN ('r', 'p', 'v', 'm') AND {USER_OBJECT} ORDER BY 1"
        ),
    )?;
    let mut quoted = Vec::new();
    for r in &rels {
        let (Some(n), Some(kind), Some(q)) = (r.first(), r.get(1), r.get(2)) else {
            continue;
        };
        match kind.as_str() {
            "v" => d.views.push(n.clone()),
            "m" => d.matviews.push(n.clone()),
            _ => {
                d.tables.push(TableInv {
                    name: n.clone(),
                    rows: 0,
                    hash: String::new(),
                });
                quoted.push(q.clone());
            }
        }
    }
    // One query per table: a big table does not hold the others back in
    // one statement, and an error names the table.
    for (t, q) in d.tables.iter_mut().zip(&quoted) {
        let r = c.query_in(
            &name,
            &format!(
                "SELECT count(*), coalesce(sum(('x' || substr(md5(t::text), 1, 16))::bit(64)::bigint::numeric), 0) FROM ONLY {q} t"
            ),
        )?;
        if let Some(r) = r.first() {
            t.rows = num(r.first());
            t.hash = r.get(1).cloned().unwrap_or_default();
        }
    }
    for r in c.query_in(
        &name,
        "SELECT schemaname || '.' || sequencename, coalesce(last_value::text, '') FROM pg_sequences \
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema') ORDER BY 1",
    )? {
        if let (Some(n), Some(v)) = (r.first(), r.get(1)) {
            d.sequences.insert(n.clone(), v.clone());
        }
    }
    let counts = c.query_in(
        &name,
        "SELECT \
           (SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
             WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') \
             AND NOT EXISTS (SELECT 1 FROM pg_depend x WHERE x.classid = 'pg_proc'::regclass AND x.objid = p.oid AND x.deptype = 'e')), \
           (SELECT count(*) FROM pg_trigger WHERE NOT tgisinternal)",
    )?;
    if let Some(r) = counts.first() {
        d.functions = num(r.first());
        d.triggers = num(r.get(1));
    }
    Ok(d)
}

/// Takes the inventory of the server `c` connects to (as a superuser).
/// `progress` gets the name of each database as it is read.
pub fn inventory(c: &Client<'_>, progress: &dyn Fn(&str)) -> Result<Inventory> {
    let mut server = BTreeMap::new();
    for s in SERVER_SETTINGS {
        // lc_collate is gone in 16+ (it is per database): skipped then.
        if let Ok(r) = c.query(&format!("SHOW {s}"))
            && let Some(v) = r.into_iter().next().and_then(|r| r.into_iter().next())
        {
            server.insert(s.to_string(), v);
        }
    }
    let roles = c
        .query(
            "SELECT rolname, rolsuper, rolcanlogin, rolcreatedb, rolcreaterole, rolreplication, rolbypassrls, \
             CASE WHEN rolpassword IS NULL THEN '' WHEN rolpassword LIKE 'SCRAM-SHA-256$%' THEN 'scram' \
             WHEN rolpassword LIKE 'md5%' THEN 'md5' ELSE 'other' END \
             FROM pg_authid WHERE rolname NOT LIKE 'pg\\_%' ORDER BY 1",
        )?
        .into_iter()
        .filter_map(|r| {
            let names = [
                "superuser",
                "login",
                "createdb",
                "createrole",
                "replication",
                "bypassrls",
            ];
            let attributes = names
                .iter()
                .enumerate()
                .filter(|(i, _)| r.get(i + 1).is_some_and(|v| v == "t"))
                .map(|(_, n)| n.to_string())
                .collect();
            Some(RoleInv {
                name: r.first()?.clone(),
                attributes,
                password: r.get(7).cloned().unwrap_or_default(),
            })
        })
        .collect();
    let mut databases = Vec::new();
    for r in c.query(
        "SELECT datname, pg_get_userbyid(datdba), pg_encoding_to_char(encoding), datlocprovider, datcollate, datctype, \
         pg_database_size(oid) FROM pg_database WHERE datallowconn AND NOT datistemplate ORDER BY 1",
    )? {
        if let Some(n) = r.first() {
            progress(n);
        }
        databases.push(database_inv(c, &r)?);
    }
    Ok(Inventory {
        taken_at: winapi::local_iso(),
        host: c.host.clone(),
        port: c.port,
        server,
        roles,
        databases,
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

/// Reads an inventory: `inventory.json` itself or the folder holding it.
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

/// `data\backup\postgresql`.
pub fn backups_dir(layout: &Layout) -> PathBuf {
    layout.backup_dir().join("postgresql")
}

/// `data\backup\postgresql\<ts>-<label>` (a new folder).
pub fn new_dir(layout: &Layout, label: &str) -> Result<PathBuf> {
    let base = backups_dir(layout);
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

/// The backups in `data\backup\postgresql`, newest first.
pub fn list_backups(layout: &Layout) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(backups_dir(layout))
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

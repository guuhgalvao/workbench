//! Importing a `.sql` (or a PostgreSQL dump) and exporting a database.

use super::*;

// ------------------------------------------------------------------ import

/// Progress of an import or an export: bytes done of the total (when known).
pub trait Progress: Sync {
    fn bytes(&self, done: u64, total: Option<u64>);
    fn cancelled(&self) -> bool {
        false
    }
}

/// No progress.
pub struct Quiet;

impl Progress for Quiet {
    fn bytes(&self, _: u64, _: Option<u64>) {}
}

/// The kind of file an import reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DumpKind {
    /// Plain SQL (`mysqldump`, `pg_dump -Fp`).
    Sql,
    /// The custom format of `pg_dump -Fc` (starts with `PGDMP`).
    PgCustom,
}

pub fn dump_kind(file: &Path) -> Result<DumpKind> {
    let mut head = [0u8; 5];
    let mut f = File::open(file).map_err(|e| Error::io(file, e))?;
    let n = f.read(&mut head).map_err(|e| Error::io(file, e))?;
    Ok(if n == 5 && &head == b"PGDMP" {
        DumpKind::PgCustom
    } else {
        DumpKind::Sql
    })
}

/// What an import or an export did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub database: String,
    pub file: PathBuf,
    pub bytes: u64,
    /// The last lines of the client's errors (warnings included).
    pub messages: Vec<String>,
}

/// Runs `exe` with `file` on its standard input, reporting the bytes fed;
/// stderr is read on a thread. A cancel ends the child.
fn feed(
    exe: &Path,
    args: &[String],
    env: &[(String, String)],
    file: &Path,
    progress: &dyn Progress,
) -> Result<(i32, String)> {
    let total = fs::metadata(file).map_err(|e| Error::io(file, e))?.len();
    let mut input = File::open(file).map_err(|e| Error::io(file, e))?;
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| Error::io(exe, e))?;
    let mut stderr = child.stderr.take().expect("piped stderr");
    let errs = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let mut stdin = child.stdin.take().expect("piped stdin");
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    let cancelled = AtomicBool::new(false);
    loop {
        if progress.cancelled() {
            cancelled.store(true, Ordering::SeqCst);
            break;
        }
        let n = input.read(&mut buf).map_err(|e| Error::io(file, e))?;
        if n == 0 {
            break;
        }
        if stdin.write_all(&buf[..n]).is_err() {
            // The client stopped reading (an error with ON_ERROR_STOP).
            break;
        }
        done += n as u64;
        progress.bytes(done, Some(total));
    }
    drop(stdin);
    if cancelled.load(Ordering::SeqCst) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Cancelled);
    }
    let status = child.wait().map_err(|e| Error::io(exe, e))?;
    let text = errs.join().unwrap_or_default();
    Ok((status.code().unwrap_or(-1), text))
}

fn last_lines(text: &str, n: usize) -> Vec<String> {
    let v: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    v[v.len().saturating_sub(n)..].to_vec()
}

/// The owner of the PostgreSQL database `db` (`None` when it does not exist).
pub(super) fn pg_owner(c: &postgres_client::Client<'_>, db: &str) -> Result<Option<String>> {
    Ok(c.query(&format!(
        "SELECT pg_get_userbyid(datdba) FROM pg_database WHERE datname = {}",
        postgres_client::literal(db)
    ))?
    .into_iter()
    .next()
    .and_then(|r| r.into_iter().next()))
}

/// Gives to `owner` what the superuser `from` owns in the database `db`
/// (schemas, tables with their sequences, views, the other sequences,
/// functions and types), except what belongs to an extension. An import
/// runs as the superuser (only it may create PostGIS); this makes the
/// result the project's, as if its user had imported it.
pub fn pg_adopt(c: &postgres_client::Client<'_>, db: &str, from: &str, owner: &str) -> Result<()> {
    let sql = format!(
        r#"DO $wb$
DECLARE r record; target name := {owner}; src oid := (SELECT oid FROM pg_roles WHERE rolname = {from});
BEGIN
  FOR r IN SELECT n.oid, n.nspname FROM pg_namespace n
      WHERE n.nspowner = src AND n.nspname NOT IN ('pg_catalog', 'information_schema', 'public')
        AND n.nspname NOT LIKE 'pg\_%'
        AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_namespace'::regclass AND d.objid = n.oid AND d.deptype = 'e')
  LOOP EXECUTE format('ALTER SCHEMA %I OWNER TO %I', r.nspname, target); END LOOP;
  FOR r IN SELECT c.oid::regclass AS o, c.relkind FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE c.relowner = src AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'S')
        AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg\_%'
        AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid AND d.deptype IN ('e', 'a', 'i'))
      ORDER BY c.relkind = 'S'
  LOOP
    EXECUTE format('ALTER %s %s OWNER TO %I',
      CASE r.relkind WHEN 'v' THEN 'VIEW' WHEN 'm' THEN 'MATERIALIZED VIEW' WHEN 'f' THEN 'FOREIGN TABLE'
        WHEN 'S' THEN 'SEQUENCE' ELSE 'TABLE' END, r.o, target);
  END LOOP;
  FOR r IN SELECT p.oid::regprocedure AS o FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
      WHERE p.proowner = src AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg\_%'
        AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_proc'::regclass AND d.objid = p.oid AND d.deptype = 'e')
  LOOP EXECUTE format('ALTER ROUTINE %s OWNER TO %I', r.o, target); END LOOP;
  FOR r IN SELECT t.oid::regtype AS o FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
      WHERE t.typowner = src AND t.typtype IN ('e', 'd', 'c', 'r', 'm')
        AND (t.typtype <> 'c' OR (SELECT relkind FROM pg_class WHERE oid = t.typrelid) = 'c')
        AND n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname NOT LIKE 'pg\_%'
        AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_type'::regclass AND d.objid = t.oid AND d.deptype = 'e')
  LOOP EXECUTE format('ALTER TYPE %s OWNER TO %I', r.o, target); END LOOP;
END
$wb$;
"#,
        owner = postgres_client::literal(owner),
        from = postgres_client::literal(from),
    );
    c.execute_input(db, &sql)
}

/// Imports `file` into the existing database `db`: SQL through
/// `mysql`/`psql` (stopping at the first error), a custom dump through
/// `pg_restore` (objects that exist are reported, nothing is dropped). In
/// PostgreSQL it runs as the superuser (extensions like PostGIS need it),
/// then what it created goes to the owner of the database ([`pg_adopt`]),
/// so the user of the project can use it.
pub fn import(
    admin: &Admin<'_>,
    db: &str,
    file: &Path,
    progress: &dyn Progress,
) -> Result<Transfer> {
    let engine = admin.engine();
    let kind = dump_kind(file)?;
    let bytes = fs::metadata(file).map_err(|e| Error::io(file, e))?.len();
    let (code, stderr) = match (admin, kind) {
        (Admin::Mysql(_), DumpKind::PgCustom) => {
            return Err(err(engine, "a pg_dump custom file is not for MySQL"));
        }
        (Admin::Mysql(c), DumpKind::Sql) => {
            let mut args = c.base_args();
            args.push(format!("--database={db}"));
            feed(&c.bin.join("mysql.exe"), &args, &c.env(), file, progress)?
        }
        (Admin::Postgres(c), DumpKind::Sql) => {
            let mut args = c.conn_args();
            args.extend([
                "-d".to_string(),
                db.to_string(),
                "-X".into(),
                "-q".into(),
                "-v".into(),
                "ON_ERROR_STOP=1".into(),
                "-f".into(),
                "-".into(),
            ]);
            feed(&c.exe("psql.exe"), &args, &c.env(), file, progress)?
        }
        (Admin::Postgres(c), DumpKind::PgCustom) => {
            let mut args = c.conn_args();
            args.extend([
                "-d".to_string(),
                db.to_string(),
                "--no-owner".into(),
                "--no-privileges".into(),
            ]);
            args.push(file.to_string_lossy().into_owned());
            progress.bytes(0, Some(bytes));
            let out = c.runner.run(&c.exe("pg_restore.exe"), &args, &c.env())?;
            progress.bytes(bytes, Some(bytes));
            (out.code, out.stderr)
        }
    };
    if code != 0 {
        let line = stderr
            .lines()
            .map(str::trim)
            .find(|l| l.contains("ERROR") || l.to_ascii_lowercase().contains("error:"))
            .map(str::to_string)
            .or_else(|| last_lines(&stderr, 1).pop())
            .unwrap_or_else(|| format!("exit code {code}"));
        return Err(err(engine, format!("the import into {db} stopped: {line}")));
    }
    if let Admin::Postgres(c) = admin
        && let Some(owner) = pg_owner(c, db)?.filter(|o| *o != c.user)
    {
        pg_adopt(c, db, &c.user, &owner)?;
    }
    Ok(Transfer {
        database: db.to_string(),
        file: file.to_path_buf(),
        bytes,
        messages: last_lines(&stderr, 5),
    })
}

/// Exports `db` into the plain SQL file `out` (`mysqldump` with routines,
/// triggers and events; `pg_dump -Fp --no-owner`). An existing file is
/// refused.
pub fn export(
    admin: &Admin<'_>,
    db: &str,
    out: &Path,
    progress: &dyn Progress,
) -> Result<Transfer> {
    let engine = admin.engine();
    if out.exists() {
        return Err(err(
            engine,
            format!("{} already exists (it is never overwritten)", out.display()),
        ));
    }
    progress.bytes(0, None);
    let (code, stderr) = match admin {
        Admin::Mysql(c) => {
            let mut args = c.base_args();
            args.extend([
                "--single-transaction".to_string(),
                "--routines".into(),
                "--triggers".into(),
                "--events".into(),
                "--hex-blob".into(),
                "--set-gtid-purged=OFF".into(),
                format!("--result-file={}", out.display()),
                db.to_string(),
            ]);
            let o = c
                .runner
                .run(&c.bin.join("mysqldump.exe"), &args, &c.env())?;
            (o.code, o.stderr)
        }
        Admin::Postgres(c) => {
            let mut args = c.conn_args();
            args.extend([
                "-Fp".to_string(),
                "--no-owner".into(),
                "-f".into(),
                out.to_string_lossy().into_owned(),
                "-d".into(),
                db.to_string(),
            ]);
            let o = c.runner.run(&c.exe("pg_dump.exe"), &args, &c.env())?;
            (o.code, o.stderr)
        }
    };
    if code != 0 {
        return Err(err(
            engine,
            format!(
                "the export of {db} failed: {}",
                last_lines(&stderr, 1).pop().unwrap_or_default()
            ),
        ));
    }
    let bytes = fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    progress.bytes(bytes, Some(bytes));
    Ok(Transfer {
        database: db.to_string(),
        file: out.to_path_buf(),
        bytes,
        messages: last_lines(&stderr, 5),
    })
}

/// A free name for an export: `<dir>\<db>-<ts>.sql`.
pub fn export_name(dir: &Path, db: &str) -> PathBuf {
    let ts = crate::platform::winapi::local_timestamp();
    let mut p = dir.join(format!("{db}-{ts}.sql"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{db}-{ts}-{n}.sql"));
        n += 1;
    }
    p
}

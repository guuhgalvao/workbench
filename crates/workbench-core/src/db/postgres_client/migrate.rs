//! The migration from another server: the dump (read-only there) and the
//! restore here, compared by the inventories.

use super::*;

// ------------------------------------------------------------------ migrate

/// The migration of another server (decided on 2026-11-30, option a): its
/// inventory and its dump into `data\backup\postgresql\<ts>-migrate\`. The
/// other server is only read.
pub fn migrate_dump(
    source: &Client<'_>,
    layout: &Layout,
    progress: &dyn Fn(&str),
) -> Result<(PathBuf, DumpSet)> {
    let dir = new_dir(layout, "migrate")?;
    progress("(inventory)");
    let inv = inventory(source, progress)?;
    let before = dir.join("before");
    save_inventory(&inv, &before)?;
    let mut set = dump(source, &dir, &[], true, progress)?;
    set.inventory = Some(before.join("inventory.json"));
    save_set(&set, &dir)?;
    Ok((dir, set))
}

/// What [`migrate_restore`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub dir: PathBuf,
    pub restored: Vec<String>,
    /// Errors of `psql`/`pg_restore` that were not expected (the role
    /// `postgres` existing is expected): each one is a difference to look at.
    pub errors: Vec<String>,
    pub comparison: Option<Comparison>,
    pub after: Option<PathBuf>,
}

/// The `ERROR:` lines of a restore, without the expected ones: `CREATE ROLE`
/// of a role the server had already (its superuser, or a role of an earlier
/// restore that stopped half-way).
pub fn restore_errors(stderr: &str, existing_roles: &[String]) -> Vec<String> {
    let expected: Vec<String> = existing_roles
        .iter()
        .map(|r| format!("role \"{r}\" already exists"))
        .collect();
    stderr
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("ERROR:"))
        .filter(|l| !expected.iter().any(|e| l.contains(e.as_str())))
        .map(str::to_string)
        .collect()
}

/// The role an `ALTER ROLE <name> WITH …` line of `pg_dumpall` is about
/// (`name` or `"name"`, as `fmtId` writes it).
fn altered_role(line: &str) -> Option<String> {
    let rest = line.strip_prefix("ALTER ROLE ")?;
    let (name, after) = if let Some(q) = rest.strip_prefix('"') {
        let mut name = String::new();
        let mut end = None;
        let mut it = q.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if c != '"' {
                name.push(c);
            } else if it.peek().map(|&(_, n)| n) == Some('"') {
                it.next();
                name.push('"');
            } else {
                end = Some(i + 1);
                break;
            }
        }
        (name, &q[end?..])
    } else {
        let (n, a) = rest.split_once(' ')?;
        (n.to_string(), a)
    };
    after.trim_start().starts_with("WITH ").then_some(name)
}

/// `line` without its ` PASSWORD '…'` (the literal with quotes doubled).
fn without_password(line: &str) -> String {
    let Some(at) = line.find(" PASSWORD '") else {
        return line.to_string();
    };
    let body = &line[at + " PASSWORD '".len()..];
    let mut end = None;
    let mut chars = body.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\'' {
            if chars.peek().map(|&(_, n)| n) == Some('\'') {
                chars.next();
            } else {
                end = Some(i + 1);
                break;
            }
        }
    }
    match end {
        Some(e) => format!("{}{}", &line[..at], &body[e..]),
        None => line.to_string(),
    }
}

/// The text of `globals.sql` to run on the server of Workbench: the
/// `ALTER ROLE` of its superuser loses the password of the other server
/// (otherwise the password Workbench knows stops working half-way).
pub fn globals_for(text: &str, superuser: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if altered_role(line).as_deref() == Some(superuser) {
            out.push_str(&without_password(line));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// The roles of the server.
pub fn roles(c: &Client<'_>) -> Result<Vec<String>> {
    Ok(c.query("SELECT rolname FROM pg_roles ORDER BY 1")?
        .into_iter()
        .filter_map(|r| r.into_iter().next())
        .collect())
}

/// Restores the dump folder `dir` into the Workbench server `c` (its
/// superuser, with the password Workbench knows), then takes the inventory
/// "after" and compares it with the one "before".
///
/// - The roles first (`globals.sql` on the input of `psql`, going on after
///   an error), without the password of the superuser of the other server
///   ([`globals_for`]): `c` keeps the one Workbench knows. Roles the server
///   has already (also of an earlier restore that stopped half-way) are
///   altered, their `CREATE ROLE` errors expected.
/// - Then each database with `pg_restore --create`, refused when it exists
///   (nothing is replaced).
pub fn migrate_restore(
    c: &Client<'_>,
    dir: &Path,
    progress: &dyn Fn(&str),
) -> Result<RestoreOutcome> {
    let set = load_set(dir)?;
    let existing = c.databases()?;
    for d in &set.dumps {
        if existing.contains(&d.database) && d.database != "postgres" {
            return Err(Error::Service {
                name: "PostgreSQL".into(),
                message: format!(
                    "the database {} already exists in the PostgreSQL of Workbench: nothing was restored",
                    d.database
                ),
            });
        }
    }
    let mut errors = Vec::new();
    let mut existing_roles = roles(c)?;
    if !existing_roles.contains(&c.user) {
        existing_roles.push(c.user.clone());
    }
    if let Some(g) = &set.globals {
        progress("(roles)");
        let text = fs::read_to_string(g).map_err(|e| Error::io(g, e))?;
        let mut args = c.conn_args();
        args.extend([
            "-d".to_string(),
            "postgres".into(),
            "-X".into(),
            "-q".into(),
            "-f".into(),
            "-".into(),
        ]);
        let out = c.runner.run_input(
            &c.exe("psql.exe"),
            &args,
            &c.env(),
            &globals_for(&text, &c.user),
        )?;
        errors.extend(restore_errors(&out.stderr, &existing_roles));
    }
    let mut restored = Vec::new();
    for d in &set.dumps {
        progress(&d.database);
        let mut args = c.conn_args();
        if d.database == "postgres" {
            // It exists already: its objects go into it.
            args.extend(["-d".to_string(), "postgres".into()]);
        } else {
            args.extend(["--create".to_string(), "-d".into(), "postgres".into()]);
        }
        args.push(d.file.to_string_lossy().into_owned());
        let out = c.runner.run(&c.exe("pg_restore.exe"), &args, &c.env())?;
        let e = restore_errors(&out.stderr, &existing_roles);
        if out.code != 0 && e.is_empty() {
            return Err(c.fail(&format!("pg_restore {}", d.database), &out.stderr));
        }
        errors.extend(e.into_iter().map(|e| format!("{}: {e}", d.database)));
        restored.push(d.database.clone());
    }
    let (mut comparison, mut after) = (None, None);
    if let Some(before) = &set.inventory {
        progress("(inventory)");
        let b = load_inventory(before)?;
        let a = inventory(c, &|_| {})?;
        let path = save_inventory(&a, &dir.join("after"))?;
        // Only the databases that came from the dump are compared (the
        // Workbench server may have others).
        let mut a_only = a.clone();
        a_only
            .databases
            .retain(|x| b.databases.iter().any(|y| y.name == x.name));
        comparison = Some(expected_on_restore(compare(&b, &a_only), &c.user));
        after = Some(path);
    }
    Ok(RestoreOutcome {
        dir: dir.to_path_buf(),
        restored,
        errors,
        comparison,
        after,
    })
}

/// Two differences every migration has, moved to the notes: the
/// superuser of Workbench keeps the password Workbench set (the one of the
/// other server is not carried), and the `postgres` database existed
/// already, with the locale of `wb postgres init`.
pub fn expected_on_restore(mut c: Comparison, superuser: &str) -> Comparison {
    let role = format!("role {superuser}: ");
    let (moved, kept): (Vec<String>, Vec<String>) = c.differences.into_iter().partition(|d| {
        (d.starts_with(&role) && d.contains("password"))
            || d.starts_with("postgres: collate ")
            || d.starts_with("postgres: ctype ")
    });
    c.differences = kept;
    c.notes
        .extend(moved.into_iter().map(|d| format!("{d} (expected)")));
    c
}

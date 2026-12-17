//! The users of each server: the user of the Workbench (`workbench`), the
//! others shown on the screen, and their passwords.

use super::*;

/// The user of Workbench on each server: by default one user for all the
/// databases it creates (decided on 2026-12-01), its password generated
/// once and remembered (DPAPI), since each new `.env` gets it.
pub const SHARED_USER: &str = "workbench";

/// Where the password of [`SHARED_USER`] is remembered.
pub fn shared_secret(engine: Engine) -> Secret {
    match engine {
        Engine::Mysql => Secret::MysqlApp,
        Engine::Postgres => Secret::PostgresApp,
    }
}

/// The user of Workbench on one server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedUser {
    pub engine: Engine,
    pub name: String,
    /// It exists on the server.
    pub exists: bool,
    /// Its password is remembered on this PC.
    pub remembered: bool,
    /// It reaches every database, the existing and the future ones (decided
    /// on 2026-12-01: an administrator of the local server, as `root` and
    /// `postgres`, only on the loopback).
    pub all_databases: bool,
}

pub fn shared_user(admin: &Admin<'_>, layout: &Layout) -> Result<SharedUser> {
    let engine = admin.engine();
    let exists = user_exists(admin, SHARED_USER)?;
    let all_databases = exists
        && match admin {
            // Without GRANT OPTION: ALL PRIVILEGES on *.* leaves it out.
            Admin::Mysql(c) => !c
                .query(&format!(
                    "SELECT 1 FROM mysql.user WHERE user = '{SHARED_USER}' AND host = 'localhost' \
                     AND Select_priv = 'Y' AND Create_priv = 'Y' AND Drop_priv = 'Y' AND Alter_priv = 'Y'"
                ))?
                .is_empty(),
            Admin::Postgres(c) => {
                c.query(&format!(
                    "SELECT rolsuper FROM pg_roles WHERE rolname = '{SHARED_USER}'"
                ))?
                .first()
                .and_then(|r| r.first())
                .map(String::as_str)
                    == Some("t")
            }
        };
    Ok(SharedUser {
        engine,
        name: SHARED_USER.into(),
        exists,
        remembered: secret::is_remembered_for(layout, shared_secret(engine)),
        all_databases,
    })
}

/// The statements that make the user of Workbench reach every database:
/// `ALL PRIVILEGES ON *.*` (without `GRANT OPTION`) on its three hosts, or
/// `SUPERUSER` (also what `CREATE EXTENSION postgis` needs).
pub(super) fn all_databases_sql(engine: Engine) -> String {
    match engine {
        Engine::Mysql => MYSQL_HOSTS
            .iter()
            .map(|h| format!("GRANT ALL PRIVILEGES ON *.* TO '{SHARED_USER}'@'{h}';\n"))
            .collect(),
        Engine::Postgres => format!("ALTER ROLE \"{SHARED_USER}\" SUPERUSER CREATEDB;\n"),
    }
}

/// Gives the existing user of Workbench every database (see
/// [`all_databases_sql`]).
pub fn grant_all_databases(admin: &Admin<'_>) -> Result<()> {
    let engine = admin.engine();
    if !user_exists(admin, SHARED_USER)? {
        return Err(err(
            engine,
            format!("the user {SHARED_USER} does not exist yet: the first new database creates it"),
        ));
    }
    let sql = all_databases_sql(engine);
    match admin {
        Admin::Mysql(c) => c.execute_input(&sql),
        Admin::Postgres(c) => c.execute_input("postgres", &sql),
    }
}

// ------------------------------------------------------------------ other users

/// A user of a server besides its superuser, the user of Workbench and the
/// users of the server itself (a user of a database, or one that came from
/// the Laragon or from the PostgreSQL of Windows).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherUser {
    pub name: String,
    /// MySQL: its hosts (`localhost`, `127.0.0.1`, `%`…).
    pub hosts: Vec<String>,
    /// PostgreSQL: a superuser.
    pub superuser: bool,
    /// PostgreSQL: the databases it owns (they go to the user of Workbench
    /// when it is dropped).
    pub owns: Vec<String>,
}

/// Users never listed nor dropped here.
pub fn protected_user(engine: Engine, name: &str) -> bool {
    name == SHARED_USER
        || match engine {
            Engine::Mysql => name == "root" || name.starts_with("mysql.") || name.is_empty(),
            Engine::Postgres => name == "postgres" || name.starts_with("pg_"),
        }
}

/// The other users of a server (see [`OtherUser`]).
pub fn other_users(admin: &Admin<'_>) -> Result<Vec<OtherUser>> {
    let engine = admin.engine();
    let mut out: Vec<OtherUser> = Vec::new();
    match admin {
        Admin::Mysql(c) => {
            for r in c.query("SELECT user, host FROM mysql.user ORDER BY user, host")? {
                let (Some(u), Some(h)) = (r.first(), r.get(1)) else {
                    continue;
                };
                if protected_user(engine, u) {
                    continue;
                }
                match out.iter_mut().find(|x| &x.name == u) {
                    Some(x) => x.hosts.push(h.clone()),
                    None => out.push(OtherUser {
                        name: u.clone(),
                        hosts: vec![h.clone()],
                        superuser: false,
                        owns: Vec::new(),
                    }),
                }
            }
        }
        Admin::Postgres(c) => {
            for r in c.query(
                "SELECT r.rolname, r.rolsuper, coalesce((SELECT string_agg(d.datname, ',' ORDER BY d.datname) \
                 FROM pg_database d WHERE d.datdba = r.oid), '') FROM pg_roles r ORDER BY 1",
            )? {
                let Some(u) = r.first() else { continue };
                if protected_user(engine, u) {
                    continue;
                }
                out.push(OtherUser {
                    name: u.clone(),
                    hosts: Vec::new(),
                    superuser: r.get(1).map(String::as_str) == Some("t"),
                    owns: r
                        .get(2)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.split(',').map(str::to_string).collect())
                        .unwrap_or_default(),
                });
            }
        }
    }
    Ok(out)
}

/// A `'text'` of MySQL (quotes doubled, backslashes escaped).
fn mysql_str(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "''"))
}

/// Drops another user (on all its hosts). On PostgreSQL, what it owns in
/// each database (and the databases themselves) goes first to the user of
/// Workbench (`REASSIGN OWNED`, then `DROP OWNED` for its privileges), so
/// no data goes with it.
pub fn drop_user(admin: &Admin<'_>, name: &str) -> Result<()> {
    let engine = admin.engine();
    if protected_user(engine, name) {
        return Err(err(engine, format!("{name} is never dropped here")));
    }
    let Some(u) = other_users(admin)?.into_iter().find(|u| u.name == name) else {
        return Err(err(engine, format!("the user {name} does not exist")));
    };
    match admin {
        Admin::Mysql(c) => {
            let sql: String = u
                .hosts
                .iter()
                .map(|h| format!("DROP USER {}@{};\n", mysql_str(name), mysql_str(h)))
                .collect();
            c.execute_input(&sql)
        }
        Admin::Postgres(c) => {
            let to = if user_exists(admin, SHARED_USER)? {
                SHARED_USER
            } else {
                "postgres"
            };
            let role = postgres_client::ident(name);
            let sql = format!(
                "REASSIGN OWNED BY {role} TO {};\nDROP OWNED BY {role};\n",
                postgres_client::ident(to)
            );
            let mut dbs: Vec<String> = list(admin)?.into_iter().map(|d| d.name).collect();
            if !dbs.iter().any(|d| d == "postgres") {
                dbs.push("postgres".into());
            }
            for db in &dbs {
                c.execute_input(db, &sql)?;
            }
            c.execute_input("postgres", &format!("DROP ROLE {role};\n"))
        }
    }
}

/// A new generated password for the user of Workbench: changed on the
/// server (when the user exists) and remembered. The `.env` files that use
/// the old one stop connecting.
pub fn reset_shared_password(admin: &Admin<'_>, layout: &Layout) -> Result<()> {
    let engine = admin.engine();
    let made = Password::new(scram::random_password(24)?);
    if user_exists(admin, SHARED_USER)? {
        match admin {
            Admin::Mysql(c) => {
                let pw = mysql_password_literal(&made);
                let mut sql = String::new();
                for host in MYSQL_HOSTS {
                    sql.push_str(&format!(
                        "ALTER USER IF EXISTS '{SHARED_USER}'@'{host}' IDENTIFIED BY {pw};\n"
                    ));
                }
                c.execute_input(&sql)?;
            }
            Admin::Postgres(c) => postgres_client::set_password(c, SHARED_USER, &made)?,
        }
    }
    secret::remember_for(layout, shared_secret(engine), &made)
}

/// The hosts of a MySQL user of Workbench: a TCP connection from 127.0.0.1
/// is matched as `localhost` (the server resolves names) or as the address.
pub(super) const MYSQL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "::1"];

pub(super) fn mysql_password_literal(p: &Password) -> String {
    format!("'{}'", p.as_str().replace('\\', "\\\\").replace('\'', "''"))
}

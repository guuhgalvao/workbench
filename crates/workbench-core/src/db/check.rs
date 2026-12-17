//! Whether the database of each project answers (`wb db check`).

use super::*;

// ------------------------------------------------------------------ check

/// The result of [`check_projects`] for one project (no value is kept).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCheck {
    pub project: String,
    pub folder: PathBuf,
    /// `mysql`, `pgsql`, or what the `.env` says.
    pub connection: String,
    /// `ok`, `refused` (user or password), `no-database`, `remote` (not
    /// this PC: not tried), `other-port`, `no-env`, `incomplete`, `error`.
    pub result: String,
    /// The first line of an error, without any value of the `.env`.
    pub detail: Option<String>,
}

/// The database keys of a `.env`.
#[derive(Debug, Clone, Default)]
pub struct DbKeys {
    pub connection: String,
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    pub user: String,
    pub password: String,
}

pub fn db_keys(text: &str) -> DbKeys {
    DbKeys {
        connection: env_value(text, "DB_CONNECTION").unwrap_or_default(),
        host: env_value(text, "DB_HOST").unwrap_or_default(),
        port: env_value(text, "DB_PORT").and_then(|p| p.parse().ok()),
        database: env_value(text, "DB_DATABASE").unwrap_or_default(),
        user: env_value(text, "DB_USERNAME").unwrap_or_default(),
        password: env_value(text, "DB_PASSWORD").unwrap_or_default(),
    }
}

/// The servers a check may connect to: their clients and ports.
pub struct Servers {
    pub mysql: Option<(PathBuf, u16)>,
    pub postgres: Option<(PathBuf, u16)>,
}

/// Tries the database keys of the `.env` of each project against the
/// servers of Workbench (only `127.0.0.1`, `localhost` and `::1`; a remote
/// host is not tried). Nothing of the `.env` is returned but the kind of
/// connection.
pub fn check_projects(
    projects: &[(String, PathBuf)],
    servers: &Servers,
    runner: &dyn crate::platform::exec::Runner,
) -> Vec<ProjectCheck> {
    projects
        .iter()
        .map(|(name, folder)| {
            let mut r = ProjectCheck {
                project: name.clone(),
                folder: folder.clone(),
                connection: String::new(),
                result: "no-env".into(),
                detail: None,
            };
            let Ok(text) = fs::read_to_string(env_path(folder)) else {
                return r;
            };
            let k = db_keys(&text);
            r.connection = k.connection.clone();
            let engine = match k.connection.as_str() {
                "mysql" | "mariadb" => Engine::Mysql,
                "pgsql" => Engine::Postgres,
                _ => {
                    r.result = "incomplete".into();
                    return r;
                }
            };
            if !matches!(k.host.as_str(), "127.0.0.1" | "localhost" | "::1") {
                r.result = "remote".into();
                return r;
            }
            if k.database.is_empty() || k.user.is_empty() {
                r.result = "incomplete".into();
                return r;
            }
            let server = match engine {
                Engine::Mysql => servers.mysql.as_ref(),
                Engine::Postgres => servers.postgres.as_ref(),
            };
            let Some((bin, port)) = server else {
                r.result = "error".into();
                r.detail = Some(format!("{} is not installed", engine.label()));
                return r;
            };
            let default_port = match engine {
                Engine::Mysql => 3306,
                Engine::Postgres => 5432,
            };
            if k.port.unwrap_or(default_port) != *port {
                r.result = "other-port".into();
                r.detail = Some(format!(
                    "the .env uses port {}, Workbench {}",
                    k.port.unwrap_or(default_port),
                    port
                ));
                return r;
            }
            let pw = Password::new(k.password.clone());
            let pwo = (!pw.is_empty()).then_some(&pw);
            let outcome = match engine {
                Engine::Mysql => {
                    let c = mysql_client::Client {
                        bin: bin.clone(),
                        port: *port,
                        user: k.user.clone(),
                        password: pwo,
                        runner,
                    };
                    c.query(&format!(
                        "USE {}; SELECT 1",
                        mysql_client::ident(&k.database)
                    ))
                    .map(|_| ())
                }
                Engine::Postgres => {
                    let c = postgres_client::Client {
                        bin: bin.clone(),
                        host: "127.0.0.1".into(),
                        port: *port,
                        user: k.user.clone(),
                        password: pwo,
                        runner,
                    };
                    c.query_in(&k.database, "SELECT 1").map(|_| ())
                }
            };
            match outcome {
                Ok(()) => r.result = "ok".into(),
                Err(e) => {
                    let m = e.to_string();
                    let l = m.to_ascii_lowercase();
                    r.result = if l.contains("access denied")
                        || l.contains("password authentication failed")
                        || l.contains("no password supplied")
                    {
                        "refused".into()
                    } else if l.contains("unknown database")
                        || (l.contains("database") && l.contains("does not exist"))
                    {
                        "no-database".into()
                    } else {
                        "error".into()
                    };
                    // The messages of the clients name the user and the
                    // database, never the password.
                    r.detail = Some(m.replace(&k.password, "********"));
                }
            }
            r
        })
        .collect()
}

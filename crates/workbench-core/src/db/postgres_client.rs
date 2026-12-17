//! What Workbench asks a running PostgreSQL (phase 12), through the
//! `psql.exe`, `pg_dump.exe`, `pg_dumpall.exe` and `pg_restore.exe` of
//! `bin\postgresql\current` (no PostgreSQL crate):
//!
//! - [`inventory`]: the facts of the server, the roles (attributes and the
//!   kind of password, never the hash), and per database its owner,
//!   encoding and locale, the extensions with their versions, the tables
//!   with their exact rows and a hash of their content, the views, the
//!   sequences with their last value, the functions and the triggers.
//!   Taken before the migration (on the other server) and after (on the
//!   Workbench one), and compared by [`compare`].
//! - [`migrate_dump`] and [`migrate_restore`]: the roles
//!   (`pg_dumpall --globals-only`) and each database (`pg_dump -Fc`), then
//!   `psql` for the roles and `pg_restore --create` for each database.
//! - [`backup`]: the same dump, into `data\backup\postgresql\<ts>\`.
//! - [`set_password`]: `ALTER ROLE … PASSWORD '<SCRAM verifier>'` on the
//!   standard input ([`crate::db::scram`]): the password itself never reaches
//!   the server.
//!
//! The password goes to the child only in its environment (`PGPASSWORD`):
//! never on the command line, in a file or in a log. The output settings of
//! the session are fixed (`PGDATESTYLE`, `PGTZ`, `PGOPTIONS`), so the hash
//! of a table is the same on two servers whatever their configuration.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::scram;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::platform::secret::Password;
use crate::platform::winapi;

mod backup;
mod compare;
mod inventory;
mod migrate;

pub use backup::*;
pub use compare::*;
pub use inventory::*;
pub use migrate::*;

/// A connection to `host:<port>` as `user`.
pub struct Client<'a> {
    /// The `bin` folder with `psql.exe`, `pg_dump.exe`…
    pub bin: PathBuf,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Option<&'a Password>,
    pub runner: &'a dyn Runner,
}

/// `"name"` with quotes doubled.
pub fn ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// `'text'` with quotes doubled (`standard_conforming_strings` is on).
pub fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The rows of `psql --csv` (RFC 4180: quotes around fields with a comma,
/// a quote or a line break; quotes doubled inside).
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut it = text.chars().peekable();
    let mut any = false;
    while let Some(c) = it.next() {
        any = true;
        if quoted {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    field.push('"');
                    it.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            _ => field.push(c),
        }
    }
    if any {
        row.push(field);
        rows.push(row);
    }
    rows
}

impl Client<'_> {
    /// The environment of every child: the password, and the settings that
    /// make the text of the values the same on any server.
    pub fn env(&self) -> Vec<(String, String)> {
        let mut e = vec![
            ("PGCLIENTENCODING".to_string(), "UTF8".to_string()),
            ("PGCONNECT_TIMEOUT".into(), "10".into()),
            ("PGDATESTYLE".into(), "ISO".into()),
            ("PGTZ".into(), "UTC".into()),
            // Settings any role may change (lc_messages is for superusers:
            // the server of Workbench runs with it in English already).
            (
                "PGOPTIONS".into(),
                "-c extra_float_digits=1 -c intervalstyle=postgres -c bytea_output=hex".into(),
            ),
            // The messages of psql and libpq in English (checked by text).
            ("LC_MESSAGES".into(), "C".into()),
            ("LANG".into(), "C".into()),
            // Nothing from a pgpass.conf of the user is used.
            ("PGPASSFILE".into(), "NUL".into()),
        ];
        if let Some(p) = self.password {
            e.push(("PGPASSWORD".into(), p.as_str().to_string()));
        }
        e
    }

    /// `-h`, `-p`, `-U`, and no password prompt (`-w`).
    pub fn conn_args(&self) -> Vec<String> {
        vec![
            "-h".to_string(),
            self.host.clone(),
            "-p".into(),
            self.port.to_string(),
            "-U".into(),
            self.user.clone(),
            "-w".into(),
        ]
    }

    pub fn exe(&self, name: &str) -> PathBuf {
        self.bin.join(name)
    }

    pub fn fail(&self, what: &str, stderr: &str) -> Error {
        let first = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("no message");
        Error::Service {
            name: "PostgreSQL".into(),
            message: format!("{what}: {first}"),
        }
    }

    /// Runs `sql` in `db` and returns the rows.
    pub fn query_in(&self, db: &str, sql: &str) -> Result<Vec<Vec<String>>> {
        let mut args = self.conn_args();
        args.extend([
            "-d".to_string(),
            db.to_string(),
            "-X".into(),
            "-q".into(),
            "--csv".into(),
            "-t".into(),
            "-v".into(),
            "ON_ERROR_STOP=1".into(),
            // The SQL on the standard input, in UTF-8: on the command line
            // Windows hands psql the ANSI code page (1252), and `ã` breaks.
            "-f".into(),
            "-".into(),
        ]);
        let mut input = sql.trim_end().trim_end_matches(';').to_string();
        input.push_str(";\n");
        let out = self
            .runner
            .run_input(&self.exe("psql.exe"), &args, &self.env(), &input)?;
        if out.code != 0 {
            return Err(self.fail("psql", &out.stderr));
        }
        Ok(parse_csv(&out.stdout))
    }

    /// Runs `sql` in the `postgres` database.
    pub fn query(&self, sql: &str) -> Result<Vec<Vec<String>>> {
        self.query_in("postgres", sql)
    }

    /// Runs the statements of `sql` in `db`, given on the standard input,
    /// stopping at the first error.
    pub fn execute_input(&self, db: &str, sql: &str) -> Result<()> {
        let mut args = self.conn_args();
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
        let out = self
            .runner
            .run_input(&self.exe("psql.exe"), &args, &self.env(), sql)?;
        if out.code != 0 {
            return Err(self.fail("psql", &out.stderr));
        }
        Ok(())
    }

    /// The databases one can connect to, without the templates, sorted.
    pub fn databases(&self) -> Result<Vec<String>> {
        Ok(self
            .query("SELECT datname FROM pg_database WHERE datallowconn AND NOT datistemplate ORDER BY 1")?
            .into_iter()
            .filter_map(|r| r.into_iter().next())
            .collect())
    }
}

/// True when the credentials of `c` are accepted.
pub fn can_connect(c: &Client<'_>) -> Result<bool> {
    match c.query("SELECT 1") {
        Ok(_) => Ok(true),
        Err(Error::Service { message, .. })
            if message.contains("password authentication failed")
                || message.contains("no password supplied")
                || message.contains("fe_sendauth") =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

// ------------------------------------------------------------------ roles

/// Sets the password of `role` to the SCRAM verifier of `new`, on the
/// standard input of `psql`.
pub fn set_password(c: &Client<'_>, role: &str, new: &Password) -> Result<()> {
    let v = scram::verifier(new.as_str())?;
    c.execute_input(
        "postgres",
        &format!("ALTER ROLE {} PASSWORD {};\n", ident(role), literal(&v)),
    )
}

#[cfg(test)]
mod tests;

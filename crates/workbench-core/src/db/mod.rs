//! The screen "Bancos" and `wb db` (phase 12): what only Workbench knows
//! how to do with the databases of its MySQL and its PostgreSQL, through
//! their own clients (no new dependency):
//!
//! - [`list`]: the databases of each server, with their size and tables;
//! - [`plan_create`]/[`apply_create`]: a database and a user for a project
//!   (the names from its folder, a generated password), and the keys of
//!   its `.env`;
//! - [`plan_env`]/[`apply_env`]: those keys written into the `.env` of the
//!   project, after a diff with the password masked and a backup in
//!   `data\backup\<ts>-env\`;
//! - [`import`]/[`export`]: a `.sql` (or a `pg_dump` custom file) into a
//!   database, with its progress, and a database into a `.sql`;
//! - [`check_projects`]: whether the database keys of each project's `.env`
//!   connect, without showing any value.
//!
//! Passwords go to the clients in their environment (`MYSQL_PWD`,
//! `PGPASSWORD`) or their standard input; to PostgreSQL only as a SCRAM
//! verifier. They are never printed, logged or written anywhere else than
//! the `.env` the user confirmed.

pub mod mysql_client;
pub mod mysql_data;
#[cfg(test)]
mod mysql_real_tests;
pub mod postgres_client;
pub mod postgres_data;
#[cfg(test)]
mod postgres_real_tests;
pub mod scram;
pub mod sqlite;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::secret::{self, Password, Secret};
use crate::util::textdiff::{self, Hunk};

mod check;
mod create;
mod dotenv;
mod transfer;
mod users;
mod wipe;

pub use check::*;
pub use create::*;
pub use dotenv::*;
pub use transfer::*;
pub use users::*;
pub use wipe::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The two servers of Workbench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Mysql,
    #[serde(rename = "postgresql")]
    Postgres,
}

impl Engine {
    pub fn parse(s: &str) -> Option<Engine> {
        match s.to_ascii_lowercase().as_str() {
            "mysql" => Some(Engine::Mysql),
            "postgres" | "postgresql" | "pgsql" | "pg" => Some(Engine::Postgres),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Engine::Mysql => "MySQL",
            Engine::Postgres => "PostgreSQL",
        }
    }

    /// `DB_CONNECTION` of Laravel.
    pub fn laravel(self) -> &'static str {
        match self {
            Engine::Mysql => "mysql",
            Engine::Postgres => "pgsql",
        }
    }

    /// The longest name of a database or user (MySQL users: 32).
    pub fn max_name(self) -> usize {
        match self {
            Engine::Mysql => 32,
            Engine::Postgres => 63,
        }
    }
}

fn err(engine: Engine, message: impl Into<String>) -> Error {
    Error::Service {
        name: engine.label().into(),
        message: message.into(),
    }
}

/// A connection as the superuser of one of the servers.
pub enum Admin<'a> {
    Mysql(&'a mysql_client::Client<'a>),
    Postgres(&'a postgres_client::Client<'a>),
}

impl Admin<'_> {
    pub fn engine(&self) -> Engine {
        match self {
            Admin::Mysql(_) => Engine::Mysql,
            Admin::Postgres(_) => Engine::Postgres,
        }
    }

    fn port(&self) -> u16 {
        match self {
            Admin::Mysql(c) => c.port,
            Admin::Postgres(c) => c.port,
        }
    }
}

// ------------------------------------------------------------------ list

/// A database of one of the servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DbInfo {
    pub name: String,
    pub bytes: u64,
    pub tables: u64,
    pub owner: Option<String>,
}

fn num(s: Option<&String>) -> u64 {
    s.and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// The user databases of a server, sorted, with their size and tables.
pub fn list(admin: &Admin<'_>) -> Result<Vec<DbInfo>> {
    match admin {
        Admin::Mysql(c) => {
            let sizes = c.query(&format!(
                "SELECT s.schema_name, IFNULL(SUM(t.data_length + t.index_length), 0), \
                 COUNT(CASE WHEN t.table_type = 'BASE TABLE' THEN 1 END) \
                 FROM information_schema.schemata s LEFT JOIN information_schema.tables t ON t.table_schema = s.schema_name \
                 WHERE s.schema_name NOT IN ({}) GROUP BY s.schema_name ORDER BY 1",
                mysql_client::SYSTEM_SCHEMAS
                    .iter()
                    .map(|s| format!("'{s}'"))
                    .collect::<Vec<_>>()
                    .join(",")
            ))?;
            Ok(sizes
                .into_iter()
                .filter_map(|r| {
                    Some(DbInfo {
                        name: r.first()?.clone(),
                        bytes: num(r.get(1)),
                        tables: num(r.get(2)),
                        owner: None,
                    })
                })
                .collect())
        }
        Admin::Postgres(c) => {
            let rows = c.query(
                "SELECT datname, pg_database_size(oid), pg_get_userbyid(datdba) FROM pg_database \
                 WHERE datallowconn AND NOT datistemplate ORDER BY 1",
            )?;
            let mut out = Vec::new();
            for r in rows {
                let Some(name) = r.first().cloned() else {
                    continue;
                };
                let tables = c
                    .query_in(
                        &name,
                        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                         WHERE c.relkind IN ('r', 'p') AND n.nspname NOT IN ('pg_catalog', 'information_schema') \
                         AND n.nspname NOT LIKE 'pg\\_toast%' \
                         AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid = 'pg_class'::regclass \
                         AND d.objid = c.oid AND d.deptype = 'e')",
                    )
                    .ok()
                    .and_then(|r| r.first().and_then(|r| r.first()).and_then(|n| n.parse().ok()))
                    .unwrap_or(0);
                out.push(DbInfo {
                    bytes: num(r.get(1)),
                    owner: r.get(2).cloned(),
                    name,
                    tables,
                });
            }
            Ok(out)
        }
    }
}

// ------------------------------------------------------------------ create

/// `clinic-reports-system` -> `clinic_reports_system`: lowercase
/// letters, digits and `_`, starting with a letter, at most `max` long.
pub fn name_for(project: &str, max: usize) -> String {
    let mut s: String = project
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let mut s = s.trim_matches('_').to_string();
    if !s.starts_with(|c: char| c.is_ascii_lowercase()) {
        s = format!("db_{s}");
    }
    s.truncate(max);
    s.trim_end_matches('_').to_string()
}

/// A name Workbench accepts for a database or a user (so it never needs
/// quoting in a `.env` or a URL).
pub fn valid_name(s: &str, engine: Engine) -> bool {
    !s.is_empty()
        && s.len() <= engine.max_name()
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests;

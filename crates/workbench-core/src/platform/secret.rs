//! The MySQL root password (decided on 2026-11-24): asked at each use, and
//! remembered only when asked ("Lembrar neste PC"), protected by the DPAPI
//! of the Windows user in `data\secrets\mysql-root.dpapi`.
//!
//! - Only this Windows user, on this PC, can read it back (another PC, or
//!   the pen drive, needs it typed again).
//! - Never in plain text, in a log, on a command line or in `%APPDATA%`:
//!   a child gets it in its environment only (`MYSQL_PWD`), or on its
//!   standard input.
//! - "Forget" empties the file (nothing in `C:\workbench` is deleted).
//!
//! Phase 12: the password of the `postgres` role of the PostgreSQL of
//! Workbench, the same way ([`Secret::Postgres`], `data\secrets\postgres.dpapi`,
//! `PGPASSWORD` in the environment of `psql`/`pg_dump`).

use std::fmt;
use std::fs;
use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;
use crate::platform::winapi;

/// A remembered password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// `root@localhost` of the MySQL of Workbench.
    MysqlRoot,
    /// `postgres` of the PostgreSQL of Workbench (phase 12).
    Postgres,
    /// The user of Workbench for the databases of the MySQL (one user for
    /// all of them, decided on 2026-12-01): always remembered, since the
    /// screen "Bancos" hands it to each new `.env`.
    MysqlApp,
    /// The same for the PostgreSQL.
    PostgresApp,
}

impl Secret {
    fn file(self) -> &'static str {
        match self {
            Secret::MysqlRoot => "mysql-root.dpapi",
            Secret::Postgres => "postgres.dpapi",
            Secret::MysqlApp => "mysql-workbench.dpapi",
            Secret::PostgresApp => "postgres-workbench.dpapi",
        }
    }

    /// The second key of the DPAPI blob.
    fn entropy(self) -> &'static [u8] {
        match self {
            Secret::MysqlRoot => b"Workbench: MySQL root password",
            Secret::Postgres => b"Workbench: PostgreSQL postgres password",
            Secret::MysqlApp => b"Workbench: MySQL user of Workbench",
            Secret::PostgresApp => b"Workbench: PostgreSQL user of Workbench",
        }
    }

    /// `data\secrets\<file>`.
    pub fn path(self, layout: &Layout) -> PathBuf {
        layout.secrets_dir().join(self.file())
    }
}

/// A password in memory, overwritten with zeros when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(Vec<u8>);

impl Password {
    pub fn new(text: String) -> Password {
        Password(text.into_bytes())
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Drop for Password {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(***)")
    }
}

/// `data\secrets\mysql-root.dpapi`.
pub fn mysql_root_path(layout: &Layout) -> PathBuf {
    Secret::MysqlRoot.path(layout)
}

/// Remembers the MySQL root password on this PC (DPAPI of the user).
pub fn remember(layout: &Layout, pw: &Password) -> Result<()> {
    remember_for(layout, Secret::MysqlRoot, pw)
}

/// The remembered MySQL root password, if any.
pub fn recall(layout: &Layout) -> Result<Option<Password>> {
    recall_for(layout, Secret::MysqlRoot)
}

/// True when the MySQL root password is remembered.
pub fn is_remembered(layout: &Layout) -> bool {
    is_remembered_for(layout, Secret::MysqlRoot)
}

/// Forgets the MySQL root password: the file is emptied, not deleted.
pub fn forget(layout: &Layout) -> Result<bool> {
    forget_for(layout, Secret::MysqlRoot)
}

/// Remembers a password on this PC (DPAPI of the user).
pub fn remember_for(layout: &Layout, which: Secret, pw: &Password) -> Result<()> {
    let blob = winapi::dpapi_protect(&pw.0, which.entropy())?;
    download::write_replace(&which.path(layout), &blob)
}

/// A remembered password, if any.
pub fn recall_for(layout: &Layout, which: Secret) -> Result<Option<Password>> {
    let path = which.path(layout);
    let blob = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(&path, e)),
    };
    if blob.is_empty() {
        return Ok(None);
    }
    let bytes = winapi::dpapi_unprotect(&blob, which.entropy())?;
    match String::from_utf8(bytes) {
        Ok(s) => Ok(Some(Password::new(s))),
        Err(_) => Ok(None),
    }
}

/// True when a password is remembered.
pub fn is_remembered_for(layout: &Layout, which: Secret) -> bool {
    fs::metadata(which.path(layout)).is_ok_and(|m| m.len() > 0)
}

/// Forgets a password: the file is emptied, not deleted.
pub fn forget_for(layout: &Layout, which: Secret) -> Result<bool> {
    let had = is_remembered_for(layout, which);
    if which.path(layout).exists() {
        download::write_replace(&which.path(layout), b"")?;
    }
    Ok(had)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    #[test]
    fn remember_recall_and_forget() {
        let t = TestDir::new("secret");
        let l = t.layout();
        assert!(recall(&l).unwrap().is_none());
        remember(&l, &Password::new("pa ss".into())).unwrap();
        assert!(is_remembered(&l));
        let raw = fs::read(mysql_root_path(&l)).unwrap();
        assert!(!raw.windows(5).any(|w| w == b"pa ss"), "not in plain text");
        assert_eq!(recall(&l).unwrap().unwrap().as_str(), "pa ss");
        assert!(forget(&l).unwrap());
        assert!(mysql_root_path(&l).exists(), "emptied, not deleted");
        assert!(recall(&l).unwrap().is_none());
        assert_eq!(format!("{:?}", Password::new("x".into())), "Password(***)");
        // The PostgreSQL password is apart, with its own entropy.
        remember_for(&l, Secret::Postgres, &Password::new("pg-pass-1".into())).unwrap();
        assert!(!is_remembered(&l));
        assert_eq!(
            recall_for(&l, Secret::Postgres).unwrap().unwrap().as_str(),
            "pg-pass-1"
        );
        let blob = fs::read(Secret::Postgres.path(&l)).unwrap();
        assert!(winapi::dpapi_unprotect(&blob, Secret::MysqlRoot.entropy()).is_err());
    }
}

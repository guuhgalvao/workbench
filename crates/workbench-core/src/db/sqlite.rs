//! The SQLite files of the projects (phase 21): the group "SQLite" of the
//! screen "Bancos" and `wb db … sqlite`.
//!
//! - [`list`] reads only the 100-byte header: `sqlite3` is never run to
//!   list (opening a database may apply and delete its `-wal`);
//! - [`backup`] (`VACUUM INTO`) and [`export`] (`.dump`) open the file
//!   read-only;
//! - [`import`] runs the `.sql` on a copy, with `-safe`, and only a copy
//!   that passes `integrity_check` takes the place of the file;
//! - [`empty`] and [`delete`] send the file and its `-wal`, `-shm` and
//!   `-journal` to the Recycle Bin together, after a backup by default.
//!
//! Only a file inside the folder of its project (junctions and `..`
//! resolved) is ever written. Nothing of the content of a table is shown:
//! the messages of `sqlite3` are cut down to the line and the kind of error.

mod actions;
mod files;
mod script;

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;

pub use actions::*;
pub(crate) use files::env_file_inside;
pub use files::*;
pub use script::*;

use std::fs::{self, File};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::php::profile::Profile;
use crate::php::version::PhpVersion;
use crate::tools;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// One run of `sqlite3`.
pub struct Call<'a> {
    pub db: &'a Path,
    /// Options besides `-batch -bail -init <empty file>`.
    pub flags: &'a [&'a str],
    /// The SQL or dot command after the database (only Workbench's own).
    pub command: Option<&'a str>,
    /// A script given to the standard input.
    pub stdin: Option<File>,
    /// Where the output goes (kept in the reply when `None`).
    pub stdout: Option<File>,
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// The `sqlite3` Workbench runs; the tests use a fake one.
pub trait Shell {
    fn run(&self, call: Call<'_>) -> Result<Reply>;
}

/// `bin\sqlite\current\sqlite3.exe`, by its full path.
pub struct RealShell {
    exe: PathBuf,
    /// `tmp\sqlite`: the `HOME` of the process and its empty init file, so
    /// the `.sqliterc` of the user is never read.
    home: PathBuf,
}

impl RealShell {
    pub fn new(layout: &Layout) -> Result<RealShell> {
        let exe = tools::sqlite::exe(layout)?.ok_or_else(|| Error::Sqlite {
            name: "SQLite".into(),
            message: "not installed: wb sqlite install latest --apply".into(),
        })?;
        RealShell::with_exe(layout, exe)
    }

    pub fn with_exe(layout: &Layout, exe: PathBuf) -> Result<RealShell> {
        let home = layout.tmp_dir().join("sqlite");
        fs::create_dir_all(&home).map_err(|e| Error::io(&home, e))?;
        let init = home.join("empty.sqliterc");
        fs::write(&init, b"").map_err(|e| Error::io(&init, e))?;
        Ok(RealShell { exe, home })
    }
}

impl Shell for RealShell {
    fn run(&self, call: Call<'_>) -> Result<Reply> {
        let mut cmd = Command::new(&self.exe);
        cmd.args(["-batch", "-bail", "-init"])
            .arg(self.home.join("empty.sqliterc"))
            .args(call.flags)
            .arg(call.db)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(call.stdin.map_or_else(Stdio::null, Stdio::from))
            .stdout(call.stdout.map_or_else(Stdio::piped, Stdio::from))
            .stderr(Stdio::piped());
        if let Some(c) = call.command {
            cmd.arg(c);
        }
        let out = cmd.output().map_err(|e| Error::io(&self.exe, e))?;
        Ok(Reply {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

/// `pdo_sqlite` and `sqlite3` in a build: those its effective profile does
/// not turn on, and those turned on whose DLL is not there.
pub fn php_extensions(effective: &Profile, build: &Path) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut off = Vec::new();
    let mut missing = Vec::new();
    for name in ["pdo_sqlite", "sqlite3"] {
        if !effective
            .extensions
            .iter()
            .any(|x| x.eq_ignore_ascii_case(name))
        {
            off.push(name);
        } else if !build.join(format!("ext\\php_{name}.dll")).is_file() {
            missing.push(name);
        }
    }
    (off, missing)
}

/// How to turn `name` on in a build: in the build itself when the profile has
/// it (an override turns it off), else in the profile.
pub fn turn_on_command(base: &Profile, version: &PhpVersion, name: &str) -> String {
    if base.extensions.iter().any(|x| x.eq_ignore_ascii_case(name)) {
        format!("wb php ext {version} on {name} --apply")
    } else {
        format!("wb php profile ext add {name} --all --apply")
    }
}

/// What is left of an error of `sqlite3` once everything that may carry data
/// of the script or of a table is gone: the kind, the line and the messages
/// that only name the schema.
pub fn safe_error(stderr: &str) -> String {
    const KNOWN: [&str; 9] = [
        "constraint failed",
        "database is locked",
        "database table is locked",
        "attempt to write a readonly database",
        "database or disk is full",
        "database disk image is malformed",
        "file is not a database",
        "not authorized",
        "in safe mode",
    ];
    let Some(line) = stderr
        .lines()
        .map(str::trim)
        .find(|l| l.contains("rror") || l.contains("in safe mode"))
    else {
        return "sqlite3 failed".into();
    };
    let (head, rest) = line.split_once(": ").unwrap_or((line, ""));
    // `Parse error near line 3`, `Runtime error`, `line 2`: no data there.
    let head = if head.len() <= 40 && !head.contains(['"', '\'']) {
        head
    } else {
        "error"
    };
    match KNOWN.iter().find(|k| rest.contains(**k)) {
        // `not authorized to use function: x` and the like name no data.
        Some(_) if !rest.contains(['"', '\'']) => format!("{head}: {rest}"),
        Some(k) => format!("{head}: {k}"),
        None => format!("{head}: SQL error"),
    }
}

//! The fixed launchers of `bin\yarn`: `yarn.cmd` and `yarnpkg.cmd` (cmd and
//! PowerShell) and `yarn` (the shell of Git Bash). They run
//! `bin\wb\wb.exe yarn exec`, which picks the version ([`super::plan_run`]),
//! refuses `self-update` and returns the exit code of Yarn.

use std::fs;

use serde::Serialize;

use super::*;
use crate::install::download::write_replace;

/// A line of every launcher that says whose they are.
pub const MARKER: &str = "Managed by Workbench";

/// A `.cmd` launcher, with CRLF line ends. `"%~dp0."` and not `"%~dp0"`:
/// the folder ends with a backslash, which would escape the closing quote.
pub fn cmd_text() -> String {
    let lines = [
        "@echo off".to_string(),
        format!(":: {MARKER} (wb yarn): rewritten by Workbench, do not edit."),
        "\"%~dp0..\\wb\\wb.exe\" yarn exec --dir \"%~dp0.\" -- %*".into(),
    ];
    let mut s = lines.join("\r\n");
    s.push_str("\r\n");
    s
}

/// `yarn` (a `sh` script, LF line ends).
pub fn sh_text() -> String {
    format!(
        "#!/bin/sh\n\
         # {MARKER} (wb yarn): rewritten by Workbench, do not edit.\n\
         dir=$(cd \"${{0%[/\\\\]*}}\" > /dev/null; pwd)\n\
         exec \"$dir/../wb/wb.exe\" yarn exec --dir \"$dir\" -- \"$@\"\n"
    )
}

/// The three launchers and what each must contain.
pub fn launcher_files(layout: &Layout) -> [(PathBuf, String); 3] {
    let dir = layout.yarn_dir();
    [
        (dir.join("yarn.cmd"), cmd_text()),
        (dir.join("yarnpkg.cmd"), cmd_text()),
        (dir.join("yarn"), sh_text()),
    ]
}

/// The state of the launchers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LauncherState {
    /// All are what Workbench writes.
    Ours,
    /// One is missing.
    Missing,
    /// One is something else (an older text of ours, or a file of the user).
    Other,
}

/// See [`LauncherState`].
pub fn launcher_state(layout: &Layout) -> LauncherState {
    let mut missing = false;
    for (path, text) in launcher_files(layout) {
        match fs::read_to_string(&path) {
            Ok(t) if t == text => {}
            Ok(_) => return LauncherState::Other,
            Err(_) => missing = true,
        }
    }
    if missing {
        LauncherState::Missing
    } else {
        LauncherState::Ours
    }
}

fn is_managed(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|t| t.contains(MARKER))
}

/// Writes the launchers when a version is installed, backing up first, in
/// `data\backup\<ts>-yarn`, any file that is not ours. Returns the names
/// written.
pub fn ensure_launchers(layout: &Layout) -> Result<Vec<String>> {
    let any = tools::discover(layout, Tool::Yarn).is_ok_and(|f| !f.installs.is_empty());
    if !any {
        return Ok(Vec::new());
    }
    let mut written = Vec::new();
    let mut backup: Option<PathBuf> = None;
    for (path, text) in launcher_files(layout) {
        let existing = fs::read_to_string(&path).ok();
        if existing.as_deref() == Some(text.as_str()) {
            continue;
        }
        if path.is_file() && !is_managed(&path) {
            let dir = match &backup {
                Some(d) => d.clone(),
                None => {
                    let d = layout.new_backup_dir("yarn");
                    fs::create_dir_all(&d).map_err(|e| Error::io(&d, e))?;
                    backup = Some(d.clone());
                    d
                }
            };
            let to = dir.join(path.file_name().expect("launcher name"));
            fs::copy(&path, &to).map_err(|e| Error::io(&to, e))?;
        }
        write_replace(&path, text.as_bytes())?;
        written.push(
            path.file_name()
                .expect("launcher name")
                .to_string_lossy()
                .into_owned(),
        );
    }
    Ok(written)
}

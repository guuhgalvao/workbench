//! The fixed launchers of `bin\composer`: `composer.bat` (cmd and
//! PowerShell) and `composer` (the shell of Git Bash). They run the `php`
//! of the PATH (the active PHP) with `current\composer.phar`, and refuse
//! `self-update`: the version is switched by Workbench, never by Composer.

use std::fs;

use serde::Serialize;

use super::*;
use crate::install::download::write_replace;

/// A line of both launchers that says whose they are.
pub const MARKER: &str = "Managed by Workbench";

/// What the launchers say to a `self-update`.
pub const REFUSAL: &str =
    "Composer is managed by Workbench: use \"wb composer update\" to change versions.";

/// The commands the launchers refuse (Composer has no setting that turns
/// them off; Symfony Console also takes abbreviations, which the Doctor
/// catches by comparing the phar with the manifest).
pub const REFUSED: [&str; 3] = ["self-update", "selfupdate", "self-upgrade"];

/// `composer.bat`, with CRLF line ends.
pub fn bat_text() -> String {
    let lines = [
        "@echo OFF".to_string(),
        format!(":: {MARKER} (wb composer): rewritten when the version changes, do not edit."),
        "setlocal DISABLEDELAYEDEXPANSION".into(),
        "if /I \"%~1\"==\"self-update\" goto managed".into(),
        "if /I \"%~1\"==\"selfupdate\" goto managed".into(),
        "if /I \"%~1\"==\"self-upgrade\" goto managed".into(),
        "php \"%~dp0current\\composer.phar\" %*".into(),
        "exit /b %ERRORLEVEL%".into(),
        ":managed".into(),
        format!("echo {REFUSAL} 1>&2"),
        "exit /b 1".into(),
    ];
    let mut s = lines.join("\r\n");
    s.push_str("\r\n");
    s
}

/// `composer` (a `sh` script, LF line ends).
pub fn sh_text() -> String {
    format!(
        "#!/bin/sh\n\
         # {MARKER} (wb composer): rewritten when the version changes, do not edit.\n\
         dir=$(cd \"${{0%[/\\\\]*}}\" > /dev/null; pwd)\n\
         case \"$1\" in\n\
         \x20 self-update|selfupdate|self-upgrade)\n\
         \x20   echo '{REFUSAL}' >&2\n\
         \x20   exit 1\n\
         \x20   ;;\n\
         esac\n\
         if [ -d /proc/cygdrive ]; then\n\
         \x20   case $(which php) in\n\
         \x20       $(readlink -n /proc/cygdrive)/*)\n\
         \x20           # Cygwin with a Windows php: translate the path.\n\
         \x20           dir=$(cygpath -m \"$dir\")\n\
         \x20           ;;\n\
         \x20   esac\n\
         fi\n\
         php \"${{dir}}/current/composer.phar\" \"$@\"\n"
    )
}

/// The two launchers and what each must contain.
pub fn launcher_files(layout: &Layout) -> [(PathBuf, String); 2] {
    [
        (layout.composer_dir().join("composer.bat"), bat_text()),
        (layout.composer_dir().join("composer"), sh_text()),
    ]
}

/// The state of the launchers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LauncherState {
    /// Both are what Workbench writes.
    Ours,
    /// One is missing.
    Missing,
    /// One is something else (the launchers of Composer's installer, or an
    /// older text of ours).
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

/// Writes the launchers when `current` has a phar, backing up first, in
/// `data\backup\<ts>-composer`, any file that is not ours. Returns the
/// names written. Nothing is written without an active version: the
/// launchers of before keep running the loose phar.
pub fn ensure_launchers(layout: &Layout) -> Result<Vec<String>> {
    let current = Tool::Composer.current_link(layout).join(SPEC.exe);
    if !current.is_file() {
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
                    let d = layout.new_backup_dir("composer");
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

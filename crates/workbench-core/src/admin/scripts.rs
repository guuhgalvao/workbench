//! The elevated scripts, embedded. Each one is standalone: no `_common.ps1`,
//! only ASCII, simulation by default, `-Apply` and `-Undo`, and it runs by
//! hand too (`wb admin script <id> --out <folder>`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// One embedded script.
#[derive(Debug, Clone, Copy)]
pub struct Script {
    /// The id of the action that runs it (`wb admin list`).
    pub id: &'static str,
    /// The file name it is written with.
    pub file: &'static str,
    pub text: &'static str,
}

macro_rules! embed {
    ($id:literal, $file:literal, $path:literal) => {
        Script {
            id: $id,
            file: $file,
            text: include_str!(concat!("../../../../scripts/", $path)),
        }
    };
}

/// Every script, in the order the interface lists them.
pub const SCRIPTS: &[Script] = &[
    embed!("dns-rule", "dns-ADMIN.ps1", "phase10/dns-ADMIN.ps1"),
    embed!("hosts", "hosts-ADMIN.ps1", "phase9/hosts-ADMIN.ps1"),
    embed!(
        "system-path-php",
        "system-path-php-ADMIN.ps1",
        "phase23/system-path-php-ADMIN.ps1"
    ),
    embed!(
        "nvm-system",
        "nvm-system-ADMIN.ps1",
        "phase7/nvm-system-ADMIN.ps1"
    ),
    embed!(
        "git-system",
        "git-system-ADMIN.ps1",
        "phase18/git-system-ADMIN.ps1"
    ),
    embed!(
        "ssh-agent",
        "ssh-agent-ADMIN.ps1",
        "phase18/ssh-agent-ADMIN.ps1"
    ),
    embed!(
        "yarn-system",
        "yarn-system-ADMIN.ps1",
        "phase19/yarn-system-ADMIN.ps1"
    ),
    embed!(
        "java-system",
        "java-system-ADMIN.ps1",
        "phase20/java-system-ADMIN.ps1"
    ),
    embed!(
        "pg-service",
        "pg-service-ADMIN.ps1",
        "phase12/pg-service-ADMIN.ps1"
    ),
    embed!(
        "windows-service",
        "windows-service-ADMIN.ps1",
        "phase22/windows-service-ADMIN.ps1"
    ),
    embed!(
        "cli-system",
        "cli-system-ADMIN.ps1",
        "phase25/cli-system-ADMIN.ps1"
    ),
];

/// Writes a script to `dir` (made when missing), with CRLF. Never replaces a
/// file.
pub fn save_script(script: &Script, dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let path = dir.join(script.file);
    let text = script.text.replace("\r\n", "\n").replace('\n', "\r\n");
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| Error::io(&path, e))?;
    f.write_all(text.as_bytes())
        .map_err(|e| Error::io(&path, e))?;
    Ok(path)
}

/// The script of an action id.
pub fn script(id: &str) -> Option<&'static Script> {
    SCRIPTS.iter().find(|s| s.id == id)
}

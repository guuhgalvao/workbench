//! The SSH keys in `<home>\.ssh`: listed from the `.pub` files only, a new
//! `ed25519` made by `ssh-keygen` in a console of its own, the public key
//! copied, the key added to the agent of Windows.
//!
//! A private key is never opened, shown, copied or logged: it is only asked
//! whether the file exists (its metadata), and its path is handed to
//! `ssh-add`. The passphrase is typed in the `ssh-keygen` (or `ssh-add`)
//! console and never passes through Workbench.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use super::GitEnv;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::exec::Runner;

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// A key pair as far as the public half says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKey {
    /// The file name without `.pub`.
    pub name: String,
    pub public_path: PathBuf,
    /// `ssh-ed25519`, `ssh-rsa`…
    pub kind: String,
    pub comment: String,
    /// `SHA256:…` from `ssh-keygen -lf`.
    pub fingerprint: Option<String>,
    /// The private file is there (only its existence is checked).
    pub private_exists: bool,
}

/// `ssh-keygen.exe` of the Git of Workbench (`usr\bin`).
pub fn keygen_exe(layout: &Layout) -> PathBuf {
    layout
        .git_cmd_dir()
        .parent()
        .unwrap_or(Path::new(""))
        .join("usr")
        .join("bin")
        .join("ssh-keygen.exe")
}

/// The OpenSSH that comes with Windows (`System32\OpenSSH`).
pub fn windows_ssh_dir() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join("OpenSSH")
}

fn bad(what: &str, message: impl Into<String>) -> Error {
    Error::BadData {
        what: what.to_string(),
        message: message.into(),
    }
}

/// A file name for a key: letters, digits, `_`, `-` and `.`, not ending in
/// `.pub`.
pub fn valid_key_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !name.to_ascii_lowercase().ends_with(".pub");
    if ok {
        Ok(())
    } else {
        Err(bad(
            name,
            "a key name is letters, digits, _, - and . (up to 64), and does not end in .pub",
        ))
    }
}

/// `ssh-ed25519 AAAA… comment` → the type and the comment.
fn parse_public(text: &str) -> Option<(String, String)> {
    let line = text.lines().find(|l| !l.trim().is_empty())?;
    let mut parts = line.split_whitespace();
    let kind = parts.next()?.to_string();
    if !(kind.starts_with("ssh-") || kind.starts_with("ecdsa-") || kind.starts_with("sk-")) {
        return None;
    }
    parts.next()?;
    Some((kind, parts.collect::<Vec<_>>().join(" ")))
}

/// `256 SHA256:abc… comment (ED25519)` → `SHA256:abc…`.
fn parse_fingerprint(out: &str) -> Option<String> {
    out.split_whitespace()
        .find(|w| w.starts_with("SHA256:") || w.starts_with("MD5:"))
        .map(str::to_string)
}

/// The keys of `.ssh`, from the `.pub` files (and `ssh-keygen -lf` on each).
pub fn list_keys(runner: &dyn Runner, env: &GitEnv, keygen: &Path) -> Result<Vec<SshKey>> {
    let dir = env.ssh_dir();
    let read = match fs::read_dir(&dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(&dir, e)),
    };
    let mut keys = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(name) = file.strip_suffix(".pub") else {
            continue;
        };
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Some((kind, comment)) = parse_public(&text) else {
            continue;
        };
        let fingerprint = runner
            .run(
                keygen,
                &["-lf".to_string(), path.to_string_lossy().into_owned()],
                &env.command_env(),
            )
            .ok()
            .filter(|o| o.code == 0)
            .and_then(|o| parse_fingerprint(&o.stdout));
        keys.push(SshKey {
            name: name.to_string(),
            // Only the metadata of the private file: it is not opened.
            private_exists: fs::metadata(dir.join(name)).is_ok_and(|m| m.is_file()),
            public_path: path,
            kind,
            comment,
            fingerprint,
        });
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(keys)
}

/// The text of `<name>.pub`, to copy. Only a public file is read.
pub fn read_public(env: &GitEnv, name: &str) -> Result<String> {
    valid_key_name(name)?;
    let path = env.ssh_dir().join(format!("{name}.pub"));
    let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    parse_public(&text).ok_or_else(|| bad(name, "not a public key"))?;
    Ok(text.trim().to_string())
}

/// A key to generate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewKey {
    pub name: String,
    pub path: PathBuf,
    pub public_path: PathBuf,
    pub comment: String,
    /// The `ssh-keygen` arguments (never `-N`: the passphrase is typed in its
    /// own console).
    pub args: Vec<String>,
}

/// Plans an `ed25519` key. Refused when `<name>` or `<name>.pub` exists.
pub fn plan_new_key(env: &GitEnv, name: &str, comment: &str) -> Result<NewKey> {
    valid_key_name(name)?;
    let comment = comment.trim();
    if comment.is_empty() || comment.len() > 200 || comment.chars().any(|c| c.is_control()) {
        return Err(bad(
            "the comment",
            "one line of plain text, up to 200 characters",
        ));
    }
    if comment.starts_with('-') {
        return Err(bad("the comment", "cannot start with -"));
    }
    let dir = env.ssh_dir();
    env.guard(&dir)?;
    let path = dir.join(name);
    let public_path = dir.join(format!("{name}.pub"));
    for p in [&path, &public_path] {
        if fs::symlink_metadata(p).is_ok() {
            return Err(bad(
                &p.display().to_string(),
                "already exists: Workbench never overwrites a key (choose another name)",
            ));
        }
    }
    Ok(NewKey {
        name: name.to_string(),
        args: vec![
            "-t".into(),
            "ed25519".into(),
            "-C".into(),
            comment.to_string(),
            "-f".into(),
            path.to_string_lossy().into_owned(),
        ],
        path,
        public_path,
        comment: comment.to_string(),
    })
}

/// Runs `exe` on a console the user types in. `new_console` gives it a window
/// of its own (the app, which has none); without it the program uses the
/// console of the caller (the CLI).
fn run_on_console(exe: &Path, args: &[String], env: &GitEnv, new_console: bool) -> Result<i32> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    for (k, v) in env.command_env() {
        cmd.env(k, v);
    }
    if new_console {
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    let status = cmd.status().map_err(|e| Error::io(exe, e))?;
    Ok(status.code().unwrap_or(-1))
}

/// Generates the key with `ssh-keygen`, asking for the passphrase in its own
/// console. Checks again that nothing is in the way right before. Returns
/// whether the key exists afterwards.
pub fn generate(env: &GitEnv, keygen: &Path, key: &NewKey, new_console: bool) -> Result<bool> {
    // Nothing may have appeared since the plan.
    plan_new_key(env, &key.name, &key.comment)?;
    let dir = env.ssh_dir();
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    run_on_console(keygen, &key.args, env, new_console)?;
    Ok(key.public_path.is_file())
}

/// The agent of Windows (`ssh-agent` service).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    /// `System32\OpenSSH\ssh-add.exe` is there.
    pub installed: bool,
    pub running: bool,
    pub automatic: bool,
}

pub fn agent_status() -> AgentStatus {
    let svc = crate::platform::winproc::windows_services("ssh-agent")
        .ok()
        .and_then(|v| {
            v.into_iter()
                .find(|s| s.name.eq_ignore_ascii_case("ssh-agent"))
        });
    AgentStatus {
        installed: windows_ssh_dir().join("ssh-add.exe").is_file(),
        running: svc.as_ref().is_some_and(|s| s.running),
        automatic: svc.as_ref().is_some_and(|s| s.automatic),
    }
}

/// Adds a key to the agent of Windows (`System32\OpenSSH\ssh-add.exe`, whose
/// agent is the one `core.sshCommand` uses), in a console for the passphrase.
/// The path of the private file is only handed over, not opened.
pub fn add_to_agent(env: &GitEnv, name: &str, new_console: bool) -> Result<i32> {
    valid_key_name(name)?;
    let private = env.ssh_dir().join(name);
    if !fs::metadata(&private).is_ok_and(|m| m.is_file()) {
        return Err(bad(name, "there is no private key with this name"));
    }
    let status = agent_status();
    if !status.installed || !status.running {
        return Err(bad(
            "ssh-agent",
            "the ssh-agent service of Windows is not running (wb admin run ssh-agent --apply turns it on; Windows asks for administrator)",
        ));
    }
    let exe = windows_ssh_dir().join("ssh-add.exe");
    run_on_console(
        &exe,
        &[private.to_string_lossy().into_owned()],
        env,
        new_console,
    )
}

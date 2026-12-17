//! `etc\git\gitconfig`: the system-level Git configuration of Workbench.
//!
//! It lives outside the version folder and every installed Git includes it
//! (see [`super::include_text`]), so it survives an update. It is seeded once,
//! from the choices the Git for Windows installer left in
//! `Program Files\Git\etc\gitconfig` (when that Git is still there) and a few
//! defaults, after the diff is shown and with the existing file backed up.
//! Nothing here touches `%USERPROFILE%`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::util::textdiff::{self, Hunk};

/// The settings taken from the Git for Windows installer, in this order:
/// (section, key). `http.sslCAInfo` and `http.sslBackend` are not among them:
/// the Workbench Git always uses `schannel`, the certificate store of
/// Windows, where its CA already is.
pub const MIGRATED: [(&str, &str); 4] = [
    ("core", "autocrlf"),
    ("core", "editor"),
    ("init", "defaultBranch"),
    ("pull", "rebase"),
];

/// What [`plan`] will write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemConfigPlan {
    pub path: PathBuf,
    /// The file is already there (nothing is seeded over it).
    pub exists: bool,
    pub current: String,
    pub new: String,
    pub hunks: Vec<Hunk>,
    /// The system Git whose choices were read, when there is one.
    pub from: Option<PathBuf>,
    /// `key = value` read from it and kept.
    pub migrated: Vec<(String, String)>,
    /// `data\backup\<ts>-git-config` (made when applied and the file exists).
    pub backup: PathBuf,
}

impl SystemConfigPlan {
    /// Nothing to write.
    pub fn is_noop(&self) -> bool {
        self.exists || self.current == self.new
    }
}

/// `Program Files\Git\etc\gitconfig`, where the installer's choices are.
pub fn system_git_config() -> Option<PathBuf> {
    let pf = std::env::var_os("ProgramFiles")?;
    let p = PathBuf::from(pf).join(r"Git\etc\gitconfig");
    p.is_file().then_some(p)
}

/// `section.key = value` pairs of a Git config text, section and key as
/// written (compared without case by the callers). Subsections are skipped.
fn read_pairs(text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut section: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest.split(']').next().unwrap_or("").trim();
            // `[credential "https://x"]` has a subsection: not read here.
            section = (!name.contains(char::is_whitespace) && !name.contains('"'))
                .then(|| name.to_string());
            continue;
        }
        let Some(s) = &section else { continue };
        if let Some((k, v)) = line.split_once('=') {
            out.push((s.clone(), k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

/// The text of `etc\git\gitconfig` for the choices read (`(section, key,
/// value)`, grouped by section in the order of [`MIGRATED`]).
fn render(pairs: &[(String, String, String)]) -> String {
    let mut s = String::from(
        "# The system-level Git configuration of Workbench (included by every installed Git).\n\
         # It survives Git updates. Change it in the Git page or with `wb git`.\n",
    );
    let mut sections: Vec<&str> = Vec::new();
    for (sec, _, _) in pairs {
        if !sections.contains(&sec.as_str()) {
            sections.push(sec);
        }
    }
    for sec in sections {
        s.push_str(&format!("[{sec}]\n"));
        for (_, k, v) in pairs.iter().filter(|p| p.0 == sec) {
            if v.is_empty() {
                s.push_str(&format!("\t{k} =\n"));
            } else {
                s.push_str(&format!("\t{k} = {v}\n"));
            }
        }
    }
    s
}

/// Plans seeding `etc\git\gitconfig`. `source` is the `etc\gitconfig` of the
/// Git whose installer choices are kept (see [`system_git_config`]); without
/// one only the defaults are written. Reads only.
pub fn plan(layout: &Layout, source: Option<&Path>) -> Result<SystemConfigPlan> {
    let path = layout.git_config();
    let exists = path.is_file();
    let current = if exists {
        fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?
    } else {
        String::new()
    };
    let from_text = match source {
        Some(p) => Some((p, fs::read_to_string(p).map_err(|e| Error::io(p, e))?)),
        None => None,
    };
    let theirs = from_text
        .as_ref()
        .map(|(_, t)| read_pairs(t))
        .unwrap_or_default();
    let mut pairs: Vec<(String, String, String)> = Vec::new();
    let mut migrated = Vec::new();
    for (sec, key) in MIGRATED {
        let found = theirs
            .iter()
            .rev()
            .find(|(s, k, _)| s.eq_ignore_ascii_case(sec) && k.eq_ignore_ascii_case(key));
        let value = match (found, (sec, key)) {
            (Some((_, _, v)), _) => {
                migrated.push((format!("{sec}.{key}"), v.clone()));
                Some(v.clone())
            }
            // The defaults the installer would have chosen.
            (None, ("core", "autocrlf")) => Some("true".to_string()),

            (None, _) => None,
        };
        if let Some(v) = value {
            pairs.push((sec.to_string(), key.to_string(), v));
        }
    }
    pairs.push(("http".into(), "sslBackend".into(), "schannel".into()));
    // Credentials: the Git Credential Manager. The empty value first clears
    // the helper the portable package sets, so only one runs.
    pairs.push(("credential".into(), "helper".into(), String::new()));
    pairs.push(("credential".into(), "helper".into(), "manager".into()));
    let new = if exists {
        current.clone()
    } else {
        render(&pairs)
    };
    Ok(SystemConfigPlan {
        path,
        exists,
        hunks: textdiff::hunks(&current, &new, 3),
        current,
        new,
        from: from_text.map(|(p, _)| p.to_path_buf()),
        migrated,
        backup: layout.new_backup_dir("git-config"),
    })
}

/// Writes the planned file. An existing file is never replaced here (the plan
/// is a no-op then); the backup is for a file that appeared since the plan.
pub fn apply(layout: &Layout, plan: &SystemConfigPlan) -> Result<()> {
    if plan.is_noop() {
        return Ok(());
    }
    let path = layout.git_config();
    if path.is_file() {
        let now = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        if now != plan.current {
            return Err(Error::BadData {
                what: path.display().to_string(),
                message: "the file changed after the plan; plan again".into(),
            });
        }
        fs::create_dir_all(&plan.backup).map_err(|e| Error::io(&plan.backup, e))?;
        let to = plan.backup.join("gitconfig");
        fs::copy(&path, &to).map_err(|e| Error::io(&to, e))?;
    }
    crate::install::download::write_replace(&path, plan.new.as_bytes())
}

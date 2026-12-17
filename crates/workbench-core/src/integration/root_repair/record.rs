//! `data\root.json`: where this root was when it was integrated, and on which
//! PC and user (phase 23). It is what tells a moved or copied root apart.
//! Nothing here writes the registry.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;
use crate::platform::env::{self, EnvKey};
use crate::platform::winapi;
use crate::root;

use super::text::same_path;

/// `data\root.json`.
pub fn record_path(layout: &Layout) -> PathBuf {
    layout.data_dir().join("root.json")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub schema_version: u32,
    pub path: PathBuf,
    /// Hash of the `MachineGuid`.
    pub machine: String,
    /// Hash of the SID of the user.
    pub user: String,
}

/// The PC and the user, as hashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub machine: String,
    pub user: String,
}

fn hash(bytes: &[u8]) -> String {
    crate::util::hex(&Sha256::digest(bytes))
}

impl Identity {
    /// Reads `HKLM` (the `MachineGuid`) and the token of the process. A value
    /// that cannot be read is empty, and an empty value matches anything.
    pub fn current() -> Self {
        Identity {
            machine: winapi::machine_guid()
                .map(|g| hash(g.as_bytes()))
                .unwrap_or_default(),
            user: winapi::user_sid().map(|s| hash(&s)).unwrap_or_default(),
        }
    }

    fn differs(&self, r: &Record) -> bool {
        let other = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && a != b;
        other(&self.machine, &r.machine) || other(&self.user, &r.user)
    }
}

pub fn read_record(layout: &Layout) -> Option<Record> {
    let text = fs::read_to_string(record_path(layout)).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn write_record(layout: &Layout, id: &Identity) -> Result<()> {
    let path = record_path(layout);
    let record = Record {
        schema_version: 1,
        // The long names: what the generated files (Nginx) use.
        path: winapi::long_path(&layout.root),
        machine: id.machine.clone(),
        user: id.user.clone(),
    };
    let text = serde_json::to_string_pretty(&record).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    download::write_replace(&path, format!("{text}\n").as_bytes())
}

/// How this root compares with the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Status {
    /// No record.
    Unknown,
    Same,
    /// The path changed and the old folder is not a root.
    Moved {
        from: PathBuf,
    },
    /// The path changed and the old folder is still a root.
    Copied {
        from: PathBuf,
    },
    /// Another PC or another user; `from` when the path changed too.
    OtherPc {
        from: Option<PathBuf>,
    },
}

impl Status {
    /// The place the files of this root still name.
    pub fn from(&self) -> Option<&Path> {
        match self {
            Status::Moved { from } | Status::Copied { from } => Some(from),
            Status::OtherPc { from } => from.as_deref(),
            _ => None,
        }
    }
}

pub fn status(layout: &Layout, id: &Identity) -> Status {
    let Some(r) = read_record(layout) else {
        return Status::Unknown;
    };
    let here = winapi::long_path(&layout.root);
    let from = (!same_path(&r.path, &here)).then(|| r.path.clone());
    if id.differs(&r) {
        return Status::OtherPc { from };
    }
    match from {
        None => Status::Same,
        Some(from) if root::is_root(&from) => Status::Copied { from },
        Some(from) => Status::Moved { from },
    }
}

/// The root integrated for this user: the one of the first `<root>\bin\wb`
/// in the `PATH` that has a `wb.exe`.
pub fn integrated_root(user: &EnvKey) -> Option<PathBuf> {
    let entries = env::read_path(user).ok()?.entries();
    entries.iter().find_map(|e| {
        let dir = Path::new(e.trim().trim_end_matches('\\'));
        let wb = dir.file_name()?.eq_ignore_ascii_case("wb");
        let bin = dir.parent()?.file_name()?.eq_ignore_ascii_case("bin");
        (wb && bin && dir.join("wb.exe").is_file())
            .then(|| dir.parent()?.parent().map(Path::to_path_buf))?
    })
}

/// The record of a root just integrated. A root that still names another
/// place keeps its record: only the repair moves it.
pub fn record_after_integrate(layout: &Layout) -> Result<()> {
    let id = Identity::current();
    if matches!(status(layout, &id), Status::Unknown | Status::Same) {
        write_record(layout, &id)?;
    }
    Ok(())
}

/// Writes the record of a root from before the records, only when it is the
/// integrated one: a copy of it never stamps itself as the original.
pub fn record_if_integrated(layout: &Layout, user: &EnvKey) -> Result<bool> {
    if read_record(layout).is_some()
        || !integrated_root(user).is_some_and(|r| same_path(&r, &layout.root))
    {
        return Ok(false);
    }
    write_record(layout, &Identity::current())?;
    Ok(true)
}

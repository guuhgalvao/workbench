//! The journal of a setup (`tmp\staging\setup.json`), to resume or discard
//! it, and the lasting mark of a configured root. No password is kept here.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::*;
use crate::appsettings;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::tools::Tool;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub step: Step,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    pub request: Request,
    pub started: String,
    #[serde(default)]
    pub done: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<Failure>,
    #[serde(default)]
    pub finished: bool,
    /// This setup made the data folder of MySQL ([`Step::MysqlRoot`]).
    #[serde(default)]
    pub mysql_made: bool,
}

pub fn journal_path(layout: &Layout) -> PathBuf {
    layout.staging_dir().join("setup.json")
}

/// The journal there is, if it can be read.
pub fn journal(layout: &Layout) -> Option<Journal> {
    let bytes = fs::read(journal_path(layout)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn save_journal(layout: &Layout, j: &Journal) -> Result<()> {
    let path = journal_path(layout);
    fs::create_dir_all(layout.staging_dir()).map_err(|e| Error::io(layout.staging_dir(), e))?;
    let text = serde_json::to_string_pretty(j).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    let new = path.with_extension("json.new");
    fs::write(&new, text).map_err(|e| Error::io(&new, e))?;
    fs::rename(&new, &path).map_err(|e| Error::io(&path, e))
}

/// Forgets a setup that stopped. What was installed stays.
pub fn discard(layout: &Layout) -> Result<()> {
    let path = journal_path(layout);
    match fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&path, e)),
        _ => Ok(()),
    }
}

/// True when anything is installed in `bin`.
fn anything_installed(layout: &Layout) -> bool {
    crate::php::discovery::discover(layout).is_ok_and(|d| !d.installs.is_empty())
        || Tool::ALL
            .into_iter()
            .any(|t| crate::tools::discover(layout, t).is_ok_and(|f| !f.installs.is_empty()))
}

/// The first run: a root that was never configured. Removing every version of
/// a configured root does not bring the assistant back.
pub fn needed(layout: &Layout) -> bool {
    !layout.data_dir().join("settings.json").exists()
        && !journal(layout).is_some_and(|j| j.finished)
        && !anything_installed(layout)
}

/// Marks the root as configured ("Pular" and "Pronto").
pub fn finish(layout: &Layout) -> Result<()> {
    if !layout.data_dir().join("settings.json").exists() {
        let settings = appsettings::load(layout)?;
        appsettings::save(layout, &settings)?;
    }
    Ok(())
}

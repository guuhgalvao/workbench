//! The journal of a project being created (`tmp\staging\new-<name>.json`),
//! to resume or discard it.

use super::*;

/// The database a job created (the password is not here).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedDb {
    pub engine: Engine,
    pub database: String,
    pub user: String,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub step: Step,
    pub message: String,
}

/// `tmp\staging\new-<name>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    pub request: Request,
    pub started: String,
    #[serde(default)]
    pub done: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<CreatedDb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<Failure>,
}

/// `tmp\staging\new-<name>`: where the project is built.
pub fn staging_dir(layout: &Layout, name: &str) -> PathBuf {
    layout.staging_dir().join(format!("new-{name}"))
}

/// `tmp\staging\new-<name>.json`.
pub fn journal_path(layout: &Layout, name: &str) -> PathBuf {
    layout.staging_dir().join(format!("new-{name}.json"))
}

/// The journal of a project being made (or left by a failure).
pub fn journal(layout: &Layout, name: &str) -> Option<Journal> {
    fs::read_to_string(journal_path(layout, name))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// The journals in `tmp\staging` (the jobs that failed, or that run).
pub fn journals(layout: &Layout) -> Vec<Journal> {
    let Ok(rd) = fs::read_dir(layout.staging_dir()) else {
        return Vec::new();
    };
    let mut out: Vec<Journal> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let name = n.strip_prefix("new-")?.strip_suffix(".json")?.to_string();
            journal(layout, &name)
        })
        .collect();
    out.sort_by(|a, b| a.request.name.cmp(&b.request.name));
    out
}

pub(super) fn save_journal(layout: &Layout, j: &Journal) -> Result<()> {
    let p = journal_path(layout, &j.request.name);
    let text = serde_json::to_string_pretty(j).expect("serializable");
    download::write_replace(&p, text.as_bytes())
}

/// Discards a job that failed: its staging folder and its journal go to
/// the Recycle Bin. The database it made stays (it is returned, to be
/// named): dropping it is a choice of the Bancos screen.
pub fn discard(
    layout: &Layout,
    trash: &dyn download::Trash,
    name: &str,
) -> Result<Option<CreatedDb>> {
    let j = journal(layout, name);
    let dir = staging_dir(layout, name);
    if dir.exists() {
        trash.trash(&dir)?;
    }
    let jp = journal_path(layout, name);
    if jp.exists() {
        trash.trash(&jp)?;
    }
    Ok(j.and_then(|j| j.database))
}

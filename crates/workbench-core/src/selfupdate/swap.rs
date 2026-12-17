//! The copy of the files in use and their replacement, one by one and in
//! place: the root always has a `Workbench.exe`. Each step looks at the hash
//! of the file that is there, so it can be done again after a cut.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::journal::{FileChange, Journal, Kind, Phase, lock, read_journal, save_journal};
use super::{APP, AppVersion, FILES, Staged, guard_alive, journal_path, refused};
use crate::error::{Error, Result};
use crate::install::download::{sha256_file, write_replace};
use crate::layout::Layout;
use crate::platform::{winapi, winproc};

/// How long a file in use (an antivirus, a process that is ending) is waited
/// for.
const BUSY: Duration = if cfg!(test) {
    Duration::from_secs(2)
} else {
    Duration::from_secs(20)
};

/// `data\backup\<ts>-update\update.json`: what the folder holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    /// The version of the executables in the folder.
    pub version: AppVersion,
    /// The version that took their place.
    pub replaced_by: AppVersion,
    pub at: String,
    /// The path in the root and the SHA-256 of each file.
    pub files: Vec<(String, String)>,
}

/// A backup a rollback can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub dir: PathBuf,
    pub info: BackupInfo,
}

/// The newest backup with an older version than the one in use: where `wb
/// self rollback` goes.
pub fn rollback_target(layout: &Layout, current: &AppVersion) -> Option<Backup> {
    let mut found: Vec<Backup> = fs::read_dir(layout.backup_dir())
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("-update"))
        .filter_map(|e| {
            let dir = e.path();
            let info: BackupInfo =
                serde_json::from_slice(&fs::read(dir.join("update.json")).ok()?).ok()?;
            let complete = info.files.iter().any(|(p, _)| p == APP)
                && info
                    .files
                    .iter()
                    .all(|(p, _)| FILES.contains(&p.as_str()) && dir.join(p).is_file());
            (complete && info.version < *current).then_some(Backup { dir, info })
        })
        .collect();
    found.sort_by(|a, b| a.dir.cmp(&b.dir));
    found.pop()
}

/// What a swap needs to know.
#[derive(Debug, Clone)]
pub struct Swap {
    pub kind: Kind,
    pub from: AppVersion,
    pub to: AppVersion,
    pub source: PathBuf,
    /// The path in the root and the SHA-256 of each new file.
    pub files: Vec<(String, String)>,
    pub services: Vec<String>,
    pub window: bool,
    pub args: Vec<String>,
    pub wait_for: Option<u32>,
    pub notes: String,
}

impl Swap {
    /// The update to what is staged and checked.
    pub fn update(from: AppVersion, staged: &Staged, notes: String) -> Swap {
        Swap {
            kind: Kind::Update,
            from,
            to: staged.version.clone(),
            source: staged.dir.clone(),
            files: staged.files.clone(),
            services: Vec::new(),
            window: false,
            args: Vec::new(),
            wait_for: None,
            notes,
        }
    }

    /// Back to the files of a backup.
    pub fn rollback(from: AppVersion, backup: &Backup) -> Swap {
        Swap {
            kind: Kind::Rollback,
            from,
            to: backup.info.version.clone(),
            source: backup.dir.clone(),
            files: backup.info.files.clone(),
            services: Vec::new(),
            window: false,
            args: Vec::new(),
            wait_for: None,
            notes: String::new(),
        }
    }
}

fn has_hash(path: &Path, sha: &str) -> bool {
    sha256_file(path).is_ok_and(|s| s == sha)
}

/// Copies `from` to `to` and checks the copy.
fn copy_checked(from: &Path, to: &Path, sha: &str) -> Result<()> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    fs::copy(from, to).map_err(|e| Error::io(from, e))?;
    if !has_hash(to, sha) {
        return refused(format!("{} changed while it was copied", from.display()));
    }
    Ok(())
}

/// Copies the files in use to `data\backup\<ts>-update` and writes the
/// journal. The root does not change yet: the guardian does the rest.
pub fn begin(layout: &Layout, s: Swap) -> Result<Journal> {
    let _lock = lock(layout, Duration::from_secs(2))?;
    if journal_path(layout).exists() && read_journal(layout).is_ok_and(|j| !j.phase.is_final()) {
        return refused("an update of Workbench has not ended yet (wb self status)");
    }
    let backup = layout.new_backup_dir("update");
    let mut files = Vec::new();
    for (rel, new) in &s.files {
        if !FILES.contains(&rel.as_str()) || !has_hash(&s.source.join(rel), new) {
            return refused(format!("{rel} is not the file that was checked"));
        }
        let used = layout.root.join(rel);
        let old = if used.is_file() {
            let sha = sha256_file(&used)?;
            copy_checked(&used, &backup.join(rel), &sha)?;
            Some(sha)
        } else {
            None
        };
        files.push(FileChange {
            path: rel.clone(),
            old,
            new: new.clone(),
        });
    }
    if !files.iter().any(|f| f.path == APP && f.old.is_some()) {
        return refused(format!("{} is missing", layout.workbench_exe().display()));
    }
    for p in [layout.settings_path(), layout.sites_path()] {
        if let Some(name) = p.file_name().filter(|_| p.is_file()) {
            fs::copy(&p, backup.join(name)).map_err(|e| Error::io(&p, e))?;
        }
    }
    let info = BackupInfo {
        version: s.from.clone(),
        replaced_by: s.to.clone(),
        at: winapi::local_iso(),
        files: files
            .iter()
            .filter_map(|f| Some((f.path.clone(), f.old.clone()?)))
            .collect(),
    };
    let path = backup.join("update.json");
    let text = serde_json::to_string_pretty(&info).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    write_replace(&path, text.as_bytes())?;
    let j = Journal {
        kind: s.kind,
        from: s.from,
        to: s.to,
        root: layout.root.clone(),
        backup,
        source: s.source,
        files,
        phase: Phase::Prepared,
        attempts: 0,
        services: s.services,
        window: s.window,
        args: s.args,
        wait_for: s.wait_for,
        started_at: info.at,
        notes: s.notes,
        error: None,
    };
    save_journal(layout, &j)?;
    Ok(j)
}

/// Opens the guardian (the copy of the old `Workbench.exe`) and waits until it
/// is at work. When it does not come, the swap is given up and nothing changed.
pub fn start_guard(layout: &Layout, j: &Journal) -> Result<()> {
    start_guard_with(layout, j, &winproc::spawn_detached)
}

pub(super) fn start_guard_with(
    layout: &Layout,
    j: &Journal,
    spawn: &dyn Fn(&Path, &[String]) -> Result<u32>,
) -> Result<()> {
    let exe = j.backup.join(APP);
    let want = j
        .files
        .iter()
        .find(|f| f.path == APP)
        .and_then(|f| f.old.as_deref())
        .unwrap_or_default();
    let opened = if has_hash(&exe, want) {
        let args = [
            super::ARG_GUARD.to_string(),
            journal_path(layout).to_string_lossy().into_owned(),
        ];
        spawn(&exe, &args)
    } else {
        refused(format!("{} is not the copy that was made", exe.display()))
    };
    let error = match opened {
        Ok(pid) => {
            let start = Instant::now();
            let limit = Duration::from_secs(if cfg!(test) { 2 } else { 20 });
            loop {
                if guard_alive(layout) || read_journal(layout).is_ok_and(|n| n.phase != j.phase) {
                    return Ok(());
                }
                if start.elapsed() >= limit || !winproc::is_running(pid) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if read_journal(layout).is_ok_and(|n| n.phase != j.phase) {
                return Ok(());
            }
            let _ = winproc::Process::open(pid).and_then(|p| p.terminate());
            "the copy of Workbench that does the update did not start".to_string()
        }
        Err(e) => e.to_string(),
    };
    if j.phase == Phase::Prepared
        && let Ok(_lock) = lock(layout, Duration::from_secs(2))
        && let Ok(mut now) = read_journal(layout)
        && now.phase == Phase::Prepared
    {
        now.phase = Phase::Abandoned;
        now.error = Some(error.clone());
        let _ = save_journal(layout, &now);
    }
    refused(error)
}

/// A new guardian for a swap that was cut. `wait`: the process to wait for
/// (the `Workbench.exe` that found it).
pub fn resume(layout: &Layout, wait: Option<u32>) -> Result<()> {
    let j = {
        let _lock = lock(layout, Duration::from_secs(2))?;
        let mut j = read_journal(layout)?;
        if j.phase.is_final() {
            return Ok(());
        }
        j.wait_for = wait;
        save_journal(layout, &j)?;
        j
    };
    start_guard(layout, &j)
}

/// Puts the new files in place.
pub(super) fn apply(layout: &Layout, j: &Journal) -> Result<()> {
    for f in &j.files {
        put(layout, j, &f.path, &j.source, &f.new)?;
    }
    Ok(())
}

/// Puts the old files back. One that did not exist before stays.
pub(super) fn restore(layout: &Layout, j: &Journal) -> Result<()> {
    for f in &j.files {
        if let Some(old) = &f.old {
            put(layout, j, &f.path, &j.backup, old)?;
        }
    }
    Ok(())
}

/// `rel` of `from` becomes `rel` of the root, unless it already is.
fn put(layout: &Layout, j: &Journal, rel: &str, from: &Path, sha: &str) -> Result<()> {
    let dest = layout.root.join(rel);
    if has_hash(&dest, sha) {
        return Ok(());
    }
    let mut new = dest.as_os_str().to_os_string();
    new.push(".new");
    let new = PathBuf::from(new);
    copy_checked(&from.join(rel), &new, sha)?;
    let start = Instant::now();
    loop {
        let Err(e) = winapi::replace_file(&new, &dest) else {
            return Ok(());
        };
        // A `wb.exe` that runs (the launcher of Yarn stays open with the dev
        // server) cannot be replaced, but it can be renamed. Workbench.exe
        // never is: the root is never without one.
        if rel != APP && set_aside(j, rel, &dest).is_ok() {
            continue;
        }
        if start.elapsed() >= BUSY {
            return Err(Error::io(&dest, e));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Moves a file in use to `in-use` of the backup folder.
fn set_aside(j: &Journal, rel: &str, dest: &Path) -> std::io::Result<()> {
    let dir = j.backup.join("in-use");
    fs::create_dir_all(&dir)?;
    let name = rel.rsplit('\\').next().unwrap_or(rel);
    let mut n = 1;
    let mut to = dir.join(name);
    while to.exists() {
        n += 1;
        to = dir.join(format!("{n}-{name}"));
    }
    winapi::rename_no_replace(dest, &to)
}

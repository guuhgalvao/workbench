//! The journal of a swap (`tmp\staging\self-update.json`) and what an
//! executable that opens does with one.
//!
//! Only one process moves a swap forward: the guardian, which holds
//! `self-update.lock` while it lives. A journal without a guardian is a swap
//! that was cut (the PC went off): `Swapping` and `Reverting` get a new
//! guardian, `Prepared` changed nothing and is given up.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{APP, AppVersion, FILES, package_path, refused, staged_dir};
use crate::error::{Error, Result};
use crate::install::download::{self, FileLock, Trash, write_replace};
use crate::layout::Layout;
use crate::platform::{winapi, winproc};

/// A swap that failed this many times goes back.
pub const MAX_ATTEMPTS: u32 = 3;
/// After this many, nothing opens a guardian by itself any more.
const GIVE_UP: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Update,
    /// Back to the executables of before, asked by the person.
    Rollback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// The copy of the executables is made; the root is as it was.
    Prepared,
    /// Some of the files may be the new ones.
    Swapping,
    /// All are the new ones; the new Workbench has not answered yet.
    Swapped,
    /// The new Workbench answered.
    Done,
    /// Some of the files may be the old ones again.
    Reverting,
    /// The old ones are back.
    Reverted,
    /// Nothing was swapped.
    Abandoned,
}

impl Phase {
    /// The guardian has nothing left to do.
    pub fn is_final(self) -> bool {
        matches!(self, Phase::Done | Phase::Reverted | Phase::Abandoned)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// One of [`FILES`], relative to the root.
    pub path: String,
    /// The SHA-256 of the file in use; `None`: there was none.
    pub old: Option<String>,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    pub kind: Kind,
    pub from: AppVersion,
    pub to: AppVersion,
    pub root: PathBuf,
    /// `data\backup\<ts>-update`: the files in use before the swap.
    pub backup: PathBuf,
    /// Where the new files are, laid out as in a root.
    pub source: PathBuf,
    pub files: Vec<FileChange>,
    pub phase: Phase,
    #[serde(default)]
    pub attempts: u32,
    /// The services that were running, to start again.
    #[serde(default)]
    pub services: Vec<String>,
    /// The window was open.
    #[serde(default)]
    pub window: bool,
    /// The flags of the Workbench in use (a test root).
    #[serde(default)]
    pub args: Vec<String>,
    /// The process that has to end before the swap.
    #[serde(default)]
    pub wait_for: Option<u32>,
    pub started_at: String,
    #[serde(default)]
    pub notes: String,
    /// Why it went back, or was given up.
    #[serde(default)]
    pub error: Option<String>,
}

pub fn journal_path(layout: &Layout) -> PathBuf {
    layout.staging_dir().join("self-update.json")
}

fn lock_path(layout: &Layout) -> PathBuf {
    layout.staging_dir().join("self-update.lock")
}

/// The journal there is, if it reads and belongs to this root.
pub fn journal(layout: &Layout) -> Option<Journal> {
    read_journal(layout).ok()
}

fn same(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    n(a) == n(b)
}

/// `dir` is a folder straight in `parent`, with a name `ok` takes.
fn child_of(dir: &Path, parent: &Path, ok: impl Fn(&str) -> bool) -> bool {
    dir.parent().is_some_and(|p| same(p, parent))
        && dir
            .file_name()
            .is_some_and(|n| ok(&n.to_string_lossy().to_lowercase()))
}

fn is_backup(name: &str) -> bool {
    name.contains("-update")
}

pub(super) fn read_journal(layout: &Layout) -> Result<Journal> {
    let path = journal_path(layout);
    let bytes = fs::read(&path).map_err(|e| Error::io(&path, e))?;
    let j: Journal =
        serde_json::from_slice(&bytes).map_err(|source| Error::Json { path, source })?;
    let backups = layout.backup_dir();
    let source_ok = child_of(&j.source, &layout.staging_dir(), |n| {
        n.starts_with("self-update-")
    }) || child_of(&j.source, &backups, is_backup);
    if !same(&j.root, &layout.root)
        || !child_of(&j.backup, &backups, is_backup)
        || !source_ok
        || !j.files.iter().all(|f| FILES.contains(&f.path.as_str()))
        || !j.files.iter().any(|f| f.path == APP && f.old.is_some())
    {
        return refused("self-update.json does not describe an update of this root");
    }
    Ok(j)
}

pub(super) fn save_journal(layout: &Layout, j: &Journal) -> Result<()> {
    let path = journal_path(layout);
    let text = serde_json::to_string_pretty(j).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    write_replace(&path, text.as_bytes())
}

/// The lock of who moves a swap forward.
pub(super) fn lock(layout: &Layout, timeout: Duration) -> Result<FileLock> {
    download::lock(&lock_path(layout), "the update of Workbench", timeout)
}

/// A guardian is alive. Only looks: the lock is not taken, so a guardian that
/// starts now is not disturbed.
pub fn guard_alive(layout: &Layout) -> bool {
    matches!(
        fs::File::open(lock_path(layout)),
        Err(e) if matches!(e.raw_os_error(), Some(32 | 5 | 303))
    )
}

/// The process that started the swap is still there (its number may belong to
/// another program after a restart of Windows).
fn starter_alive(layout: &Layout, j: &Journal) -> bool {
    j.wait_for
        .filter(|pid| *pid != std::process::id())
        .and_then(winproc::process_path)
        .is_some_and(|exe| same(&exe, &layout.workbench_exe()))
}

/// What a `Workbench.exe` that opens does about a swap.
#[derive(Debug, PartialEq, Eq)]
pub enum Startup {
    /// No swap, or one left for `wb self finish`.
    Normal,
    /// This is the new Workbench, and the guardian waits for it: the services
    /// start only after [`wait_finished`].
    Wait,
    /// A swap that ended: [`finish`] it.
    Finished(Box<Journal>),
    /// A swap that was cut: give it a guardian ([`resume`]) and exit.
    Resume,
    /// The guardian is at work: exit, so the file can be replaced.
    Busy,
}

pub fn startup(layout: &Layout, current: &AppVersion) -> Startup {
    if !journal_path(layout).exists() {
        return Startup::Normal;
    }
    let Ok(j) = read_journal(layout) else {
        return Startup::Normal;
    };
    if j.phase.is_final() {
        return Startup::Finished(Box::new(j));
    }
    if guard_alive(layout) {
        return if j.phase == Phase::Swapped {
            Startup::Wait
        } else {
            Startup::Busy
        };
    }
    match j.phase {
        Phase::Prepared if starter_alive(layout, &j) => Startup::Busy,
        Phase::Prepared => end(layout, Phase::Abandoned),
        // The guardian is gone, and this is the version it was waiting for.
        Phase::Swapped if j.to == *current => end(layout, Phase::Done),
        _ if j.attempts >= GIVE_UP => Startup::Normal,
        _ => Startup::Resume,
    }
}

/// Ends a swap that has no guardian.
fn end(layout: &Layout, phase: Phase) -> Startup {
    let r = lock(layout, Duration::from_secs(2)).and_then(|_lock| {
        let mut j = read_journal(layout)?;
        if !j.phase.is_final() {
            j.phase = phase;
            if phase == Phase::Abandoned && j.error.is_none() {
                j.error = Some("it stopped before any file was replaced".into());
            }
            save_journal(layout, &j)?;
        }
        Ok(j)
    });
    match r {
        Ok(j) => Startup::Finished(Box::new(j)),
        Err(_) => Startup::Normal,
    }
}

/// The new Workbench, already answering the pipe, waits for the guardian to
/// say how it ended. `None`: it did not say in `timeout`.
pub fn wait_finished(layout: &Layout, current: &AppVersion, timeout: Duration) -> Option<Journal> {
    let start = Instant::now();
    loop {
        match startup(layout, current) {
            Startup::Finished(j) => return Some(*j),
            Startup::Normal => return None,
            _ if start.elapsed() >= timeout => return None,
            _ => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Puts away a swap that ended: the journal goes to the backup folder, and the
/// download to the Recycle Bin. Nothing is removed for good.
pub fn finish(layout: &Layout, trash: &dyn Trash, j: &Journal) -> Result<()> {
    let _ = fs::create_dir_all(&j.backup);
    let mut to = j.backup.join("journal.json");
    let mut n = 2;
    while to.exists() {
        to = j.backup.join(format!("journal-{n}.json"));
        n += 1;
    }
    let path = journal_path(layout);
    winapi::rename_no_replace(&path, &to).map_err(|e| Error::io(&path, e))?;
    if j.kind == Kind::Update {
        for p in [staged_dir(layout, &j.to), package_path(layout, &j.to)] {
            if p.exists() {
                // A file in use stays; the Cleanup finds it.
                let _ = trash.trash(&p);
            }
        }
    }
    Ok(())
}

/// The journal of a swap that was put away, by its backup folder.
pub fn finished_journal(backup: &Path) -> Option<Journal> {
    serde_json::from_slice(&fs::read(backup.join("journal.json")).ok()?).ok()
}

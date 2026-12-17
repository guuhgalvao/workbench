//! Atomic installs into `bin\<runtime>`, shared by PHP, Node and pnpm.
//!
//! Everything happens in `tmp\staging\<name>`; only [`commit`] renames the
//! folder into its final place (same volume). A [`Slot`] holds the lock
//! `tmp\staging\<name>.lock` for the whole install, so the CLI and the app
//! never install the same build at the same time.
//!
//! 1. [`reserve`]: lock, and refuse a destination that already exists.
//! 2. Download (outside the slot: a partial download stays as `.part`).
//! 3. [`Slot::build`]: a leftover staging folder goes to the Recycle Bin, a
//!    fresh one is created, the step runs, and on error the staging folder
//!    goes to the Recycle Bin.
//! 4. [`commit`], inside the step: check the destination again and rename.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::install::download::{self, FileLock, Tools};
use crate::layout::Layout;

/// A reserved install of `name` into `dest`.
pub struct Slot {
    _lock: FileLock,
    pub name: String,
    /// `tmp\staging\<name>`.
    pub dir: PathBuf,
    pub dest: PathBuf,
}

/// Locks `tmp\staging\<name>.lock` and refuses an existing `dest`.
pub fn reserve(layout: &Layout, name: &str, dest: &Path) -> Result<Slot> {
    let root = layout.staging_dir();
    fs::create_dir_all(&root).map_err(|e| Error::io(&root, e))?;
    let lock = download::try_lock(
        &root.join(format!("{name}.lock")),
        &format!("the install of {name}"),
    )?;
    if dest.exists() {
        return Err(Error::AlreadyInstalled {
            name: name.to_string(),
        });
    }
    Ok(Slot {
        _lock: lock,
        name: name.to_string(),
        dir: root.join(name),
        dest: dest.to_path_buf(),
    })
}

impl Slot {
    /// Runs `step` in a fresh staging folder; on error the folder goes to the
    /// Recycle Bin (after a [`commit`] it no longer exists).
    pub fn build<T>(&self, tools: &Tools<'_>, step: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
        if self.dir.exists() {
            tools.trash.trash(&self.dir)?;
        }
        fs::create_dir_all(&self.dir).map_err(|e| Error::io(&self.dir, e))?;
        let result = step(&self.dir);
        if result.is_err() && self.dir.exists() {
            let _ = tools.trash.trash(&self.dir);
        }
        result
    }

    /// Checks the destination again and renames the staging folder into it.
    pub fn commit(&self) -> Result<()> {
        commit(&self.dir, &self.dest, &self.name)
    }
}

/// Renames `staging` to `dest`, refusing an existing `dest`.
pub fn commit(staging: &Path, dest: &Path, name: &str) -> Result<()> {
    if dest.exists() {
        return Err(Error::AlreadyInstalled {
            name: name.to_string(),
        });
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    rename_with_retry(staging, dest).map_err(|e| Error::io(dest, e))
}

/// Total wait of [`rename_with_retry`] (about 8 s).
const RETRY_WAITS_MS: [u64; 7] = [100, 200, 400, 800, 1600, 2000, 3000];

/// Renames a folder, retrying for a few seconds while Windows refuses it
/// with "access denied" (5) or "in use" (32). Right after `node.exe` or
/// `php.exe` ran inside the folder, the antivirus or the loader may still
/// hold the executable for a moment (seen on 2026-11-20 with Node 26 in
/// `C:\workbench`).
fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut waits = RETRY_WAITS_MS.iter();
    loop {
        match fs::rename(from, to) {
            Err(e) if matches!(e.raw_os_error(), Some(5) | Some(32)) => match waits.next() {
                Some(ms) => std::thread::sleep(std::time::Duration::from_millis(*ms)),
                None => return Err(e),
            },
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
    use crate::testing::TestDir;

    #[test]
    fn commit_waits_for_a_file_held_for_a_moment() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = TestDir::new("staging-held");
        let staging = t.path.join(r"tmp\staging\node-v1.0.0-win-x64");
        fs::create_dir_all(&staging).unwrap();
        let exe = staging.join("node.exe");
        fs::write(&exe, b"x").unwrap();
        // Open without FILE_SHARE_DELETE: renaming the folder is refused
        // (access denied) while the handle is open.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1) // FILE_SHARE_READ only
            .open(&exe)
            .unwrap();
        let dest = t.path.join(r"bin\node\node-v1.0.0-win-x64");
        assert!(
            fs::rename(&staging, &dest).is_err(),
            "the held file blocks the rename"
        );
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            drop(held);
        });
        commit(&staging, &dest, "node-v1.0.0-win-x64").unwrap();
        release.join().unwrap();
        assert!(dest.join("node.exe").is_file());
        assert!(!staging.exists());
    }

    #[test]
    fn failure_trashes_staging_and_keeps_dest_away() {
        let t = TestDir::new("staging-fail");
        let l = t.layout();
        let f = DirFetcher {
            dir: t.path.clone(),
        };
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        let tools = Tools {
            fetcher: &f,
            trash: &trash,
            progress: &NoProgress,
        };
        let dest = l.root.join(r"bin\node\node-v1.0.0-win-x64");
        let slot = reserve(&l, "node-v1.0.0-win-x64", &dest).unwrap();
        // A second reservation of the same name is busy.
        assert!(matches!(
            reserve(&l, "node-v1.0.0-win-x64", &dest),
            Err(Error::Busy { .. })
        ));
        let r: Result<()> = slot.build(&tools, |dir| {
            fs::write(dir.join("node.exe"), b"x").unwrap();
            Err(Error::Cancelled)
        });
        assert!(matches!(r, Err(Error::Cancelled)));
        assert!(!slot.dir.exists());
        assert!(!dest.exists());
        assert!(trash.dir.join("node-v1.0.0-win-x64").is_dir());

        slot.build(&tools, |dir| {
            fs::write(dir.join("node.exe"), b"x").unwrap();
            slot.commit()
        })
        .unwrap();
        assert!(dest.join("node.exe").is_file());
        drop(slot);
        assert!(matches!(
            reserve(&l, "node-v1.0.0-win-x64", &dest),
            Err(Error::AlreadyInstalled { .. })
        ));
    }
}

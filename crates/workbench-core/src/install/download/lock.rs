//! The lock file that keeps two downloads of the same file apart.

use super::*;

// ------------------------------------------------------------------ locks

/// An exclusive lock file, removed by Windows when it is dropped
/// (`FILE_FLAG_DELETE_ON_CLOSE`).
pub struct FileLock {
    _file: File,
}

const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;

const GENERIC_WRITE: u32 = 0x4000_0000;

const DELETE: u32 = 0x0001_0000;

/// Takes the lock or fails at once with [`Error::Busy`].
pub fn try_lock(path: &Path, what: &str) -> Result<FileLock> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    match OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .access_mode(GENERIC_WRITE | DELETE)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
    {
        Ok(f) => Ok(FileLock { _file: f }),
        // 32: sharing violation; 5: access denied (delete pending).
        Err(e) if matches!(e.raw_os_error(), Some(32) | Some(5)) => Err(Error::Busy {
            what: what.to_string(),
        }),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// Waits up to `timeout` for the lock.
pub fn lock(path: &Path, what: &str, timeout: Duration) -> Result<FileLock> {
    let start = Instant::now();
    loop {
        match try_lock(path, what) {
            Err(Error::Busy { .. }) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

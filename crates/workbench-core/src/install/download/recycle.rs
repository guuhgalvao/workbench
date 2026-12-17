//! Where removed things go: the Recycle Bin, or a folder in the tests.

use super::*;

// ------------------------------------------------------------------ trash

/// Where leftovers and removed builds go.
pub trait Trash: Send + Sync {
    fn trash(&self, path: &Path) -> Result<()>;
}

/// The Windows Recycle Bin (crate `trash`).
pub struct RecycleBin;

/// Why the Recycle Bin would not take `path` quietly. For an item larger
/// than its capacity, or on a drive whose bin deletes at once, the crate
/// `trash` (5.4.0, `FOF_WANTNUKEWARNING`) shows the dialog "This file is too
/// big for the Recycle Bin. Delete it permanently?" and waits (seen on this
/// PC in phase 11): such an item is refused here and stays where it is.
pub fn recycle_bin_refuses(path: &Path) -> Option<String> {
    let max = match recycle_bin_limit(path) {
        Ok(m) => m,
        Err(m) => return Some(m),
    };
    let size = crate::cleanup::walk::measure(path, false, &|| false).bytes;
    let max_mb = max / 1_048_576;
    (size / 1_048_576 >= max_mb).then(|| {
        format!(
            "{} MB is more than the Recycle Bin of its drive holds ({max_mb} MB); left in place",
            size / 1_048_576
        )
    })
}

/// What the Recycle Bin of the drive of `path` holds, in bytes; `Err` when
/// it deletes at once (by policy or by the setting of the drive).
pub fn recycle_bin_limit(path: &Path) -> std::result::Result<u64, String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let policy: u32 = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer")
        .and_then(|k| k.get_value("NoRecycleFiles"))
        .unwrap_or(0);
    let vol = winapi::volume_guid(path).and_then(|g| {
        hkcu.open_subkey(format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{g}"
        ))
        .ok()
    });
    let nuke: u32 = vol
        .as_ref()
        .and_then(|k| k.get_value("NukeOnDelete").ok())
        .unwrap_or(0);
    if nuke == 1 || policy == 1 {
        return Err("the Recycle Bin of this drive deletes at once; left in place".into());
    }
    let max_mb: u64 = match vol
        .as_ref()
        .and_then(|k| k.get_value::<u32, _>("MaxCapacity").ok())
    {
        Some(mb) => u64::from(mb),
        // No setting for the drive: about 5 % of it, the default of Windows.
        None => winapi::volume_bytes(path)
            .map(|b| b / 20 / 1_048_576)
            .unwrap_or(1024),
    };
    Ok(max_mb * 1_048_576)
}

impl Trash for RecycleBin {
    fn trash(&self, path: &Path) -> Result<()> {
        if let Some(message) = recycle_bin_refuses(path) {
            return Err(Error::Trash {
                path: path.to_path_buf(),
                message,
            });
        }
        trash::delete(path).map_err(|e| Error::Trash {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }
}

/// Test double: moves the item into a folder instead of the Recycle Bin.
pub struct FolderTrash {
    pub dir: PathBuf,
}

impl Trash for FolderTrash {
    fn trash(&self, path: &Path) -> Result<()> {
        fs::create_dir_all(&self.dir).map_err(|e| Error::io(&self.dir, e))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut to = self.dir.join(&name);
        let mut n = 2;
        while to.exists() {
            to = self.dir.join(format!("{name}.{n}"));
            n += 1;
        }
        fs::rename(path, &to).map_err(|e| Error::Trash {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }
}

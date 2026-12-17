//! Files and volumes: long paths, file ids, POSIX deletes, files in use,
//! renames without replacing, volume GUIDs and sizes, mount points.

use super::*;

/// Builds a mount point (junction) reparse buffer for `target`.
pub(crate) fn mount_point_buffer(target: &Path) -> Vec<u8> {
    let print: Vec<u16> = target.as_os_str().encode_wide().collect();
    let mut substitute: Vec<u16> = r"\??\".encode_utf16().collect();
    substitute.extend_from_slice(&print);

    let sub_bytes = (substitute.len() * 2) as u16;
    let print_bytes = (print.len() * 2) as u16;
    // Path buffer: substitute name + NUL + print name + NUL.
    let path_bytes = sub_bytes + 2 + print_bytes + 2;
    let data_len = 8 + path_bytes;

    let mut buf = Vec::with_capacity(8 + data_len as usize);
    buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf.extend_from_slice(&data_len.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    buf.extend_from_slice(&0u16.to_le_bytes()); // SubstituteNameOffset
    buf.extend_from_slice(&sub_bytes.to_le_bytes());
    buf.extend_from_slice(&(sub_bytes + 2).to_le_bytes()); // PrintNameOffset
    buf.extend_from_slice(&print_bytes.to_le_bytes());
    for u in substitute.iter().chain(std::iter::once(&0)) {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    for u in print.iter().chain(std::iter::once(&0)) {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    buf
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed only here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Rewrites the target of an existing junction (or sets it on an empty
/// folder) with one `FSCTL_SET_REPARSE_POINT` call. `target` must be absolute.
pub(crate) fn set_mount_point(link: &Path, target: &Path) -> Result<()> {
    let name = wide(link.as_os_str());
    let buf = mount_point_buffer(target);
    // SAFETY: `name` is NUL-terminated; `buf` is a well-formed
    // REPARSE_DATA_BUFFER that outlives the call; the handle is closed on drop.
    unsafe {
        let h = CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
        .map_err(|e| Error::win32("CreateFileW(junction)", e))?;
        let h = OwnedHandle(h);
        DeviceIoControl(
            h.0,
            FSCTL_SET_REPARSE_POINT,
            Some(buf.as_ptr().cast()),
            buf.len() as u32,
            None,
            0,
            None,
            None,
        )
        .map_err(|e| Error::win32("DeviceIoControl(FSCTL_SET_REPARSE_POINT)", e))?;
    }
    Ok(())
}

// ------------------------------------------------------------------ disk

/// Free bytes for the current user on the volume of `path`.
pub fn free_bytes(path: &Path) -> Result<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(path.as_os_str());
    let mut free = 0u64;
    // SAFETY: `w` outlives the call; only the first output is asked.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None) }
        .map_err(|e| Error::win32("GetDiskFreeSpaceExW", e))?;
    Ok(free)
}

// ------------------------------------------------------------------ paths

/// `p` with its 8.3 short names (`USERNA~1`) made long, as far as it
/// exists (the rest is kept). Nginx for Windows refuses short names in
/// its paths (`ngx_win32_check_filename`). Unchanged when it cannot be read.
pub fn long_path(p: &Path) -> std::path::PathBuf {
    use windows::Win32::Storage::FileSystem::GetLongPathNameW;
    let mut existing = p.to_path_buf();
    let mut rest = Vec::new();
    while !existing.exists() {
        match (existing.file_name(), existing.parent()) {
            (Some(n), Some(parent)) => {
                rest.push(n.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
    let w = wide(existing.as_os_str());
    let mut buf = vec![0u16; 32_768];
    // SAFETY: `w` is NUL-terminated; the buffer outlives the call and its
    // length is passed with it.
    let n = unsafe { GetLongPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return p.to_path_buf();
    }
    let mut out = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]));
    for r in rest.into_iter().rev() {
        out.push(r);
    }
    out
}

// ------------------------------------------------------------------ cleanup

/// The `\\?\` form of an absolute path, so that paths longer than
/// `MAX_PATH` work with the calls below (`\\server\share` becomes
/// `\\?\UNC\server\share`). Relative and already verbatim paths are kept.
pub fn verbatim(p: &Path) -> std::path::PathBuf {
    let s = p.to_string_lossy();
    if s.starts_with(r"\\?\") || s.starts_with(r"\\.\") {
        return p.to_path_buf();
    }
    let s = s.replace('/', "\\");
    if let Some(unc) = s.strip_prefix(r"\\") {
        return std::path::PathBuf::from(format!(r"\\?\UNC\{unc}"));
    }
    if s.len() >= 3 && s.as_bytes()[1] == b':' && s.as_bytes()[2] == b'\\' {
        return std::path::PathBuf::from(format!(r"\\?\{s}"));
    }
    p.to_path_buf()
}

/// A Win32 failure as an `io::Error` with its Win32 code (5, 32…), not the
/// HRESULT (`0x80070005`) the crate `windows` carries.
pub(crate) fn io_err(e: windows::core::Error) -> std::io::Error {
    let code = e.code().0 as u32;
    if code & 0xFFFF_0000 == 0x8007_0000 {
        std::io::Error::from_raw_os_error((code & 0xFFFF) as i32)
    } else {
        std::io::Error::other(e)
    }
}

/// The identity and the hard-link count of a file (of the link itself when
/// it is a junction or a symbolic link).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    pub volume: u32,
    pub index: u64,
    pub links: u32,
}

fn open_entry(path: &Path, access: u32) -> std::io::Result<OwnedHandle> {
    let w = wide(verbatim(path).as_os_str());
    // SAFETY: `w` is NUL-terminated and outlives the call; the handle is
    // owned by the returned value.
    let h = unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(io_err)?;
    Ok(OwnedHandle(h))
}

/// [`FileId`] of `path`, never following a link (`GetFileInformationByHandle`).
pub fn file_id(path: &Path) -> std::io::Result<FileId> {
    use windows::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES;
    let h = open_entry(path, FILE_READ_ATTRIBUTES.0)?;
    id_of_handle(h.0)
}

/// [`FileId`] of a file that is already open.
pub fn file_id_of(file: &std::fs::File) -> std::io::Result<FileId> {
    use std::os::windows::io::AsRawHandle;
    id_of_handle(HANDLE(file.as_raw_handle()))
}

fn id_of_handle(h: HANDLE) -> std::io::Result<FileId> {
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open; `info` is a valid output buffer.
    unsafe { GetFileInformationByHandle(h, &mut info) }.map_err(io_err)?;
    Ok(FileId {
        volume: info.dwVolumeSerialNumber,
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        links: info.nNumberOfLinks,
    })
}

/// Deletes one entry: a file, an empty folder, or a junction or symbolic
/// link itself (never its target). POSIX semantics (the name goes at once,
/// even with other handles open with `FILE_SHARE_DELETE`) and read-only
/// files too; on a file system without them, the classic deletion.
pub fn delete_entry(path: &Path) -> std::io::Result<()> {
    use windows::Win32::Storage::FileSystem::{
        DELETE, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX,
        FILE_DISPOSITION_INFO_EX_FLAGS, FILE_READ_ATTRIBUTES, FileDispositionInfoEx,
        SetFileInformationByHandle,
    };
    let h = open_entry(path, DELETE.0 | FILE_READ_ATTRIBUTES.0)?;
    let info = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_INFO_EX_FLAGS(
            FILE_DISPOSITION_FLAG_DELETE.0
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0,
        ),
    };
    // SAFETY: the handle is open with DELETE access; `info` outlives the
    // call and its size is passed with it.
    let ex = unsafe {
        SetFileInformationByHandle(
            h.0,
            FileDispositionInfoEx,
            (&info as *const FILE_DISPOSITION_INFO_EX).cast(),
            size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        )
    };
    let Err(e) = ex else { return Ok(()) };
    let err = io_err(e);
    // ERROR_INVALID_PARAMETER / ERROR_NOT_SUPPORTED: no POSIX deletion here
    // (FAT, older Windows). Anything else (in use, access denied) is final.
    if !matches!(err.raw_os_error(), Some(87) | Some(50)) {
        return Err(err);
    }
    drop(h);
    let meta = std::fs::symlink_metadata(path)?;
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = std::fs::set_permissions(path, perms);
    }
    if meta.is_dir() {
        std::fs::remove_dir(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// True when another process has `path` open (an exclusive open fails with
/// a sharing violation): the lock of a running browser, a log being written.
pub fn in_use(path: &Path) -> bool {
    use windows::Win32::Storage::FileSystem::{FILE_GENERIC_READ, FILE_SHARE_NONE};
    let w = wide(verbatim(path).as_os_str());
    // SAFETY: `w` is NUL-terminated; the handle is closed on drop.
    let r = unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    };
    match r {
        Ok(h) => {
            drop(OwnedHandle(h));
            false
        }
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        Err(e) => matches!(io_err(e).raw_os_error(), Some(32) | Some(33)),
    }
}

/// Renames `from` to `to` on the same volume, never replacing `to`. Fails
/// when a file inside a folder is open, the folder is the current directory
/// of a process or is being watched.
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
    let f = wide(verbatim(from).as_os_str());
    let t = wide(verbatim(to).as_os_str());
    // SAFETY: both names are NUL-terminated and outlive the call.
    unsafe { MoveFileExW(PCWSTR(f.as_ptr()), PCWSTR(t.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(io_err)
}

/// Renames `from` to `to` on the same volume in one step, replacing `to`: the
/// name always has a file. Fails while `to` runs or is open without sharing.
pub fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use windows::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let f = wide(verbatim(from).as_os_str());
    let t = wide(verbatim(to).as_os_str());
    // SAFETY: both names are NUL-terminated and outlive the call.
    unsafe {
        MoveFileExW(
            PCWSTR(f.as_ptr()),
            PCWSTR(t.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(io_err)
}

/// The volume GUID of the volume of `path` (`{ed9c2374-…}`), as the
/// Recycle Bin settings name it.
pub fn volume_guid(path: &Path) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{
        GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    let w = wide(path.as_os_str());
    let mut mount = vec![0u16; 1024];
    // SAFETY: `w` is NUL-terminated; the buffer is passed with its length.
    unsafe { GetVolumePathNameW(PCWSTR(w.as_ptr()), &mut mount) }.ok()?;
    let mut name = vec![0u16; 64];
    // SAFETY: `mount` is NUL-terminated (written by the call above).
    unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(mount.as_ptr()), &mut name) }.ok()?;
    let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    let s = String::from_utf16_lossy(&name[..len]);
    let start = s.find('{')?;
    let end = s.find('}')?;
    Some(s[start..=end].to_string())
}

/// What the volume of a path is (phase 23: where a root may live).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    /// `GetDriveTypeW`: 3 is a fixed disk (2 removable, 4 network, 5 CD-ROM).
    pub drive_type: u32,
    /// `NTFS`, `ReFS`, `exFAT`, …
    pub file_system: String,
    /// `FILE_SUPPORTS_REPARSE_POINTS`: junctions work.
    pub reparse_points: bool,
}

/// The type, the file system and the junction support of the volume of
/// `path` (which may not exist yet). `None` when Windows does not answer.
pub fn volume_info(path: &Path) -> Option<VolumeInfo> {
    use windows::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW,
    };
    let w = wide(path.as_os_str());
    let mut mount = vec![0u16; 1024];
    // SAFETY: `w` is NUL-terminated; the buffer is passed with its length.
    unsafe { GetVolumePathNameW(PCWSTR(w.as_ptr()), &mut mount) }.ok()?;
    // SAFETY: `mount` is NUL-terminated (written by the call above).
    let drive_type = unsafe { GetDriveTypeW(PCWSTR(mount.as_ptr())) };
    let mut flags = 0u32;
    let mut fs_name = vec![0u16; 64];
    // SAFETY: `mount` is NUL-terminated; the out pointers outlive the call.
    unsafe {
        GetVolumeInformationW(
            PCWSTR(mount.as_ptr()),
            None,
            None,
            None,
            Some(&mut flags),
            Some(&mut fs_name),
        )
    }
    .ok()?;
    let len = fs_name
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(fs_name.len());
    Some(VolumeInfo {
        drive_type,
        file_system: String::from_utf16_lossy(&fs_name[..len]),
        // FILE_SUPPORTS_REPARSE_POINTS
        reparse_points: flags & 0x0000_0080 != 0,
    })
}

/// The total size of the volume of `path`.
pub fn volume_bytes(path: &Path) -> Result<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let w = wide(path.as_os_str());
    let mut total = 0u64;
    // SAFETY: `w` outlives the call; only the total is asked.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), None, Some(&mut total), None) }
        .map_err(|e| Error::win32("GetDiskFreeSpaceExW", e))?;
    Ok(total)
}

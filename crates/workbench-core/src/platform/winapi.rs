//! Thin wrappers over the Win32 calls the crate needs. All `unsafe` lives here.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileVersionInfoSizeW,
    GetFileVersionInfoW, OPEN_EXISTING, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::PCWSTR;

use crate::error::{Error, Result};

mod certs;
mod console;
mod crypto;
mod files;
mod process;

pub use certs::*;
pub use console::*;
pub use crypto::*;
pub use files::*;
pub use process::*;

const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

pub(crate) fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Reads the fixed file version (`VS_FIXEDFILEINFO`) of an executable.
/// Returns `None` when the file has no version resource.
pub fn file_version(exe: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
    if !exe.is_file() {
        return Err(Error::TargetMissing {
            path: exe.to_path_buf(),
        });
    }
    let name = wide(exe.as_os_str());
    let name = PCWSTR(name.as_ptr());
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the calls;
    // the buffer is sized by GetFileVersionInfoSizeW and outlives VerQueryValueW.
    unsafe {
        let size = GetFileVersionInfoSizeW(name, None);
        if size == 0 {
            return Ok(None);
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(name, None, size, buf.as_mut_ptr().cast()).is_err() {
            return Ok(None);
        }
        let root: Vec<u16> = "\\\0".encode_utf16().collect();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let ok = VerQueryValueW(
            buf.as_ptr().cast(),
            PCWSTR(root.as_ptr()),
            &mut ptr,
            &mut len,
        );
        if !ok.as_bool() || ptr.is_null() || (len as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return Ok(None);
        }
        let info = &*(ptr as *const VS_FIXEDFILEINFO);
        if info.dwSignature != 0xFEEF_04BD {
            return Ok(None);
        }
        Ok(Some((
            (info.dwFileVersionMS >> 16) as u16,
            (info.dwFileVersionMS & 0xFFFF) as u16,
            (info.dwFileVersionLS >> 16) as u16,
            (info.dwFileVersionLS & 0xFFFF) as u16,
        )))
    }
}

/// A text of the version resource of an executable (`ProductName`), in the
/// first language it has. The file is only read, never run.
pub fn version_string(exe: &Path, name: &str) -> Result<Option<String>> {
    if !exe.is_file() {
        return Err(Error::TargetMissing {
            path: exe.to_path_buf(),
        });
    }
    let file = wide(exe.as_os_str());
    let file = PCWSTR(file.as_ptr());
    // SAFETY: the names are NUL-terminated and outlive the calls; the buffer
    // is sized by GetFileVersionInfoSizeW; what VerQueryValueW points at is
    // inside the buffer, with the length it gives.
    unsafe {
        let size = GetFileVersionInfoSizeW(file, None);
        if size == 0 {
            return Ok(None);
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(file, None, size, buf.as_mut_ptr().cast()).is_err() {
            return Ok(None);
        }
        let query = |block: &str| {
            let block = wide(block.as_ref());
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            let ok = VerQueryValueW(
                buf.as_ptr().cast(),
                PCWSTR(block.as_ptr()),
                &mut ptr,
                &mut len,
            );
            (ok.as_bool() && !ptr.is_null() && len > 0).then_some((ptr, len as usize))
        };
        let Some((lang, bytes)) = query(r"\VarFileInfo\Translation") else {
            return Ok(None);
        };
        if bytes < 4 {
            return Ok(None);
        }
        let lang = lang.cast::<u16>();
        let (language, codepage) = (lang.read_unaligned(), lang.add(1).read_unaligned());
        let block = format!(r"\StringFileInfo\{language:04x}{codepage:04x}\{name}");
        Ok(query(&block).map(|(text, chars)| {
            let text = std::slice::from_raw_parts(text.cast::<u16>(), chars);
            String::from_utf16_lossy(text)
                .trim_end_matches('\0')
                .to_string()
        }))
    }
}

/// Broadcasts `WM_SETTINGCHANGE("Environment")` so that new processes started
/// by Explorer see the updated environment.
pub fn broadcast_environment_change() -> Result<()> {
    let param: Vec<u16> = "Environment\0".encode_utf16().collect();
    let mut result = 0usize;
    // SAFETY: `param` is NUL-terminated and outlives the call; the message is
    // sent with a timeout and SMTO_ABORTIFHUNG, so a hung window cannot block us.
    let r = unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(param.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            5000,
            Some(&mut result),
        )
    };
    if r.0 == 0 {
        return Err(Error::win32(
            "SendMessageTimeoutW(WM_SETTINGCHANGE)",
            windows::core::Error::from_thread(),
        ));
    }
    Ok(())
}

/// Local time as `yyyyMMdd-HHmmss` (the backup folder prefix used since phase 1).
pub fn local_timestamp() -> String {
    // SAFETY: GetLocalTime has no preconditions.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Local time as `yyyy-MM-ddTHH:mm:ss` (the `recordedAt` of the download manifest).
pub fn local_iso() -> String {
    // SAFETY: GetLocalTime has no preconditions.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Local time as `yyyy-MM-dd HH:mm` (the header of a generated php.ini).
pub fn local_minute() -> String {
    // SAFETY: GetLocalTime has no preconditions.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
    )
}

// ------------------------------------------------------------------ certificates

/// The UTC date today (`year`, `month`, `day`).
pub fn utc_date() -> (i32, u8, u8) {
    use windows::Win32::System::SystemInformation::GetSystemTime;
    // SAFETY: GetSystemTime has no preconditions.
    let t = unsafe { GetSystemTime() };
    (i32::from(t.wYear), t.wMonth as u8, t.wDay as u8)
}

/// The `MachineGuid` of this Windows (read only).
pub fn machine_guid() -> Option<String> {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Cryptography",
            winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY,
        )
        .and_then(|k| k.get_value("MachineGuid"))
        .ok()
}

/// The bytes of the SID of the user of this process.
pub fn user_sid() -> Option<Vec<u8>> {
    use windows::Win32::Security::{
        GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of this process; `token` receives a handle
    // that is closed below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let mut size = 0;
    // SAFETY: the first call only asks for the size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut size) };
    // `u64`: aligned for the pointers of `TOKEN_USER`.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: the buffer has at least `size` bytes.
    let got = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size,
            &mut size,
        )
    };
    let sid = got.ok().filter(|()| !buffer.is_empty()).map(|()| {
        // SAFETY: the call filled a `TOKEN_USER`, whose SID points into the
        // buffer and is `GetLengthSid` bytes long.
        unsafe {
            let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            let len = GetLengthSid(user.User.Sid) as usize;
            std::slice::from_raw_parts(user.User.Sid.0.cast::<u8>(), len).to_vec()
        }
    });
    // SAFETY: the handle opened above, closed once.
    let _ = unsafe { CloseHandle(token) };
    sid
}

#[cfg(test)]
mod tests;

/// The Documents folder of the user, as Windows says it (it may be redirected,
/// to OneDrive for one).
pub fn documents_dir() -> Result<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: on success the string is NUL-terminated and ours to free.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).map_err(|e| {
            Error::BadData {
                what: "the Documents folder".into(),
                message: e.message(),
            }
        })?;
        let text = p.to_string();
        CoTaskMemFree(Some(p.0 as *const _));
        text.map(std::path::PathBuf::from)
            .map_err(|e| Error::BadData {
                what: "the Documents folder".into(),
                message: e.to_string(),
            })
    }
}

//! Running a program as administrator, and the System32 folder.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::core::PCWSTR;

use super::wide;
use crate::error::{Error, Result};

/// `C:\Windows\System32`, asked to Windows (not to the `SystemRoot` variable,
/// which a user environment can override).
pub fn system_directory() -> Result<PathBuf> {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer and its length go together.
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return Err(Error::Win32 {
            op: "GetSystemDirectoryW",
            source: windows::core::Error::from_thread(),
        });
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

/// Quotes one argument for a Windows command line.
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

/// Runs `exe` through the UAC prompt (`runas`) and waits for it. `None` when
/// the person refused the prompt; otherwise the exit code.
pub fn run_elevated(exe: &Path, args: &[String]) -> Result<Option<u32>> {
    let verb = wide("runas".as_ref());
    let file = wide(exe.as_os_str());
    let params: Vec<String> = args.iter().map(|a| quote_arg(a)).collect();
    let params = wide(params.join(" ").as_ref());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: 0, // SW_HIDE
        ..Default::default()
    };
    // SAFETY: the strings outlive the call; the process handle is closed below.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(Error::Win32 {
                op: "ShellExecuteExW",
                source: e,
            });
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 0u32;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        got.map_err(|source| Error::Win32 {
            op: "GetExitCodeProcess",
            source,
        })?;
        Ok(Some(code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_quoted_as_windows_reads_them() {
        assert_eq!(quote_arg("--admin"), "--admin");
        assert_eq!(quote_arg(r"D:\my tools\x.json"), r#""D:\my tools\x.json""#);
        assert_eq!(quote_arg(r"a b\"), r#""a b\\""#);
        assert_eq!(quote_arg(r#"a"b"#), r#""a\"b""#);
        assert_eq!(quote_arg(""), r#""""#);
    }

    #[test]
    fn system32_is_found() {
        assert!(system_directory().unwrap().join("cmd.exe").is_file());
    }
}

//! The console: Ctrl+C and a password read without echo.

use super::*;

static CTRL_C: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn on_ctrl(ctrl: u32) -> windows::core::BOOL {
    use std::sync::atomic::Ordering;
    use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};
    if (ctrl == CTRL_C_EVENT || ctrl == CTRL_BREAK_EVENT) && !CTRL_C.swap(true, Ordering::SeqCst) {
        // First Ctrl+C: handled (the caller stops cleanly). A second one
        // falls through to the default handler, which ends the process.
        return true.into();
    }
    false.into()
}

/// Turns the first Ctrl+C of the console into a flag (for a clean cancel).
pub fn catch_ctrl_c() -> &'static std::sync::atomic::AtomicBool {
    // SAFETY: `on_ctrl` is a valid handler for the whole process lifetime.
    let _ = unsafe { windows::Win32::System::Console::SetConsoleCtrlHandler(Some(on_ctrl), true) };
    &CTRL_C
}

unsafe extern "system" fn ignore_ctrl(ctrl: u32) -> windows::core::BOOL {
    use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};
    (ctrl == CTRL_C_EVENT || ctrl == CTRL_BREAK_EVENT).into()
}

/// Leaves Ctrl+C to a child that shares the console (the Yarn launcher,
/// phase 19): this process keeps running until the child ends, and returns
/// its exit code. A handler, not `SetConsoleCtrlHandler(None, TRUE)`: that
/// flag would be inherited by the child, which would then ignore Ctrl+C.
pub fn leave_ctrl_c_to_child() {
    // SAFETY: `ignore_ctrl` is a valid handler for the whole process lifetime.
    let _ =
        unsafe { windows::Win32::System::Console::SetConsoleCtrlHandler(Some(ignore_ctrl), true) };
}

// ------------------------------------------------------------------ console

/// Reads a line from the console without showing it (a password). The
/// echo comes back even when the read fails. When the standard input is a
/// pipe (the scenarios of the fake roots), the line is read from it as is:
/// still never from the command line or a file.
pub fn read_hidden_line() -> Result<String> {
    use windows::Win32::System::Console::{
        CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE,
        SetConsoleMode,
    };
    // SAFETY: the standard input handle is not owned (never closed); the
    // mode is restored before returning.
    unsafe {
        let h = GetStdHandle(STD_INPUT_HANDLE).map_err(|e| Error::win32("GetStdHandle", e))?;
        let mut mode = CONSOLE_MODE::default();
        if GetConsoleMode(h, &mut mode).is_err() {
            let mut line = String::new();
            std::io::stdin()
                .read_line(&mut line)
                .map_err(|e| Error::io("stdin", e))?;
            while line.ends_with(['\r', '\n']) {
                line.pop();
            }
            // Windows PowerShell with $OutputEncoding = UTF-8 starts the
            // pipe with a BOM.
            return Ok(line.trim_start_matches('\u{feff}').to_string());
        }
        SetConsoleMode(h, mode & !ENABLE_ECHO_INPUT)
            .map_err(|e| Error::win32("SetConsoleMode", e))?;
        let mut line = String::new();
        let r = std::io::stdin().read_line(&mut line);
        let _ = SetConsoleMode(h, mode);
        r.map_err(|e| Error::io("console", e))?;
        while line.ends_with(['\r', '\n']) {
            line.pop();
        }
        Ok(line)
    }
}

//! Windows sign-out and shutdown: the services stop cleanly before Windows
//! ends the tray. Without this, the Job Object would end `mysqld` abruptly
//! (InnoDB then recovers on the next start, as happened to the MySQL of
//! Laragon in November).
//!
//! A hidden top-level window (message-only windows do not get these
//! messages) on its own thread: on `WM_QUERYENDSESSION` with a service
//! running it asks Windows to wait (`ShutdownBlockReasonCreate`, the text
//! Windows shows), and on `WM_ENDSESSION` it stops the services.

use std::sync::OnceLock;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
    TranslateMessage, WINDOW_EX_STYLE, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, w};
use workbench_core::services::supervisor::Supervisor;

use crate::state::AppState;

static SUPERVISOR: OnceLock<Supervisor> = OnceLock::new();

/// Time the services get to stop cleanly when Windows ends the session.
const STOP_TIMEOUT: Duration = Duration::from_secs(25);

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let busy = || SUPERVISOR.get().is_some_and(|s| !s.active().is_empty());
    match msg {
        WM_QUERYENDSESSION => {
            if busy() {
                let reason = HSTRING::from(crate::i18n::t().quit.shutdown_reason.as_str());
                // SAFETY: `hwnd` is this window; Windows copies the text.
                unsafe {
                    let _ = ShutdownBlockReasonCreate(hwnd, PCWSTR(reason.as_ptr()));
                }
            }
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if wparam.0 != 0
                && let Some(s) = SUPERVISOR.get()
            {
                for k in s.stop_all_clean(STOP_TIMEOUT) {
                    let _ = s.kill(&k);
                }
            }
            // SAFETY: `hwnd` is this window.
            unsafe {
                let _ = ShutdownBlockReasonDestroy(hwnd);
            }
            LRESULT(0)
        }
        // SAFETY: the default handler with the arguments as received.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Starts the hidden window. Called once, from `setup`, after the services.
pub fn start(app: &AppHandle) {
    let Some(sup) = app.state::<AppState>().supervisor.get().cloned() else {
        return;
    };
    if SUPERVISOR.set(sup).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("workbench-session".into())
        .spawn(|| {
            // SAFETY: a window class and a window of this thread, with a
            // message loop on the same thread; the class name is static.
            unsafe {
                let Ok(module) = GetModuleHandleW(PCWSTR::null()) else {
                    return;
                };
                let class = w!("WorkbenchSessionWatcher");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(wndproc),
                    hInstance: module.into(),
                    lpszClassName: class,
                    ..Default::default()
                };
                if RegisterClassW(&wc) == 0 {
                    return;
                }
                let Ok(_hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    w!("Workbench"),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(module.into()),
                    None,
                ) else {
                    return;
                };
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
}

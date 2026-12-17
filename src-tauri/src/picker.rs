//! The native pickers of Windows (`IFileOpenDialog`, `IFileSaveDialog`),
//! each on a thread of its own with COM initialized for it: a folder (the
//! projects of Node), a file to open (a `.sql` to import) and a file to
//! save (an export).

use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
    IFileDialog, IFileOpenDialog, IFileSaveDialog, SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, Interface, PCWSTR};

use crate::window;

/// The window of the app, owner of the dialogs.
pub fn owner(app: &AppHandle) -> Option<isize> {
    app.get_webview_window(window::LABEL)
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
}

/// What to pick.
pub enum Pick {
    Folder,
    /// Name and pattern of each filter (`("SQL", "*.sql")`).
    Open(Vec<(String, String)>),
    /// The proposed name and the filters.
    Save(String, Vec<(String, String)>),
}

/// Shows the picker; `None` when cancelled.
pub fn pick(owner: Option<isize>, title: String, what: Pick) -> Option<PathBuf> {
    std::thread::spawn(move || {
        // SAFETY: COM is initialized on this thread for the dialog only and
        // uninitialized before it ends; the HSTRINGs of the filters outlive
        // SetFileTypes; the returned string is freed with CoTaskMemFree.
        unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                return None;
            }
            let result = (|| {
                let dlg: IFileDialog = match &what {
                    Pick::Save(..) => {
                        let d: IFileSaveDialog =
                            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                        d.cast().ok()?
                    }
                    _ => {
                        let d: IFileOpenDialog =
                            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
                        d.cast().ok()?
                    }
                };
                let mut opts = dlg.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
                match &what {
                    Pick::Folder => opts |= FOS_PICKFOLDERS,
                    Pick::Save(..) => opts |= FOS_OVERWRITEPROMPT,
                    Pick::Open(_) => {}
                }
                dlg.SetOptions(opts).ok()?;
                let _ = dlg.SetTitle(&HSTRING::from(title.as_str()));
                let filters = match &what {
                    Pick::Open(f) | Pick::Save(_, f) => f.clone(),
                    Pick::Folder => Vec::new(),
                };
                let names: Vec<(HSTRING, HSTRING)> = filters
                    .iter()
                    .map(|(n, p)| (HSTRING::from(n.as_str()), HSTRING::from(p.as_str())))
                    .collect();
                let specs: Vec<COMDLG_FILTERSPEC> = names
                    .iter()
                    .map(|(n, p)| COMDLG_FILTERSPEC {
                        pszName: PCWSTR(n.as_ptr()),
                        pszSpec: PCWSTR(p.as_ptr()),
                    })
                    .collect();
                if !specs.is_empty() {
                    let _ = dlg.SetFileTypes(&specs);
                }
                if let Pick::Save(name, _) = &what {
                    let _ = dlg.SetFileName(&HSTRING::from(name.as_str()));
                    // The one of the first filter (`*.sql`, `*.json`).
                    if let Some((_, pattern)) = filters.first() {
                        let ext = pattern.trim_start_matches("*.");
                        let _ = dlg.SetDefaultExtension(&HSTRING::from(ext));
                    }
                }
                let parent = owner.map(|h| HWND(h as *mut _));
                dlg.Show(parent).ok()?;
                let item = dlg.GetResult().ok()?;
                let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let path = name.to_string().ok().map(PathBuf::from);
                CoTaskMemFree(Some(name.0 as _));
                path
            })();
            CoUninitialize();
            result
        }
    })
    .join()
    .ok()
    .flatten()
}

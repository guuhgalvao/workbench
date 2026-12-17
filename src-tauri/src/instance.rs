//! One Workbench per user (phase 23): a second copy of the same root opens
//! its window; a copy of another root asks which of the two stays.

use std::path::{Path, PathBuf};
use std::process::Command;

use tauri::{AppHandle, Manager};
use workbench_core::platform::autostart::TRAY_ARG;
use workbench_core::root;

use crate::state::{AppState, lock, split_flags};
use crate::{dialog, window};

/// The other copy, to open when this one closes.
pub struct Relaunch {
    pub root: PathBuf,
    exe: PathBuf,
    args: Vec<String>,
}

/// The second copy that was started, with its arguments and folder.
pub fn second(app: &AppHandle, args: Vec<String>, cwd: String) {
    let args = split_flags(args);
    let state = app.state::<AppState>();
    let exe = args
        .first()
        .map(|a| Path::new(&cwd).join(a))
        .unwrap_or_default();
    let flag = args
        .windows(2)
        .find(|w| w[0] == "--root")
        .map(|w| Path::new(&cwd).join(&w[1]));
    let other = root::resolve(flag.as_deref(), Some(&exe)).layout.root;
    let tray_only = args.iter().any(|a| a == TRAY_ARG);
    if same(&other, &state.layout.root) {
        if !tray_only {
            window::open(app);
        }
    } else if !tray_only {
        // Opened by `wb` (--tray), another root is ignored: `wb` says why.
        *lock(&state.relaunch) = Some(Relaunch {
            root: other,
            exe,
            args: args.into_iter().skip(1).collect(),
        });
        dialog::other_root(app);
    }
}

fn same(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    n(a) == n(b)
}

/// At the very end of the app: the single instance is let go before the
/// other copy starts, or it would be handed back here.
pub fn relaunch(app: &AppHandle) {
    let Some(r) = lock(&app.state::<AppState>().relaunch).take() else {
        return;
    };
    tauri_plugin_single_instance::destroy(app);
    let _ = Command::new(&r.exe).args(&r.args).spawn();
}

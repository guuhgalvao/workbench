//! Notices changes made outside the app (`wb php use`, `wb integrate`,
//! Explorer, another tool) and refreshes the tray menu and the window.
//!
//! Every [`INTERVAL`] a thread reads a cheap fingerprint of what the menu
//! shows: the junction targets and the folder names of `bin\php`, `bin\node`
//! and `bin\pnpm`, and the user `Path`/`COMPOSER_HOME`/`PNPM_HOME` values.
//! No program runs, and the menu is rebuilt
//! only when the fingerprint changes.

use std::fmt::Write as _;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use workbench_core::integration::COMPOSER_HOME;
use workbench_core::platform::env;
use workbench_core::platform::junction;

use crate::state::AppState;
use crate::tray;

const INTERVAL: Duration = Duration::from_secs(2);

fn fingerprint(state: &AppState) -> String {
    let mut s = String::new();
    let l = &state.layout;
    for (link, dir) in [
        (l.current_link(), l.php_dir()),
        (l.node_current_link(), l.node_dir()),
        (l.pnpm_current_link(), l.pnpm_dir()),
        (l.yarn_dir().join("current"), l.yarn_dir()),
        (l.bun_current_link(), l.bun_dir()),
        (l.deno_current_link(), l.deno_dir()),
        (l.python_current_link(), l.python_dir()),
        (l.uv_current_link(), l.uv_dir()),
        (l.java_current_link(), l.java_dir()),
        (l.mysql_current_link(), l.mysql_dir()),
        (l.mailpit_current_link(), l.mailpit_dir()),
        (l.sqlite_current_link(), l.root.join(r"bin\sqlite")),
    ] {
        let _ = write!(s, "{:?}|", junction::read(&link));
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let _ = write!(s, "{names:?}|");
    }
    for name in [
        "Path",
        COMPOSER_HOME,
        workbench_core::tools::pnpm::PNPM_HOME,
    ] {
        let _ = write!(s, "{:?}|", env::read(&state.user, name).ok().flatten());
    }
    s
}

/// Starts the watcher thread. Called once, from `setup`.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("workbench-watch".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut last = fingerprint(&app.state::<AppState>());
            loop {
                std::thread::sleep(INTERVAL);
                let now = fingerprint(&app.state::<AppState>());
                if now != last {
                    last = now;
                    tray::refresh(&app);
                }
            }
        });
}

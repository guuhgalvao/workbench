//! Phase 11 in the app: the Cleanup screen and the "Espaço" card. The
//! analysis and the cleaning run in the queue (`jobs.rs`), on their own
//! thread, with progress and cancel; the result is kept in `data\cleanup`
//! and announced with `cleanup-changed`.
//!
//! The caches of WebView2 cannot go while the window is open: marked on the
//! screen, they go when it closes (`window_closed`).

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::appsettings;
use workbench_core::cleanup::{
    self, Category, Outcome, RunReport, RunTools, Scan, ScanOptions, Selection,
};
use workbench_core::install::download::{Progress, RecycleBin};
use workbench_core::platform::exec::RealRunner;

use crate::actions;
use crate::i18n;
use crate::jobs::{JobOutcome, Work};
use crate::state::AppState;
use crate::tr;
use crate::window;

/// Emitted after an analysis or a cleaning (and when the settings change).
pub const CLEANUP_CHANGED: &str = "cleanup-changed";

/// What the screen and the card show.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupView {
    pub scan: Option<Scan>,
    pub report: Option<RunReport>,
    pub settings: appsettings::Cleanup,
    /// The caches of WebView2 go when the window closes.
    pub webview_on_close: bool,
}

#[tauri::command]
pub fn get_cleanup(state: State<'_, AppState>) -> CleanupView {
    CleanupView {
        scan: cleanup::load_scan(&state.layout),
        report: cleanup::load_report(&state.layout),
        settings: appsettings::load(&state.layout)
            .map(|s| s.cleanup)
            .unwrap_or_default(),
        webview_on_close: state.clean_webview_on_close.load(Ordering::SeqCst),
    }
}

#[tauri::command]
pub fn start_clean_scan(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.jobs.push(Work::CleanScan)?;
    let _ = app.emit(crate::jobs::JOBS_CHANGED, state.jobs.list());
    Ok(())
}

/// Removes the items of the last analysis with these ids. The caches of
/// WebView2, when chosen with the window open, wait for it to close.
#[tauri::command]
pub fn apply_clean(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    webview_on_close: bool,
) -> Result<(), String> {
    state
        .clean_webview_on_close
        .store(webview_on_close, Ordering::SeqCst);
    if !ids.is_empty() {
        state.jobs.push(Work::CleanRun { ids })?;
        let _ = app.emit(crate::jobs::JOBS_CHANGED, state.jobs.list());
    }
    let _ = app.emit(CLEANUP_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn set_cleanup_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: appsettings::Cleanup,
) -> Result<(), String> {
    let mut s = appsettings::load(&state.layout).map_err(|e| e.to_string())?;
    s.cleanup = appsettings::Cleanup {
        idle_days: settings.idle_days.clamp(1, 3650),
        backup_days: settings.backup_days.clamp(1, 3650),
        ..settings
    };
    appsettings::save(&state.layout, &s).map_err(|e| e.to_string())?;
    let _ = app.emit(CLEANUP_CHANGED, ());
    Ok(())
}

/// Opens a folder of the screen (`_archive`, a project) in the Explorer:
/// only under the root or a project root of the last analysis.
#[tauri::command]
pub fn open_cleanup_folder(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let p = std::path::PathBuf::from(&path);
    let inside_root = cleanup::remove::is_inside(&p, &state.layout.root);
    let a_project = cleanup::load_scan(&state.layout).is_some_and(|s| {
        s.projects
            .iter()
            .any(|q| cleanup::remove::is_inside(&p, &q.path))
    });
    if !(inside_root || a_project) || !p.is_dir() {
        return Err(tr!(i18n::t().errors.not_cleanup_folder, path = path));
    }
    actions::open_folder(&p)
}

fn summary(r: &RunReport) -> JobOutcome {
    JobOutcome {
        clean_removed: Some(
            r.results
                .iter()
                .filter(|x| x.outcome == Outcome::Removed)
                .count(),
        ),
        clean_kept: Some(
            r.results
                .iter()
                .filter(|x| x.outcome != Outcome::Removed)
                .count(),
        ),
        clean_freed: Some(r.freed()),
        clean_estimated: Some(r.estimated),
        ..JobOutcome::default()
    }
}

/// The analysis (a job of the queue).
pub(crate) fn run_scan(
    app: &AppHandle,
    progress: &dyn Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let opts = ScanOptions {
        // Phase 25: the caches of the areas in use only.
        categories: state.areas().categories(),
        window_open: Some(app.get_webview_window(window::LABEL).is_some()),
        downloads_busy: state.jobs.versions_busy(),
        ..ScanOptions::default()
    };
    let s = cleanup::scan(&state.layout, &opts, progress)?;
    if s.cancelled {
        return Err(workbench_core::Error::Cancelled);
    }
    cleanup::save_scan(&state.layout, &s)?;
    let _ = app.emit(CLEANUP_CHANGED, ());
    Ok(JobOutcome {
        clean_items: Some(s.items.len()),
        clean_estimated: Some(s.marked_freeable()),
        ..JobOutcome::default()
    })
}

/// The cleaning of `ids` (a job of the queue).
pub(crate) fn run_clean(
    app: &AppHandle,
    ids: &[String],
    progress: &dyn Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let s = cleanup::load_scan(&state.layout).ok_or_else(|| workbench_core::Error::BadData {
        what: i18n::t().errors.scan.clone(),
        message: i18n::t().errors.no_scan.clone(),
    })?;
    let items = cleanup::select(
        &s,
        &Selection {
            ids: ids.to_vec(),
            ..Selection::default()
        },
    );
    let r = cleanup::run(
        &state.layout,
        &items,
        &RunTools {
            trash: &RecycleBin,
            runner: &RealRunner,
            progress,
        },
    );
    cleanup::save_report(&state.layout, &r)?;
    cleanup::forget_removed(&state.layout, &r);
    let _ = app.emit(CLEANUP_CHANGED, ());
    if r.cancelled {
        return Err(workbench_core::Error::Cancelled);
    }
    Ok(summary(&r))
}

/// After the window is destroyed: the caches of WebView2, when marked, once
/// its processes let go of `data\webview2` (up to 30 s).
pub fn window_closed(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.clean_webview_on_close.swap(false, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let started = Instant::now();
        while cleanup::webview_open(&state.layout) && started.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(500));
        }
        if app.get_webview_window(window::LABEL).is_some() || cleanup::webview_open(&state.layout) {
            return;
        }
        let opts = ScanOptions {
            categories: vec![Category::Webview],
            window_open: Some(false),
            ..ScanOptions::default()
        };
        let Ok(s) = cleanup::scan(
            &state.layout,
            &opts,
            &workbench_core::install::download::NoProgress,
        ) else {
            return;
        };
        let items = cleanup::select(&s, &Selection::default());
        let r = cleanup::run(
            &state.layout,
            &items,
            &RunTools {
                trash: &RecycleBin,
                runner: &RealRunner,
                progress: &workbench_core::install::download::NoProgress,
            },
        );
        // The last report stays the one of the screen; only the analysis
        // loses what went.
        cleanup::forget_removed(&state.layout, &r);
    });
}

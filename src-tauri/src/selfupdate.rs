//! The update of Workbench itself (phase 24) in the app: looking for a
//! version, the download with its progress, and the hand-over to the guardian
//! (`workbench_core::selfupdate`), which swaps the executables after the tray
//! exits. Nothing happens without a request: "look by itself" is off until
//! the person turns it on, and it only looks.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::appsettings::{self, UpdateChannel};
use workbench_core::install::download::{Progress, RecycleBin, Stage, Tools};
use workbench_core::platform::autostart::TRAY_ARG;
use workbench_core::platform::exec::{RealRunner, Runner};
use workbench_core::selfupdate::{
    self, AppVersion, Ask, Journal, Outcome, Phase, Release, Startup, Swap,
};
use workbench_core::services::supervisor::Supervisor;
use workbench_core::{Layout, services, web};

use crate::i18n::{self, t};
use crate::state::{AppState, lock, split_flags};
use crate::{dialog, tr, tray, window};

pub const CHANGED: &str = "self-update-changed";

/// How often "look by itself" asks while the tray is open.
const EVERY: u64 = 24 * 3600;
/// How long the new tray waits for the guardian to say how it ended.
const VERDICT: Duration = Duration::from_secs(120);

/// What is going on.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Busy {
    Checking,
    /// The download and its checks.
    Preparing {
        to: AppVersion,
        stage: Option<Stage>,
    },
    /// The services stop; then Workbench closes and opens again.
    Stopping {
        to: AppVersion,
    },
}

/// How the last swap ended, until the person closes the message.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Last {
    kind: selfupdate::Kind,
    from: AppVersion,
    to: AppVersion,
    phase: Phase,
    error: Option<String>,
    notes: String,
}

#[derive(Default)]
pub struct UpdateHost {
    busy: Mutex<Option<Busy>>,
    /// Held while a swap is prepared: one at a time.
    working: AtomicBool,
    last: Mutex<Option<Last>>,
    error: Mutex<Option<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    current: AppVersion,
    auto: bool,
    channel: UpdateChannel,
    /// When GitHub answered for the last time.
    checked_at: Option<String>,
    available: Option<Release>,
    /// The version "go back" goes to.
    rollback: Option<AppVersion>,
    busy: Option<Busy>,
    last: Option<Last>,
    error: Option<String>,
}

/// What the confirmation shows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePlanView {
    from: AppVersion,
    to: AppVersion,
    date: String,
    size: Option<u64>,
    notes: String,
    /// The services that stop and start again.
    services: Vec<String>,
    /// The sites that stop being shared.
    shares: usize,
    /// A download or an install runs: wait for it.
    queue_busy: bool,
}

fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

fn changed(app: &AppHandle) {
    let _ = app.emit(CHANGED, ());
}

fn view(state: &AppState) -> UpdateView {
    let current = AppVersion::current();
    let settings = appsettings::load(&state.layout).unwrap_or_default().update;
    let list = selfupdate::cached(&state.layout);
    let host = &state.self_update;
    UpdateView {
        available: list
            .as_ref()
            .and_then(|l| l.newer(settings.channel, &current).cloned()),
        checked_at: list.map(|l| l.checked_at),
        rollback: selfupdate::rollback_target(&state.layout, &current).map(|b| b.info.version),
        auto: settings.auto,
        channel: settings.channel,
        busy: lock(&host.busy).clone(),
        last: lock(&host.last).clone(),
        error: lock(&host.error).clone(),
        current,
    }
}

/// The version the tray menu offers.
pub fn available(state: &AppState) -> Option<AppVersion> {
    if state.self_update.working.load(Ordering::SeqCst) {
        return None;
    }
    let channel = appsettings::load(&state.layout).ok()?.update.channel;
    selfupdate::cached(&state.layout)?
        .newer(channel, &AppVersion::current())
        .map(|r| r.version.clone())
}

#[tauri::command]
pub async fn get_self_update(app: AppHandle) -> Result<UpdateView, String> {
    tauri::async_runtime::spawn_blocking(move || view(&app.state::<AppState>()))
        .await
        .map_err(|e| e.to_string())
}

/// Asks GitHub; the tray menu shows what was found.
fn check(app: &AppHandle, ask: Ask) -> Result<(), String> {
    let state = app.state::<AppState>();
    let fetcher = selfupdate::fetcher(&state.layout, state.update_dir.as_deref()).map_err(err)?;
    {
        let mut busy = lock(&state.self_update.busy);
        if busy.is_some() {
            return Ok(());
        }
        *busy = Some(Busy::Checking);
    }
    changed(app);
    let r = selfupdate::releases(&state.layout, fetcher.as_ref(), ask);
    {
        // An update may have started meanwhile: its state stays.
        let mut busy = lock(&state.self_update.busy);
        if matches!(*busy, Some(Busy::Checking)) {
            *busy = None;
        }
    }
    changed(app);
    tray::refresh(app);
    r.map(|_| ()).map_err(err)
}

#[tauri::command]
pub async fn check_self_update(app: AppHandle) -> Result<UpdateView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        check(&app, Ask::Now)?;
        Ok(view(&app.state::<AppState>()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_self_update_settings(
    app: AppHandle,
    auto: bool,
    channel: UpdateChannel,
) -> Result<UpdateView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut s = appsettings::load(&state.layout).map_err(err)?;
        let turned_on = auto && !s.update.auto;
        s.update.auto = auto;
        s.update.channel = channel;
        appsettings::save(&state.layout, &s).map_err(err)?;
        let _ = app.emit("settings-changed", &s);
        changed(&app);
        tray::refresh(&app);
        if turned_on {
            let app = app.clone();
            std::thread::spawn(move || {
                let _ = check(&app, Ask::Old);
            });
        }
        Ok(view(&state))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Closes the message about the last swap, or about an error.
#[tauri::command]
pub fn dismiss_self_update(app: AppHandle, state: State<'_, AppState>) {
    lock(&state.self_update.last).take();
    lock(&state.self_update.error).take();
    changed(&app);
}

/// The services that are running, and how many sites are shared.
fn running(sup: &Supervisor) -> (Vec<String>, usize) {
    let active = sup.active();
    (
        active
            .iter()
            .filter(|k| services::KEYS.contains(&k.as_str()))
            .cloned()
            .collect(),
        active.iter().filter(|k| k.starts_with("share-")).count(),
    )
}

fn release(state: &AppState, version: &AppVersion) -> Result<Release, String> {
    let current = AppVersion::current();
    selfupdate::cached(&state.layout)
        .and_then(|l| l.find(version).cloned())
        .filter(|r| r.version > current)
        .ok_or_else(|| tr!(t().update.not_found, version = version))
}

/// `version`: the release to update to; `None`: going back.
#[tauri::command]
pub async fn plan_self_update(
    app: AppHandle,
    version: Option<AppVersion>,
) -> Result<UpdatePlanView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let current = AppVersion::current();
        let (keys, shares) = state.supervisor.get().map(running).unwrap_or_default();
        let services = state
            .supervisor
            .get()
            .map(|s| keys.iter().map(|k| s.status_of(k).label).collect())
            .unwrap_or_default();
        let (to, date, size, notes) = match &version {
            Some(v) => {
                let r = release(&state, v)?;
                (r.version, r.date, r.size, r.notes)
            }
            None => {
                let b = selfupdate::rollback_target(&state.layout, &current)
                    .ok_or_else(|| t().update.no_rollback.clone())?;
                let date = b.info.at.chars().take(10).collect();
                (b.info.version, date, None, String::new())
            }
        };
        Ok(UpdatePlanView {
            from: current,
            to,
            date,
            size,
            notes,
            services,
            shares,
            queue_busy: state.jobs.busy(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn apply_self_update(app: AppHandle, version: AppVersion) -> Result<(), String> {
    let r = release(&app.state::<AppState>(), &version)?;
    start(&app, move |app| download_and_swap(app, &r))
}

#[tauri::command]
pub fn rollback_self_update(app: AppHandle) -> Result<(), String> {
    start(&app, rollback_now)
}

/// The same as the window, from the tray menu (already confirmed there).
pub fn start_from_tray(app: &AppHandle, version: &AppVersion) {
    let r = match release(&app.state::<AppState>(), version) {
        Ok(r) => r,
        Err(e) => return dialog::error_async(&t().window.title, &t().update.failed, &e),
    };
    if let Err(e) = start(app, move |app| {
        let done = download_and_swap(app, &r);
        if let Err(e) = &done {
            dialog::error_async(&t().window.title, &t().update.failed, e);
        }
        done
    }) {
        dialog::error_async(&t().window.title, &t().update.failed, &e);
    }
}

/// What `wb self update --apply` asks: the version it already downloaded and
/// checked is checked again here.
pub fn update_from_wb(app: &AppHandle, version: &str) -> Result<(), String> {
    let version = AppVersion::parse_newer(version, &AppVersion::current()).map_err(err)?;
    let state = app.state::<AppState>();
    let staged = selfupdate::check_staged(
        &state.layout,
        &RealRunner,
        &version,
        signer(&state)?.as_deref(),
    )
    .map_err(err)?;
    let notes = selfupdate::cached(&state.layout)
        .and_then(|l| l.find(&version).map(|r| r.notes.clone()))
        .unwrap_or_default();
    start(app, move |app| {
        swap(app, Swap::update(AppVersion::current(), &staged, notes))
    })
}

pub fn rollback_from_wb(app: &AppHandle) -> Result<(), String> {
    start(app, rollback_now)
}

/// Who signed the Workbench in use.
fn signer(state: &AppState) -> Result<Option<String>, String> {
    RealRunner
        .signer(&state.layout.workbench_exe())
        .map_err(err)
}

/// Runs one swap on a thread; an error stays for the window to show.
fn start(
    app: &AppHandle,
    work: impl FnOnce(&AppHandle) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.jobs.busy() {
        return Err(t().update.queue_busy.clone());
    }
    if state.self_update.working.swap(true, Ordering::SeqCst) {
        return Err(t().update.already.clone());
    }
    lock(&state.self_update.error).take();
    let app = app.clone();
    std::thread::spawn(move || {
        let done = work(&app);
        let state = app.state::<AppState>();
        // Done: the app is already closing, and nothing else may start.
        if let Err(e) = done {
            *lock(&state.self_update.error) = Some(e);
            *lock(&state.self_update.busy) = None;
            state.self_update.working.store(false, Ordering::SeqCst);
            changed(&app);
            tray::refresh(&app);
        }
    });
    Ok(())
}

/// The progress of the download, told to the window a few times a second.
struct Reporter<'a> {
    app: &'a AppHandle,
    to: AppVersion,
    told: Mutex<Option<Instant>>,
}

impl Progress for Reporter<'_> {
    fn report(&self, stage: Stage) {
        let moving = matches!(
            stage,
            Stage::Downloading { .. } | Stage::Extracting { .. } | Stage::Transferring { .. }
        );
        *lock(&self.app.state::<AppState>().self_update.busy) = Some(Busy::Preparing {
            to: self.to.clone(),
            stage: Some(stage),
        });
        let mut told = lock(&self.told);
        if moving && told.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
            return;
        }
        *told = Some(Instant::now());
        changed(self.app);
    }

    fn cancelled(&self) -> bool {
        false
    }
}

fn download_and_swap(app: &AppHandle, r: &Release) -> Result<(), String> {
    let state = app.state::<AppState>();
    let fetcher = selfupdate::fetcher(&state.layout, state.update_dir.as_deref()).map_err(err)?;
    let progress = Reporter {
        app,
        to: r.version.clone(),
        told: Mutex::new(None),
    };
    let tools = Tools {
        fetcher: fetcher.as_ref(),
        trash: &RecycleBin,
        progress: &progress,
    };
    let signer = signer(&state)?;
    let staged = selfupdate::prepare(&state.layout, &tools, &RealRunner, r, signer.as_deref())
        .map_err(err)?;
    swap(
        app,
        Swap::update(AppVersion::current(), &staged, r.notes.clone()),
    )
}

fn rollback_now(app: &AppHandle) -> Result<(), String> {
    let current = AppVersion::current();
    let b = selfupdate::rollback_target(&app.state::<AppState>().layout, &current)
        .ok_or_else(|| t().update.no_rollback.clone())?;
    swap(app, Swap::rollback(current, &b))
}

/// The flags this process was opened with, for the one the guardian opens.
fn own_args() -> Vec<String> {
    split_flags(std::env::args())
        .into_iter()
        .skip(1)
        .filter(|a| a != TRAY_ARG)
        .collect()
}

/// Stops the services cleanly (never by force), hands over to the guardian
/// and closes. Whatever fails, the services start again and nothing changed.
fn swap(app: &AppHandle, mut s: Swap) -> Result<(), String> {
    let state = app.state::<AppState>();
    let layout = &state.layout;
    *lock(&state.self_update.busy) = Some(Busy::Stopping { to: s.to.clone() });
    changed(app);
    let sup = state.supervisor.get();
    s.services = sup.map(|s| running(s).0).unwrap_or_default();
    s.window = app.get_webview_window(window::LABEL).is_some();
    s.args = own_args();
    s.wait_for = Some(std::process::id());
    let back = s.services.clone();
    let done = (|| {
        let left = sup
            .map(|s| s.stop_all_clean(Duration::from_secs(60)))
            .unwrap_or_default();
        if !left.is_empty() {
            return Err(tr!(t().update.still_running, services = left.join(", ")));
        }
        // Something may have been queued meanwhile.
        if state.jobs.busy() {
            return Err(t().update.queue_busy.clone());
        }
        let j = selfupdate::begin(layout, s).map_err(err)?;
        selfupdate::start_guard(layout, &j).map_err(err)
    })();
    if let Err(e) = done {
        if let Some(j) = selfupdate::journal(layout).filter(|j| j.phase == Phase::Abandoned) {
            let _ = selfupdate::finish(layout, &RecycleBin, &j);
        }
        if let Some(sup) = sup {
            start_services(sup, layout, &back);
        }
        return Err(e);
    }
    // One started meanwhile (the window, wb) also stops cleanly: what is left
    // when this process ends is killed.
    if let Some(sup) = sup {
        sup.stop_all_clean(Duration::from_secs(20));
    }
    app.exit(0);
    Ok(())
}

fn start_services(sup: &Supervisor, layout: &Layout, keys: &[String]) {
    for k in keys {
        // A failure is in the log and in the state of the service.
        let _ = web::start_service(sup, layout, k);
    }
}

// ------------------------------------------------------------------- startup

/// `Workbench.exe --update-guard <journal>`: the copy in `data\backup`.
pub fn guard(args: &[String]) -> i32 {
    let root: Option<PathBuf> = args
        .first()
        .and_then(|a| Path::new(a).ancestors().nth(3).map(Path::to_path_buf));
    let outcome = selfupdate::guard_main(args);
    i18n::set(
        &root
            .and_then(|r| appsettings::load(&Layout::new(r)).ok())
            .map(|s| s.language)
            .unwrap_or_else(|| appsettings::SYSTEM_LANGUAGE.to_string()),
    );
    let (title, text) = match outcome {
        Ok(Outcome::Updated(_) | Outcome::Nothing) => return 0,
        Ok(Outcome::Reverted { to, error }) => (tr!(t().update.reverted, version = to), error),
        Ok(Outcome::Abandoned { to, error }) => (tr!(t().update.abandoned, version = to), error),
        Err(e) => (t().update.failed.clone(), e.to_string()),
    };
    dialog::error(&t().window.title, &title, &text);
    1
}

/// Before the tray exists: what to do about a swap. `None`: this process
/// exits (the guardian has the word, or gets it now).
pub fn on_start(layout: &Layout) -> Option<Startup> {
    match selfupdate::startup(layout, &AppVersion::current()) {
        Startup::Busy => None,
        Startup::Resume => match selfupdate::resume(layout, Some(std::process::id())) {
            Ok(()) => None,
            // Without a guardian, the Workbench that is here opens anyway.
            Err(_) => Some(Startup::Normal),
        },
        s => Some(s),
    }
}

/// Puts away the swap that brought this process, and returns the services it
/// had stopped. Waits for the guardian first: until it is sure, it may end
/// this process, and the services with it.
pub fn conclude(app: &AppHandle, how: Startup) -> Vec<String> {
    let state = app.state::<AppState>();
    let j: Option<Journal> = match how {
        Startup::Finished(j) => Some(*j),
        Startup::Wait => selfupdate::wait_finished(&state.layout, &AppVersion::current(), VERDICT),
        _ => None,
    };
    let Some(j) = j else {
        return Vec::new();
    };
    let _ = selfupdate::finish(&state.layout, &RecycleBin, &j);
    *lock(&state.self_update.last) = Some(Last {
        kind: j.kind,
        from: j.from,
        to: j.to,
        phase: j.phase,
        error: j.error,
        notes: j.notes,
    });
    changed(app);
    tray::refresh(app);
    j.services
}

/// "Look by itself": when the tray opens and once a day, only when it is on.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("workbench-self-update".into())
        .spawn(move || {
            loop {
                let state = app.state::<AppState>();
                let auto = appsettings::load(&state.layout).is_ok_and(|s| s.update.auto);
                let old = selfupdate::cached(&state.layout).is_none_or(|l| l.is_older_than(EVERY));
                if auto && old {
                    // No network is no news: the next hour tries again.
                    let _ = check(&app, Ask::Old);
                }
                std::thread::sleep(Duration::from_secs(3600));
            }
        });
}

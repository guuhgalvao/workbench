//! Tray icon with a native menu (no WebView). The menu is rebuilt from the
//! core by [`refresh`]: at start, after every action, when the cursor enters
//! the icon (at most once a second) and when [`crate::watch`] sees a change
//! made outside the app, such as `wb php use`.

use std::time::{Duration, Instant};

use tauri::image::Image;
use tauri::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
use workbench_core::tools::{self, Tool};
use workbench_core::{php, php::discovery};

use crate::actions;
use crate::dialog;
use crate::i18n::t;
use crate::state::{AppState, Snapshot, snapshot};
use crate::tr;
use crate::window;

mod menu;

use menu::*;

const TRAY_ID: &str = "main";
const PHP_PREFIX: &str = "php:";
const NODE_PREFIX: &str = "node:";
const PNPM_PREFIX: &str = "pnpm:";
const PYTHON_PREFIX: &str = "python:";
const UV_PREFIX: &str = "uv:";
const JAVA_PREFIX: &str = "java:";
const YARN_PREFIX: &str = "yarn:";
const BUN_PREFIX: &str = "bun:";
const DENO_PREFIX: &str = "deno:";
const SVC_START: &str = "svc-start:";
const SVC_STOP: &str = "svc-stop:";
const SVC_RESTART: &str = "svc-restart:";
const SVC_LOG: &str = "svc-log:";
const SITE_OPEN: &str = "site-open:";
const SITE_SHARE: &str = "site-share:";
const SITE_UNSHARE: &str = "site-unshare:";
const SITE_COPY: &str = "site-copy:";
const HOVER_INTERVAL: Duration = Duration::from_secs(1);

/// Event the window listens to (`state-changed`).
pub const STATE_CHANGED: &str = "state-changed";

/// Creates the tray icon. Called once, from `setup`.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let snap = snapshot(&state);
    let menu = build_menu(app, snap.as_ref().ok())?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip(snap.as_ref().ok(), &state.dns.state(), None))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(on_tray_event);
    match small_icon() {
        Some(icon) => builder = builder.icon(icon),
        None => {
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
        }
    }
    let tray = builder.build(app)?;
    *state.tray.lock().unwrap_or_else(|e| e.into_inner()) = Some(tray);
    if let Err(e) = snap {
        dialog::error_async(&t().window.title, &t().tray.read_failed, &e.to_string());
    }
    Ok(())
}

/// The icon of the executable at the small-icon size (16 px at 100%): the
/// .ico has the small design for 16 to 32 px, which Windows then picks
/// instead of shrinking the 32 px one.
fn small_icon() -> Option<Image<'static>> {
    // SAFETY: GetSystemMetrics has no preconditions.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let size = u32::try_from(size).ok().filter(|s| *s > 0).unwrap_or(16);
    Image::from_app_icon_resource(size).ok()
}

fn tooltip(s: Option<&Snapshot>, dns: &crate::dns::DnsState, job: Option<String>) -> String {
    let mut base = match s.and_then(|s| s.active.as_deref()) {
        Some(v) => tr!(t().tray.tooltip_php, version = v),
        None => t().tray.tooltip_none.clone(),
    };
    if let Some(v) = s.and_then(|s| s.node.active.as_deref()) {
        base.push_str(&format!(" · Node {v}"));
    }
    if let Some(s) = s {
        // The PHP groups of the sites go with Nginx in the tooltip.
        for svc in s.services.iter().filter(|x| !x.key.starts_with("php-")) {
            if svc.state.is_active() {
                let name = svc.label.split(' ').next().unwrap_or(&svc.key);
                let mark = match svc.state {
                    workbench_core::services::supervisor::State::Running
                        if !svc.conflicts.is_empty() =>
                    {
                        "⚠"
                    }
                    workbench_core::services::supervisor::State::Running => "●",
                    _ => "…",
                };
                base.push_str(&format!(" · {name} {mark}"));
            }
        }
    }
    match dns {
        crate::dns::DnsState::Running { .. } => base.push_str(" · DNS ●"),
        crate::dns::DnsState::Failed { .. } => base.push_str(" · DNS ⚠"),
        crate::dns::DnsState::Off => {}
    }
    match job {
        Some(j) => format!("{base}\n{j}"),
        None => base,
    }
}

/// Updates only the tooltip (the progress of a download). Any thread.
pub fn refresh_tooltip(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = handle.state::<AppState>();
        let snap = snapshot(&state).ok();
        let tray: Option<TrayIcon> = state.tray.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(tray) = tray {
            let _ = tray.set_tooltip(Some(tooltip(
                snap.as_ref(),
                &state.dns.state(),
                state.jobs.running_text(),
            )));
        }
    });
}

/// Rereads the environment, rebuilds the menu and the tooltip (on the main
/// thread) and tells the window. Safe to call from any thread.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let state = handle.state::<AppState>();
        let snap = snapshot(&state).ok();
        let tray: Option<TrayIcon> = state.tray.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(tray) = tray {
            if let Ok(menu) = build_menu(&handle, snap.as_ref()) {
                let _ = tray.set_menu(Some(menu));
            }
            let _ = tray.set_tooltip(Some(tooltip(
                snap.as_ref(),
                &state.dns.state(),
                state.jobs.running_text(),
            )));
        }
        let _ = handle.emit(STATE_CHANGED, ());
    });
}

/// Runs a service action off the main thread; an error goes to a dialog.
fn service_action(
    app: &AppHandle,
    what: &str,
    f: impl FnOnce(&workbench_core::services::supervisor::Supervisor) -> Result<(), String>
    + Send
    + 'static,
) {
    let Some(sup) = app.state::<AppState>().supervisor.get().cloned() else {
        return;
    };
    let what = what.to_string();
    std::thread::spawn(move || {
        if let Err(e) = f(&sup) {
            dialog::error_async(&t().window.title, &what, &e);
        }
    });
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id.as_ref();
    if let Some(k) = id.strip_prefix(SVC_START) {
        let k = k.to_string();
        let layout = app.state::<AppState>().layout.clone();
        service_action(app, &t().tray.start_failed, move |s| {
            workbench_core::web::start_service(s, &layout, &k).map_err(|e| e.to_string())
        });
        return;
    }
    if let Some(k) = id.strip_prefix(SVC_STOP) {
        let k = k.to_string();
        service_action(app, &t().tray.stop_failed, move |s| {
            workbench_core::web::stop_service(s, &k)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        return;
    }
    if let Some(k) = id.strip_prefix(SVC_RESTART) {
        let k = k.to_string();
        let layout = app.state::<AppState>().layout.clone();
        service_action(app, &t().tray.restart_failed, move |s| {
            crate::services::restart_one(s, &layout, &k)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        return;
    }
    if let Some(name) = id.strip_prefix(SITE_SHARE) {
        crate::share::start_from_tray(app, name.to_string());
        return;
    }
    if let Some(name) = id.strip_prefix(SITE_UNSHARE) {
        crate::share::stop_from_tray(app, name.to_string());
        return;
    }
    if let Some(name) = id.strip_prefix(SITE_COPY) {
        let url = app
            .state::<AppState>()
            .supervisor
            .get()
            .and_then(|s| s.status_of(&workbench_core::web::share::key(name)).found);
        if let Some(url) = url
            && let Err(e) = crate::clipboard::set_text(&url)
        {
            dialog::error_async(&t().window.title, &t().tray.copy_failed, &e);
        }
        return;
    }
    if let Some(name) = id.strip_prefix(SITE_OPEN) {
        let state = app.state::<AppState>();
        let url = crate::web::tray_sites(&state)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, u)| u);
        if let Some(url) = url
            && let Err(e) = actions::open_site_url(&url)
        {
            dialog::error_async(&t().window.title, &t().tray.open_site_failed, &e);
        }
        return;
    }
    if let Some(k) = id.strip_prefix(SVC_LOG) {
        let path = app
            .state::<AppState>()
            .layout
            .logs_dir()
            .join(format!("{k}.log"));
        if let Err(e) = actions::edit_file(&path) {
            dialog::error_async(&t().window.title, &t().tray.open_log_failed, &e);
        }
        return;
    }
    if let Some(name) = id.strip_prefix(PHP_PREFIX) {
        let state = app.state::<AppState>();
        match php::use_version(&state.layout, name) {
            Ok(_) => crate::services::web_changed(app),
            Err(e) => {
                dialog::error_async(&t().window.title, &t().tray.use_php_failed, &e.to_string())
            }
        }
        // Also fixes the check mark Windows toggled on the clicked item.
        refresh(app);
        return;
    }
    for (prefix, tool) in [
        (NODE_PREFIX, Tool::Node),
        (PNPM_PREFIX, Tool::Pnpm),
        (PYTHON_PREFIX, Tool::Python),
        (UV_PREFIX, Tool::Uv),
        (JAVA_PREFIX, Tool::Java),
        (YARN_PREFIX, Tool::Yarn),
        (BUN_PREFIX, Tool::Bun),
        (DENO_PREFIX, Tool::Deno),
    ] {
        if let Some(name) = id.strip_prefix(prefix) {
            let state = app.state::<AppState>();
            if let Err(e) = tools::use_version(&state.layout, tool, name) {
                dialog::error_async(
                    &t().window.title,
                    &tr!(t().tray.use_tool_failed, tool = tool.label()),
                    &e.to_string(),
                );
            }
            refresh(app);
            return;
        }
    }
    match id {
        "self-update" => dialog::self_update(app),
        "node-page" => window::open_page(app, "node"),
        "services-page" => window::open_page(app, "services"),
        "dns-page" => window::open_page(app, "domains"),
        "dns-on" | "dns-off" => {
            let app = app.clone();
            let on = id == "dns-on";
            std::thread::spawn(move || {
                if let Err(e) = crate::dns::set_enabled(&app, on) {
                    dialog::error_async(&t().window.title, &t().tray.dns_failed, &e);
                } else if let crate::dns::DnsState::Failed { message } =
                    app.state::<AppState>().dns.state()
                {
                    dialog::error_async(&t().window.title, &t().tray.dns_start_failed, &message);
                }
            });
        }
        "sites-page" => window::open_page(app, "sites"),
        "new-project-page" => window::open_page(app, "new-project"),
        "projects-page" => window::open_page(app, "projects"),
        "svc-start-all" => {
            let layout = app.state::<AppState>().layout.clone();
            service_action(app, &t().tray.start_all_failed, move |s| {
                let errors = crate::services::start_all(s, &layout);
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors.join("\n"))
                }
            });
        }
        "svc-stop-all" => service_action(app, &t().tray.stop_all_failed, |s| {
            crate::services::stop_all(s).map_err(|e| e.to_string())
        }),
        "mailbox" => {
            let url = crate::services::mailbox_url(&app.state::<AppState>());
            if let Err(e) = actions::open_url(&url) {
                dialog::error_async(&t().window.title, &t().tray.mailbox_failed, &e);
            }
        }
        "pnpm-page" => window::open_page(app, "pnpm"),
        "yarn-page" => window::open_page(app, "yarn"),
        "bun-page" => window::open_page(app, "bun"),
        "deno-page" => window::open_page(app, "deno"),
        "python-page" => window::open_page(app, "python"),
        "uv-page" => window::open_page(app, "uv"),
        "java-page" => window::open_page(app, "java"),
        "composer-page" => window::open_page(app, "composer"),
        "install-php" => window::open_page(app, "php"),
        "install-nginx" => window::open_page(app, "nginx"),
        "git-page" => window::open_page(app, "git"),
        "open" => window::open(app),
        "profile" => window::open_page(app, "profile"),
        "setup" => window::open_page(app, "setup"),
        "terminal" => {
            if let Err(e) = open_active_terminal(app) {
                dialog::error_async(&t().window.title, &t().tray.terminal_failed, &e);
            }
        }
        "root-folder" => {
            let root = app.state::<AppState>().layout.root.clone();
            if let Err(e) = actions::open_folder(&root) {
                dialog::error_async(&t().window.title, &t().tray.folder_failed, &e);
            }
        }
        "integrate" => dialog::integrate(app),
        "disconnect" => dialog::disconnect(app),
        "quit" => {
            let state = app.state::<AppState>();
            // "Sair" closes only: a switch of root that was given up is gone.
            crate::state::lock(&state.relaunch).take();
            let services = state
                .supervisor
                .get()
                .map(|s| s.active())
                .unwrap_or_default();
            if state.jobs.busy() || !services.is_empty() {
                dialog::quit_while_busy(app);
            } else {
                app.exit(0);
            }
        }
        _ => {}
    }
}

/// "Terminal (PHP ativo)": the same terminal as the version card.
fn open_active_terminal(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let found = discovery::discover(&state.layout).map_err(|e| e.to_string())?;
    let php::Active::Build { install } =
        php::active(&state.layout, &found).map_err(|e| e.to_string())?
    else {
        return Err(t().tray.no_active.clone());
    };
    let apps = state.layout.root.join("apps");
    let start = if apps.is_dir() {
        apps
    } else {
        state.layout.root.clone()
    };
    actions::open_terminal(&install, &start)
}

/// Clicks (the Windows default, decided on 20/11/2026): the left button
/// opens the window; the right one opens the menu (shown by the tray-icon
/// crate).
fn on_tray_event(tray: &TrayIcon, event: TrayIconEvent) {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } => window::open(tray.app_handle()),
        TrayIconEvent::Enter { .. } => {
            let app = tray.app_handle();
            let state = app.state::<AppState>();
            let mut last = state
                .last_hover_refresh
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let due = last.is_none_or(|t| t.elapsed() >= HOVER_INTERVAL);
            if due {
                *last = Some(Instant::now());
                drop(last);
                refresh(app);
            }
        }
        _ => {}
    }
}

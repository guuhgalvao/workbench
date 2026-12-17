//! The React window: created on demand, destroyed when closed (the close
//! button is not intercepted). The app keeps running in the tray because
//! `main` prevents the exit requested when the last window closes.
//!
//! Windows 11 look: Mica behind a transparent window and webview (the page
//! paints only its cards), the system theme (`theme(None)`) and the native
//! title bar.
//!
//! The window is created hidden and shown by the page once it has painted
//! (`show_window`), so the empty transparent frame never shows; a timer
//! shows it anyway if the page never asks.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::utils::config::Color;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use workbench_core::appsettings::{self, Accent, Theme};

use crate::dialog;
use crate::i18n::{self, t};
use crate::state::{AppState, lock};

pub const LABEL: &str = "main";

/// Event that switches the page of an open window (`navigate`).
pub const NAVIGATE: &str = "navigate";

/// Opens the window on a page ("profile"): switches the open window, or
/// creates it there.
pub fn open_page(app: &AppHandle, page: &str) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.emit(NAVIGATE, page);
    } else {
        *lock(&app.state::<AppState>().start_page) = Some(page.to_string());
    }
    open(app);
}

/// The title of the window, in the language in use.
fn title(state: &AppState) -> &'static str {
    if state.is_test() {
        &t().window.title_test
    } else {
        &t().window.title
    }
}

fn window_theme(theme: Theme) -> Option<tauri::Theme> {
    match theme {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    }
}

/// After a change of language or theme: the title and the theme (with the
/// Mica) of the open window.
pub fn apply_settings(app: &AppHandle, theme: Theme) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_title(title(&app.state::<AppState>()));
        let _ = w.set_theme(window_theme(theme));
    }
}

/// Runs before the page: the accent mode and the theme (so neither the
/// Windows color nor the other theme flashes), the language (phase 17) and
/// the start page.
fn init_script(state: &AppState) -> String {
    let settings = appsettings::load(&state.layout).ok();
    let accent = match settings.as_ref().map(|s| s.accent) {
        Some(Accent::System) => "system",
        _ => "brand",
    };
    let theme = match settings.as_ref().map(|s| s.theme) {
        Some(Theme::Light) => "light",
        Some(Theme::Dark) => "dark",
        _ => "system",
    };
    // Tags of the catalogs: plain ASCII.
    let (lang, system) = (i18n::current(), i18n::system());
    let page = lock(&state.start_page).take();
    script_text(accent, theme, lang, system, page.as_deref())
}

/// The text of [`init_script`]. It runs before the document has its `<html>`
/// element (`document.documentElement` is `null` then): the globals come
/// first, and the attributes wait for the element.
fn script_text(accent: &str, theme: &str, lang: &str, system: &str, page: Option<&str>) -> String {
    let page = page
        .filter(|p| p.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
        .map(|p| format!("window.__WB_START_PAGE = \"{p}\";"))
        .unwrap_or_default();
    format!(
        "window.__WB_LANG = \"{lang}\";window.__WB_SYSTEM_LANG = \"{system}\";{page}\
         (function () {{\
           var apply = function (d) {{\
             d.dataset.accent = \"{accent}\";d.dataset.theme = \"{theme}\";d.lang = \"{lang}\";\
           }};\
           if (document.documentElement) {{ apply(document.documentElement); return; }}\
           new MutationObserver(function (_, o) {{\
             if (document.documentElement) {{ o.disconnect(); apply(document.documentElement); }}\
           }}).observe(document, {{ childList: true }});\
         }})();"
    )
}

/// Longest wait for the page before the window is shown anyway.
const SHOW_FALLBACK: Duration = Duration::from_secs(3);

/// Shows the hidden new window (called by the page after its first paint,
/// or by the fallback timer). Nothing when it is already visible.
pub fn reveal(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL)
        && !w.is_visible().unwrap_or(true)
    {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Focuses the window, or creates it. Safe to call from any thread.
pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Without the runtime of WebView2 there is no window; the tray keeps
    // working (phase 23).
    if workbench_core::platform::webview2::installed_version().is_none() {
        let w = &i18n::t().window;
        dialog::error_async(
            &w.title,
            &w.webview2_missing,
            workbench_core::platform::webview2::DOWNLOAD_PAGE,
        );
        return;
    }
    let state = app.state::<AppState>();
    if state.window_opening.swap(true, Ordering::SeqCst) {
        return;
    }
    *lock(&state.window_started) = Some(Instant::now());
    let app = app.clone();
    // On Windows, building a webview from the event loop thread (menu and
    // tray handlers) deadlocks: build it from the async runtime instead.
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let title = title(&state);
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html".into()))
            .title(title)
            .inner_size(1000.0, 700.0)
            .min_inner_size(640.0, 480.0)
            .center()
            .visible(false)
            .theme(window_theme(
                appsettings::load(&state.layout)
                    .map(|s| s.theme)
                    .unwrap_or_default(),
            ))
            .transparent(true)
            .background_color(Color(0, 0, 0, 0))
            .effects(EffectsBuilder::new().effect(Effect::Mica).build())
            .data_directory(state.layout.webview_dir())
            .initialization_script(init_script(&state))
            .build();
        state.window_opening.store(false, Ordering::SeqCst);
        match built {
            Ok(_) => {
                let app = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(SHOW_FALLBACK);
                    reveal(&app);
                });
            }
            Err(e) => {
                dialog::error_async(&t().window.title, &t().window.open_failed, &e.to_string())
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::script_text;

    #[test]
    fn the_globals_come_before_the_html_element_is_used() {
        let s = script_text("system", "dark", "en", "pt-BR", Some("setup"));
        let first_use = s.find("document.documentElement").unwrap();
        for global in [
            "window.__WB_LANG = \"en\"",
            "window.__WB_SYSTEM_LANG = \"pt-BR\"",
            "window.__WB_START_PAGE = \"setup\"",
        ] {
            let at = s.find(global).unwrap_or_else(|| panic!("{global} missing"));
            assert!(
                at < first_use,
                "{global} comes after the <html> element is used"
            );
        }
        // Every use of the element is guarded (`if (document.documentElement)`)
        // or receives it as an argument: never a bare `document.documentElement.x`.
        assert!(!s.contains("document.documentElement."));
        assert!(s.contains("d.dataset.accent = \"system\""));
        assert!(s.contains("d.dataset.theme = \"dark\""));
        assert!(s.contains("MutationObserver"));
    }

    #[test]
    fn a_start_page_outside_the_ids_is_dropped() {
        let s = script_text("brand", "system", "pt-BR", "pt-BR", Some("x\";alert(1);\""));
        assert!(!s.contains("__WB_START_PAGE"));
        assert!(
            !script_text("brand", "system", "pt-BR", "pt-BR", None).contains("__WB_START_PAGE")
        );
    }
}

//! "Compartilhar" (phase 13): the commands of the screens and the tray for
//! the tunnels of the sites ([`workbench_core::web::share`]).

use tauri::{AppHandle, Manager, State};
use workbench_core::platform::exec::RealRunner;
use workbench_core::web::share::{self, ShareStatus};

use crate::i18n::t;
use crate::services::{blocking, err};
use crate::state::AppState;
use crate::tr;

/// The shared sites and their tunnels (empty without the supervisor).
#[tauri::command]
pub async fn get_shares(state: State<'_, AppState>) -> Result<Vec<ShareStatus>, String> {
    let Some(s) = state.supervisor.get().cloned() else {
        return Ok(Vec::new());
    };
    let layout = state.layout.clone();
    blocking(move || Ok(share::list(&layout, &s))).await
}

/// Shares a site and waits for its URL, which goes to the clipboard.
#[tauri::command]
pub async fn start_share(
    app: AppHandle,
    state: State<'_, AppState>,
    site: String,
    allowed_mail: Vec<String>,
) -> Result<ShareStatus, String> {
    let s = state
        .supervisor
        .get()
        .cloned()
        .ok_or_else(|| t().share.no_services.clone())?;
    crate::services::refuse_off(&state.layout, &format!("share-{site}"))?;
    let layout = state.layout.clone();
    let st =
        blocking(move || share::start(&layout, &RealRunner, &s, &site, &allowed_mail).map_err(err))
            .await?;
    if let Some(url) = &st.service.found {
        let _ = crate::clipboard::set_text(url);
    }
    crate::tray::refresh(&app);
    Ok(st)
}

/// Stops sharing a site.
#[tauri::command]
pub async fn stop_share(
    app: AppHandle,
    state: State<'_, AppState>,
    site: String,
) -> Result<bool, String> {
    let s = state
        .supervisor
        .get()
        .cloned()
        .ok_or_else(|| t().share.no_services.clone())?;
    let layout = state.layout.clone();
    let was = blocking(move || share::stop(&layout, &RealRunner, &s, &site).map_err(err)).await?;
    crate::tray::refresh(&app);
    Ok(was)
}

/// Opens the public URL of a shared site in the browser.
#[tauri::command]
pub fn open_share(state: State<'_, AppState>, site: String) -> Result<(), String> {
    let url = state
        .supervisor
        .get()
        .and_then(|s| s.status_of(&share::key(&site)).found)
        .ok_or_else(|| tr!(t().share.no_url, site = site))?;
    crate::actions::open_public_url(&url)
}

/// Copies a text (a public URL) to the clipboard.
#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    crate::clipboard::set_text(&text)
}

/// The tray: share a site, copy its URL and say so.
pub fn start_from_tray(app: &AppHandle, site: String) {
    let state = app.state::<AppState>();
    let Some(s) = state.supervisor.get().cloned() else {
        return;
    };
    let layout = state.layout.clone();
    let app = app.clone();
    std::thread::spawn(move || {
        match share::start(&layout, &RealRunner, &s, &site, &[]) {
            Ok(st) => {
                let url = st.service.found.clone().unwrap_or_default();
                let copied = crate::clipboard::set_text(&url).is_ok();
                crate::dialog::info(
                    &t().window.title,
                    &tr!(t().share.shared, site = site),
                    &tr!(
                        t().share.shared_body,
                        url = url,
                        copied = if copied {
                            t().share.copied.as_str()
                        } else {
                            ""
                        }
                    ),
                );
            }
            Err(e) => crate::dialog::error(
                &t().window.title,
                &tr!(t().share.failed, site = site),
                &e.to_string(),
            ),
        }
        crate::tray::refresh(&app);
    });
}

/// The tray: stop sharing a site.
pub fn stop_from_tray(app: &AppHandle, site: String) {
    let state = app.state::<AppState>();
    let Some(s) = state.supervisor.get().cloned() else {
        return;
    };
    let layout = state.layout.clone();
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = share::stop(&layout, &RealRunner, &s, &site) {
            crate::dialog::error(
                &t().window.title,
                &tr!(t().share.stop_failed, site = site),
                &e.to_string(),
            );
        }
        crate::tray::refresh(&app);
    });
}

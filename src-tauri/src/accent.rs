//! The Windows accent color (Settings > Personalization > Colors), read with
//! `UISettings`. `ColorValuesChanged` fires when the accent color or the
//! light/dark mode changes; the window gets `accent-changed` with the new
//! colors and updates its CSS variables, without reloading.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Foundation::TypedEventHandler;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// Event the window listens to.
pub const ACCENT_CHANGED: &str = "accent-changed";

/// The accent shades, as `#rrggbb`.
#[derive(Debug, Clone, Serialize)]
pub struct Accent {
    pub accent: String,
    pub dark1: String,
    pub dark2: String,
    pub dark3: String,
    pub light1: String,
    pub light2: String,
    pub light3: String,
}

/// The `UISettings` that holds the event subscription (it must stay alive).
static SETTINGS: Mutex<Option<UISettings>> = Mutex::new(None);

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B)
}

fn read_from(s: &UISettings) -> windows::core::Result<Accent> {
    let get = |t| s.GetColorValue(t).map(hex);
    Ok(Accent {
        accent: get(UIColorType::Accent)?,
        dark1: get(UIColorType::AccentDark1)?,
        dark2: get(UIColorType::AccentDark2)?,
        dark3: get(UIColorType::AccentDark3)?,
        light1: get(UIColorType::AccentLight1)?,
        light2: get(UIColorType::AccentLight2)?,
        light3: get(UIColorType::AccentLight3)?,
    })
}

/// Reads the current accent colors.
pub fn read() -> Result<Accent, String> {
    let s = UISettings::new().map_err(|e| e.to_string())?;
    read_from(&s).map_err(|e| e.to_string())
}

/// Subscribes to `ColorValuesChanged` once, for the life of the app. The
/// handler runs on a WinRT thread and only emits an event (no WebView needed).
pub fn watch(app: &AppHandle) {
    let mut slot = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    let Ok(s) = UISettings::new() else { return };
    let app = app.clone();
    let handler =
        TypedEventHandler::<UISettings, windows::core::IInspectable>::new(move |sender, _| {
            if let Some(s) = sender.as_ref()
                && let Ok(a) = read_from(s)
            {
                let _ = app.emit(ACCENT_CHANGED, a);
            }
            Ok(())
        });
    if s.ColorValuesChanged(&handler).is_ok() {
        *slot = Some(s);
    }
}

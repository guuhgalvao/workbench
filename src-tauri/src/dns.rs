//! Phase 10 in the app: the DNS of `*.test` and `*.localhost`, a fixed part
//! of the tray (not a service of the supervisor). It starts with the tray
//! when `dns.enabled` (`data\settings.json`), stops with it, and is moved or
//! turned off by the window, the tray menu and `wb dns config` (pipe
//! request `dns-reload`).

use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::appsettings;
use workbench_core::web::dns::{self, Answer, Probe, Server};

use crate::state::{AppState, lock};
use crate::tray;

/// Emitted after the DNS starts, stops or fails.
pub const DNS_CHANGED: &str = "dns-changed";

/// What the tray's DNS is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum DnsState {
    /// Turned off in the settings.
    Off,
    Running {
        addr: String,
    },
    Failed {
        message: String,
    },
}

/// The responder and its state, in [`AppState`].
#[derive(Default)]
pub struct DnsHost {
    server: Mutex<Option<Server>>,
    state: Mutex<Option<DnsState>>,
}

impl DnsHost {
    pub fn state(&self) -> DnsState {
        lock(&self.state).clone().unwrap_or(DnsState::Off)
    }

    /// Starts, moves or stops the responder to match `settings`.
    fn apply(&self, settings: &appsettings::Dns) -> DnsState {
        let mut server = lock(&self.server);
        let want: Result<Option<SocketAddr>, String> = if settings.enabled {
            settings.socket_addr().map(Some).map_err(|e| e.to_string())
        } else {
            Ok(None)
        };
        let keep = matches!((&*server, &want), (Some(s), Ok(Some(a))) if s.addr() == *a);
        let new_state = if keep {
            self.state()
        } else {
            if let Some(s) = server.take() {
                s.stop();
            }
            match want {
                Ok(None) => DnsState::Off,
                Err(message) => DnsState::Failed { message },
                Ok(Some(a)) => match Server::start(a) {
                    Ok(s) => {
                        let addr = s.addr().to_string();
                        *server = Some(s);
                        DnsState::Running { addr }
                    }
                    Err(e) => DnsState::Failed {
                        message: e.to_string(),
                    },
                },
            }
        };
        *lock(&self.state) = Some(new_state.clone());
        new_state
    }
}

/// Reads the settings again and applies them; refreshes the tray and tells
/// the window. Any thread.
pub fn reload(app: &AppHandle) -> DnsState {
    let state = app.state::<AppState>();
    let settings = appsettings::load(&state.layout).unwrap_or_default().dns;
    let s = state.dns.apply(&settings);
    tray::refresh(app);
    let _ = app.emit(DNS_CHANGED, ());
    s
}

/// Called once, from `setup`.
pub fn start(app: &AppHandle) {
    reload(app);
}

/// Whether the tray runs on the real `C:\workbench` (the Windows rule
/// points to its DNS only).
fn is_real(state: &AppState) -> bool {
    !state.is_test() && state.layout.is_real()
}

/// The DNS on the Nginx screen and the Painel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsView {
    #[serde(flatten)]
    pub tray: DnsState,
    pub status: dns::Status,
    /// The PID of this tray (its own sockets are in `status.owners`).
    pub own_pid: u32,
    /// The probes of Windows and the rule only matter for `C:\workbench`.
    pub real_root: bool,
}

fn view(state: &AppState) -> DnsView {
    let settings = appsettings::load(&state.layout).unwrap_or_default().dns;
    let real = is_real(state);
    DnsView {
        tray: state.dns.state(),
        status: dns::status(&settings, real),
        own_pid: std::process::id(),
        real_root: real,
    }
}

#[tauri::command]
pub async fn get_dns(app: AppHandle) -> Result<DnsView, String> {
    tauri::async_runtime::spawn_blocking(move || view(&app.state::<AppState>()))
        .await
        .map_err(|e| e.to_string())
}

/// "Ligar" / "Desligar": saves `dns.enabled` and applies it.
#[tauri::command]
pub async fn set_dns_enabled(app: AppHandle, on: bool) -> Result<DnsView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        set_enabled(&app, on)?;
        Ok(view(&app.state::<AppState>()))
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn set_enabled(app: &AppHandle, on: bool) -> Result<DnsState, String> {
    let state = app.state::<AppState>();
    let mut s = appsettings::load(&state.layout).map_err(|e| e.to_string())?;
    if s.dns.enabled != on {
        s.dns.enabled = on;
        appsettings::save(&state.layout, &s).map_err(|e| e.to_string())?;
    }
    Ok(reload(app))
}

/// "Testar um nome": the DNS of the Workbench next to Windows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameTest {
    pub name: String,
    pub in_zone: bool,
    pub workbench: Vec<IpAddr>,
    pub workbench_error: Option<String>,
    pub windows: Probe,
}

#[tauri::command]
pub async fn test_dns_name(state: State<'_, AppState>, name: String) -> Result<NameTest, String> {
    let settings = appsettings::load(&state.layout)
        .map_err(|e| e.to_string())?
        .dns;
    let addr = settings.socket_addr().map_err(|e| e.to_string())?;
    let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
    if name.is_empty() {
        return Err(crate::i18n::t().dns.type_name.clone());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let t = Duration::from_millis(1500);
        let mut addrs = Vec::new();
        let mut error = None;
        for q in [dns::TYPE_A, dns::TYPE_AAAA] {
            match dns::query(addr, &name, q, t) {
                Ok(Answer {
                    addrs: a, rcode, ..
                }) => {
                    if a.is_empty() && error.is_none() {
                        error = Some(rcode.to_string());
                    }
                    addrs.extend(a);
                }
                Err(e) => error = Some(e.to_string()),
            }
        }
        if !addrs.is_empty() {
            error = None;
        }
        NameTest {
            in_zone: dns::in_zone(&name),
            windows: dns::probe(&name),
            name,
            workbench: addrs,
            workbench_error: error,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The line of the tray menu and of the tooltip.
pub fn menu_text(s: &DnsState) -> String {
    match s {
        DnsState::Off => crate::i18n::t().menu.dns_off.clone(),
        DnsState::Running { addr } => {
            crate::tr!(
                crate::i18n::t().menu.dns_running,
                address = short_addr(addr)
            )
        }
        DnsState::Failed { .. } => crate::i18n::t().menu.dns_failed.clone(),
    }
}

/// `127.0.0.53` for `127.0.0.53:53`.
fn short_addr(addr: &str) -> &str {
    addr.strip_suffix(":53").unwrap_or(addr)
}

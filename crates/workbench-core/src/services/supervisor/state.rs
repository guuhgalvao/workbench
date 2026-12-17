//! The state of a service and who holds its ports.

use super::*;

// ------------------------------------------------------------------ status

/// State of a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum State {
    Stopped,
    Starting,
    Running,
    Stopping,
    Restarting { attempt: usize, of: usize },
    Failed { message: String },
}

impl State {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            State::Starting | State::Running | State::Stopping | State::Restarting { .. }
        )
    }
}

/// A process listening on a port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortOwner {
    pub port: u16,
    pub addr: String,
    pub pid: u32,
    /// `mysqld.exe`.
    pub name: String,
    pub exe: Option<String>,
}

impl std::fmt::Display for PortOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (PID {}", self.name, self.pid)?;
        if let Some(e) = &self.exe {
            write!(f, ", {e}")?;
        }
        write!(f, ") on {}", self.addr)
    }
}

/// The processes (other than `except`) listening on `port`.
pub fn port_owners(port: u16, except: Option<u32>) -> Result<Vec<PortOwner>> {
    Ok(owners_of(winproc::tcp_listeners()?, port, except))
}

/// The processes (other than `except`) with a UDP socket on `port` (phase
/// 10: the DNS).
pub fn udp_port_owners(port: u16, except: Option<u32>) -> Result<Vec<PortOwner>> {
    Ok(owners_of(winproc::udp_endpoints()?, port, except))
}

fn owners_of(sockets: Vec<winproc::Listener>, port: u16, except: Option<u32>) -> Vec<PortOwner> {
    let mut out: Vec<PortOwner> = sockets
        .into_iter()
        .filter(|l| l.port == port && Some(l.pid) != except)
        .map(|l| {
            let exe = winproc::process_path(l.pid);
            let name = exe
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| {
                    if l.pid == 4 {
                        "System".into()
                    } else {
                        "process".into()
                    }
                });
            let addr = match l.addr {
                IpAddr::V6(a) => format!("[{a}]:{}", l.port),
                IpAddr::V4(a) => format!("{a}:{}", l.port),
            };
            PortOwner {
                port,
                addr,
                pid: l.pid,
                name,
                exe: exe.map(|p| p.display().to_string()),
            }
        })
        .collect();
    out.sort_by(|a, b| a.pid.cmp(&b.pid).then(a.addr.cmp(&b.addr)));
    out.dedup_by(|a, b| a.pid == b.pid && a.addr == b.addr);
    out
}

/// What the screens, the tray and `wb service list` show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub key: String,
    pub label: String,
    #[serde(flatten)]
    pub state: State,
    pub pid: Option<u32>,
    pub ports: Vec<u16>,
    /// When it started (`yyyy-MM-ddTHH:mm:ss`).
    pub since: Option<String>,
    pub uptime_secs: Option<u64>,
    /// Restarts in the last window.
    pub restarts: usize,
    /// Other processes on its ports while it runs.
    pub conflicts: Vec<PortOwner>,
    pub log: PathBuf,
    /// What [`ServiceDef::watch`] found in its output since it started
    /// (the public URL of a tunnel), while it is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
}

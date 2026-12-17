//! What a service is ([`ServiceDef`], [`Stop`]), who defines them
//! ([`Provider`]) and the restart policy ([`Policy`]).

use super::*;

// ------------------------------------------------------------------ definitions

/// How a service is stopped cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// Set the named event (`{pid}` is replaced by the PID): `mysqld` stops
    /// cleanly on `mysqld<pid>_shutdown`. Without the event (yet), the
    /// process is ended.
    Event(String),
    /// A PostgreSQL signal through the pipe `pgsignal_<pid>`
    /// ([`winproc::pg_signal`]): `SIGINT` is the fast shutdown of
    /// `pg_ctl stop -m fast`. Without the pipe (yet), the process is ended.
    PgSignal(u8),
    /// `TerminateProcess` (Mailpit keeps its messages in SQLite).
    Terminate,
}

/// What to run for a service, read again at each start.
#[derive(Debug, Clone)]
pub struct ServiceDef {
    /// `mysql`: the name in the CLI and in `data\logs\<key>.log`.
    pub key: String,
    /// `MySQL 8.4.13.1`.
    pub label: String,
    pub exe: PathBuf,
    pub args: Vec<String>,
    /// Extra environment variables of the child.
    pub env: Vec<(String, String)>,
    pub cwd: Option<PathBuf>,
    /// Every port the service listens on (checked before a start).
    pub ports: Vec<u16>,
    /// Running once `127.0.0.1:<port>` accepts a connection; `None`: once
    /// the process is alive for a moment.
    pub ready_port: Option<u16>,
    pub ready_timeout: Duration,
    pub stop: Stop,
    pub stop_timeout: Duration,
    /// Also needed to be running: a line of its output containing this
    /// (PostgreSQL opens its port before it accepts sessions).
    pub ready_line: Option<String>,
    /// Reads a value out of a line of its output (the public URL of a
    /// tunnel, phase 13): the first one found since the start is in the
    /// status ([`ServiceStatus::found`]).
    pub watch: Option<fn(&str) -> Option<String>>,
    /// Started again when it exits without being asked (within the
    /// [`Policy`]). A tunnel is not: it would come back with another URL.
    pub restart: bool,
}

/// The services a supervisor knows, and how to run each.
pub trait Provider: Send + Sync {
    /// The keys, in the order of the screens (`mysql`, `mailpit`).
    fn keys(&self) -> Vec<String>;
    /// A label when there is no definition (nothing installed).
    fn label(&self, key: &str) -> String;
    /// The definition for a start (`Err`: not installed, not configured).
    fn def(&self, key: &str) -> Result<ServiceDef>;
    /// Runs before each start; the lines returned go to the log.
    fn prepare(&self, _def: &ServiceDef) -> Result<Vec<String>> {
        Ok(Vec::new())
    }
}

/// Limits of the supervisor.
#[derive(Debug, Clone)]
pub struct Policy {
    pub max_restarts: usize,
    pub window: Duration,
    pub backoff: Vec<Duration>,
    pub log_max_bytes: u64,
    pub log_keep: usize,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            max_restarts: 3,
            window: Duration::from_secs(600),
            backoff: vec![
                Duration::from_secs(2),
                Duration::from_secs(5),
                Duration::from_secs(15),
            ],
            log_max_bytes: 5 * 1024 * 1024,
            log_keep: 5,
        }
    }
}

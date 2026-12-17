//! The CLI talks to the tray, the only owner of the services, through a
//! local named pipe: `\\.\pipe\Workbench-<hash of the root>` (a fake root
//! never reaches the real tray).
//!
//! - One request per connection: a JSON line, answered by a JSON line.
//! - `PIPE_REJECT_REMOTE_CLIENTS`; the first instance is created with
//!   `FILE_FLAG_FIRST_PIPE_INSTANCE`, so another process cannot take the
//!   name first. The default security of a pipe lets only the user (and
//!   administrators) write to it.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::core::PCWSTR;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::winapi::wide;
use crate::services::supervisor::{ServiceStatus, StopOutcome};

/// The pipe of the tray of a root.
pub fn pipe_name(layout: &Layout) -> String {
    let root = layout.root.to_string_lossy().to_lowercase();
    let root = root.trim_end_matches('\\');
    let h = Sha256::digest(root.as_bytes());
    format!(r"\\.\pipe\Workbench-{}", &crate::util::hex(&h)[..16])
}

/// What the CLI asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Ping,
    List,
    Start {
        service: String,
    },
    Stop {
        service: String,
    },
    Restart {
        service: String,
    },
    Logs {
        service: String,
        lines: usize,
    },
    /// Apply the configuration of the sites (`nginx -t` first), start and
    /// stop the PHP groups they need, and reload Nginx (phase 9).
    WebApply,
    /// Read `data\settings.json` again and start, stop or move the DNS of
    /// the local domains (phase 10).
    DnsReload,
    /// Share a site through a Quick Tunnel (phase 13), waiting for its URL.
    Share {
        site: String,
        #[serde(default)]
        allowed_mail: Vec<String>,
    },
    /// Stop sharing a site.
    Unshare {
        site: String,
    },
    /// The shared sites and their tunnels.
    Shares,
    /// Swap this Workbench for the version `wb` already downloaded and checked
    /// (phase 24). The tray checks it again, stops the services and exits.
    SelfUpdate {
        version: String,
    },
    /// Go back to the executables of before.
    SelfRollback,
}

/// What the tray answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub services: Vec<ServiceStatus>,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop: Option<StopOutcome>,
    /// The shared sites (phase 13).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<crate::web::share::ShareStatus>,
    /// The version of the tray (phase 24), in the answer to `Ping`: the
    /// guardian of an update waits for the new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

impl Response {
    pub fn error(e: impl std::fmt::Display) -> Response {
        Response {
            ok: false,
            error: Some(e.to_string()),
            ..Response::default()
        }
    }
}

type Handler = Arc<dyn Fn(Request) -> Response + Send + Sync>;

fn create(name: &[u16], first: bool) -> Result<File> {
    let mut flags = PIPE_ACCESS_DUPLEX;
    if first {
        flags |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: `name` is NUL-terminated and outlives the call; the handle
    // returned is owned by the File.
    unsafe {
        let h = CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(flags.0),
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            None,
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(Error::win32(
                "CreateNamedPipeW",
                windows::core::Error::from_thread(),
            ));
        }
        Ok(File::from_raw_handle(h.0))
    }
}

fn connect(pipe: &File) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    let h = windows::Win32::Foundation::HANDLE(pipe.as_raw_handle());
    // SAFETY: a live pipe handle, without overlapped I/O.
    match unsafe { ConnectNamedPipe(h, None) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
        Err(e) => Err(Error::win32("ConnectNamedPipe", e)),
    }
}

fn answer(pipe: File, handler: &Handler) {
    let mut reader = BufReader::new(pipe);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let response = match serde_json::from_str::<Request>(line.trim()) {
        Ok(req) => handler(req),
        Err(e) => Response::error(format!("bad request: {e}")),
    };
    let mut pipe = reader.into_inner();
    let mut text = serde_json::to_string(&response).unwrap_or_else(|_| "{\"ok\":false}".into());
    text.push('\n');
    let _ = pipe.write_all(text.as_bytes());
    // Waits until the client has read the answer.
    let _ = pipe.sync_all();
}

/// Serves `name` on a thread of its own, each connection on another
/// thread. Fails when the name is already served (another tray).
pub fn serve(name: &str, handler: Handler) -> Result<()> {
    let w = wide(std::ffi::OsStr::new(name));
    let first = create(&w, true)?;
    std::thread::spawn(move || {
        let mut next = Some(first);
        loop {
            let pipe = match next.take() {
                Some(p) => p,
                None => match create(&w, false) {
                    Ok(p) => p,
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                },
            };
            if connect(&pipe).is_err() {
                continue;
            }
            let handler = handler.clone();
            std::thread::spawn(move || answer(pipe, &handler));
        }
    });
    Ok(())
}

/// True when a tray serves `name`.
pub fn is_served(name: &str) -> bool {
    matches!(call(name, &Request::Ping, Duration::from_secs(2)), Ok(r) if r.ok)
}

/// Sends `request` to the tray and waits for the answer (as long as the
/// operation takes). Waits up to `connect_timeout` for a free instance.
pub fn call(name: &str, request: &Request, connect_timeout: Duration) -> Result<Response> {
    let start = Instant::now();
    let mut pipe = loop {
        match OpenOptions::new().read(true).write(true).open(name) {
            Ok(p) => break p,
            // 231: all instances busy; try again.
            Err(e) if e.raw_os_error() == Some(231) && start.elapsed() < connect_timeout => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                return Err(Error::TrayUnavailable {
                    message: e.to_string(),
                });
            }
        }
    };
    let mut text = serde_json::to_string(request).expect("serializable");
    text.push('\n');
    pipe.write_all(text.as_bytes())
        .map_err(|e| Error::TrayUnavailable {
            message: e.to_string(),
        })?;
    let mut line = String::new();
    BufReader::new(pipe)
        .read_line(&mut line)
        .map_err(|e| Error::TrayUnavailable {
            message: e.to_string(),
        })?;
    serde_json::from_str(line.trim()).map_err(|e| Error::TrayUnavailable {
        message: format!("bad answer: {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_depend_on_the_root() {
        let a = pipe_name(&Layout::new(r"C:\workbench"));
        assert_eq!(a, pipe_name(&Layout::new(r"c:\WORKBENCH\")));
        assert!(a.starts_with(r"\\.\pipe\Workbench-"));
        assert_ne!(a, pipe_name(&Layout::new(r"C:\Temp\fake")));
    }

    #[test]
    fn requests_are_answered_and_the_name_is_exclusive() {
        let name = format!(r"\\.\pipe\Workbench-test-{}", std::process::id());
        assert!(matches!(
            call(&name, &Request::List, Duration::from_millis(100)),
            Err(Error::TrayUnavailable { .. })
        ));
        serve(
            &name,
            Arc::new(|req| match req {
                Request::Ping => Response {
                    ok: true,
                    ..Response::default()
                },
                Request::Logs { service, lines } => Response {
                    ok: true,
                    lines: vec![format!("{service}:{lines}")],
                    ..Response::default()
                },
                other => Response::error(format!("not here: {other:?}")),
            }),
        )
        .unwrap();
        assert!(is_served(&name));
        let r = call(
            &name,
            &Request::Logs {
                service: "mysql".into(),
                lines: 3,
            },
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(r.lines, ["mysql:3"]);
        // Several clients at once.
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let name = name.clone();
                std::thread::spawn(move || is_served(&name))
            })
            .collect();
        assert!(threads.into_iter().all(|t| t.join().unwrap()));
        let r = call(&name, &Request::List, Duration::from_secs(2)).unwrap();
        assert!(!r.ok && r.error.unwrap().contains("not here"));
        // A second server for the same name is refused.
        assert!(serve(&name, Arc::new(|_| Response::default())).is_err());
    }
}

//! Docker (phase 25): only detected. The engine, the context and the version
//! of Compose, and the two Compose commands of a project, on request.
//!
//! Workbench installs, updates and removes nothing of Docker: no images,
//! containers, volumes or networks (rule 2). "Stop" is `docker compose
//! stop`, never `down`. The engine is asked only when the context points at
//! a named pipe of this PC (a remote endpoint is never contacted), never
//! with `docker info` (it shows the registry login), and always with a time
//! limit (Docker Desktop can hang while it starts).

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::platform::exec::Runner;

/// The Compose files `docker compose` finds in a folder, in its order.
pub const COMPOSE_FILES: [&str; 4] = [
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

const TIMEOUT: Duration = Duration::from_secs(10);

/// Where the current context sends the commands.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Endpoint {
    /// A named pipe of this PC (`\\.\pipe\docker_engine`).
    Local {
        pipe: String,
    },
    /// Another machine (`ssh`, `tcp`): never contacted.
    Remote {
        scheme: String,
    },
    Unknown,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Engine {
    /// The pipe is there; `version` is `None` when it did not answer in time
    /// (Docker Desktop starting).
    Running {
        version: Option<String>,
    },
    Stopped,
    /// A remote endpoint: not asked.
    NotAsked,
    Unknown,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The name of the current context (shown only on the screen).
    pub context: Option<String>,
    pub endpoint: Endpoint,
    pub engine: Engine,
    /// The version of the Compose plugin (client side only).
    pub compose: Option<String>,
}

/// The endpoint of a Docker host (`npipe:////./pipe/docker_engine`).
pub fn endpoint(host: &str) -> Endpoint {
    let host = host.trim();
    if let Some(rest) = host.strip_prefix("npipe://") {
        let pipe = rest.replace('/', "\\");
        return if pipe.to_ascii_lowercase().starts_with(r"\\.\pipe\") && pipe.len() > 9 {
            Endpoint::Local { pipe }
        } else {
            Endpoint::Unknown
        };
    }
    match host.split_once("://") {
        Some((scheme, _)) if !scheme.is_empty() => Endpoint::Remote {
            scheme: scheme.to_ascii_lowercase(),
        },
        _ => Endpoint::Unknown,
    }
}

/// True when a named pipe of this PC exists (the pipe folder is listed: a
/// pipe is never opened, which would take one of its instances).
pub fn pipe_exists(pipe: &str) -> bool {
    let Some(name) = pipe
        .get(9..)
        .filter(|_| pipe.to_ascii_lowercase().starts_with(r"\\.\pipe\"))
    else {
        return false;
    };
    std::fs::read_dir(r"\\.\pipe\").is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
    })
}

fn version_like(s: &str) -> Option<String> {
    let v = s.trim().trim_start_matches('v');
    let ok = !v.is_empty()
        && v.len() <= 40
        && v.chars().next().is_some_and(|c| c.is_ascii_digit())
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c));
    ok.then(|| v.to_string())
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// What `exe` (the `docker.exe` a new terminal runs) says, with no network:
/// the context is read from the local configuration, the engine is asked
/// only through a local pipe that exists.
pub fn status(runner: &dyn Runner, exe: &Path, pipe_exists: &dyn Fn(&str) -> bool) -> Status {
    let run = |a: &[&str]| {
        runner
            .run_timeout(exe, &args(a), &[], TIMEOUT)
            .ok()
            .filter(|o| o.code == 0)
            .map(|o| o.stdout)
    };
    let inspect = run(&[
        "context",
        "inspect",
        "--format",
        "{{.Name}}|{{.Endpoints.docker.Host}}",
    ]);
    let (context, endpoint) = match inspect
        .as_deref()
        .and_then(|s| s.lines().next())
        .and_then(|l| l.split_once('|'))
    {
        Some((name, host)) => (
            Some(name.trim().to_string()).filter(|n| !n.is_empty()),
            endpoint(host),
        ),
        None => (None, Endpoint::Unknown),
    };
    let engine = match &endpoint {
        Endpoint::Local { pipe } if !pipe_exists(pipe) => Engine::Stopped,
        Endpoint::Local { .. } => Engine::Running {
            version: run(&["version", "--format", "{{.Server.Version}}"])
                .and_then(|s| version_like(&s)),
        },
        Endpoint::Remote { .. } => Engine::NotAsked,
        Endpoint::Unknown => Engine::Unknown,
    };
    let compose = run(&["compose", "version", "--short"]).and_then(|s| version_like(&s));
    Status {
        context,
        endpoint,
        engine,
        compose,
    }
}

/// The Compose file of a project folder, by the name `docker compose` finds
/// first (only its presence: nothing is read or run).
pub fn compose_file(dir: &Path) -> Option<String> {
    COMPOSE_FILES
        .iter()
        .find(|f| dir.join(f).is_file())
        .map(|f| f.to_string())
}

/// The two Compose commands of a project, run in its folder on request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeAction {
    /// `docker compose up -d`: creates and starts the containers (a changed
    /// service is recreated by Compose itself; the images come from the
    /// registries the file names).
    Up,
    /// `docker compose stop`: stops them and removes nothing.
    Stop,
}

impl ComposeAction {
    /// The arguments of `docker` (never `down`, `rm`, `-v` or
    /// `--remove-orphans`).
    pub fn args(self) -> Vec<String> {
        match self {
            ComposeAction::Up => args(&["compose", "up", "-d"]),
            ComposeAction::Stop => args(&["compose", "stop"]),
        }
    }

    /// `docker compose up -d`, as typed in a terminal.
    pub fn command_line(self) -> String {
        format!("docker {}", self.args().join(" "))
    }
}

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Mutex;

use super::*;
use crate::error::{Error, Result};
use crate::platform::exec::Output;
use crate::testing::TestDir;

#[test]
fn the_endpoint_says_where_the_commands_go() {
    assert_eq!(
        endpoint("npipe:////./pipe/dockerDesktopLinuxEngine"),
        Endpoint::Local {
            pipe: r"\\.\pipe\dockerDesktopLinuxEngine".into()
        }
    );
    assert_eq!(
        endpoint(" npipe:////./pipe/docker_engine\r\n"),
        Endpoint::Local {
            pipe: r"\\.\pipe\docker_engine".into()
        }
    );
    assert_eq!(
        endpoint("ssh://user@example.com"),
        Endpoint::Remote {
            scheme: "ssh".into()
        }
    );
    assert_eq!(
        endpoint("TCP://10.0.0.5:2376"),
        Endpoint::Remote {
            scheme: "tcp".into()
        }
    );
    for odd in ["", "npipe://", "npipe:////./other/x", "docker_engine"] {
        assert_eq!(endpoint(odd), Endpoint::Unknown, "{odd:?}");
    }
}

#[test]
fn a_missing_pipe_is_not_found() {
    assert!(!pipe_exists(r"\\.\pipe\workbench-no-such-pipe-7f3a"));
    assert!(!pipe_exists("docker_engine"));
    assert!(!pipe_exists(r"\\.\pipe\"));
}

/// Answers by the first argument; records every call.
struct Docker {
    host: &'static str,
    server: Option<&'static str>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Runner for Docker {
    fn run(&self, _: &Path, args: &[String], _: &[(String, String)]) -> Result<Output> {
        self.calls.lock().unwrap().push(args.to_vec());
        let out = |s: &str| Output {
            code: 0,
            stdout: s.into(),
            stderr: String::new(),
        };
        match args.first().map(String::as_str) {
            Some("context") => Ok(out(&format!("desktop-linux|{}\n", self.host))),
            Some("version") => match self.server {
                Some(v) => Ok(out(&format!("{v}\n"))),
                None => Err(Error::Network {
                    url: "pipe".into(),
                    message: "timed out".into(),
                }),
            },
            Some("compose") => Ok(out("v2.40.3\n")),
            _ => panic!("not expected: {args:?}"),
        }
    }

    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

fn docker(host: &'static str, server: Option<&'static str>) -> Docker {
    Docker {
        host,
        server,
        calls: Mutex::new(Vec::new()),
    }
}

fn asked(d: &Docker) -> Vec<String> {
    d.calls
        .lock()
        .unwrap()
        .iter()
        .map(|a| a.join(" "))
        .collect()
}

#[test]
fn the_engine_is_asked_only_through_a_local_pipe_that_exists() {
    let exe = PathBuf::from(r"C:\x\docker.exe");
    let local = "npipe:////./pipe/dockerDesktopLinuxEngine";

    let d = docker(local, Some("29.1.2"));
    let s = status(&d, &exe, &|p| p == r"\\.\pipe\dockerDesktopLinuxEngine");
    assert_eq!(s.context.as_deref(), Some("desktop-linux"));
    assert_eq!(
        s.engine,
        Engine::Running {
            version: Some("29.1.2".into())
        }
    );
    assert_eq!(s.compose.as_deref(), Some("2.40.3"));
    let calls = asked(&d);
    assert!(
        calls
            .iter()
            .any(|c| c == "version --format {{.Server.Version}}")
    );
    // Never `docker info`, which shows the registry login.
    assert!(calls.iter().all(|c| !c.starts_with("info")), "{calls:?}");

    // Docker Desktop closed: the pipe is gone and the engine is not asked.
    let d = docker(local, Some("29.1.2"));
    let s = status(&d, &exe, &|_| false);
    assert_eq!(s.engine, Engine::Stopped);
    assert!(asked(&d).iter().all(|c| !c.starts_with("version")));

    // Starting: the pipe is there, the answer is not.
    let d = docker(local, None);
    assert_eq!(
        status(&d, &exe, &|_| true).engine,
        Engine::Running { version: None }
    );

    // A remote context is never contacted.
    let d = docker("ssh://user@example.com", Some("29.1.2"));
    let s = status(&d, &exe, &|_| true);
    assert_eq!(s.engine, Engine::NotAsked);
    assert_eq!(
        s.endpoint,
        Endpoint::Remote {
            scheme: "ssh".into()
        }
    );
    assert!(asked(&d).iter().all(|c| !c.starts_with("version")));
}

#[test]
fn compose_stops_and_never_takes_anything_down() {
    assert_eq!(ComposeAction::Up.args(), ["compose", "up", "-d"]);
    assert_eq!(ComposeAction::Stop.args(), ["compose", "stop"]);
    assert_eq!(ComposeAction::Stop.command_line(), "docker compose stop");
    for a in [ComposeAction::Up, ComposeAction::Stop] {
        for bad in ["down", "rm", "-v", "--volumes", "--remove-orphans", "--rmi"] {
            assert!(!a.args().iter().any(|x| x == bad), "{a:?} {bad}");
        }
    }
}

#[test]
fn the_compose_file_is_found_by_its_name_only() {
    let t = TestDir::new("docker-compose-file");
    let dir = t.path.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(compose_file(&dir), None);
    std::fs::write(dir.join("docker-compose.yml"), "not: [valid").unwrap();
    assert_eq!(compose_file(&dir).as_deref(), Some("docker-compose.yml"));
    std::fs::write(dir.join("compose.yaml"), "").unwrap();
    assert_eq!(compose_file(&dir).as_deref(), Some("compose.yaml"));
}

/// The pipe folder of this PC is listed (`lsass` is in every Windows).
#[test]
#[ignore = "reads the named pipes of this PC"]
fn real_pipe_listing() {
    assert!(pipe_exists(r"\\.\pipe\lsass"));
    assert!(pipe_exists(r"\\.\PIPE\LSASS"));
}

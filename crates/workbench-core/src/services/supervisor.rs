//! The process supervisor (phase 8): starts, stops and watches the services
//! (MySQL, Mailpit; Nginx and PHP-CGI in phase 9) as children of the tray.
//!
//! - **Owner:** one [`Supervisor`] per tray process. Every child starts
//!   suspended, goes into a Job Object with `KILL_ON_JOB_CLOSE` and only
//!   then runs ([`winproc::Job::adopt`]): when the tray exits or dies,
//!   Windows ends them all. The CLI talks to the tray ([`crate::services::ipc`]).
//! - **States:** stopped, starting, running (after the ready port accepts a
//!   connection), stopping, restarting (n of the limit) and failed.
//! - **Stop:** a clean stop where the program has one (the `mysqld<pid>_shutdown`
//!   event of `mysqld`, the fast shutdown signal of PostgreSQL), then, after
//!   the timeout, `TerminateProcess`.
//! - **Restart:** only when a running child exits without being asked,
//!   up to [`Policy::max_restarts`] times in [`Policy::window`], after the
//!   delays of [`Policy::backoff`]. Then the service fails.
//! - **Ports:** before a start, a port of the service in use by any process
//!   refuses the start and names the process; while running, another
//!   process listening on one of its ports is a conflict in the status.
//! - **Log:** stdout and stderr of each child go to `data\logs\<service>.log`,
//!   one timestamped line each. Above [`Policy::log_max_bytes`] the file
//!   rotates (`<service>.1.log` … `<service>.<keep>.log`); what falls off
//!   goes to the Recycle Bin, never deleted.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download::Trash;
use crate::platform::winapi;
use crate::platform::winproc::{self, Job, Process};

mod def;
mod log;
mod state;

pub use def::*;
pub use log::*;
pub use state::*;

// ------------------------------------------------------------------ supervisor

struct Slot {
    label: String,
    state: State,
    /// Incremented at each spawn: an exit of an older child is ignored.
    generation: u64,
    process: Option<Arc<Process>>,
    started: Option<(Instant, String)>,
    ports: Vec<u16>,
    stop: Stop,
    stop_timeout: Duration,
    ready_port: Option<u16>,
    ready_timeout: Duration,
    ready_line: Option<String>,
    /// The ready line was seen since the last spawn.
    ready_seen: Arc<std::sync::atomic::AtomicBool>,
    watch: Option<fn(&str) -> Option<String>>,
    /// What `watch` found since the last spawn.
    found: Arc<Mutex<Option<String>>>,
    restart: bool,
    /// A stop was asked: the next exit is expected.
    stopping: bool,
    restarts: Vec<Instant>,
    log: Arc<Mutex<ServiceLog>>,
}

struct Inner {
    job: Job,
    provider: Box<dyn Provider>,
    policy: Policy,
    logs_dir: PathBuf,
    trash: Arc<dyn Trash>,
    slots: Mutex<HashMap<String, Slot>>,
    changed: Condvar,
    on_change: Box<dyn Fn(&str) + Send + Sync>,
}

/// Result of [`Supervisor::stop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopOutcome {
    /// The service was running.
    pub was_running: bool,
    /// It did not stop cleanly in time and was ended.
    pub forced: bool,
}

/// Starts, stops and watches the services. Cheap to clone (shared).
#[derive(Clone)]
pub struct Supervisor {
    inner: Arc<Inner>,
}

const POLL: Duration = Duration::from_millis(100);

impl Supervisor {
    /// A supervisor with its own Job Object. `on_change` is called (from
    /// any thread) after a state change of the service it names.
    pub fn new(
        provider: Box<dyn Provider>,
        logs_dir: PathBuf,
        trash: Arc<dyn Trash>,
        policy: Policy,
        on_change: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Result<Supervisor> {
        Ok(Supervisor {
            inner: Arc::new(Inner {
                job: Job::new()?,
                provider,
                policy,
                logs_dir,
                trash,
                slots: Mutex::new(HashMap::new()),
                changed: Condvar::new(),
                on_change,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.inner.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The keys of the provider, plus the services still active that it no
    /// longer lists (a PHP group no site uses any more, until it stops).
    fn keys(&self) -> Vec<String> {
        let mut keys = self.inner.provider.keys();
        let slots = self.lock();
        let mut extra: Vec<String> = slots
            .iter()
            .filter(|(k, s)| s.state.is_active() && !keys.contains(k))
            .map(|(k, _)| k.clone())
            .collect();
        drop(slots);
        extra.sort();
        keys.extend(extra);
        keys
    }

    fn known(&self, key: &str) -> Result<()> {
        let keys = self.keys();
        if keys.iter().any(|k| k == key) {
            Ok(())
        } else {
            Err(Error::UnknownService {
                name: key.to_string(),
                known: keys,
            })
        }
    }

    /// The slot of `key`, created stopped.
    fn slot<'a>(&self, slots: &'a mut HashMap<String, Slot>, key: &str) -> &'a mut Slot {
        slots.entry(key.to_string()).or_insert_with(|| Slot {
            label: self.inner.provider.label(key),
            state: State::Stopped,
            generation: 0,
            process: None,
            started: None,
            ports: Vec::new(),
            stop: Stop::Terminate,
            stop_timeout: Duration::from_secs(10),
            ready_port: None,
            ready_timeout: Duration::from_secs(30),
            ready_line: None,
            ready_seen: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            watch: None,
            found: Arc::new(Mutex::new(None)),
            restart: true,
            stopping: false,
            restarts: Vec::new(),
            log: Arc::new(Mutex::new(ServiceLog::new(
                &self.inner.logs_dir,
                key,
                &self.inner.policy,
                self.inner.trash.clone(),
            ))),
        })
    }

    fn notify(&self, key: &str) {
        self.inner.changed.notify_all();
        (self.inner.on_change)(key);
    }

    fn log(&self, key: &str, text: &str) {
        let log = {
            let mut slots = self.lock();
            self.slot(&mut slots, key).log.clone()
        };
        log.lock().unwrap_or_else(|e| e.into_inner()).line(text);
    }

    fn set_state(&self, key: &str, state: State) {
        {
            let mut slots = self.lock();
            self.slot(&mut slots, key).state = state;
        }
        self.notify(key);
    }

    /// True when the process `pid` is in the Job of this supervisor (ended
    /// with it): the children a service starts by itself (the backends of
    /// PostgreSQL) must be.
    pub fn in_job(&self, pid: u32) -> bool {
        self.inner.job.contains(pid)
    }

    /// The status of every service.
    pub fn status(&self) -> Vec<ServiceStatus> {
        self.keys().iter().map(|k| self.status_of(k)).collect()
    }

    /// The status of one service.
    pub fn status_of(&self, key: &str) -> ServiceStatus {
        let (mut s, check) = {
            let mut slots = self.lock();
            let window = self.inner.policy.window;
            let slot = self.slot(&mut slots, key);
            slot.restarts.retain(|t| t.elapsed() < window);
            let pid = slot.process.as_ref().map(|p| p.pid);
            let st = ServiceStatus {
                key: key.to_string(),
                label: slot.label.clone(),
                state: slot.state.clone(),
                pid,
                ports: slot.ports.clone(),
                since: slot.started.as_ref().map(|s| s.1.clone()),
                uptime_secs: slot.started.as_ref().map(|s| s.0.elapsed().as_secs()),
                restarts: slot.restarts.len(),
                conflicts: Vec::new(),
                log: slot
                    .log
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .path()
                    .to_path_buf(),
                found: slot.found.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            };
            let check = (slot.state == State::Running).then(|| (slot.ports.clone(), pid));
            (st, check)
        };
        if let Some((ports, pid)) = check {
            for p in ports {
                // The processes of the job are the service's own: `mysqld`
                // runs as a monitor process and a server under it, and the
                // server is the one listening.
                if let Ok(o) = port_owners(p, pid) {
                    s.conflicts
                        .extend(o.into_iter().filter(|o| !self.inner.job.contains(o.pid)));
                }
            }
        }
        if !s.state.is_active() {
            s.pid = None;
            s.since = None;
            s.uptime_secs = None;
            s.found = None;
        }
        s
    }

    /// The last `n` lines of the log of `key`.
    pub fn log_tail(&self, key: &str, n: usize) -> Result<Vec<String>> {
        self.known(key)?;
        let path = self.status_of(key).log;
        Ok(tail(&path, n))
    }

    /// Starts `key` and waits until it is running (or fails). A running
    /// service is left as it is.
    pub fn start(&self, key: &str) -> Result<ServiceStatus> {
        self.known(key)?;
        {
            let mut slots = self.lock();
            let slot = self.slot(&mut slots, key);
            match slot.state {
                State::Running | State::Starting => {
                    drop(slots);
                    return self.wait_running(key);
                }
                State::Stopping => {
                    return Err(Error::Service {
                        name: slot.label.clone(),
                        message: "is stopping; try again in a moment".into(),
                    });
                }
                _ => {}
            }
            slot.state = State::Starting;
            slot.stopping = false;
        }
        self.notify(key);
        match self.spawn(key) {
            Ok(()) => self.wait_running(key),
            Err(e) => {
                self.log(key, &format!("== not started: {e}"));
                self.set_state(
                    key,
                    State::Failed {
                        message: e.to_string(),
                    },
                );
                Err(e)
            }
        }
    }

    fn spawn(&self, key: &str) -> Result<()> {
        let def = self.inner.provider.def(key)?;
        {
            let mut slots = self.lock();
            let slot = self.slot(&mut slots, key);
            slot.label = def.label.clone();
            slot.ports = def.ports.clone();
            slot.stop = def.stop.clone();
            slot.stop_timeout = def.stop_timeout;
            slot.ready_port = def.ready_port;
            slot.ready_line = def.ready_line.clone();
            slot.ready_timeout = def.ready_timeout;
            slot.watch = def.watch;
            slot.restart = def.restart;
        }
        for &p in &def.ports {
            if let Some(o) = port_owners(p, None)?.into_iter().next() {
                return Err(Error::PortBusy {
                    port: p,
                    owner: o.to_string(),
                });
            }
        }
        for note in self.inner.provider.prepare(&def)? {
            self.log(key, &format!("== {note}"));
        }
        self.log(
            key,
            &format!(
                "== starting {}: {} {}",
                def.label,
                def.exe.display(),
                def.args.join(" ")
            ),
        );
        let mut cmd = Command::new(&def.exe);
        cmd.args(&def.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(winproc::CREATE_SUSPENDED | winproc::CREATE_NO_WINDOW);
        for (k, v) in &def.env {
            cmd.env(k, v);
        }
        if let Some(d) = &def.cwd {
            cmd.current_dir(d);
        }
        let mut child = cmd.spawn().map_err(|e| Error::io(&def.exe, e))?;
        let pid = child.id();
        let adopted = self
            .inner
            .job
            .adopt(&child)
            .and_then(|_| Process::open(pid));
        let process = match adopted {
            Ok(p) => Arc::new(p),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        let (log, ready_line, ready_seen, watch, found) = {
            let mut slots = self.lock();
            let slot = self.slot(&mut slots, key);
            slot.generation += 1;
            slot.process = Some(process);
            slot.started = Some((Instant::now(), winapi::local_iso()));
            slot.ready_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
            slot.found = Arc::new(Mutex::new(None));
            (
                slot.log.clone(),
                slot.ready_line.clone(),
                slot.ready_seen.clone(),
                slot.watch,
                slot.found.clone(),
            )
        };
        for stream in [
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let log = log.clone();
            let (ready_line, ready_seen) = (ready_line.clone(), ready_seen.clone());
            let found = found.clone();
            let me = self.clone();
            let key = key.to_string();
            std::thread::spawn(move || {
                for line in BufReader::new(stream).lines() {
                    let Ok(line) = line else { break };
                    if ready_line.as_deref().is_some_and(|r| line.contains(r)) {
                        ready_seen.store(true, std::sync::atomic::Ordering::SeqCst);
                        me.inner.changed.notify_all();
                    }
                    if let Some(w) = watch {
                        let mut f = found.lock().unwrap_or_else(|e| e.into_inner());
                        if f.is_none()
                            && let Some(v) = w(&line)
                        {
                            *f = Some(v);
                            drop(f);
                            me.notify(&key);
                        }
                    }
                    log.lock().unwrap_or_else(|e| e.into_inner()).line(&line);
                }
            });
        }
        let generation = {
            let slots = self.lock();
            slots.get(key).map(|s| s.generation).unwrap_or(0)
        };
        let me = self.clone();
        let key = key.to_string();
        std::thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code());
            me.exited(&key, generation, code);
        });
        Ok(())
    }

    /// Waits until `key` is running, or it fails, up to its ready timeout.
    fn wait_running(&self, key: &str) -> Result<ServiceStatus> {
        let (def_port, timeout, line_needed, seen) = {
            let slots = self.lock();
            let Some(slot) = slots.get(key) else {
                drop(slots);
                return Ok(self.status_of(key));
            };
            (
                slot.ready_port,
                slot.ready_timeout,
                slot.ready_line.is_some(),
                slot.ready_seen.clone(),
            )
        };
        let start = Instant::now();
        let alive_for = Duration::from_millis(500);
        loop {
            let (state, generation) = {
                let slots = self.lock();
                let s = slots.get(key).expect("slot");
                (s.state.clone(), s.generation)
            };
            match state {
                State::Running => return Ok(self.status_of(key)),
                State::Starting => {}
                State::Failed { message } => {
                    return Err(Error::Service {
                        name: self.status_of(key).label,
                        message,
                    });
                }
                other => {
                    return Err(Error::Service {
                        name: self.status_of(key).label,
                        message: format!("did not start ({other:?})"),
                    });
                }
            }
            let ready = match def_port {
                Some(p) => TcpStream::connect_timeout(
                    &SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), p),
                    Duration::from_millis(300),
                )
                .is_ok(),
                None => start.elapsed() >= alive_for,
            } && (!line_needed || seen.load(std::sync::atomic::Ordering::SeqCst));
            if ready {
                let mut slots = self.lock();
                let s = slots.get_mut(key).expect("slot");
                if s.generation == generation && s.state == State::Starting {
                    s.state = State::Running;
                    drop(slots);
                    self.log(key, "== running");
                    self.notify(key);
                }
                continue;
            }
            if start.elapsed() > timeout {
                let message = match def_port {
                    Some(p) => format!(
                        "did not answer on port {p} in {} s; see the log",
                        timeout.as_secs()
                    ),
                    None => "did not start in time".into(),
                };
                self.log(key, &format!("== {message}"));
                {
                    let mut slots = self.lock();
                    let s = slots.get_mut(key).expect("slot");
                    s.stopping = true;
                    let p = s.process.clone();
                    drop(slots);
                    if let Some(p) = p {
                        let _ = self.end_tree(&p);
                    }
                }
                self.wait_exit(key, Duration::from_secs(10));
                self.set_state(
                    key,
                    State::Failed {
                        message: message.clone(),
                    },
                );
                return Err(Error::Service {
                    name: self.status_of(key).label,
                    message,
                });
            }
            let guard = self.lock();
            let _ = self.inner.changed.wait_timeout(guard, POLL);
        }
    }

    /// A child ended (the waiting thread).
    fn exited(&self, key: &str, generation: u64, code: Option<i32>) {
        let code_text = code.map_or("unknown".to_string(), |c| c.to_string());
        let restart = {
            let mut slots = self.lock();
            let policy = self.inner.policy.clone();
            let Some(slot) = slots.get_mut(key) else {
                return;
            };
            if slot.generation != generation {
                return;
            }
            slot.process = None;
            slot.started = None;
            if slot.stopping {
                slot.state = State::Stopped;
                slot.stopping = false;
                None
            } else if slot.state == State::Starting {
                slot.state = State::Failed {
                    message: format!("exited with code {code_text} while starting; see the log"),
                };
                None
            } else if !slot.restart {
                slot.state = State::Failed {
                    message: format!("exited with code {code_text}; see the log"),
                };
                None
            } else {
                slot.restarts.retain(|t| t.elapsed() < policy.window);
                if slot.restarts.len() < policy.max_restarts {
                    slot.restarts.push(Instant::now());
                    let attempt = slot.restarts.len();
                    slot.state = State::Restarting {
                        attempt,
                        of: policy.max_restarts,
                    };
                    let delay = policy
                        .backoff
                        .get(attempt - 1)
                        .or(policy.backoff.last())
                        .copied()
                        .unwrap_or(Duration::from_secs(2));
                    Some((attempt, delay))
                } else {
                    slot.state = State::Failed {
                        message: format!(
                            "exited with code {code_text}; it stopped {} times in {} min, so it is not restarted again",
                            policy.max_restarts + 1,
                            policy.window.as_secs() / 60
                        ),
                    };
                    None
                }
            }
        };
        match restart {
            None => self.log(key, &format!("== exited with code {code_text}")),
            Some((attempt, delay)) => self.log(
                key,
                &format!(
                    "== exited unexpectedly with code {code_text}; restart {attempt} in {} s",
                    delay.as_secs()
                ),
            ),
        }
        self.notify(key);
        if let Some((attempt, delay)) = restart {
            let me = self.clone();
            let key = key.to_string();
            std::thread::spawn(move || {
                std::thread::sleep(delay);
                let go = {
                    let mut slots = me.lock();
                    let slot = me.slot(&mut slots, &key);
                    if matches!(slot.state, State::Restarting { attempt: a, .. } if a == attempt) {
                        slot.state = State::Starting;
                        true
                    } else {
                        false
                    }
                };
                if go {
                    me.notify(&key);
                    let r = me
                        .spawn(&key)
                        .and_then(|_| me.wait_running(&key).map(|_| ()));
                    if let Err(e) = r {
                        me.log(&key, &format!("== restart failed: {e}"));
                        let failed = {
                            let slots = me.lock();
                            slots
                                .get(&key)
                                .is_some_and(|s| !matches!(s.state, State::Failed { .. }))
                        };
                        if failed {
                            me.set_state(
                                &key,
                                State::Failed {
                                    message: e.to_string(),
                                },
                            );
                        }
                    }
                }
            });
        }
    }

    /// Waits up to `timeout` for the child of `key` to be gone.
    fn wait_exit(&self, key: &str, timeout: Duration) -> bool {
        let start = Instant::now();
        let mut slots = self.lock();
        loop {
            let gone = slots.get(key).is_none_or(|s| s.process.is_none());
            if gone {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            slots = self
                .inner
                .changed
                .wait_timeout(slots, POLL)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Asks `key` to stop cleanly. `Ok(false)` when it was not running.
    pub fn request_stop(&self, key: &str) -> Result<bool> {
        self.known(key)?;
        let (process, stop) = {
            let mut slots = self.lock();
            let slot = self.slot(&mut slots, key);
            match slot.state {
                State::Stopped => return Ok(false),
                State::Failed { .. } | State::Restarting { .. } => {
                    slot.state = State::Stopped;
                    drop(slots);
                    self.notify(key);
                    return Ok(false);
                }
                _ => {}
            }
            slot.stopping = true;
            slot.state = State::Stopping;
            (slot.process.clone(), slot.stop.clone())
        };
        self.notify(key);
        let Some(process) = process else {
            self.set_state(key, State::Stopped);
            return Ok(false);
        };
        self.log(key, "== stop requested");
        match stop {
            Stop::Event(template) => {
                let name = template.replace("{pid}", &process.pid.to_string());
                if !winproc::signal_event(&name)? {
                    self.log(key, &format!("== no {name} event yet: ending the process"));
                    self.end_tree(&process)?;
                }
            }
            Stop::PgSignal(sig) => {
                if !winproc::pg_signal(process.pid, sig)? {
                    self.log(
                        key,
                        &format!(
                            "== no pgsignal_{} pipe yet: ending the process",
                            process.pid
                        ),
                    );
                    self.end_tree(&process)?;
                }
            }
            Stop::Terminate => self.end_tree(&process)?,
        }
        Ok(true)
    }

    /// Ends `p` and the processes under it that are in the Job (the workers
    /// of Nginx, the children of `php-cgi.exe`): ending only the first one
    /// would leave the others running until the tray exits.
    fn end_tree(&self, p: &Process) -> Result<()> {
        let kids: Vec<u32> = winproc::descendants(p.pid)
            .unwrap_or_default()
            .into_iter()
            .filter(|k| self.inner.job.contains(*k))
            .collect();
        let r = p.terminate();
        for k in kids {
            let _ = winproc::terminate_pid(k);
        }
        r
    }

    /// Sets the event `template` (`{pid}` replaced by the PID) of a running
    /// service: `Global\ngx_reload_{pid}` makes Nginx reload its
    /// configuration. `Ok(false)` when it is not running or has no such event.
    pub fn signal(&self, key: &str, template: &str) -> Result<bool> {
        self.known(key)?;
        let pid = {
            let slots = self.lock();
            match slots.get(key) {
                Some(s) if s.state == State::Running => s.process.as_ref().map(|p| p.pid),
                _ => None,
            }
        };
        let Some(pid) = pid else {
            return Ok(false);
        };
        let name = template.replace("{pid}", &pid.to_string());
        let ok = winproc::signal_event(&name)?;
        self.log(
            key,
            &if ok {
                format!("== signaled {name}")
            } else {
                format!("== no {name} event: not signaled")
            },
        );
        Ok(ok)
    }

    /// True while `key` is running (ready).
    pub fn is_running(&self, key: &str) -> bool {
        let slots = self.lock();
        slots.get(key).is_some_and(|s| s.state == State::Running)
    }

    /// Ends `key` at once (after a clean stop did not finish).
    pub fn kill(&self, key: &str) -> Result<()> {
        self.known(key)?;
        let process = {
            let mut slots = self.lock();
            let slot = self.slot(&mut slots, key);
            slot.stopping = true;
            slot.process.clone()
        };
        if let Some(p) = process {
            self.log(key, "== ended without a clean stop");
            self.end_tree(&p)?;
            self.wait_exit(key, Duration::from_secs(10));
        }
        Ok(())
    }

    /// Waits up to `timeout` for `key` to stop. True when it did.
    pub fn wait_stopped(&self, key: &str, timeout: Duration) -> bool {
        self.wait_exit(key, timeout)
    }

    /// Stops `key`: cleanly, then by force after its stop timeout.
    pub fn stop(&self, key: &str) -> Result<StopOutcome> {
        let timeout = {
            let mut slots = self.lock();
            self.slot(&mut slots, key).stop_timeout
        };
        let was_running = self.request_stop(key)?;
        if !was_running {
            return Ok(StopOutcome {
                was_running,
                forced: false,
            });
        }
        if self.wait_stopped(key, timeout) {
            return Ok(StopOutcome {
                was_running,
                forced: false,
            });
        }
        self.kill(key)?;
        Ok(StopOutcome {
            was_running,
            forced: true,
        })
    }

    /// Stops and starts `key`.
    pub fn restart(&self, key: &str) -> Result<ServiceStatus> {
        self.stop(key)?;
        self.start(key)
    }

    /// The keys of the active services.
    pub fn active(&self) -> Vec<String> {
        self.status()
            .into_iter()
            .filter(|s| s.state.is_active())
            .map(|s| s.key)
            .collect()
    }

    /// Asks every active service to stop cleanly (in reverse order) and
    /// waits up to `timeout`. Returns the ones still running.
    pub fn stop_all_clean(&self, timeout: Duration) -> Vec<String> {
        let active = self.active();
        for k in active.iter().rev() {
            let _ = self.request_stop(k);
        }
        let start = Instant::now();
        active
            .into_iter()
            .filter(|k| {
                let left = timeout.saturating_sub(start.elapsed());
                !self.wait_stopped(k, left)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;

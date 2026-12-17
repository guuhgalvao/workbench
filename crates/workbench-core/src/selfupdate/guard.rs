//! The guardian: `Workbench.exe --update-guard <journal>`, run from the copy
//! in `data\backup\<ts>-update`. It waits for the Workbench in use to exit,
//! swaps the files, opens the new one and waits for it to answer with its
//! version; when it does not, the old files go back.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::journal::{Journal, MAX_ATTEMPTS, Phase, lock, read_journal, save_journal};
use super::{AppVersion, journal_path, refused, swap};
use crate::error::Result;
use crate::layout::Layout;
use crate::platform::autostart::TRAY_ARG;
use crate::platform::winproc::{self, Process};
use crate::root;
use crate::services::ipc;

/// Handled at the start of `main`, like `--admin`.
pub const ARG_GUARD: &str = "--update-guard";

/// How long the new Workbench has to answer.
pub const ANSWER: Duration = Duration::from_secs(60);
/// How long the Workbench in use has to exit.
const EXIT: Duration = Duration::from_secs(60);

/// How the guardian left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Updated(AppVersion),
    /// The old files are back, and why.
    Reverted {
        to: AppVersion,
        error: String,
    },
    /// Nothing was swapped, and why.
    Abandoned {
        to: AppVersion,
        error: String,
    },
    Nothing,
}

/// The processes of the guardian: the real ones, or the fakes of a test.
pub(super) trait Host {
    /// True when `pid` ended in `timeout`.
    fn wait_exit(&self, pid: u32, timeout: Duration) -> bool;
    fn open(&self, exe: &Path, args: &[String]) -> Result<u32>;
    /// The version the Workbench of `layout` answers with.
    fn answers(&self, layout: &Layout) -> Option<String>;
    fn kill(&self, pid: u32);
    fn sleep(&self, d: Duration);
    /// Between two steps; an error is a cut (the tests).
    fn step(&self, _phase: Phase) -> Result<()> {
        Ok(())
    }
}

struct Machine;

impl Host for Machine {
    fn wait_exit(&self, pid: u32, timeout: Duration) -> bool {
        Process::open(pid).map_or(true, |p| p.wait(timeout).is_some())
    }

    fn open(&self, exe: &Path, args: &[String]) -> Result<u32> {
        winproc::spawn_detached(exe, args)
    }

    fn answers(&self, layout: &Layout) -> Option<String> {
        ipc::call(
            &ipc::pipe_name(layout),
            &ipc::Request::Ping,
            Duration::from_secs(1),
        )
        .ok()
        .filter(|r| r.ok)?
        .version
    }

    fn kill(&self, pid: u32) {
        if let Ok(p) = Process::open(pid) {
            let _ = p.terminate();
            p.wait(Duration::from_secs(10));
        }
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// The root of `<root>\tmp\staging\self-update.json`.
fn root_of(journal: &Path) -> Option<PathBuf> {
    let root = journal.parent()?.parent()?.parent()?;
    (journal_path(&Layout::new(root)) == journal).then(|| root.to_path_buf())
}

/// The entry point of `Workbench.exe --update-guard <journal>`.
pub fn guard_main(args: &[String]) -> Result<Outcome> {
    let [path] = args else {
        return refused(format!("usage: {ARG_GUARD} <journal>"));
    };
    let Some(root) = root_of(Path::new(path)) else {
        return refused(format!("{path} is not the journal of an update"));
    };
    run(&root::resolve_dir(&root), &Machine)
}

fn open_app(layout: &Layout, j: &Journal, host: &dyn Host) -> Result<u32> {
    let mut args = j.args.clone();
    if !j.window {
        args.insert(0, TRAY_ARG.to_string());
    }
    host.open(&layout.workbench_exe(), &args)
}

/// Opens the new Workbench and waits for its answer.
fn try_new(layout: &Layout, j: &Journal, host: &dyn Host) -> Result<()> {
    let pid = open_app(layout, j, host)?;
    let want = j.to.to_string();
    let start = Instant::now();
    let mut slept = Duration::ZERO;
    let mut gone = Duration::ZERO;
    loop {
        match host.answers(layout) {
            Some(v) if v == want => return Ok(()),
            Some(v) => {
                host.kill(pid);
                return refused(format!("the Workbench that answered is {v}, not {want}"));
            }
            None => {}
        }
        // A copy that exits may have handed over to another one that opened at
        // the same time: that one answers soon, or nobody does.
        if host.wait_exit(pid, Duration::ZERO) {
            gone += Duration::from_millis(500);
            if gone > Duration::from_secs(5) {
                return refused(format!("Workbench {want} closed as soon as it opened"));
            }
        }
        if start.elapsed().max(slept) >= ANSWER {
            host.kill(pid);
            return refused(format!(
                "Workbench {want} did not answer in {} s",
                ANSWER.as_secs()
            ));
        }
        host.sleep(Duration::from_millis(500));
        slept += Duration::from_millis(500);
    }
}

/// Moves the swap forward from the phase it is in.
pub(super) fn run(layout: &Layout, host: &dyn Host) -> Result<Outcome> {
    let _lock = lock(layout, Duration::from_secs(10))?;
    let mut j = read_journal(layout)?;
    if j.phase.is_final() {
        return Ok(Outcome::Nothing);
    }
    j.attempts += 1;
    save_journal(layout, &j)?;
    let go = |j: &mut Journal, phase: Phase| {
        j.phase = phase;
        save_journal(layout, j)
    };
    if let Some(pid) = j.wait_for.take()
        && !host.wait_exit(pid, EXIT)
    {
        let error = "the Workbench in use did not exit".to_string();
        if j.phase != Phase::Prepared {
            return refused(error);
        }
        j.error = Some(error.clone());
        go(&mut j, Phase::Abandoned)?;
        return Ok(Outcome::Abandoned {
            to: j.to.clone(),
            error,
        });
    }
    loop {
        host.step(j.phase)?;
        match j.phase {
            Phase::Prepared => go(&mut j, Phase::Swapping)?,
            Phase::Swapping => {
                let done = if j.attempts > MAX_ATTEMPTS {
                    refused("it was cut too many times")
                } else {
                    swap::apply(layout, &j)
                };
                match done {
                    Ok(()) => go(&mut j, Phase::Swapped)?,
                    Err(e) => {
                        j.error = Some(e.to_string());
                        go(&mut j, Phase::Reverting)?;
                    }
                }
            }
            Phase::Swapped => match try_new(layout, &j, host) {
                Ok(()) => {
                    go(&mut j, Phase::Done)?;
                    return Ok(Outcome::Updated(j.to));
                }
                Err(e) => {
                    j.error = Some(e.to_string());
                    go(&mut j, Phase::Reverting)?;
                }
            },
            Phase::Reverting => {
                swap::restore(layout, &j)?;
                go(&mut j, Phase::Reverted)?;
                let _ = open_app(layout, &j, host);
                return Ok(Outcome::Reverted {
                    to: j.to,
                    error: j.error.unwrap_or_default(),
                });
            }
            Phase::Done | Phase::Reverted | Phase::Abandoned => return Ok(Outcome::Nothing),
        }
    }
}

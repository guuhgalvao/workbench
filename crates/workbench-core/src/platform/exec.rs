//! Running the executables of a version (`node.exe`, `pnpm.exe`) without a
//! console window. [`RealRunner`] in production; the tests use fakes.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use crate::error::{Error, Result};
use crate::platform::winapi;

/// Output of a program run (`php.exe`, `node.exe`, `mysql.exe`...).
#[derive(Debug, Clone, Default)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a program of an installed version and reads its version resource.
pub trait Runner: Send + Sync {
    /// Runs `exe` with `args` and the extra environment variables `env`.
    fn run(&self, exe: &Path, args: &[String], env: &[(String, String)]) -> Result<Output>;
    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>>;

    /// Like [`Runner::run`], writing `input` to the standard input (SQL with
    /// a password, never on the command line).
    fn run_input(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        input: &str,
    ) -> Result<Output> {
        let _ = input;
        self.run(exe, args, env)
    }

    /// The signer of a valid Authenticode signature of `exe` (see
    /// [`winapi::authenticode_signer`]); the tests answer for their fakes.
    fn signer(&self, exe: &Path) -> Result<Option<String>> {
        winapi::authenticode_signer(exe)
    }

    /// [`Runner::run`] with a time limit: past it, the program (and what it
    /// started) is ended and the result is an error. The standard input is
    /// closed. The tests answer through [`Runner::run`].
    fn run_timeout(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        timeout: std::time::Duration,
    ) -> Result<Output> {
        let _ = timeout;
        self.run(exe, args, env)
    }

    /// The `ProductName` of the version resource of `exe`, without running it.
    fn product_name(&self, exe: &Path) -> Result<Option<String>> {
        winapi::version_string(exe, "ProductName")
    }

    /// Runs `exe` in `cwd` (a long command: `composer create-project`,
    /// `npm ci`), giving each line of its output to `line` as it comes. The
    /// output kept in the result is its last [`KEEP`] bytes.
    fn run_lines(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        cwd: &Path,
        line: &mut dyn FnMut(&str),
    ) -> Result<Output> {
        let _ = cwd;
        let out = self.run(exe, args, env)?;
        for l in out.stdout.lines().chain(out.stderr.lines()) {
            line(l);
        }
        Ok(out)
    }
}

/// How much of the output [`Runner::run_lines`] keeps (the end).
pub const KEEP: usize = 16 * 1024;

fn keep_tail(s: &mut String) {
    if s.len() > KEEP {
        let mut cut = s.len() - KEEP;
        while !s.is_char_boundary(cut) {
            cut += 1;
        }
        s.drain(..cut);
    }
}

/// The real programs.
pub struct RealRunner;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_SUSPENDED: u32 = 0x0000_0004;

impl Runner for RealRunner {
    fn run(&self, exe: &Path, args: &[String], env: &[(String, String)]) -> Result<Output> {
        let mut cmd = Command::new(exe);
        cmd.args(args).creation_flags(CREATE_NO_WINDOW);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().map_err(|e| Error::io(exe, e))?;
        Ok(Output {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        winapi::file_version(exe)
    }

    fn run_lines(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        cwd: &Path,
        line: &mut dyn FnMut(&str),
    ) -> Result<Output> {
        use std::io::{BufRead, BufReader};
        use std::process::Stdio;
        use std::sync::mpsc;
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .current_dir(cwd)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| Error::io(exe, e))?;
        let (tx, rx) = mpsc::channel::<(bool, String)>();
        let mut readers = Vec::new();
        for (err, stream) in [
            (
                false,
                child
                    .stdout
                    .take()
                    .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            ),
            (
                true,
                child
                    .stderr
                    .take()
                    .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            ),
        ] {
            let Some(stream) = stream else { continue };
            let tx = tx.clone();
            readers.push(std::thread::spawn(move || {
                for l in BufReader::new(stream).split(b'\n').map_while(|l| l.ok()) {
                    let text = String::from_utf8_lossy(&l)
                        .trim_end_matches('\r')
                        .to_string();
                    if tx.send((err, text)).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(tx);
        let (mut stdout, mut stderr) = (String::new(), String::new());
        for (err, text) in rx {
            line(&text);
            let s = if err { &mut stderr } else { &mut stdout };
            s.push_str(&text);
            s.push('\n');
            keep_tail(s);
        }
        for r in readers {
            let _ = r.join();
        }
        let status = child.wait().map_err(|e| Error::io(exe, e))?;
        Ok(Output {
            code: status.code().unwrap_or(-1),
            stdout,
            stderr,
        })
    }

    fn run_timeout(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        timeout: std::time::Duration,
    ) -> Result<Output> {
        use std::io::Read;
        use std::process::Stdio;
        use std::sync::mpsc;
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + timeout;
        // Everything it starts runs in a job that ends with this call: a
        // `.cmd` runs `node.exe` under `cmd.exe`, and a program left in the
        // background would hold the pipes open.
        let job = crate::platform::winproc::Job::new()?;
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| Error::io(exe, e))?;
        if let Err(e) = job.adopt(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let (tx, rx) = mpsc::channel::<(bool, String)>();
        for (err, stream) in [
            (
                false,
                child
                    .stdout
                    .take()
                    .map(|s| Box::new(s) as Box<dyn Read + Send>),
            ),
            (
                true,
                child
                    .stderr
                    .take()
                    .map(|s| Box::new(s) as Box<dyn Read + Send>),
            ),
        ] {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut s) = stream {
                    let _ = s.read_to_end(&mut buf);
                }
                let _ = tx.send((err, String::from_utf8_lossy(&buf).into_owned()));
            });
        }
        drop(tx);
        let status = loop {
            if let Some(st) = child.try_wait().map_err(|e| Error::io(exe, e))? {
                break st;
            }
            if Instant::now() >= deadline {
                drop(job);
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::BuildCheck {
                    name: exe.display().to_string(),
                    message: format!("no answer in {} s", timeout.as_secs()),
                });
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        // The output, within what is left of the time; past it, what the
        // program left running ends, and its pipes with it.
        let (mut stdout, mut stderr) = (None, None);
        let mut job = Some(job);
        while stdout.is_none() || stderr.is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            let wait = if job.is_some() {
                left
            } else {
                Duration::from_secs(2)
            };
            match rx.recv_timeout(wait) {
                Ok((false, text)) => stdout = Some(text),
                Ok((true, text)) => stderr = Some(text),
                Err(mpsc::RecvTimeoutError::Timeout) if job.is_some() => job = None,
                Err(_) => break,
            }
        }
        Ok(Output {
            code: status.code().unwrap_or(-1),
            stdout: stdout.unwrap_or_default(),
            stderr: stderr.unwrap_or_default(),
        })
    }

    fn run_input(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        input: &str,
    ) -> Result<Output> {
        use std::io::Write;
        use std::process::Stdio;
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().map_err(|e| Error::io(exe, e))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(input.as_bytes())
                .map_err(|e| Error::io(exe, e))?;
        }
        let out = child.wait_with_output().map_err(|e| Error::io(exe, e))?;
        Ok(Output {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

#[cfg(test)]
mod tests;

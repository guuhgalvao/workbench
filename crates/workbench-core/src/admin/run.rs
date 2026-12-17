//! Running the steps: simulated by the app without elevation, applied by the
//! same executable started with `--admin` through the UAC prompt.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Action, Plan, Step, pin, read_plan, vcredist, write_plan};
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::winapi;
use crate::root;

/// `Workbench.exe --admin <plan> <sha256>`: handled before anything else.
pub const ARG_ADMIN: &str = "--admin";

/// The exit code of an elevated side that refused the plan.
pub const EXIT_REFUSED: i32 = 3;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Reads `{script, params}` from the standard input and calls the script with
/// the parameters (splatted). No double quotes: it is one argument.
const WRAPPER: &str = "$ErrorActionPreference = 'Stop'; \
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false; \
try { \
$j = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::In.ReadToEnd().Trim())) | ConvertFrom-Json; \
$p = @{}; foreach ($n in $j.params.PSObject.Properties) { $p[$n.Name] = $n.Value }; \
& ([scriptblock]::Create($j.script)) @p; exit 0 \
} catch { [Console]::Out.WriteLine('ERROR: ' + $_.Exception.Message); exit 1 }";

/// What a script (or the installer) answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub code: i32,
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepResult {
    pub action: Action,
    pub code: i32,
    pub output: String,
}

impl StepResult {
    /// 0, or for the VC++ installer "a newer one is there" and "restart".
    pub fn ok(&self) -> bool {
        self.code == 0 || (self.action == Action::Vcredist && matches!(self.code, 1638 | 3010))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub steps: Vec<StepResult>,
    /// Why the elevated side refused the plan (nothing ran).
    pub error: Option<String>,
}

/// Runs `script` in Windows PowerShell, through its standard input. The
/// modules and the programs come only from Windows: the variables of the user
/// do not choose what an elevated script loads.
pub(super) fn run_script(script: &str, params: &Value) -> Result<Outcome> {
    let system32 = winapi::system_directory()?;
    let home = system32.join(r"WindowsPowerShell\v1.0");
    let exe = home.join("powershell.exe");
    let windows = system32.parent().unwrap_or(&system32).to_path_buf();
    let path = [&system32, &windows, &system32.join("Wbem"), &home]
        .map(|p| p.to_string_lossy().into_owned())
        .join(";");
    let envelope = json!({ "script": script, "params": params }).to_string();
    let mut child = Command::new(&exe)
        .args(["-NoProfile", "-NonInteractive", "-Command", WRAPPER])
        .env("PATH", path)
        .env("PSModulePath", home.join("Modules"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| Error::io(&exe, e))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Base64: the codepage of the console does not touch the text.
        stdin
            .write_all(crate::util::base64(envelope.as_bytes()).as_bytes())
            .map_err(|e| Error::io(&exe, e))?;
    }
    let out = child.wait_with_output().map_err(|e| Error::io(&exe, e))?;
    let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
    output.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(Outcome {
        code: out.status.code().unwrap_or(-1),
        output,
    })
}

/// How a step runs: the real PowerShell and installer, or the fake of a test.
pub(super) trait Host {
    fn script(&self, script: &str, params: &Value) -> Result<Outcome>;
    fn vcredist(&self, layout: &Layout) -> Result<Outcome>;
}

pub(super) struct Machine;

impl Host for Machine {
    fn script(&self, script: &str, params: &Value) -> Result<Outcome> {
        run_script(script, params)
    }

    fn vcredist(&self, layout: &Layout) -> Result<Outcome> {
        vcredist::install(layout)
    }
}

pub(super) fn run_step(
    host: &dyn Host,
    layout: &Layout,
    step: &Step,
    apply: bool,
) -> Result<StepResult> {
    let outcome = match step.action.script() {
        Some(s) => host.script(s.text, &step.params(layout, apply)?)?,
        None if apply => host.vcredist(layout)?,
        None => Outcome {
            code: 0,
            output: "Simulation: the installer of Microsoft would run with /install /quiet /norestart.\n"
                .to_string(),
        },
    };
    Ok(StepResult {
        action: step.action,
        code: outcome.code,
        output: outcome.output,
    })
}

/// The plan of one step, without elevation and without writing anything.
pub fn simulate(layout: &Layout, step: &Step) -> Result<StepResult> {
    run_step(&Machine, layout, step, false)
}

/// Applies the steps in order and stops at the first that fails. Every step is
/// checked before the first one runs.
fn apply(host: &dyn Host, layout: &Layout, plan: &Plan) -> Result<Report> {
    for step in &plan.steps {
        if step.action != Action::Vcredist {
            step.params(layout, true)?;
        }
    }
    let mut report = Report::default();
    for step in &plan.steps {
        // A step that could not run is a failed step: what the earlier ones
        // did is still reported.
        let r = run_step(host, layout, step, true).unwrap_or_else(|e| StepResult {
            action: step.action,
            code: EXIT_REFUSED,
            output: format!("{e}\n"),
        });
        let ok = r.ok();
        report.steps.push(r);
        if !ok {
            break;
        }
    }
    Ok(report)
}

pub(super) fn result_path(plan: &Path) -> PathBuf {
    let mut s = plan.as_os_str().to_os_string();
    s.push(".result.json");
    PathBuf::from(s)
}

/// The elevated side: `own` is the root of the executable that runs, `real`
/// says whether this root may be elevated.
pub(super) fn execute(
    host: &dyn Host,
    path: &Path,
    sha256: &str,
    own: &Path,
    real: impl Fn(&Layout) -> bool,
) -> Result<()> {
    let checked = || -> Result<Report> {
        let plan = read_plan(path, sha256)?;
        let layout = root::resolve_dir(&plan.root);
        if !same_folder(&plan.root, own) || !root::is_root(&plan.root) || !real(&layout) {
            return Err(Error::Admin {
                message: format!(
                    "the plan is for {}, which is not the root of this Workbench or is a test root; nothing ran",
                    plan.root.display()
                ),
            });
        }
        apply(host, &layout, &plan)
    };
    match checked() {
        Ok(report) => write_report(path, &report),
        Err(e) => {
            // The reason goes back only to a plan of this root: nothing is
            // written next to a file of anywhere else.
            let ours = own.join(r"tmp\admin");
            if path.parent().is_some_and(|p| same_folder(p, &ours)) {
                let _ = write_report(
                    path,
                    &Report {
                        error: Some(e.to_string()),
                        ..Default::default()
                    },
                );
            }
            Err(e)
        }
    }
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    n(a) == n(b)
}

fn write_report(plan: &Path, report: &Report) -> Result<()> {
    let out = result_path(plan);
    let bytes = serde_json::to_vec(report).map_err(|source| Error::Json {
        path: out.clone(),
        source,
    })?;
    // `create_new`: an elevated process never writes over a file that is there.
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&out)
        .map_err(|e| Error::io(&out, e))?;
    f.write_all(&bytes).map_err(|e| Error::io(&out, e))
}

/// The entry point of `Workbench.exe --admin <plan> <sha256>`.
pub fn elevated_main(args: &[String]) -> i32 {
    let run = || -> Result<()> {
        let [path, sha] = args else {
            return Err(Error::Admin {
                message: "usage: --admin <plan> <sha256>".into(),
            });
        };
        let exe = std::env::current_exe().map_err(|e| Error::io(Path::new("."), e))?;
        pin::check_own(&exe)?;
        let found = root::resolve(None, Some(&exe));
        if found.source != root::Source::Executable {
            return Err(Error::Admin {
                message: "this executable is not in a root".into(),
            });
        }
        let own = found.layout.root;
        execute(&Machine, Path::new(path), sha, &own, Layout::is_real)
    };
    match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            EXIT_REFUSED
        }
    }
}

/// Writes the plan, asks for administrator with `exe` (the `Workbench.exe` of
/// the root) and reads what happened. `None`: the person refused the prompt,
/// and nothing changed.
pub fn request(layout: &Layout, exe: &Path, steps: Vec<Step>) -> Result<Option<Report>> {
    if !layout.is_real() {
        return Err(Error::Admin {
            message: "a test root never asks for administrator".into(),
        });
    }
    // Held until the elevated side ends: what was checked is what runs.
    let _pin = pin::pin_for_request(exe)?;
    let (path, sha) = write_plan(layout, &Plan::new(layout, steps))?;
    let args = [
        ARG_ADMIN.to_string(),
        path.to_string_lossy().into_owned(),
        sha,
    ];
    let Some(code) = winapi::run_elevated(exe, &args)? else {
        return Ok(None);
    };
    let out = result_path(&path);
    let bytes = fs::read(&out).map_err(|_| Error::Admin {
        message: format!("the elevated side ended with code {code} and left no result"),
    })?;
    let report =
        serde_json::from_slice(&bytes).map_err(|source| Error::Json { path: out, source })?;
    Ok(Some(report))
}

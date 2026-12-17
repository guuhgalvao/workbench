//! `wb yarn which|exec` (phase 19) and the dispatch of the other `wb yarn`
//! commands.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::platform::winapi;
use workbench_core::tools::Tool;
use workbench_core::tools::yarn::{self, Choice};
use workbench_core::{Error, Layout};

use super::tools::{ToolCommand, tool_command};
use crate::ctx::{Ctx, print_json};

#[derive(Subcommand)]
pub enum YarnCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// The Yarn that runs in a folder and why: the yarnPath of .yarnrc.yml,
    /// the packageManager of package.json (in the folder or its parents),
    /// or the active version.
    Which {
        /// Project folder (default: the current folder).
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Run Yarn as the launchers of bin\yarn do (they call this).
    #[command(hide = true)]
    Exec {
        /// The folder of the launcher (bin\yarn): the root is two levels up.
        #[arg(long)]
        dir: PathBuf,
        /// The arguments for Yarn.
        #[arg(last = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

pub fn yarn_command(ctx: &Ctx, c: &YarnCommand) -> Result<ExitCode, Error> {
    match c {
        YarnCommand::Common(c) => tool_command(ctx, Tool::Yarn, c),
        YarnCommand::Which { dir, json } => which(&ctx.layout, dir.as_deref(), *json),
        YarnCommand::Exec { dir, args } => exec(dir, args),
    }
}

fn io_err(path: impl Into<PathBuf>, source: std::io::Error) -> Error {
    Error::Io {
        path: path.into(),
        source,
    }
}

fn cwd_or(dir: Option<&Path>) -> Result<PathBuf, Error> {
    match dir {
        Some(d) => Ok(std::path::absolute(d).map_err(|e| io_err(d, e))?),
        None => std::env::current_dir().map_err(|e| io_err(".", e)),
    }
}

fn which(layout: &Layout, dir: Option<&Path>, json: bool) -> Result<ExitCode, Error> {
    let cwd = cwd_or(dir)?;
    let r = yarn::resolve(layout, &cwd);
    if json {
        print_json(&match &r {
            Ok(c) => serde_json::json!({ "folder": cwd, "choice": c }),
            Err(e) => serde_json::json!({ "folder": cwd, "refusal": e, "message": e.message() }),
        });
        return Ok(if r.is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    println!("Folder: {}", cwd.display());
    match r {
        Ok(c) => {
            match &c {
                Choice::YarnPath { rc, script } => {
                    println!("Yarn of the project: {}", script.display());
                    println!("  from yarnPath in {}", rc.display());
                }
                Choice::Pinned {
                    package, version, ..
                } => {
                    println!("Yarn {version} (installed)");
                    println!("  from packageManager in {}", package.display());
                }
                Choice::SameMajor {
                    package,
                    requested,
                    version,
                    ..
                } => {
                    println!("Yarn {version}, in place of {requested} (not installed)");
                    println!("  from packageManager in {}", package.display());
                    println!("  install it: wb yarn install {requested} --apply");
                }
                Choice::Active { version, .. } => {
                    println!("Yarn {version} (the active version; the project sets none)");
                }
            }
            println!("  runs {}", c.script().display());
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            println!("{}", e.message());
            Ok(ExitCode::FAILURE)
        }
    }
}

/// The launcher: picks the version, runs `node <yarn.js> <args>` with the
/// console, and ends with its exit code.
fn exec(dir: &Path, args: &[String]) -> Result<ExitCode, Error> {
    let root = dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io_err(dir, std::io::Error::other("not bin\\yarn of a root")))?;
    // The launcher lives in `<root>\bin\yarn`: that is the root, real unless
    // it is a test location (a marker or %TEMP%).
    let layout = workbench_core::root::resolve_dir(root);
    let cwd = std::env::current_dir().map_err(|e| io_err(".", e))?;
    let path = std::env::var_os("PATH");
    let has = |k: &str| std::env::var_os(k).is_some();
    let launch = match yarn::plan_run(&layout, &cwd, args, path.as_deref(), &has) {
        Ok(l) => l,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::FAILURE);
        }
    };
    if let Some(w) = launch.choice.warning() {
        eprintln!("{w}");
    }
    winapi::leave_ctrl_c_to_child();
    let status = std::process::Command::new(&launch.node)
        .args(&launch.args)
        .envs(launch.env.iter().map(|(k, v)| (k, v)))
        .status()
        .map_err(|e| io_err(&launch.node, e))?;
    // The exact code (an exit code of Windows does not fit in a u8).
    std::process::exit(status.code().unwrap_or(1));
}

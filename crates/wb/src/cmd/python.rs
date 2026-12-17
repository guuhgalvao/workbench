//! `wb python which|venv fix` (phase 14) and the dispatch of the other
//! `wb python` commands.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::php::catalog::Refresh;
use workbench_core::projects::python_project;
use workbench_core::projects::python_project::Home;
use workbench_core::tools::Tool;
use workbench_core::{Error, Layout, tools};

use super::tools::{ToolCommand, tool_command};
use crate::ctx::{Ctx, VersionCtx, print_json, simulation};

#[derive(Subcommand)]
pub enum PythonCommand {
    #[command(flatten)]
    Common(ToolCommand),
    /// The Python version a project asks for (.python-version or
    /// requires-python of pyproject.toml), in the folder or its parents,
    /// and its venvs.
    Which {
        /// Project folder (default: the current folder).
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// The venvs of a project.
    #[command(subcommand)]
    Venv(VenvCommand),
}

#[derive(Subcommand)]
pub enum VenvCommand {
    /// Point the home of a venv (its pyvenv.cfg) at the junction of its
    /// line (bin\python\<x.y>), with a backup; survives patch updates.
    Fix {
        /// The venv folder (the one with pyvenv.cfg), or a project with .venv or venv.
        dir: PathBuf,
        #[arg(long)]
        apply: bool,
    },
}

// ------------------------------------------------------------- python which, venv fix

fn venv_line(venv: &python_project::Venv) -> String {
    let state = match &venv.state {
        Home::Line { line } => format!("ok, on the line junction {line}"),
        Home::Current => {
            "on bin\\python\\current: breaks when the active line changes (wb python venv fix)"
                .into()
        }
        Home::Patch { name } => {
            format!("on the version folder {name}: breaks when it is updated (wb python venv fix)")
        }
        Home::Other => "outside Workbench".into(),
        Home::Broken => {
            "broken: its home does not exist (wb python venv fix, or recreate it)".into()
        }
    };
    format!(
        "venv {} (Python {}): {state}",
        venv.dir.display(),
        venv.version.as_deref().unwrap_or("?")
    )
}

pub fn python_which(v: &VersionCtx<'_>, dir: Option<&Path>, json: bool) -> Result<ExitCode, Error> {
    let dir: PathBuf = match dir {
        Some(d) => d.to_path_buf(),
        None => std::env::current_dir().map_err(|e| Error::Io {
            path: PathBuf::from("."),
            source: e,
        })?,
    };
    let venvs = python_project::venvs(v.layout, &dir);
    let Some(spec) = python_project::detect(&dir) else {
        if json {
            print_json(&serde_json::json!({ "resolution": null, "venvs": venvs }));
        } else {
            println!(
                "No .python-version or requires-python in {} or its parents: the active version is used.",
                dir.display()
            );
            for venv in &venvs {
                println!("  {}", venv_line(venv));
            }
        }
        return Ok(ExitCode::SUCCESS);
    };
    let found = tools::discover(v.layout, Tool::Python)?;
    let cat = tools::load_catalog(v.layout, Tool::Python, v.fetcher.as_ref(), Refresh::Never).ok();
    let r = python_project::resolve(spec, &found, cat.as_ref());
    if json {
        print_json(&serde_json::json!({ "resolution": r, "venvs": venvs }));
        return Ok(ExitCode::SUCCESS);
    }
    let from = match r.spec.source {
        python_project::Source::Workbench => ".workbench.json",
        python_project::Source::PythonVersion => ".python-version",
        python_project::Source::RequiresPython => "pyproject.toml requires-python",
    };
    println!("{}: {} ({from})", r.spec.file.display(), r.spec.raw);
    for venv in &venvs {
        println!("  {}", venv_line(venv));
    }
    if !r.understood {
        println!("  ! not understood; the active version is used");
        return Ok(ExitCode::FAILURE);
    }
    match (&r.installed, &r.suggestion) {
        (Some(i), _) => {
            println!("  uses Python {} ({})", i.version, i.dir.display());
            Ok(ExitCode::SUCCESS)
        }
        (None, Some(s)) => {
            println!(
                "  no installed version fits; install it with: wb python install {}",
                s.version
            );
            Ok(ExitCode::FAILURE)
        }
        (None, None) => {
            println!("  no installed version fits (and none in the cached list)");
            Ok(ExitCode::FAILURE)
        }
    }
}

pub fn venv_fix(layout: &Layout, dir: &Path, apply: bool) -> Result<ExitCode, Error> {
    let plan = python_project::plan_fix(layout, dir)?;
    println!("{}", venv_line(&plan.venv));
    println!("  pyvenv.cfg: home -> {}", plan.new_home.display());
    for (a, b) in plan.before.lines().zip(plan.after.lines()) {
        if a != b {
            println!("  - {a}");
            println!("  + {b}");
        }
    }
    if !apply {
        simulation("rewrite it (the old pyvenv.cfg is backed up)");
        return Ok(ExitCode::SUCCESS);
    }
    let backup = python_project::apply_fix(layout, &plan)?;
    println!("Done. The previous pyvenv.cfg was saved to:");
    println!("  {}", backup.display());
    Ok(ExitCode::SUCCESS)
}

pub fn python_command(ctx: &Ctx, cmd: &PythonCommand) -> Result<ExitCode, Error> {
    match cmd {
        PythonCommand::Which { dir, json } => {
            let v = VersionCtx::new(
                &ctx.layout,
                ctx.catalog_dir.as_deref(),
                ctx.trash_dir.as_deref(),
            )?;
            python_which(&v, dir.as_deref(), *json)
        }
        PythonCommand::Venv(VenvCommand::Fix { dir, apply }) => venv_fix(&ctx.layout, dir, *apply),
        PythonCommand::Common(c) => tool_command(ctx, Tool::Python, c),
    }
}

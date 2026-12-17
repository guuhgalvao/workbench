//! `wb root`: where this root is, and repairing a moved or copied one
//! (phase 23).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::Error;
use workbench_core::integration::root_repair::{
    self, Followup, Identity, Keys, RepairPlan, Status,
};
use workbench_core::platform::exec::RealRunner;
use workbench_core::shell::ShellEnv;
use workbench_core::util::textdiff;

use super::system;
use crate::ctx::{Ctx, print_json, simulation};

#[derive(Subcommand)]
pub enum RootCommand {
    /// The root, the integrated one and whether it was moved or copied
    /// (read-only).
    Status {
        /// Print it as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Point a moved or copied root at where it is now: the junctions, the
    /// files that name the old folder, the pip launchers and, for a moved
    /// root, the user PATH, the variables, the Run value, the PEP 514 keys and
    /// the PowerShell profile. A backup goes to data\backup\<ts>-root first;
    /// no file is removed. Simulated unless --apply is given.
    Repair {
        /// The folder the root was in, when data\root.json does not say.
        #[arg(long, value_name = "FOLDER")]
        from: Option<PathBuf>,
        /// Do it.
        #[arg(long)]
        apply: bool,
        /// Undo the repair saved in this folder (data\backup\<ts>-root).
        #[arg(long, value_name = "FOLDER", conflicts_with = "from")]
        undo: Option<PathBuf>,
    },
    /// Make this root the integrated one of this user, in place of the one
    /// that is. Simulated unless --apply is given.
    IntegrateHere {
        /// Do it.
        #[arg(long)]
        apply: bool,
    },
}

fn followup(f: &Followup) -> String {
    let s = &f.subject;
    match f.code {
        "junction-folder" => format!(
            "{s} is a folder, not a junction (a copy followed it): rename it aside, then `wb <tool> use <version>`"
        ),
        "node-modules" => format!("{s}: node_modules links into the old folder, run the install again"),
        "junction-target" => format!("{s} points at a folder that is not in this root"),
        "uv-tool" => format!("uv tool '{s}': uv tool install --reinstall {s}"),
        "pnpm-globals" => "pnpm global packages: install them again (pnpm add -g ...)".into(),
        "python-script" => format!("{s} names the old folder: install its package again"),
        "venvs" => "virtual environments: see `wb doctor` (wb python venv fix)".into(),
        "other-pc" => {
            "another PC or user: run `wb ssl init --replace`, type the database passwords again and ask for the DNS and VC++ (`wb admin list`)".into()
        }
        other => format!("{other}: {s}"),
    }
}

fn print_plan(plan: &RepairPlan) {
    if plan.from != plan.to {
        println!("{} -> {}", plan.from.display(), plan.to.display());
    }
    if !plan.links.is_empty() {
        println!("Junctions:");
        for l in &plan.links {
            println!("  {} -> {}", l.link.display(), l.to.display());
        }
    }
    for f in &plan.files {
        println!("{}", f.path.display());
        print!("{}", textdiff::to_text(&f.hunks));
    }
    if !plan.pips.is_empty() {
        println!("pip launchers written again:");
        for p in &plan.pips {
            println!("  {}", p.display());
        }
    }
    if !plan.vars.is_empty() {
        println!("User variables:");
        for v in &plan.vars {
            println!("  {}: {} -> {}", v.name, v.before.raw, v.after.raw);
        }
    }
    if let Some(run) = &plan.run {
        println!("Start with Windows: {run} -> this root");
    }
    if !plan.pep514_tags.is_empty() {
        println!("Python in the registry: {}", plan.pep514_tags.join(", "));
    }
    if let Some(h) = &plan.profile {
        for p in &h.profiles {
            println!("PowerShell profile: {}", p.path.display());
            print!("{}", textdiff::to_text(&p.hunks));
        }
    }
    if plan.record {
        println!("data\\root.json is written.");
    }
    if !plan.followups.is_empty() {
        println!("Left for you:");
        for f in &plan.followups {
            println!("  {}", followup(f));
        }
    }
    if !plan.running.is_empty() {
        println!("  ! stop the services first: {}", plan.running.join(", "));
    }
}

pub fn root_command(ctx: &Ctx, c: &RootCommand) -> Result<ExitCode, Error> {
    let layout = &ctx.layout;
    let id = Identity::current();
    let env = ShellEnv::for_layout(layout, ctx.home.as_deref()).ok();
    let keys = Keys {
        user: &ctx.user,
        run: &ctx.run,
        shell: env.as_ref(),
    };
    let (plan, apply) = match c {
        RootCommand::Status { json } => {
            let status = root_repair::status(layout, &id);
            let integrated = root_repair::integrated_root(&ctx.user);
            if *json {
                print_json(&serde_json::json!({
                    "root": layout.root,
                    "test": !layout.is_real(),
                    "integrated": integrated,
                    "status": status,
                }));
                return Ok(ExitCode::SUCCESS);
            }
            println!(
                "Root:       {}{}",
                layout.root.display(),
                if layout.is_real() { "" } else { " (test)" }
            );
            println!(
                "Integrated: {}",
                integrated.map_or_else(|| "(none)".into(), |r| r.display().to_string())
            );
            println!(
                "State:      {}",
                match &status {
                    Status::Unknown => "no record yet".into(),
                    Status::Same => "in place".into(),
                    Status::Moved { from } => format!("moved from {}", from.display()),
                    Status::Copied { from } => format!("a copy of {}", from.display()),
                    Status::OtherPc { .. } => "from another PC or user".into(),
                }
            );
            return Ok(ExitCode::SUCCESS);
        }
        RootCommand::Repair {
            undo: Some(dir),
            apply,
            ..
        } => {
            let plan = root_repair::plan_undo(layout, dir)?;
            println!("Put back:");
            for f in &plan.files {
                println!("  {}", f.display());
            }
            for v in &plan.vars {
                println!("  variable {v}");
            }
            for l in &plan.links {
                println!("  {} -> {}", l.link.display(), l.from.display());
            }
            for l in &plan.links_kept {
                println!("  ! {} stays: the folder of before is gone", l.display());
            }
            if !apply {
                simulation("undo it");
                return Ok(ExitCode::SUCCESS);
            }
            root_repair::apply_undo(layout, &plan, &keys)?;
            if !plan.vars.is_empty() {
                system::broadcast(&ctx.user)?;
            }
            println!("Undone.");
            return Ok(ExitCode::SUCCESS);
        }
        RootCommand::Repair { from, apply, .. } => (
            root_repair::plan_repair(layout, &id, from.as_deref(), &keys)?,
            *apply,
        ),
        RootCommand::IntegrateHere { apply } => {
            (root_repair::plan_integrate_here(layout, &keys)?, *apply)
        }
    };
    print_plan(&plan);
    if plan.is_noop() {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("apply it (with a backup in data\\backup\\<ts>-root)");
        return Ok(ExitCode::SUCCESS);
    }
    let out = root_repair::apply(layout, &plan, &keys, &RealRunner, &id)?;
    if out.changed_environment {
        system::broadcast(&ctx.user)?;
    }
    if let Some(dir) = out.backup {
        println!(
            "To undo: wb root repair --undo \"{}\" --apply",
            dir.display()
        );
    }
    Ok(ExitCode::SUCCESS)
}

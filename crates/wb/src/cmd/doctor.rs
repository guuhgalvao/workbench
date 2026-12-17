//! `wb doctor` and `wb conflicts`.

use std::process::ExitCode;

use workbench_core::doctor::{DoctorEnv, Finding, Severity};
use workbench_core::php::profile::PhpModuleProbe;
use workbench_core::platform::vcredist;
use workbench_core::{Error, doctor};

use crate::ctx::{Ctx, print_json};

pub fn doctor(ctx: &Ctx, json: bool) -> Result<ExitCode, Error> {
    let vc = vcredist::installed_x64()?;
    let git_global = ctx.git_env().ok().map(|e| e.global);
    let host = doctor::host_for(&ctx.layout, ctx.run.clone());
    let findings = doctor::run_with(
        &DoctorEnv {
            layout: &ctx.layout,
            user: ctx.user.clone(),
            system: ctx.system.clone(),
            vc,
            probe: &PhpModuleProbe,
            git_global: git_global.as_deref(),
        },
        host.as_ref(),
    );
    if json {
        print_json(&findings);
    } else {
        print_findings(&findings);
        if !findings.is_empty() {
            println!();
        }
        match vc {
            Some(v) => println!("VC++ runtime x64: {v}"),
            None => println!("VC++ runtime x64: not installed"),
        }
        print_count(&findings);
    }
    Ok(exit_code(&findings))
}

/// Only what is in front of the Workbench or holds its ports (read-only and
/// quick: no PHP, no Nginx, no network).
pub fn conflicts(ctx: &Ctx, json: bool) -> Result<ExitCode, Error> {
    let host = doctor::host_for(&ctx.layout, ctx.run.clone());
    let findings = doctor::scan(
        &DoctorEnv {
            layout: &ctx.layout,
            user: ctx.user.clone(),
            system: ctx.system.clone(),
            vc: None,
            probe: &PhpModuleProbe,
            git_global: None,
        },
        host.as_ref(),
    );
    if json {
        print_json(&findings);
    } else if findings.is_empty() {
        println!("No conflicts found.");
    } else {
        print_findings(&findings);
        println!();
        print_count(&findings);
    }
    Ok(exit_code(&findings))
}

fn print_findings(findings: &[Finding]) {
    for f in findings {
        let mark = match f.severity {
            Severity::Error => "x",
            Severity::Warning => "!",
            Severity::Info => "i",
        };
        println!(
            "{mark} {:<7} {}: {}",
            f.severity.to_string(),
            f.code,
            f.message
        );
        if let Some(h) = &f.hint {
            println!("          {h}");
        }
    }
}

fn print_count(findings: &[Finding]) {
    let count = |s| findings.iter().filter(|f| f.severity == s).count();
    let (e, w, i) = (
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info),
    );
    println!("{e} error(s), {w} warning(s), {i} note(s).");
}

fn exit_code(findings: &[Finding]) -> ExitCode {
    if doctor::has_errors(findings) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

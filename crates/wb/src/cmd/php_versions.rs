//! `wb php available|install|update|remove|apply-profile|ext`.

use std::process::ExitCode;
use std::time::Duration;

use workbench_core::install::download::Tools;
use workbench_core::php::catalog::{Checksum, EntryState, Refresh};
use workbench_core::php::discovery::PhpInstall;
use workbench_core::php::extensions::{EditOutcome, IniEdit};
use workbench_core::php::inigen::{NotApplied, Reason};
use workbench_core::php::install::{
    InstallOutcome, InstallPlan, Installer, RealPhp, RunnerProbe, UpdateOptions, UpdatePlan,
};
use workbench_core::php::profile::ModuleProbe;
use workbench_core::php::remove::RemovePlan;
use workbench_core::php::{Active, catalog, discovery, extensions, install, profile, remove};
use workbench_core::tools::packages;
use workbench_core::util::textdiff;
use workbench_core::{Error, Layout, php};

use super::php_profile;
use super::tools::print_package;
use crate::ctx::{CliProgress, VersionCtx, mb, print_json, simulation};

/// The cached catalog is used for 12 hours.
const CATALOG_MAX_AGE: Duration = Duration::from_secs(12 * 3600);

fn exit_for(e: Error) -> Result<ExitCode, Error> {
    match e {
        Error::Cancelled => {
            eprintln!();
            eprintln!(
                "Cancelled. bin\\php was not changed; a partial download is kept and resumed next time."
            );
            Ok(ExitCode::from(130))
        }
        other => Err(other),
    }
}

fn active_name(layout: &Layout) -> Result<Option<String>, Error> {
    let found = discovery::discover(layout)?;
    Ok(match php::active(layout, &found)? {
        Active::Build { install } => Some(install.name),
        Active::Unknown { .. } => None,
    })
}

// ------------------------------------------------------------- available

pub fn available(
    v: &VersionCtx<'_>,
    refresh: bool,
    all: bool,
    json: bool,
) -> Result<ExitCode, Error> {
    let c = v.catalog(if refresh {
        Refresh::Always
    } else {
        Refresh::IfOlder(CATALOG_MAX_AGE)
    })?;
    let found = discovery::discover(v.layout)?;
    let active = active_name(v.layout)?;
    let entries = catalog::entries(&c, v.layout, &found, active.as_deref())?;
    if json {
        print_json(&serde_json::json!({
            "fetchedAt": c.fetched_at,
            "refreshError": c.refresh_error,
            "builds": entries,
        }));
        return Ok(ExitCode::SUCCESS);
    }
    let mut minor = String::new();
    let mut shown_in_minor = false;
    let mut hidden = 0;
    for e in &entries {
        let r = &e.release;
        let m = r.version.minor_str();
        if m != minor {
            minor = m;
            shown_in_minor = false;
            println!();
            println!("PHP {minor}");
        }
        let notable = !matches!(e.state, EntryState::Available);
        let first_installable = !shown_in_minor && r.installable();
        if !(all || notable || first_installable) {
            hidden += 1;
            continue;
        }
        if r.installable() {
            shown_in_minor = true;
        }
        let state = match &e.state {
            EntryState::Installed { active: true } => "installed, active".to_string(),
            EntryState::Installed { active: false } => "installed".into(),
            EntryState::Downloaded => "downloaded (install: no network needed)".into(),
            EntryState::Available => match r.size {
                Some(s) => format!("available, ~{}", mb(s)),
                None => "available".into(),
            },
        };
        let mark = match e.state {
            EntryState::Installed { active: true } => '*',
            EntryState::Installed { .. } => '=',
            EntryState::Downloaded => 'v',
            EntryState::Available => '+',
        };
        let latest = if r.latest { "  latest" } else { "" };
        println!(
            "  {mark} {:<10} {}  {state}{latest}",
            r.version.to_string(),
            r.compiler
        );
    }
    println!();
    if hidden > 0 {
        println!("{hidden} older patch(es) not shown (--all shows them).");
    }
    match &c.fetched_at {
        Some(t) => println!(
            "List from {t} (releases.json + archives; builds without a published SHA-256 are not listed)."
        ),
        None => println!("No list yet."),
    }
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------- install

fn checksum_text(c: &Checksum) -> &'static str {
    match c {
        Checksum::Published { .. } => "SHA-256 from releases.json",
        Checksum::Spdx { .. } => "SHA-256 from the SPDX file",
        Checksum::None => "no published SHA-256",
    }
}

fn print_install_plan(p: &InstallPlan) {
    let r = &p.release;
    println!(
        "Install PHP {} ({}) -> {}",
        r.version,
        r.compiler,
        p.dest.display()
    );
    let size = r.size.map(|s| format!(", ~{}", mb(s))).unwrap_or_default();
    let state = if p.zip_ready {
        "already downloaded"
    } else {
        "to download"
    };
    println!(
        "  zip:     {}{size}  [{state}; {}]",
        r.url,
        checksum_text(&r.checksum)
    );
    for x in &p.pecl {
        let state = if x.ready {
            "already downloaded"
        } else {
            "to download"
        };
        println!(
            "  PECL:    {} {}  [{state}] {}",
            x.name,
            x.version,
            x.url.as_deref().unwrap_or("(no urlTemplate)")
        );
    }
    println!("  php.ini: generated from php.ini-development and etc\\php\\profile.json");
    println!("  bin\\php changes only at the end (a rename from tmp\\staging).");
}

pub fn print_not_applied(list: &[NotApplied]) {
    for n in list {
        let why = match &n.reason {
            Reason::DllMissing { dll } => format!("{dll} is not in ext\\"),
            Reason::PeclUnavailable { url } => format!("no PECL build for this version ({url})"),
            Reason::PeclFailed { message } => format!("PECL download failed: {message}"),
            Reason::TemplateMissing { path } => format!("{path} not found"),
            Reason::CacertMissing { path } => format!("{path} does not exist"),
        };
        println!("  ! not applied: {}: {why}", n.item);
    }
}

fn print_install_outcome(o: &InstallOutcome) {
    let how = if o.downloaded {
        "downloaded"
    } else {
        "already downloaded"
    };
    println!("Installed {} ({how}).", o.dir.display());
    println!("  sha256 {} ({})", o.sha256, o.checksum_source);
    print_not_applied(&o.not_applied);
    match &o.final_problem {
        None => println!(
            "  php -m: {} modules, the profile ones included",
            o.modules.len()
        ),
        Some(p) => println!("  ! php -m in bin\\php: {p}"),
    }
}

fn installer<'a>(v: &'a VersionCtx<'a>, progress: &'a CliProgress) -> Installer<'a> {
    Installer {
        layout: v.layout,
        tools: Tools {
            fetcher: v.fetcher.as_ref(),
            trash: v.trash.as_ref(),
            progress,
        },
        php: &RealPhp,
    }
}

pub fn install_cmd(v: &VersionCtx<'_>, query: &str, apply: bool) -> Result<ExitCode, Error> {
    let c = v.catalog(Refresh::IfOlder(CATALOG_MAX_AGE))?;
    let plan = install::plan_install(v.layout, &c, query)?;
    print_install_plan(&plan);
    if !apply {
        simulation("install it");
        return Ok(ExitCode::SUCCESS);
    }
    println!();
    let progress = CliProgress::new();
    let out = install::install(&installer(v, &progress), &plan);
    progress.finish();
    match out {
        Ok(o) => {
            print_install_outcome(&o);
            println!("Use it with: wb php use {}", plan.release.version);
            Ok(if o.final_problem.is_some() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Err(e) => exit_for(e),
    }
}

// ------------------------------------------------------------- update

/// What `wb php update` does with the junction and the old build.
fn update_options(p: &UpdatePlan, no_use: bool, keep_old: bool) -> UpdateOptions {
    let use_new = p.active && !no_use;
    UpdateOptions {
        use_new,
        // The old build cannot go while it stays the active one.
        remove_old: !keep_old && !(p.active && !use_new),
    }
}

fn print_update_plan(p: &UpdatePlan, opts: UpdateOptions) {
    println!(
        "Update PHP {} -> {}",
        p.from_version, p.install.release.version
    );
    if opts.remove_old {
        println!(
            "  old build: {} goes to the Recycle Bin after the update (--keep-old keeps it)",
            p.from
        );
    } else {
        println!("  old build: {} stays in bin\\php", p.from);
    }
    print_install_plan(&p.install);
    if p.active {
        if opts.use_new {
            println!(
                "  junction: bin\\php\\current will point to {}",
                p.install.release.name
            );
        } else {
            println!("  junction: stays on {} (--no-use)", p.from);
        }
    }
    if let Some(e) = &p.report_error {
        println!("  ! could not compare the old php.ini with the profile: {e}");
    }
    for d in &p.not_carried {
        println!("  ! not carried to the new php.ini: {d}");
    }
    for x in &p.extra_extensions {
        println!("  ! not carried to the new php.ini: extension={x} (not in the profile)");
    }
}

pub fn update_cmd(
    v: &VersionCtx<'_>,
    query: Option<&str>,
    all: bool,
    no_use: bool,
    keep_old: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let found = discovery::discover(v.layout)?;
    let targets: Vec<PhpInstall> = match (query, all) {
        (Some(q), false) => vec![remove::resolve_one(&found, q)?.clone()],
        (None, true) => found.installs.clone(),
        _ => {
            eprintln!("error: give a version (wb php update 8.3) or --all");
            return Ok(ExitCode::from(2));
        }
    };
    let c = v.catalog(Refresh::IfOlder(CATALOG_MAX_AGE))?;
    let probe = RunnerProbe(&RealPhp);
    let mut plans = Vec::new();
    for t in &targets {
        match install::plan_update(v.layout, &c, t, &probe)? {
            None => println!("PHP {} is up to date ({}).", t.build.version, t.name),
            Some(p) => plans.push(p),
        }
    }
    for p in &plans {
        println!();
        print_update_plan(p, update_options(p, no_use, keep_old));
    }
    if plans.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("update");
        return Ok(ExitCode::SUCCESS);
    }
    let progress = CliProgress::new();
    let mut code = ExitCode::SUCCESS;
    for p in &plans {
        println!();
        println!("PHP {} -> {}", p.from_version, p.install.release.version);
        let out = install::apply_update(
            &installer(v, &progress),
            p,
            update_options(p, no_use, keep_old),
        );
        progress.finish();
        match out {
            Ok(o) => {
                print_install_outcome(&o.install);
                for d in &o.missing_dlls {
                    println!("  ! {d} was in the old ext\\ and is not in the new one");
                }
                if o.switched {
                    println!("  PHP {} is now active.", p.install.release.version);
                }
                if o.old_removed {
                    println!("  Moved to the Recycle Bin: {}", p.from);
                }
                if let Some(e) = &o.remove_problem {
                    println!("  ! the old build stays in bin\\php: {e}");
                }
                if o.install.final_problem.is_some() {
                    code = ExitCode::FAILURE;
                }
            }
            Err(e) => return exit_for(e),
        }
    }
    Ok(code)
}

// ------------------------------------------------------------- remove

fn print_remove_plan(p: &RemovePlan) {
    println!(
        "Move PHP {} to the Recycle Bin: {} ({}, {} files)",
        p.version,
        p.dir.display(),
        mb(p.bytes),
        p.files
    );
    if p.only_build {
        println!("  ! it is the only build: bin\\php\\current is removed with it");
    }
    if p.needed_by_composer {
        println!("  ! Composer runs on PHP: it stops working until a PHP is installed");
    }
}

pub fn remove_cmd(
    v: &VersionCtx<'_>,
    query: &str,
    apply: bool,
    keep_package: bool,
) -> Result<ExitCode, Error> {
    let plan = remove::plan_remove(v.layout, query)?;
    print_remove_plan(&plan);
    print_package(plan.package_bytes, keep_package);
    if !apply {
        simulation("move it to the Recycle Bin");
        return Ok(ExitCode::SUCCESS);
    }
    remove::apply_remove(v.layout, &plan, v.trash.as_ref())?;
    println!("Moved to the Recycle Bin: {}", plan.dir.display());
    if !keep_package {
        for p in packages::delete(v.layout, "php", &plan.name) {
            println!("Package deleted: {}", p.path.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------- php.ini edits

pub fn print_edit(e: &IniEdit) {
    println!("php.ini: {}", e.ini.display());
    print_not_applied(&e.not_applied);
    for d in &e.dropped {
        println!("  - goes away (outside the profile): {d}");
    }
    for x in &e.dropped_extensions {
        println!("  - goes away (outside the profile): extension={x}");
    }
    for x in &e.pecl {
        let how = if x.ready { "" } else { " (downloaded first)" };
        println!(
            "  + ext\\php_{}.dll from PECL {} {}{how}",
            x.name, x.name, x.version
        );
    }
    if e.hunks.is_empty() {
        println!("  (php.ini does not change)");
    } else {
        print!("{}", textdiff::to_text(&e.hunks));
    }
    if let Some(c) = &e.override_change {
        php_profile::print_override_change(c);
    }
}

pub fn print_edit_outcome(o: &EditOutcome) {
    if let Some(b) = &o.bak_file {
        println!("  backup: {}", b.display());
    }
    if let Some(d) = &o.backup_dir {
        println!("  backup: {}", d.display());
    }
    if o.warnings.is_empty() {
        println!("  php -m: no startup warnings");
    }
    for w in &o.warnings {
        println!("  ! php -m: {w}");
    }
}

pub(crate) fn apply_edit(
    v: &VersionCtx<'_>,
    i: &PhpInstall,
    edit: &IniEdit,
) -> Result<ExitCode, Error> {
    let progress = CliProgress::new();
    let tools = Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress: &progress,
    };
    let out = extensions::apply_edit(v.layout, &tools, &RealPhp, i, edit);
    progress.finish();
    let out = out?;
    println!("Written.");
    print_edit_outcome(&out);
    Ok(if out.warnings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub fn apply_profile_cmd(v: &VersionCtx<'_>, query: &str, apply: bool) -> Result<ExitCode, Error> {
    let found = discovery::discover(v.layout)?;
    let i = remove::resolve_one(&found, query)?.clone();
    let progress = CliProgress::new();
    let tools = Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress: &progress,
    };
    let edit = extensions::plan_apply_profile(v.layout, &tools, &RealPhp, &i, apply)?;
    progress.finish();
    println!("Apply the profile to PHP {} ({})", i.build.version, i.name);
    print_edit(&edit);
    if edit.is_noop() {
        println!("Nothing to do: the php.ini already follows the profile.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("write it (with a dated backup)");
        return Ok(ExitCode::SUCCESS);
    }
    apply_edit(v, &i, &edit)
}

pub fn ext_cmd(
    v: &VersionCtx<'_>,
    query: &str,
    on: bool,
    name: &str,
    apply: bool,
) -> Result<ExitCode, Error> {
    let found = discovery::discover(v.layout)?;
    let i = remove::resolve_one(&found, query)?.clone();
    let p = profile::load(&v.layout.profile_path()).ok();
    let builtins = RunnerProbe(&RealPhp).builtins(&i)?;
    let edit = extensions::plan_toggle(v.layout, p.as_ref(), &i, &builtins, name, on)?;
    let verb = if on { "Enable" } else { "Disable" };
    println!("{verb} {name} in PHP {} ({})", i.build.version, i.name);
    print_edit(&edit);
    if !apply {
        simulation("write it (with a dated backup)");
        return Ok(ExitCode::SUCCESS);
    }
    apply_edit(v, &i, &edit)
}

//! `wb php profile …` and `wb php override …`: the editable profile and the
//! per-build overrides. Everything is a simulation without `--apply`.

use std::process::ExitCode;

use clap::{Args, Subcommand, ValueEnum};
use workbench_core::Error;
use workbench_core::install::download::Tools;
use workbench_core::php::discovery::PhpInstall;
use workbench_core::php::extensions::IniEdit;
use workbench_core::php::install::{RealPhp, RunnerProbe};
use workbench_core::php::overrides::{Item, OverrideChange};
use workbench_core::php::profile::Profile;
use workbench_core::php::profile_edit::{ApplyAllOutcome, ApplyAllPlan, Level, ProfileSave};
use workbench_core::php::{discovery, extensions, overrides, profile, profile_edit, remove};
use workbench_core::util::textdiff;

use super::{OnOff, php_versions};
use crate::ctx::{CliProgress, VersionCtx, print_json, simulation};

/// Flags of the commands that change the profile.
#[derive(Args, Clone, Copy)]
pub struct SaveFlags {
    /// Also write the php.ini of every build (one confirmation, backups).
    #[arg(long)]
    all: bool,
    #[arg(long)]
    apply: bool,
}

#[derive(Subcommand)]
pub enum ProfileCommand {
    /// Show the profile and the overrides of the builds.
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Set a setting of the profile. It replaces the overrides of that key.
    Set {
        key: String,
        value: String,
        #[command(flatten)]
        flags: SaveFlags,
    },
    /// Remove a setting from the profile (PHP's default then applies).
    Unset {
        key: String,
        #[command(flatten)]
        flags: SaveFlags,
    },
    /// Add or remove an extension of the profile, or list the available ones.
    #[command(subcommand)]
    Ext(ProfileExtCommand),
    /// Add or remove a line kept commented (commentOut).
    Comment {
        #[arg(value_enum)]
        action: AddRemove,
        key: String,
        #[command(flatten)]
        flags: SaveFlags,
    },
    /// curl.cainfo and openssl.cafile: the bundle with the local CA
    /// (etc\ssl\cacert-workbench.pem, on) or only cacert.pem (off).
    CaBundle {
        #[arg(value_enum)]
        state: OnOff,
        #[command(flatten)]
        flags: SaveFlags,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AddRemove {
    Add,
    Remove,
}

#[derive(Subcommand)]
pub enum ProfileExtCommand {
    /// Add an extension (a DLL of the installed builds) to the profile.
    Add {
        name: String,
        #[command(flatten)]
        flags: SaveFlags,
    },
    /// Remove an extension from the profile.
    Remove {
        name: String,
        #[command(flatten)]
        flags: SaveFlags,
    },
    /// The extensions the installed builds have (DLLs in ext\).
    Available {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OnOffReset {
    On,
    Off,
    Reset,
}

#[derive(Subcommand)]
pub enum OverrideCommand {
    /// Show the override of a build.
    Show {
        version: String,
        #[arg(long)]
        json: bool,
    },
    /// Set a setting for one build (php.ini written again with it).
    Set {
        version: String,
        key: String,
        value: String,
        #[arg(long)]
        apply: bool,
    },
    /// Back to the profile for one setting of a build.
    Unset {
        version: String,
        key: String,
        #[arg(long)]
        apply: bool,
    },
    /// Turn an extension on or off for one build; reset = back to the profile.
    Ext {
        version: String,
        #[arg(value_enum)]
        action: OnOffReset,
        name: String,
        #[arg(long)]
        apply: bool,
    },
    /// "Use in all": the override's value goes to the profile, applied to
    /// every build.
    Promote {
        version: String,
        /// The setting to take to the profile.
        key: Option<String>,
        /// The extension to take to the profile.
        #[arg(long, conflicts_with = "key")]
        ext: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Turn the differences of each php.ini from the profile into overrides,
    /// so "Apply profile" keeps them (php.ini files are not changed).
    Migrate {
        #[arg(long)]
        apply: bool,
    },
}

/// What a `wb php profile` command changes.
pub enum ProfileChange {
    Set { key: String, value: String },
    Unset { key: String },
    ExtAdd { name: String },
    ExtRemove { name: String },
    CommentAdd { key: String },
    CommentRemove { key: String },
}

pub fn print_override_change(c: &OverrideChange) {
    let what = if c.trashed {
        " (nothing is left: the file goes to the Recycle Bin)"
    } else {
        ""
    };
    println!("override: {}{what}", c.path.display());
    print!("{}", textdiff::to_text(&c.hunks));
}

fn item_text(i: &Item) -> String {
    match i {
        Item::Setting(k) => k.clone(),
        Item::Extension(n) => format!("extension {n}"),
    }
}

fn print_save(s: &ProfileSave) {
    println!("profile: {}", s.path.display());
    for i in &s.issues {
        let l = match i.level {
            Level::Error => "error",
            Level::Warning => "warning",
        };
        println!("  ! {l}: {}", i.message);
    }
    if s.hunks.is_empty() {
        println!("  (profile.json does not change)");
    } else {
        print!("{}", textdiff::to_text(&s.hunks));
    }
    for r in &s.replaced {
        println!(
            "  - the profile replaces the override of {}: {} = {}",
            r.build,
            item_text(&r.item),
            r.value
        );
    }
    for c in &s.overrides {
        print_override_change(c);
    }
}

fn tools<'a>(v: &'a VersionCtx<'a>, progress: &'a CliProgress) -> Tools<'a> {
    Tools {
        fetcher: v.fetcher.as_ref(),
        trash: v.trash.as_ref(),
        progress,
    }
}

fn load(v: &VersionCtx<'_>) -> Result<Profile, Error> {
    profile::load(&v.layout.profile_path())
}

// ------------------------------------------------------------------ profile

pub fn show(v: &VersionCtx<'_>, json: bool) -> Result<ExitCode, Error> {
    let p = load(v)?;
    let found = discovery::discover(v.layout)?;
    let mut overs = Vec::new();
    for i in &found.installs {
        if let Some(o) = overrides::load(v.layout, &i.name)? {
            overs.push(o);
        }
    }
    if json {
        print_json(&serde_json::json!({
            "profile": p,
            "draft": profile_edit::draft_of(&p),
            "overrides": overs,
            "known": profile_edit::KNOWN_SETTINGS,
            "available": profile_edit::available_extensions(&p, &found),
            "issues": profile_edit::validate(&p, &profile_edit::template_keys(&p, &found)),
        }));
        return Ok(ExitCode::SUCCESS);
    }
    println!("Profile: {}", v.layout.profile_path().display());
    println!();
    println!("Settings:");
    for (k, val) in &p.settings {
        println!("  {k} = {val}");
    }
    println!();
    println!("Paths (managed by Workbench):");
    for (k, val) in &p.paths {
        println!("  {k} = {val}");
    }
    println!();
    println!("Extensions: {}", profile::extension_names(&p).join(", "));
    println!("Kept commented: {}", p.comment_out.join(", "));
    println!();
    if overs.is_empty() {
        println!("No build has an override.");
    }
    for o in &overs {
        println!("Override of {}:", o.build);
        for (k, val) in &o.settings {
            let pv = p.settings.get(k).unwrap_or("not set");
            println!("  {k} = {val}  (profile: {pv})");
        }
        for (n, on) in &o.extensions {
            println!("  extension {n} {}", if *on { "on" } else { "off" });
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn available(v: &VersionCtx<'_>, json: bool) -> Result<ExitCode, Error> {
    let p = load(v)?;
    let found = discovery::discover(v.layout)?;
    let list = profile_edit::available_extensions(&p, &found);
    if json {
        print_json(&list);
        return Ok(ExitCode::SUCCESS);
    }
    let total = found.installs.len();
    for a in &list {
        let mark = if a.in_profile { '*' } else { ' ' };
        let kind = if a.kind == "regular" {
            String::new()
        } else {
            format!(" ({})", a.kind)
        };
        println!(
            "{mark} {:<14}{kind}  DLL in {} of {total} build(s)",
            a.name,
            a.builds.len()
        );
    }
    println!();
    println!("* = in the profile");
    Ok(ExitCode::SUCCESS)
}

fn changed(mut p: Profile, change: &ProfileChange) -> Profile {
    let mut d = profile_edit::draft_of(&p);
    match change {
        ProfileChange::Set { key, value } => d.settings.insert(key.clone(), value.clone()),
        ProfileChange::Unset { key } => {
            d.settings.remove(key);
        }
        ProfileChange::ExtAdd { name } => {
            let n = name.trim().to_ascii_lowercase();
            if !d.extensions.contains(&n) {
                d.extensions.push(n);
            }
        }
        ProfileChange::ExtRemove { name } => {
            let n = name.trim().to_ascii_lowercase();
            d.extensions.retain(|x| *x != n);
        }
        ProfileChange::CommentAdd { key } => {
            if !d.comment_out.contains(key) {
                d.comment_out.push(key.clone());
            }
        }
        ProfileChange::CommentRemove { key } => d.comment_out.retain(|x| x != key),
    }
    p = profile_edit::apply_draft(&p, &d);
    p
}

pub(crate) fn print_apply_all(plan: &ApplyAllPlan) {
    print_save(&plan.save);
    for e in &plan.builds {
        println!();
        println!("== {}", e.build);
        php_versions::print_edit(e);
    }
}

/// Saves `new` (and, with `all`, applies it to every build).
pub fn save(v: &VersionCtx<'_>, new: Profile, all: bool, apply: bool) -> Result<ExitCode, Error> {
    let progress = CliProgress::new();
    let t = tools(v, &progress);
    if !all {
        let plan = profile_edit::plan_save(v.layout, new)?;
        print_save(&plan);
        if plan.is_noop() {
            println!("Nothing to do.");
            return Ok(ExitCode::SUCCESS);
        }
        if plan.has_errors() {
            return Ok(ExitCode::FAILURE);
        }
        if !plan.pending_builds.is_empty() {
            println!(
                "  {} build(s) differ from the new profile until it is applied (--all does it).",
                plan.pending_builds.len()
            );
        }
        if !apply {
            simulation("save it (with a dated backup)");
            return Ok(ExitCode::SUCCESS);
        }
        let out = profile_edit::apply_save(v.layout, v.trash.as_ref(), &plan)?;
        println!("Saved. backup: {}", out.backup_dir.display());
        return Ok(ExitCode::SUCCESS);
    }
    let plan = profile_edit::plan_apply_all(v.layout, &t, &RealPhp, new, apply)?;
    progress.finish();
    print_apply_all(&plan);
    if plan.save.is_noop() && plan.builds.iter().all(IniEdit::is_noop) {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if plan.save.has_errors() {
        return Ok(ExitCode::FAILURE);
    }
    if !apply {
        simulation("save it and write every php.ini (with dated backups)");
        return Ok(ExitCode::SUCCESS);
    }
    let out = profile_edit::apply_apply_all(v.layout, &t, &RealPhp, &plan)?;
    progress.finish();
    Ok(print_apply_all_outcome(&out))
}

/// The backup and the result of each build; FAILURE when one failed or
/// has startup warnings.
pub(crate) fn print_apply_all_outcome(out: &ApplyAllOutcome) -> ExitCode {
    println!();
    println!("Saved. backup: {}", out.backup_dir.display());
    let mut code = ExitCode::SUCCESS;
    for r in &out.builds {
        match (&r.error, &r.outcome) {
            (Some(e), _) => {
                println!("{}: ! {e}", r.build);
                code = ExitCode::FAILURE;
            }
            (None, Some(o)) => {
                println!(
                    "{}: {}",
                    r.build,
                    if r.unchanged { "unchanged" } else { "written" }
                );
                php_versions::print_edit_outcome(o);
                if !o.warnings.is_empty() {
                    code = ExitCode::FAILURE;
                }
            }
            (None, None) => {}
        }
    }
    code
}

/// `wb php profile ca-bundle on|off`: the two paths of the profile that
/// say where PHP finds the CAs (managed by Workbench, so not `set`).
pub fn ca_bundle(v: &VersionCtx<'_>, on: bool, all: bool, apply: bool) -> Result<ExitCode, Error> {
    let file = if on {
        "cacert-workbench.pem"
    } else {
        "cacert.pem"
    };
    if on
        && workbench_core::web::ssl::bundle_state(v.layout)
            != workbench_core::web::ssl::BundleState::Ok
    {
        println!(
            "The bundle {} is not up to date: write it first (wb ssl bundle --apply).",
            v.layout.ca_bundle_path().display()
        );
        return Ok(ExitCode::FAILURE);
    }
    let mut p = load(v)?;
    for key in ["curl.cainfo", "openssl.cafile"] {
        p.paths
            .insert(key.to_string(), format!("{{root}}/etc/ssl/{file}"));
    }
    save(v, p, all, apply)
}

pub fn profile_change(
    v: &VersionCtx<'_>,
    change: ProfileChange,
    all: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let new = changed(load(v)?, &change);
    save(v, new, all, apply)
}

// ------------------------------------------------------------------ override

/// What a `wb php override` command changes.
pub enum OverrideAction {
    Set { key: String, value: String },
    Unset { key: String },
    Ext { name: String, on: Option<bool> },
}

fn build(v: &VersionCtx<'_>, query: &str) -> Result<PhpInstall, Error> {
    let found = discovery::discover(v.layout)?;
    Ok(remove::resolve_one(&found, query)?.clone())
}

pub fn override_show(v: &VersionCtx<'_>, query: &str, json: bool) -> Result<ExitCode, Error> {
    let i = build(v, query)?;
    let o = overrides::load(v.layout, &i.name)?;
    if json {
        print_json(&o);
        return Ok(ExitCode::SUCCESS);
    }
    let p = load(v)?;
    match o {
        None => println!("{} has no override: it follows the profile.", i.name),
        Some(o) => {
            println!(
                "Override of {} ({})",
                i.name,
                overrides::path(v.layout, &i.name).display()
            );
            for (k, val) in &o.settings {
                let pv = p.settings.get(k).unwrap_or("not set");
                println!("  {k} = {val}  (profile: {pv})");
            }
            for (n, on) in &o.extensions {
                println!("  extension {n} {}", if *on { "on" } else { "off" });
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn override_change(
    v: &VersionCtx<'_>,
    query: &str,
    action: OverrideAction,
    apply: bool,
) -> Result<ExitCode, Error> {
    let i = build(v, query)?;
    let progress = CliProgress::new();
    let t = tools(v, &progress);
    let ii = i.clone();
    let edit = extensions::plan_override_edit(
        v.layout,
        &t,
        &RealPhp,
        &i,
        |o, base| match &action {
            OverrideAction::Set { key, value } => {
                extensions::set_override_setting(o, base, key, Some(value))
            }
            OverrideAction::Unset { key } => extensions::set_override_setting(o, base, key, None),
            OverrideAction::Ext { name, on } => {
                extensions::set_override_extension(o, base, &ii, name, *on)
            }
        },
        apply,
    )?;
    progress.finish();
    println!("Override of PHP {} ({})", i.build.version, i.name);
    php_versions::print_edit(&edit);
    if edit.is_noop() {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("write it (with a dated backup)");
        return Ok(ExitCode::SUCCESS);
    }
    php_versions::apply_edit(v, &i, &edit)
}

/// "Use in all": the override's value goes to the profile, which is saved
/// and applied to every build (so the item leaves every override).
pub fn promote(
    v: &VersionCtx<'_>,
    query: &str,
    key: Option<&str>,
    ext: Option<&str>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let i = build(v, query)?;
    let Some(o) = overrides::load(v.layout, &i.name)? else {
        eprintln!("error: {} has no override", i.name);
        return Ok(ExitCode::FAILURE);
    };
    let p = load(v)?;
    let item = match (key, ext) {
        (Some(k), None) => Item::Setting(k.to_string()),
        (None, Some(n)) => Item::Extension(n.trim().to_ascii_lowercase()),
        _ => {
            eprintln!(
                "error: give a setting (wb php override promote 8.3 memory_limit) or --ext <name>"
            );
            return Ok(ExitCode::from(2));
        }
    };
    let Some(new) = profile_edit::promoted(&p, &o, &i.build.version, &item) else {
        eprintln!(
            "error: the override of {} does not have {}",
            i.name,
            item_text(&item)
        );
        return Ok(ExitCode::FAILURE);
    };
    save(v, new, true, apply)
}

pub fn migrate(v: &VersionCtx<'_>, apply: bool) -> Result<ExitCode, Error> {
    let plan = overrides::plan_migration(v.layout, &RunnerProbe(&RealPhp))?;
    if plan.iter().all(|m| m.change.is_none()) {
        println!("Nothing to migrate: every php.ini follows its profile and override.");
    }
    for m in &plan {
        println!();
        println!("{} (PHP {})", m.build, m.version);
        for (k, val) in &m.settings {
            println!("  + {k} = {val}");
        }
        for (n, on) in &m.extensions {
            println!("  + extension {n} {}", if *on { "on" } else { "off" });
        }
        for d in &m.skipped {
            println!("  ! cannot be an override: {d}");
        }
        if let Some(c) = &m.change {
            print_override_change(c);
        }
    }
    if plan.iter().all(|m| m.change.is_none()) {
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("write the overrides (php.ini files do not change)");
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(d) = overrides::apply_migration(v.layout, v.trash.as_ref(), &plan)? {
        println!("Written. backup: {}", d.display());
    }
    Ok(ExitCode::SUCCESS)
}

pub fn profile_command(v: &VersionCtx<'_>, cmd: &ProfileCommand) -> Result<ExitCode, Error> {
    use ProfileChange as C;
    let (change, f) = match cmd {
        ProfileCommand::Show { json } => return show(v, *json),
        ProfileCommand::CaBundle { state, flags } => {
            return ca_bundle(v, *state == OnOff::On, flags.all, flags.apply);
        }
        ProfileCommand::Ext(ProfileExtCommand::Available { json }) => {
            return available(v, *json);
        }
        ProfileCommand::Set { key, value, flags } => (
            C::Set {
                key: key.clone(),
                value: value.clone(),
            },
            flags,
        ),
        ProfileCommand::Unset { key, flags } => (C::Unset { key: key.clone() }, flags),
        ProfileCommand::Ext(ProfileExtCommand::Add { name, flags }) => {
            (C::ExtAdd { name: name.clone() }, flags)
        }
        ProfileCommand::Ext(ProfileExtCommand::Remove { name, flags }) => {
            (C::ExtRemove { name: name.clone() }, flags)
        }
        ProfileCommand::Comment { action, key, flags } => (
            match action {
                AddRemove::Add => C::CommentAdd { key: key.clone() },
                AddRemove::Remove => C::CommentRemove { key: key.clone() },
            },
            flags,
        ),
    };
    profile_change(v, change, f.all, f.apply)
}

pub fn override_command(v: &VersionCtx<'_>, cmd: &OverrideCommand) -> Result<ExitCode, Error> {
    use OverrideAction as A;
    match cmd {
        OverrideCommand::Show { version, json } => override_show(v, version, *json),
        OverrideCommand::Set {
            version,
            key,
            value,
            apply,
        } => override_change(
            v,
            version,
            A::Set {
                key: key.clone(),
                value: value.clone(),
            },
            *apply,
        ),
        OverrideCommand::Unset {
            version,
            key,
            apply,
        } => override_change(v, version, A::Unset { key: key.clone() }, *apply),
        OverrideCommand::Ext {
            version,
            action,
            name,
            apply,
        } => override_change(
            v,
            version,
            A::Ext {
                name: name.clone(),
                on: match action {
                    OnOffReset::On => Some(true),
                    OnOffReset::Off => Some(false),
                    OnOffReset::Reset => None,
                },
            },
            *apply,
        ),
        OverrideCommand::Promote {
            version,
            key,
            ext,
            apply,
        } => promote(v, version, key.as_deref(), ext.as_deref(), *apply),
        OverrideCommand::Migrate { apply } => migrate(v, *apply),
    }
}

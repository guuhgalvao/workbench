//! The editable profile (the "PHP profile" screen and `wb php profile`).
//!
//! - [`Draft`]: what the screen edits (settings, the extensions of the
//!   profile, the lines kept commented); [`apply_draft`] makes the new
//!   profile out of it.
//! - [`KNOWN_SETTINGS`]: the common settings, with a type for validation.
//! - [`plan_save`]/[`apply_save`]: the diff of `profile.json`, the overrides
//!   the profile replaces (the profile wins over the items it changes), a
//!   dated backup in `data\backup\<ts>-profile\`.
//! - [`plan_apply_all`]/[`apply_apply_all`]: "Save and apply to all": the
//!   save plus one php.ini plan per build, one confirmation, one backup
//!   folder `data\backup\<ts>-apply-all\` (profile, overrides, every php.ini)
//!   and `php.ini.bak-<ts>` next to each php.ini, then `php -m` in each.

use std::fs;
use std::path::PathBuf;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download::{self, Tools, Trash};
use crate::layout::Layout;
use crate::php::discovery::{self, Discovery};
use crate::php::extensions::{self, EditOutcome, IniEdit};
use crate::php::ini;
use crate::php::install::{self, PhpRunner};
use crate::php::overrides::{self, Item, KNOWN_ZEND, OverrideChange, Replaced};
use crate::php::profile::{self, OrderedMap, Profile, ZendExtension};
use crate::platform::backup;
use crate::util::textdiff::{self, Hunk};

// ------------------------------------------------------------------ catalog

/// Type of a common setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// `128M`, `2G`, `-1`.
    Size,
    /// Whole seconds; `0` or `-1` mean no limit where PHP allows it.
    Seconds,
    /// A whole number.
    Number,
    /// On/Off.
    Bool,
    /// One of `choices`.
    Choice,
    /// Any text (the screen may offer presets).
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Known {
    pub key: &'static str,
    pub kind: Kind,
    pub choices: &'static [&'static str],
}

const fn k(key: &'static str, kind: Kind) -> Known {
    Known {
        key,
        kind,
        choices: &[],
    }
}

/// The common settings the screen shows with their own fields.
pub const KNOWN_SETTINGS: &[Known] = &[
    k("memory_limit", Kind::Size),
    k("max_execution_time", Kind::Seconds),
    k("max_input_time", Kind::Seconds),
    k("max_input_vars", Kind::Number),
    k("upload_max_filesize", Kind::Size),
    k("post_max_size", Kind::Size),
    k("file_uploads", Kind::Bool),
    k("max_file_uploads", Kind::Number),
    k("display_errors", Kind::Bool),
    k("display_startup_errors", Kind::Bool),
    k("log_errors", Kind::Bool),
    k("error_reporting", Kind::Text),
    Known {
        key: "zend.assertions",
        kind: Kind::Choice,
        choices: &["1", "0", "-1"],
    },
    k("date.timezone", Kind::Text),
    k("session.gc_maxlifetime", Kind::Seconds),
    k("session.cookie_lifetime", Kind::Seconds),
    k("opcache.enable", Kind::Bool),
    k("opcache.enable_cli", Kind::Bool),
    k("opcache.validate_timestamps", Kind::Bool),
    k("opcache.revalidate_freq", Kind::Seconds),
    k("opcache.memory_consumption", Kind::Number),
    k("opcache.max_accelerated_files", Kind::Number),
    k("opcache.jit", Kind::Text),
    k("opcache.jit_buffer_size", Kind::Size),
    k("short_open_tag", Kind::Bool),
    k("allow_url_fopen", Kind::Bool),
    k("default_charset", Kind::Text),
    k("output_buffering", Kind::Text),
    k("realpath_cache_size", Kind::Size),
    // E-mail (phase 8): on Windows mail() uses these, not sendmail_path.
    k("SMTP", Kind::Text),
    k("smtp_port", Kind::Number),
];

pub fn known(key: &str) -> Option<&'static Known> {
    KNOWN_SETTINGS.iter().find(|k| k.key == key)
}

/// `128M` -> bytes (`-1`: `None`, no limit).
pub fn size_bytes(v: &str) -> Option<u64> {
    let v = v.trim();
    let (num, mult) = match v.chars().last()?.to_ascii_uppercase() {
        'K' => (&v[..v.len() - 1], 1024),
        'M' => (&v[..v.len() - 1], 1024 * 1024),
        'G' => (&v[..v.len() - 1], 1024 * 1024 * 1024),
        _ => (v, 1),
    };
    num.parse::<u64>().ok().map(|n| n * mult)
}

fn valid_for(kind: Kind, choices: &[&str], v: &str) -> bool {
    let v = v.trim();
    match kind {
        Kind::Size => v == "-1" || size_bytes(v).is_some(),
        Kind::Seconds => v.parse::<i64>().is_ok_and(|n| n >= -1),
        Kind::Number => v.parse::<i64>().is_ok_and(|n| n >= 0),
        Kind::Bool => ["on", "off", "1", "0", "true", "false", "yes", "no"]
            .contains(&v.to_ascii_lowercase().as_str()),
        Kind::Choice => choices.contains(&v),
        Kind::Text => true,
    }
}

// ------------------------------------------------------------------ validation

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Error,
    Warning,
}

/// A problem of the new profile. `code` names it for the screen; `message`
/// is the English text of the CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub key: String,
    pub level: Level,
    pub code: String,
    pub message: String,
}

fn issue(key: &str, level: Level, code: &str, message: String) -> Issue {
    Issue {
        key: key.to_string(),
        level,
        code: code.to_string(),
        message,
    }
}

/// Checks the settings and the lines kept commented of a profile.
/// `template_keys` are the keys of the `php.ini-development` of the
/// installed builds (empty: the unknown-key check is skipped).
pub fn validate(p: &Profile, template_keys: &[String]) -> Vec<Issue> {
    let key_re = Regex::new(r"^[A-Za-z_][A-Za-z0-9_.]*$").expect("valid regex");
    let abs_re = Regex::new(r#"^"?([A-Za-z]:[\\/]|/)"#).expect("valid regex");
    let mut out = Vec::new();
    for (key, value) in &p.settings {
        if !key_re.is_match(key) {
            out.push(issue(
                key,
                Level::Error,
                "bad-key",
                format!("'{key}' is not a php.ini key"),
            ));
            continue;
        }
        if p.paths.contains_key(key) {
            out.push(issue(
                key,
                Level::Error,
                "managed-path",
                format!("{key} is a path managed by Workbench (profile paths)"),
            ));
        }
        if value.contains('\n') || value.contains('\r') {
            out.push(issue(
                key,
                Level::Error,
                "newline",
                format!("{key}: the value has a line break"),
            ));
            continue;
        }
        if let Some(k) = known(key)
            && !valid_for(k.kind, k.choices, value)
        {
            out.push(issue(
                key,
                Level::Error,
                "bad-value",
                format!("{key} = {value}: not a valid {:?} value", k.kind).to_lowercase(),
            ));
        }
        if abs_re.is_match(value) {
            out.push(issue(
                key,
                Level::Warning,
                "absolute-path",
                format!("{key} = {value} looks like an absolute path; use {{root}}"),
            ));
        }
        if !template_keys.is_empty() && known(key).is_none() && !template_keys.contains(key) {
            out.push(issue(
                key,
                Level::Warning,
                "unknown-key",
                format!("{key} is not in the php.ini-development of any installed build"),
            ));
        }
    }
    for key in &p.comment_out {
        if !key_re.is_match(key) {
            out.push(issue(
                key,
                Level::Error,
                "bad-key",
                format!("'{key}' is not a php.ini key"),
            ));
        }
    }
    let size = |k: &str| p.settings.get(k).and_then(size_bytes);
    if let (Some(post), Some(up)) = (size("post_max_size"), size("upload_max_filesize"))
        && post > 0
        && post < up
    {
        out.push(issue(
            "post_max_size",
            Level::Warning,
            "post-smaller-than-upload",
            "post_max_size is smaller than upload_max_filesize".into(),
        ));
    }
    if let (Some(mem), Some(post)) = (size("memory_limit"), size("post_max_size"))
        && post > 0
        && mem < post
    {
        out.push(issue(
            "memory_limit",
            Level::Warning,
            "memory-smaller-than-post",
            "memory_limit is smaller than post_max_size".into(),
        ));
    }
    out
}

/// Keys (active or commented) of the `php.ini-development` of the builds.
pub fn template_keys(p: &Profile, found: &Discovery) -> Vec<String> {
    let name = p.ini_base.as_deref().unwrap_or("php.ini-development");
    let mut keys: Vec<String> = found
        .installs
        .iter()
        .filter_map(|i| fs::read_to_string(i.dir.join(name)).ok())
        .flat_map(|t| ini::parse(&t).entries.into_iter().map(|e| e.key))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

// ------------------------------------------------------------------ draft

/// What the profile screen edits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub settings: OrderedMap,
    /// Profile names of the extensions (regular, PECL and Zend).
    pub extensions: Vec<String>,
    pub comment_out: Vec<String>,
}

pub fn draft_of(p: &Profile) -> Draft {
    Draft {
        settings: p.settings.clone(),
        extensions: profile::extension_names(p),
        comment_out: p.comment_out.clone(),
    }
}

/// The profile `base` with the draft applied. Extensions keep their order;
/// new ones go at the end (`xdebug` as a Zend extension). A PECL extension
/// can only be kept or removed (adding one needs its version and URL).
pub fn apply_draft(base: &Profile, d: &Draft) -> Profile {
    let names: Vec<String> = d
        .extensions
        .iter()
        .map(|n| n.trim().to_ascii_lowercase())
        .filter(|n| !n.is_empty())
        .collect();
    let has = |n: &str| names.iter().any(|x| x == n);
    let mut p = base.clone();
    p.settings = d.settings.clone();
    p.comment_out = d.comment_out.clone();
    p.extensions.retain(|e| has(&e.to_ascii_lowercase()));
    p.pecl.retain(|x| has(&x.name.to_ascii_lowercase()));
    p.zend_extensions
        .retain(|z| has(&z.name.to_ascii_lowercase()));
    let present = profile::extension_names(&p);
    for n in &names {
        if present.contains(n) || base.pecl.iter().any(|x| x.name.eq_ignore_ascii_case(n)) {
            continue;
        }
        if KNOWN_ZEND.contains(&n.as_str()) {
            p.zend_extensions.push(ZendExtension {
                name: n.clone(),
                built_in_from: None,
                note: None,
            });
        } else {
            p.extensions.push(n.clone());
        }
    }
    p
}

/// "Use in all": the profile with one item of an override (`None`: the
/// override does not have that item). Applying it with "Save and apply to
/// all" also takes the item out of every override (the profile wins).
pub fn promoted(
    base: &Profile,
    o: &overrides::Override,
    v: &crate::php::version::PhpVersion,
    item: &Item,
) -> Option<Profile> {
    let mut d = draft_of(base);
    match item {
        Item::Setting(k) => {
            d.settings.insert(k.clone(), o.settings.get(k)?.to_string());
        }
        Item::Extension(n) => {
            let n = n.trim().to_ascii_lowercase();
            if *o.extensions.get(&n)? {
                if !d.extensions.contains(&n) {
                    d.extensions.push(n);
                }
            } else {
                // The profile name (gd on 7.4, where the override says gd2).
                let name = base
                    .extensions
                    .iter()
                    .find(|e| profile::extension_file(base, v, e) == n)
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or(n);
                d.extensions.retain(|x| *x != name);
            }
        }
    }
    Some(apply_draft(base, &d))
}

/// Values of the `php.ini-development` of a build: the active line, or
/// else the first commented one (`;memory_limit = 128M`).
pub fn template_defaults(p: &Profile, install: &crate::php::discovery::PhpInstall) -> OrderedMap {
    let name = p.ini_base.as_deref().unwrap_or("php.ini-development");
    let mut out = OrderedMap::default();
    let Ok(text) = fs::read_to_string(install.dir.join(name)) else {
        return out;
    };
    let parsed = ini::parse(&text);
    for e in &parsed.entries {
        // An active line wins; a commented one only fills a missing key.
        if e.active || (!out.contains_key(&e.key) && !e.key.contains("extension")) {
            out.insert(e.key.clone(), e.value.clone());
        }
    }
    out
}

/// An extension that can be in the profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Available {
    /// Profile name (`gd`, also on 7.4 where the DLL is `php_gd2.dll`).
    pub name: String,
    pub in_profile: bool,
    /// `regular`, `pecl` or `zend`.
    pub kind: String,
    /// Builds (folder names) whose `ext\` has the DLL.
    pub builds: Vec<String>,
}

/// The DLLs of the installed builds and the extensions of the profile.
pub fn available_extensions(p: &Profile, found: &Discovery) -> Vec<Available> {
    let mut out: Vec<Available> = Vec::new();
    let kind_of = |n: &str| {
        if p.pecl.iter().any(|x| x.name.eq_ignore_ascii_case(n)) {
            "pecl"
        } else if KNOWN_ZEND.contains(&n)
            || p.zend_extensions
                .iter()
                .any(|z| z.name.eq_ignore_ascii_case(n))
        {
            "zend"
        } else {
            "regular"
        }
    };
    for n in profile::extension_names(p) {
        out.push(Available {
            kind: kind_of(&n).into(),
            name: n,
            in_profile: true,
            builds: Vec::new(),
        });
    }
    for i in &found.installs {
        let v = &i.build.version;
        for dll in install::dll_names(&i.dir.join("ext")) {
            let file = dll
                .trim_start_matches("php_")
                .trim_end_matches(".dll")
                .to_string();
            // gd2 on 7.4 is the profile's gd.
            let name = p
                .extension_name_by_version
                .keys()
                .find(|n| profile::extension_file(p, v, n) == file)
                .cloned()
                .unwrap_or(file);
            match out.iter_mut().find(|a| a.name == name) {
                Some(a) => {
                    if !a.builds.contains(&i.name) {
                        a.builds.push(i.name.clone());
                    }
                }
                None => out.push(Available {
                    kind: kind_of(&name).into(),
                    name,
                    in_profile: false,
                    builds: vec![i.name.clone()],
                }),
            }
        }
    }
    let (mut inp, mut rest): (Vec<Available>, Vec<Available>) =
        out.into_iter().partition(|a| a.in_profile);
    rest.sort_by(|a, b| a.name.cmp(&b.name));
    inp.extend(rest);
    inp
}

// ------------------------------------------------------------------ save

/// What [`apply_save`] will do.
#[derive(Debug, Clone, Serialize)]
pub struct ProfileSave {
    pub path: PathBuf,
    /// `profile.json` as read when planning.
    #[serde(skip)]
    pub current: String,
    #[serde(skip)]
    pub new_text: String,
    /// The new profile.
    #[serde(skip)]
    pub profile: Profile,
    pub hunks: Vec<Hunk>,
    pub issues: Vec<Issue>,
    /// Settings and extensions whose value changes.
    pub changed: Vec<Item>,
    /// Override items the profile replaces (they leave the overrides).
    pub replaced: Vec<Replaced>,
    pub overrides: Vec<OverrideChange>,
    /// Builds whose php.ini differs from the new profile until it is applied.
    pub pending_builds: Vec<String>,
}

impl ProfileSave {
    pub fn has_errors(&self) -> bool {
        self.issues.iter().any(|i| i.level == Level::Error)
    }

    pub fn is_noop(&self) -> bool {
        self.hunks.is_empty() && self.overrides.is_empty()
    }
}

/// Result of [`apply_save`] and of the save part of [`apply_apply_all`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveOutcome {
    pub backup_dir: PathBuf,
}

/// Plans saving `new` as `etc\php\profile.json`.
pub fn plan_save(layout: &Layout, new: Profile) -> Result<ProfileSave> {
    let path = layout.profile_path();
    let current = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    let old = profile::parse(&current).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    let found = discovery::discover(layout)?;
    let issues = validate(&new, &template_keys(&new, &found));
    let changed = overrides::changed_items(&old, &new);
    let names: Vec<String> = found.installs.iter().map(|i| i.name.clone()).collect();
    let (overrides, replaced) = overrides::plan_drop(layout, &names, &changed, &new)?;
    let new_text = profile::to_text(&new);
    let new_text = if new == old {
        current.clone()
    } else {
        new_text
    };
    Ok(ProfileSave {
        hunks: textdiff::hunks(&current, &new_text, 3),
        pending_builds: if changed.is_empty() {
            Vec::new()
        } else {
            names
        },
        path,
        current,
        new_text,
        profile: new,
        issues,
        changed,
        replaced,
        overrides,
    })
}

fn refuse_errors(plan: &ProfileSave) -> Result<()> {
    match plan.issues.iter().find(|i| i.level == Level::Error) {
        Some(i) => Err(Error::BadData {
            what: "profile".into(),
            message: i.message.clone(),
        }),
        None => Ok(()),
    }
}

fn check_unchanged(plan: &ProfileSave) -> Result<()> {
    let now = fs::read_to_string(&plan.path).map_err(|e| Error::io(&plan.path, e))?;
    if now != plan.current {
        return Err(Error::FileChanged {
            path: plan.path.clone(),
        });
    }
    Ok(())
}

fn save_in(plan: &ProfileSave, trash: &dyn Trash, dir: &std::path::Path) -> Result<()> {
    let copy = dir.join("profile.json");
    fs::write(&copy, &plan.current).map_err(|e| Error::io(&copy, e))?;
    for c in &plan.overrides {
        overrides::apply_change(c, trash, dir)?;
    }
    if plan.new_text != plan.current {
        download::write_replace(&plan.path, plan.new_text.as_bytes())?;
    }
    Ok(())
}

/// Saves the profile: refuses errors and a file changed since the plan,
/// backs up `profile.json` and the overrides it changes, writes them.
pub fn apply_save(layout: &Layout, trash: &dyn Trash, plan: &ProfileSave) -> Result<SaveOutcome> {
    refuse_errors(plan)?;
    check_unchanged(plan)?;
    let (dir, _) = backup::new_backup_dir(layout, "profile")?;
    save_in(plan, trash, &dir)?;
    Ok(SaveOutcome { backup_dir: dir })
}

// ------------------------------------------------------------------ apply to all

/// What [`apply_apply_all`] will do.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyAllPlan {
    pub save: ProfileSave,
    /// One php.ini plan per installed build (new profile + its override).
    pub builds: Vec<IniEdit>,
}

/// Plans "Save and apply to all". `download_pecl` as in
/// [`extensions::plan_apply_profile`].
pub fn plan_apply_all(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    new: Profile,
    download_pecl: bool,
) -> Result<ApplyAllPlan> {
    let save = plan_save(layout, new)?;
    let found = discovery::discover(layout)?;
    let mut builds = Vec::new();
    for i in &found.installs {
        let over = match save.overrides.iter().find(|c| c.build == i.name) {
            Some(c) => overrides::after_change(c)?,
            None => overrides::load(layout, &i.name)?,
        };
        let eff = overrides::effective(&save.profile, over.as_ref(), &i.build.version);
        builds.push(extensions::plan_apply_profile_with(
            layout,
            tools,
            php,
            i,
            &eff,
            download_pecl,
        )?);
    }
    Ok(ApplyAllPlan { save, builds })
}

/// The result for one build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildResult {
    pub build: String,
    /// The php.ini did not change (only `php -m` ran).
    pub unchanged: bool,
    pub outcome: Option<EditOutcome>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApplyAllOutcome {
    pub backup_dir: PathBuf,
    pub builds: Vec<BuildResult>,
}

/// Applies "Save and apply to all": refuses errors and any file changed
/// since the plan (before writing anything), saves the profile, then writes
/// every php.ini. A failure in one build is reported and does not undo the
/// others; the profile stays saved (with its backup).
pub fn apply_apply_all(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    plan: &ApplyAllPlan,
) -> Result<ApplyAllOutcome> {
    refuse_errors(&plan.save)?;
    check_unchanged(&plan.save)?;
    for e in &plan.builds {
        if fs::read_to_string(&e.ini).ok() != e.current {
            return Err(Error::FileChanged {
                path: e.ini.clone(),
            });
        }
    }
    let (dir, ts) = backup::new_backup_dir(layout, "apply-all")?;
    save_in(&plan.save, tools.trash, &dir)?;
    let found = discovery::discover(layout)?;
    let mut results = Vec::new();
    for e in &plan.builds {
        let mut r = BuildResult {
            build: e.build.clone(),
            unchanged: e.is_noop(),
            outcome: None,
            error: None,
        };
        let Some(i) = found.installs.iter().find(|i| i.name == e.build) else {
            r.error = Some(format!("{} is no longer in bin\\php", e.build));
            results.push(r);
            continue;
        };
        let res = if e.is_noop() {
            php.run(&i.exe(), &["-m".into()]).map(|run| EditOutcome {
                backup_dir: None,
                bak_file: None,
                warnings: install::startup_warnings(&run),
            })
        } else {
            extensions::apply_edit_in(layout, tools, php, i, e, Some((&dir, &ts)))
        };
        match res {
            Ok(o) => r.outcome = Some(o),
            Err(err) => r.error = Some(err.to_string()),
        }
        results.push(r);
    }
    Ok(ApplyAllOutcome {
        backup_dir: dir,
        builds: results,
    })
}

#[cfg(test)]
mod tests;

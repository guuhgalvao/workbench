//! The extensions screen: every extension of a build, turning one on or
//! off, and "Apply profile" (php.ini generated again from the profile).
//!
//! Every change is planned first ([`IniEdit`]: the diff, and what could not
//! be applied and why) and applied with a dated backup: `php.ini.bak-<ts>`
//! next to the file and a copy in `data\backup\<ts>-<label>\`. After
//! writing, `php -m` runs and its startup warnings are reported.
//!
//! The php.ini follows the effective profile of the build (profile +
//! override, see [`crate::php::overrides`]); turning an extension on or off also
//! records it in the build's override, so "Apply profile" keeps it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::error::{Error, Result};
use crate::install::download::{self, Expect, Tools};
use crate::layout::Layout;
use crate::php::discovery::PhpInstall;
use crate::php::ini;
use crate::php::inigen::{self, NotApplied, Reason};
use crate::php::install::{self, PeclItem, PhpRunner, RunnerProbe};
use crate::php::overrides::{self, KNOWN_ZEND, Override, OverrideChange};
use crate::php::profile::{self, Deviation, ModuleProbe, Profile};
use crate::platform::backup;
use crate::platform::winapi;
use crate::util::textdiff::{self, Hunk};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExtState {
    /// Enabled in php.ini and its DLL exists.
    Enabled,
    /// DLL in `ext\`, not enabled.
    Disabled,
    /// Compiled in: always on, no php.ini line.
    BuiltIn,
    /// Enabled in php.ini, but the DLL does not exist (PHP warns at startup).
    Broken,
    /// In the profile, but neither compiled in nor in `ext\` (PECL not installed).
    Unavailable,
}

/// One extension of a build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtInfo {
    /// Name in php.ini (`gd2` on 7.4).
    pub name: String,
    /// Listed in the profile.
    pub profile: bool,
    /// Loaded with `zend_extension=`.
    pub zend: bool,
    pub state: ExtState,
    /// Turned on or off by the build's override (`None`: follows the profile).
    #[serde(rename = "override")]
    pub over: Option<bool>,
}

fn is_zend(p: Option<&Profile>, name: &str, ini_zend: &[String]) -> bool {
    KNOWN_ZEND.contains(&name)
        || ini_zend.iter().any(|z| z == name)
        || p.is_some_and(|p| {
            p.zend_extensions
                .iter()
                .any(|z| z.name.eq_ignore_ascii_case(name))
        })
}

/// Every extension of a build: the DLLs in `ext\`, the profile ones and the
/// ones enabled in php.ini. Profile extensions first, in profile order.
/// `p` is the profile (not the effective one); `over`, the build's override.
pub fn list(
    p: Option<&Profile>,
    over: Option<&Override>,
    install: &PhpInstall,
    builtins: &[String],
) -> Result<Vec<ExtInfo>> {
    let text = fs::read_to_string(install.ini()).unwrap_or_default();
    let parsed = ini::parse(&text);
    let enabled = parsed.extensions();
    let ini_zend = parsed.zend_extensions();
    let dlls: Vec<String> = install::dll_names(&install.dir.join("ext"))
        .into_iter()
        .map(|d| {
            d.trim_start_matches("php_")
                .trim_end_matches(".dll")
                .to_string()
        })
        .collect();
    let v = &install.build.version;
    // (php.ini name, profile module name)
    let mut names: Vec<(String, Option<String>)> = Vec::new();
    if let Some(p) = p {
        for e in &p.extensions {
            names.push((
                profile::extension_file(p, v, e),
                Some(e.to_ascii_lowercase()),
            ));
        }
        for x in &p.pecl {
            names.push((
                x.name.to_ascii_lowercase(),
                Some(x.name.to_ascii_lowercase()),
            ));
        }
        for z in &p.zend_extensions {
            let n = z.name.to_ascii_lowercase();
            names.push((n.clone(), Some(format!("zend {n}"))));
        }
    }
    let profile_count = names.len();
    let mut others: Vec<String> = dlls
        .iter()
        .chain(enabled.iter())
        .chain(ini_zend.iter())
        .filter(|n| !names.iter().any(|(f, _)| f == *n))
        .cloned()
        .collect();
    others.sort();
    others.dedup();
    names.extend(others.into_iter().map(|n| (n, None)));

    let has_builtin = |n: &str| builtins.iter().any(|b| b == n);
    Ok(names
        .into_iter()
        .enumerate()
        .map(|(idx, (name, module))| {
            let zend = is_zend(p, &name, &ini_zend);
            let on = if zend {
                ini_zend.contains(&name)
            } else {
                enabled.contains(&name)
            };
            let dll = dlls.contains(&name);
            let built_in = has_builtin(&name)
                || module.as_deref().is_some_and(has_builtin)
                || has_builtin(&format!("zend {name}"));
            let state = match (on, dll, built_in) {
                (true, true, _) => ExtState::Enabled,
                (true, false, true) | (false, _, true) => ExtState::BuiltIn,
                (true, false, false) => ExtState::Broken,
                (false, true, false) => ExtState::Disabled,
                (false, false, false) => ExtState::Unavailable,
            };
            ExtInfo {
                over: over.and_then(|o| o.extensions.get(&name).copied()),
                name,
                profile: idx < profile_count,
                zend,
                state,
            }
        })
        .collect())
}

/// A planned change of a php.ini.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IniEdit {
    /// Build folder name.
    pub build: String,
    pub ini: PathBuf,
    /// `apply-profile`, `enable-<ext>` or `disable-<ext>` (backup folder label).
    pub label: String,
    /// The php.ini as read when planning (`None`: it did not exist).
    #[serde(skip)]
    pub current: Option<String>,
    #[serde(skip)]
    pub new: String,
    pub hunks: Vec<Hunk>,
    /// What of the profile cannot be applied, and why.
    pub not_applied: Vec<NotApplied>,
    /// Differences of the current php.ini from the profile that go away
    /// ("Apply profile" only).
    pub dropped: Vec<Deviation>,
    /// Extensions enabled now that the profile does not list (they go away).
    pub dropped_extensions: Vec<String>,
    /// PECL DLLs copied into `ext\` when applying (zips already downloaded).
    pub pecl: Vec<PeclItem>,
    /// The change of the build's override written with the php.ini.
    #[serde(rename = "override")]
    pub override_change: Option<OverrideChange>,
}

impl IniEdit {
    pub fn is_noop(&self) -> bool {
        self.hunks.is_empty() && self.pecl.is_empty() && self.override_change.is_none()
    }

    fn empty(install: &PhpInstall, label: &str, current: Option<String>) -> Self {
        IniEdit {
            build: install.name.clone(),
            ini: install.ini(),
            label: label.into(),
            new: current.clone().unwrap_or_default(),
            current,
            hunks: Vec::new(),
            not_applied: Vec::new(),
            dropped: Vec::new(),
            dropped_extensions: Vec::new(),
            pecl: Vec::new(),
            override_change: None,
        }
    }
}

fn ext_line(name: &str) -> Regex {
    Regex::new(&format!(
        r#"(?i)^\s*(;\s*)?(zend_)?extension\s*=\s*"?(php_)?{}(\.dll)?"?(\s|;|$)"#,
        regex::escape(name)
    ))
    .expect("valid regex")
}

static ACTIVE_EXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*(zend_)?extension\s*=").expect("valid regex"));
static ANY_EXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*;?\s*(zend_)?extension\s*=").expect("valid regex"));

fn ext_error(name: &str, message: &str) -> Error {
    Error::Extension {
        name: name.to_string(),
        message: message.to_string(),
    }
}

/// Plans turning one extension on or off in the php.ini of a build. With the
/// profile, the build's override records it too (and forgets it when the
/// new state is the one of the profile).
pub fn plan_toggle(
    layout: &Layout,
    p: Option<&Profile>,
    install: &PhpInstall,
    builtins: &[String],
    name: &str,
    on: bool,
) -> Result<IniEdit> {
    let name = name.trim().to_ascii_lowercase();
    let path = install.ini();
    let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    let over = overrides::load(layout, &install.name)?;
    let info = list(p, over.as_ref(), install, builtins)?;
    let found = info.iter().find(|e| e.name == name);
    let zend = found
        .map(|e| e.zend)
        .unwrap_or_else(|| is_zend(p, &name, &[]));
    let re = ext_line(&name);
    let is_active = |l: &str| re.captures(l).is_some_and(|c| c.get(1).is_none());
    if on {
        match found.map(|e| e.state) {
            Some(ExtState::BuiltIn) => return Err(ext_error(&name, "compiled in: always on")),
            Some(ExtState::Enabled) => return Err(ext_error(&name, "already enabled")),
            Some(ExtState::Disabled) => {}
            _ => {
                return Err(ext_error(&name, &format!("ext\\php_{name}.dll not found")));
            }
        }
        let directive = if zend { "zend_extension" } else { "extension" };
        if let Some(i) = lines
            .iter()
            .position(|l| re.captures(l).is_some_and(|c| c.get(1).is_some()))
        {
            lines[i] = lines[i]
                .trim_start()
                .trim_start_matches(';')
                .trim_start()
                .to_string();
        } else {
            let at = lines
                .iter()
                .rposition(|l| ACTIVE_EXT.is_match(l))
                .or_else(|| lines.iter().rposition(|l| ANY_EXT.is_match(l)))
                .map(|i| i + 1)
                .unwrap_or(lines.len());
            lines.insert(at, format!("{directive}={name}"));
        }
    } else {
        let mut hit = false;
        for l in lines.iter_mut() {
            if is_active(l) {
                *l = format!(";{l}");
                hit = true;
            }
        }
        if !hit {
            return Err(ext_error(&name, "not enabled in php.ini"));
        }
    }
    let new = lines.join(nl);
    let override_change = match p {
        Some(p) => {
            let wanted = profile::wants_extension(p, &install.build.version, &name);
            overrides::plan_change(layout, &install.name, |o| {
                if on == wanted {
                    o.extensions.remove(&name);
                } else {
                    o.extensions.insert(name.clone(), on);
                }
            })?
        }
        None => None,
    };
    let mut edit = IniEdit::empty(
        install,
        &format!("{}-{name}", if on { "enable" } else { "disable" }),
        Some(text.clone()),
    );
    edit.hunks = textdiff::hunks(&text, &new, 3);
    edit.new = new;
    edit.override_change = override_change;
    Ok(edit)
}

/// Plans "Apply profile": the php.ini generated again from the build's
/// `php.ini-development` and its effective profile (profile + override).
/// With `download_pecl`, downloads the missing PECL zips now (into
/// `data\downloads`; the build is not touched until [`apply_edit`]), so the
/// plan knows whether they exist; without it, they are assumed available
/// and downloaded when applying.
pub fn plan_apply_profile(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    install: &PhpInstall,
    download_pecl: bool,
) -> Result<IniEdit> {
    let eff = overrides::load_effective(layout, install)?;
    plan_apply_profile_with(layout, tools, php, install, &eff.profile, download_pecl)
}

/// Plans a change of the build's override (`f`) and the php.ini generated
/// again with it (diff, backup of both when applying). Used by "Back to the
/// profile" and `wb php override`.
pub fn plan_override_edit(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    install: &PhpInstall,
    f: impl FnOnce(&mut Override, &Profile),
    download_pecl: bool,
) -> Result<IniEdit> {
    let base = profile::load(&layout.profile_path())?;
    let change = overrides::plan_change(layout, &install.name, |o| f(o, &base))?;
    let over = match &change {
        Some(c) => overrides::after_change(c)?,
        None => overrides::load(layout, &install.name)?,
    };
    let eff = overrides::effective(&base, over.as_ref(), &install.build.version);
    let mut edit = plan_apply_profile_with(layout, tools, php, install, &eff, download_pecl)?;
    edit.label = "override".into();
    edit.override_change = change;
    Ok(edit)
}

/// Sets `key` in an override; a value equal to the profile's removes it
/// (back to the profile).
pub fn set_override_setting(o: &mut Override, base: &Profile, key: &str, value: Option<&str>) {
    match value {
        Some(v) if base.settings.get(key) != Some(v) => o.settings.insert(key, v),
        _ => {
            o.settings.remove(key);
        }
    }
}

/// Turns an extension on or off in an override (`None`: back to the
/// profile); the state of the profile removes it.
pub fn set_override_extension(
    o: &mut Override,
    base: &Profile,
    install: &PhpInstall,
    name: &str,
    on: Option<bool>,
) {
    let name = name.trim().to_ascii_lowercase();
    let wanted = profile::wants_extension(base, &install.build.version, &name);
    match on {
        Some(on) if on != wanted => {
            o.extensions.insert(name, on);
        }
        _ => {
            o.extensions.remove(&name);
        }
    }
}

/// "Apply profile" with a given effective profile (a profile not saved yet,
/// for "Save and apply to all").
pub fn plan_apply_profile_with(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    install: &PhpInstall,
    p: &Profile,
    download_pecl: bool,
) -> Result<IniEdit> {
    let current = fs::read_to_string(install.ini()).ok();
    let mut edit = IniEdit::empty(install, "apply-profile", current.clone());
    let tmpl_name = p.ini_base.as_deref().unwrap_or("php.ini-development");
    let tmpl_path = install.dir.join(tmpl_name);
    let Ok(template) = fs::read_to_string(&tmpl_path) else {
        edit.not_applied.push(NotApplied {
            item: "php.ini".into(),
            reason: Reason::TemplateMissing {
                path: tmpl_path.display().to_string(),
            },
        });
        return Ok(edit);
    };
    let ext = install.dir.join("ext");
    let mut dlls = install::dll_names(&ext);
    for item in install::pecl_items(layout, p, &install.build.version, install.build.compiler)? {
        let dll = format!("php_{}.dll", item.name);
        if dlls.contains(&dll) {
            continue;
        }
        let Some(url) = item.url.clone() else {
            continue;
        };
        if !download_pecl && !item.ready {
            // Simulation: assume it can be downloaded when applying.
            dlls.push(dll);
            edit.pecl.push(item);
            continue;
        }
        match download::fetch_verified(layout, tools, &url, &item.zip, &Expect::Tofu) {
            Ok(_) => {
                dlls.push(dll);
                edit.pecl.push(item);
            }
            Err(Error::Http { status: 404, .. }) => edit.not_applied.push(NotApplied {
                item: format!("extension={}", item.name),
                reason: Reason::PeclUnavailable { url },
            }),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => edit.not_applied.push(NotApplied {
                item: format!("extension={}", item.name),
                reason: Reason::PeclFailed {
                    message: e.to_string(),
                },
            }),
        }
    }
    let probe = RunnerProbe(php);
    let builtins = probe.builtins(install)?;
    let date = winapi::local_minute();
    let g = inigen::generate(&inigen::Input {
        profile: p,
        layout,
        version: &install.build.version,
        version_dir: &install.dir,
        builtins: &builtins,
        ext_dlls: Some(&dlls),
        template: &template,
        date: &date,
    });
    edit.not_applied.extend(g.not_applied);
    if current.is_some() {
        // What goes away: the differences of the php.ini from what the build
        // should have today (the saved profile and override), not the change
        // being planned (a new profile or override).
        let today = overrides::load_effective(layout, install)
            .map(|e| e.profile)
            .unwrap_or_else(|_| p.clone());
        let r = profile::build_report(&today, layout, install, &probe)?;
        edit.dropped = r.deviations;
        edit.dropped_extensions = r.extra;
    }
    let old = current.as_deref().unwrap_or("");
    // Only the header changes: nothing to do.
    edit.new = if current.is_some() && inigen::body(old) == inigen::body(&g.text) {
        old.to_string()
    } else {
        g.text
    };
    edit.hunks = textdiff::hunks(old, &edit.new, 3);
    Ok(edit)
}

/// Result of [`apply_edit`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditOutcome {
    /// `data\backup\<ts>-<label>\` (`None` when there was no php.ini before).
    pub backup_dir: Option<PathBuf>,
    /// `php.ini.bak-<ts>` next to the php.ini.
    pub bak_file: Option<PathBuf>,
    /// Startup warnings of `php -m` after the change.
    pub warnings: Vec<String>,
}

/// Applies a planned edit: refuses a php.ini (or override) that changed
/// since the plan, backs them up, copies the PECL DLLs, writes the override
/// and the new php.ini, and runs `php -m`.
pub fn apply_edit(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    install: &PhpInstall,
    edit: &IniEdit,
) -> Result<EditOutcome> {
    apply_edit_in(layout, tools, php, install, edit, None)
}

/// [`apply_edit`] with the backup in a given `data\backup` folder and
/// timestamp (one folder for several builds).
pub fn apply_edit_in(
    layout: &Layout,
    tools: &Tools<'_>,
    php: &dyn PhpRunner,
    install: &PhpInstall,
    edit: &IniEdit,
    backup_in: Option<(&Path, &str)>,
) -> Result<EditOutcome> {
    let now = fs::read_to_string(&edit.ini).ok();
    if now != edit.current {
        return Err(Error::FileChanged {
            path: edit.ini.clone(),
        });
    }
    if let Some(c) = &edit.override_change {
        let on_disk = fs::read_to_string(&c.path).ok();
        if on_disk != c.before {
            return Err(Error::FileChanged {
                path: c.path.clone(),
            });
        }
    }
    let mut out = EditOutcome {
        backup_dir: None,
        bak_file: None,
        warnings: Vec::new(),
    };
    let needs_dir = edit.current.is_some()
        || edit
            .override_change
            .as_ref()
            .is_some_and(|c| c.before.is_some());
    let dir_ts: Option<(PathBuf, String)> = match backup_in {
        Some((d, ts)) => Some((d.to_path_buf(), ts.to_string())),
        None if needs_dir => Some(backup::new_backup_dir(layout, &edit.label)?),
        None => None,
    };
    if let Some(cur) = &edit.current {
        let (dir, ts) = dir_ts.clone().expect("backup folder");
        let copy = dir.join(&edit.build).join("php.ini");
        fs::create_dir_all(copy.parent().expect("parent")).map_err(|e| Error::io(&dir, e))?;
        fs::write(&copy, cur).map_err(|e| Error::io(&copy, e))?;
        // Never overwrite an older backup (two changes in the same second).
        let with = |suffix: &str| {
            let mut s = edit.ini.as_os_str().to_os_string();
            s.push(suffix);
            PathBuf::from(s)
        };
        let mut bak = with(&format!(".bak-{ts}"));
        let mut n = 2;
        while bak.exists() {
            bak = with(&format!(".bak-{ts}-{n}"));
            n += 1;
        }
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&bak)
            .and_then(|mut f| std::io::Write::write_all(&mut f, cur.as_bytes()))
            .map_err(|e| Error::io(&bak, e))?;
        out.backup_dir = Some(dir);
        out.bak_file = Some(bak);
    }
    let ext = install.dir.join("ext");
    for item in &edit.pecl {
        if let Some(n) = install::install_pecl(layout, tools, item, &ext)? {
            return Err(Error::Extension {
                name: item.name.clone(),
                message: format!("{:?}", n.reason),
            });
        }
    }
    if let Some(c) = &edit.override_change {
        let dir = match &dir_ts {
            Some((d, _)) => d.clone(),
            None => layout.backup_dir(),
        };
        overrides::apply_change(c, tools.trash, &dir)?;
        if out.backup_dir.is_none() && c.before.is_some() {
            out.backup_dir = Some(dir);
        }
    }
    if edit.current.as_deref() != Some(edit.new.as_str()) {
        download::write_replace(&edit.ini, edit.new.as_bytes())?;
    }
    let run = php.run(&install.exe(), &["-m".into()])?;
    out.warnings = install::startup_warnings(&run);
    Ok(out)
}

#[cfg(test)]
mod tests;

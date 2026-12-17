//! Per-build overrides: `etc\php\overrides\<build folder>.json`, a layer
//! over the profile with the build's own settings and extensions.
//!
//! The php.ini of a build is generated from the **effective profile**
//! ([`effective`]): the profile, plus the override's settings, minus the
//! extensions it turns off, plus the ones it turns on. So "Apply profile"
//! keeps what each build has of its own.
//!
//! The profile wins over the items it changes: saving the profile drops,
//! from every override, the settings and extensions whose profile value
//! changed ([`changed_items`], [`drop_items`]). Overrides of items the
//! profile did not change stay.
//!
//! A file with nothing left goes to the Recycle Bin; nothing is deleted.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download::{self, Trash};
use crate::layout::Layout;
use crate::php::discovery::{Discovery, PhpInstall};
use crate::php::profile::{
    self, Deviation, ExtensionState, ModuleProbe, OrderedMap, Profile, ZendExtension,
};
use crate::php::version::{PhpVersion, parse_dir_name};
use crate::util::textdiff::{self, Hunk};

pub const SCHEMA: u32 = 1;

/// Zend extensions besides the ones of the profile (`zend_extension=`).
pub const KNOWN_ZEND: [&str; 2] = ["opcache", "xdebug"];

/// `<build folder>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Override {
    pub schema_version: u32,
    /// The build folder (`php-8.3.36-1-nts-Win32-vs16-x64`).
    pub build: String,
    /// php.ini name of the extension for this build (`gd2` on 7.4) -> on/off.
    #[serde(default)]
    pub extensions: BTreeMap<String, bool>,
    /// Settings that replace or add to the profile ones.
    #[serde(default)]
    pub settings: OrderedMap,
}

impl Override {
    pub fn new(build: &str) -> Self {
        Override {
            schema_version: SCHEMA,
            build: build.to_string(),
            extensions: BTreeMap::new(),
            settings: OrderedMap::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.extensions.is_empty() && self.settings.is_empty()
    }

    pub fn items(&self) -> Vec<Item> {
        self.settings
            .keys()
            .map(|k| Item::Setting(k.clone()))
            .chain(self.extensions.keys().map(|k| Item::Extension(k.clone())))
            .collect()
    }
}

/// A setting or an extension (of the profile or of an override).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "kebab-case")]
pub enum Item {
    Setting(String),
    Extension(String),
}

/// `etc\php\overrides\<build>.json`.
pub fn path(layout: &Layout, build: &str) -> PathBuf {
    layout.overrides_dir().join(format!("{build}.json"))
}

fn read_text(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn parse(text: &str, path: &Path) -> Result<Override> {
    serde_json::from_str(text).map_err(|e| Error::Json {
        path: path.to_path_buf(),
        source: e,
    })
}

/// The override of a build (`None`: it has none).
pub fn load(layout: &Layout, build: &str) -> Result<Option<Override>> {
    let p = path(layout, build);
    read_text(&p)?.map(|t| parse(&t, &p)).transpose()
}

pub fn to_text(o: &Override) -> String {
    crate::util::jsonfmt::to_text(o).expect("an override always serializes")
}

fn version_of(build: &str) -> Option<PhpVersion> {
    parse_dir_name(build).map(|b| b.version)
}

/// The profile with the override applied, for one version.
pub fn effective(p: &Profile, o: Option<&Override>, v: &PhpVersion) -> Profile {
    let mut e = p.clone();
    let Some(o) = o else { return e };
    for (k, val) in &o.settings {
        e.settings.insert(k.clone(), val.clone());
    }
    for (name, &on) in &o.extensions {
        let n = name.to_ascii_lowercase();
        if on {
            if profile::wants_extension(&e, v, &n)
                || e.zend_extensions
                    .iter()
                    .any(|z| z.name.eq_ignore_ascii_case(&n))
            {
                continue;
            }
            e.added_extensions.push(n.clone());
            if KNOWN_ZEND.contains(&n.as_str()) {
                e.zend_extensions.push(ZendExtension {
                    name: n,
                    built_in_from: None,
                    note: None,
                });
            } else {
                e.extensions.push(n);
            }
        } else {
            let keep: Vec<String> = e
                .extensions
                .iter()
                .filter(|x| !x.eq_ignore_ascii_case(&n) && profile::extension_file(&e, v, x) != n)
                .cloned()
                .collect();
            e.extensions = keep;
            e.pecl.retain(|x| !x.name.eq_ignore_ascii_case(&n));
            e.zend_extensions
                .retain(|z| !z.name.eq_ignore_ascii_case(&n));
        }
    }
    e
}

/// The profile of `etc\php\profile.json`, the build's override and the
/// effective profile of the build.
#[derive(Debug, Clone)]
pub struct Effective {
    pub base: Profile,
    pub over: Option<Override>,
    pub profile: Profile,
}

/// Loads the profile and the override of a build.
pub fn load_effective(layout: &Layout, install: &PhpInstall) -> Result<Effective> {
    let base = profile::load(&layout.profile_path())?;
    effective_for(layout, base, install)
}

/// The override of a build over a given profile (a profile not saved yet).
pub fn effective_for(layout: &Layout, base: Profile, install: &PhpInstall) -> Result<Effective> {
    let over = load(layout, &install.name)?;
    let profile = effective(&base, over.as_ref(), &install.build.version);
    Ok(Effective {
        base,
        over,
        profile,
    })
}

/// The items of an override as informational deviations (the Diagnostics
/// shows them as notes, not warnings).
pub fn deviations(base: &Profile, o: &Override) -> Vec<Deviation> {
    let mut out = Vec::new();
    for (k, v) in &o.settings {
        out.push(Deviation::OverrideSetting {
            key: k.clone(),
            value: v.clone(),
            profile: base.settings.get(k).map(str::to_string),
        });
    }
    for (name, &on) in &o.extensions {
        out.push(Deviation::OverrideExtension {
            name: name.clone(),
            on,
        });
    }
    out
}

// ------------------------------------------------------------------ changes

/// A planned change of one override file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverrideChange {
    pub build: String,
    pub path: PathBuf,
    /// The file as read when planning (`None`: it did not exist).
    #[serde(skip)]
    pub before: Option<String>,
    /// The new text (`None`: nothing is left; the file goes to the Recycle Bin).
    #[serde(skip)]
    pub after: Option<String>,
    pub hunks: Vec<Hunk>,
    /// The file goes to the Recycle Bin (nothing is left in it).
    pub trashed: bool,
}

/// Plans a change of the override of `build` (`None`: nothing changes).
pub fn plan_change(
    layout: &Layout,
    build: &str,
    f: impl FnOnce(&mut Override),
) -> Result<Option<OverrideChange>> {
    let p = path(layout, build);
    let before = read_text(&p)?;
    let mut o = match &before {
        Some(t) => parse(t, &p)?,
        None => Override::new(build),
    };
    f(&mut o);
    Ok(change_from(build, p, before, &o))
}

fn change_from(
    build: &str,
    path: PathBuf,
    before: Option<String>,
    o: &Override,
) -> Option<OverrideChange> {
    let after = (!o.is_empty()).then(|| to_text(o));
    if after == before {
        return None;
    }
    Some(OverrideChange {
        build: build.to_string(),
        hunks: textdiff::hunks(
            before.as_deref().unwrap_or(""),
            after.as_deref().unwrap_or(""),
            3,
        ),
        trashed: after.is_none(),
        path,
        before,
        after,
    })
}

/// The text of the override after the change (`None`: no override).
pub fn after_change(c: &OverrideChange) -> Result<Option<Override>> {
    c.after.as_deref().map(|t| parse(t, &c.path)).transpose()
}

/// Applies a planned change: refuses a file that changed since the plan,
/// copies the old text to `backup_dir\overrides\<build>.json`, then writes
/// the new text or sends the file to the Recycle Bin.
pub fn apply_change(c: &OverrideChange, trash: &dyn Trash, backup_dir: &Path) -> Result<()> {
    if read_text(&c.path)? != c.before {
        return Err(Error::FileChanged {
            path: c.path.clone(),
        });
    }
    if let Some(old) = &c.before {
        let copy = backup_dir
            .join("overrides")
            .join(format!("{}.json", c.build));
        fs::create_dir_all(copy.parent().expect("parent")).map_err(|e| Error::io(&copy, e))?;
        fs::write(&copy, old).map_err(|e| Error::io(&copy, e))?;
    }
    match &c.after {
        Some(text) => download::write_replace(&c.path, text.as_bytes()),
        None if c.before.is_some() => trash.trash(&c.path),
        None => Ok(()),
    }
}

/// Copies the override of `from` to the build `to` (after a patch update).
/// Does nothing when `from` has none or `to` already has one.
pub fn carry(layout: &Layout, from: &str, to: &str) -> Result<bool> {
    let Some(mut o) = load(layout, from)? else {
        return Ok(false);
    };
    let dest = path(layout, to);
    if dest.exists() {
        return Ok(false);
    }
    o.build = to.to_string();
    download::write_replace(&dest, to_text(&o).as_bytes())?;
    Ok(true)
}

/// Sends the override of a removed build to the Recycle Bin, if it has one.
pub fn trash_for(layout: &Layout, build: &str, trash: &dyn Trash) -> Result<bool> {
    let p = path(layout, build);
    if !p.is_file() {
        return Ok(false);
    }
    trash.trash(&p)?;
    Ok(true)
}

/// Override files whose build is not in `bin\php`.
pub fn orphans(layout: &Layout, found: &Discovery) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(layout.overrides_dir()) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
        })
        .filter(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            !found
                .installs
                .iter()
                .any(|i| i.name.eq_ignore_ascii_case(&stem))
        })
        .collect();
    out.sort();
    out
}

// ------------------------------------------------------------------ profile wins

/// Settings and extensions whose value differs between two profiles.
pub fn changed_items(old: &Profile, new: &Profile) -> Vec<Item> {
    let mut out = Vec::new();
    for k in old.settings.keys().chain(new.settings.keys()) {
        let item = Item::Setting(k.clone());
        if old.settings.get(k) != new.settings.get(k) && !out.contains(&item) {
            out.push(item);
        }
    }
    let (a, b) = (profile::extension_names(old), profile::extension_names(new));
    for n in a
        .iter()
        .filter(|n| !b.contains(n))
        .chain(b.iter().filter(|n| !a.contains(n)))
    {
        let item = Item::Extension(n.clone());
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// An override item replaced by the profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Replaced {
    pub build: String,
    pub item: Item,
    /// The value of the override (`on`/`off` for an extension).
    pub value: String,
}

/// Removes `items` (profile names) from an override. `new` gives the php.ini
/// name of an extension for the build's version (`gd` -> `gd2` on 7.4).
pub fn drop_items(o: &mut Override, items: &[Item], new: &Profile) -> Vec<Replaced> {
    let v = version_of(&o.build);
    let mut out = Vec::new();
    for it in items {
        match it {
            Item::Setting(k) => {
                if let Some(val) = o.settings.remove(k) {
                    out.push(Replaced {
                        build: o.build.clone(),
                        item: it.clone(),
                        value: val,
                    });
                }
            }
            Item::Extension(n) => {
                let file = v
                    .as_ref()
                    .map(|v| profile::extension_file(new, v, n))
                    .unwrap_or_else(|| n.clone());
                let keys: Vec<String> = o
                    .extensions
                    .keys()
                    .filter(|k| k.eq_ignore_ascii_case(n) || k.eq_ignore_ascii_case(&file))
                    .cloned()
                    .collect();
                for k in keys {
                    let on = o.extensions.remove(&k).unwrap_or(false);
                    out.push(Replaced {
                        build: o.build.clone(),
                        item: Item::Extension(k),
                        value: if on { "on" } else { "off" }.into(),
                    });
                }
            }
        }
    }
    out
}

/// Plans dropping `items` from the override of every build in `builds`.
pub fn plan_drop(
    layout: &Layout,
    builds: &[String],
    items: &[Item],
    new: &Profile,
) -> Result<(Vec<OverrideChange>, Vec<Replaced>)> {
    let (mut changes, mut replaced) = (Vec::new(), Vec::new());
    for b in builds {
        let mut r = Vec::new();
        if let Some(c) = plan_change(layout, b, |o| r = drop_items(o, items, new))? {
            changes.push(c);
        }
        replaced.extend(r);
    }
    Ok((changes, replaced))
}

// ------------------------------------------------------------------ migration

/// What becomes an override of one build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MigrationBuild {
    pub build: String,
    pub version: String,
    /// `(key, value of the php.ini)`.
    pub settings: Vec<(String, String)>,
    /// `(php.ini name, on)`.
    pub extensions: Vec<(String, bool)>,
    /// Differences that cannot be an override (paths, lines to comment out,
    /// a setting missing from php.ini, an extension without its DLL).
    pub skipped: Vec<Deviation>,
    pub change: Option<OverrideChange>,
}

/// The differences of each php.ini from its effective profile, offered as
/// overrides (so "Apply profile" does not lose them). Builds with nothing
/// to migrate are left out.
pub fn plan_migration(layout: &Layout, probe: &dyn ModuleProbe) -> Result<Vec<MigrationBuild>> {
    let found = crate::php::discovery::discover(layout)?;
    let base = profile::load(&layout.profile_path())?;
    let mut out = Vec::new();
    for i in &found.installs {
        let eff = effective_for(layout, base.clone(), i)?;
        let r = profile::build_report(&eff.profile, layout, i, probe)?;
        if !r.ini_exists {
            continue;
        }
        let mut m = MigrationBuild {
            build: i.name.clone(),
            version: i.build.version.to_string(),
            settings: Vec::new(),
            extensions: Vec::new(),
            skipped: Vec::new(),
            change: None,
        };
        for d in r.deviations {
            match d {
                Deviation::ValueDiffers {
                    ref key,
                    found: Some(ref f),
                    ..
                } if eff.profile.settings.contains_key(key) => {
                    m.settings.push((key.clone(), f.clone()));
                }
                other => m.skipped.push(other),
            }
        }
        for e in &r.extensions {
            if e.state != ExtensionState::Missing {
                continue;
            }
            if i.dir
                .join("ext")
                .join(format!("php_{}.dll", e.file))
                .is_file()
            {
                m.extensions.push((e.file.clone(), false));
            } else {
                m.skipped.push(Deviation::MissingExtension {
                    name: e.file.clone(),
                });
            }
        }
        for x in &r.extra {
            m.extensions.push((x.clone(), true));
        }
        if m.settings.is_empty() && m.extensions.is_empty() && m.skipped.is_empty() {
            continue;
        }
        let (settings, extensions) = (m.settings.clone(), m.extensions.clone());
        m.change = plan_change(layout, &i.name, |o| {
            for (k, v) in settings {
                o.settings.insert(k, v);
            }
            for (n, on) in extensions {
                o.extensions.insert(n, on);
            }
        })?;
        out.push(m);
    }
    Ok(out)
}

/// Writes the overrides of a migration (php.ini files are not touched), with
/// a backup of the ones that existed. Returns the backup folder.
pub fn apply_migration(
    layout: &Layout,
    trash: &dyn Trash,
    plan: &[MigrationBuild],
) -> Result<Option<PathBuf>> {
    let changes: Vec<&OverrideChange> = plan.iter().filter_map(|m| m.change.as_ref()).collect();
    if changes.is_empty() {
        return Ok(None);
    }
    let (dir, _) = crate::platform::backup::new_backup_dir(layout, "migrate-overrides")?;
    for c in changes {
        apply_change(c, trash, &dir)?;
    }
    Ok(Some(dir))
}

#[cfg(test)]
mod tests;

//! `etc\php\profile.json` and the comparison of each php.ini against it.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::php::discovery::PhpInstall;
use crate::php::ini::{self, Ini};
use crate::php::version::PhpVersion;

/// String pairs in the order of the file (a JSON object). Saving the profile
/// keeps the order, so the diff shows only what changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderedMap(pub Vec<(String, String)>);

impl OrderedMap {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    /// Replaces the value in place, or appends the pair.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let (key, value) = (key.into(), value.into());
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some(pair) => pair.1 = value,
            None => self.0.push((key, value)),
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        let i = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(i).1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter().map(|(k, v)| (k, v))
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.iter().map(|(k, _)| k)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'a> IntoIterator for &'a OrderedMap {
    type Item = (&'a String, &'a String);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (String, String)>,
        fn(&'a (String, String)) -> (&'a String, &'a String),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(k, v)| (k, v))
    }
}

impl<const N: usize> From<[(&str, &str); N]> for OrderedMap {
    fn from(pairs: [(&str, &str); N]) -> Self {
        let mut m = OrderedMap::default();
        for (k, v) in pairs {
            m.insert(k, v);
        }
        m
    }
}

impl Serialize for OrderedMap {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for OrderedMap {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = OrderedMap;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of strings")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<OrderedMap, A::Error> {
                let mut m = OrderedMap::default();
                while let Some((k, v)) = a.next_entry::<String, String>()? {
                    m.insert(k, v);
                }
                Ok(m)
            }
        }
        d.deserialize_map(V)
    }
}

/// A Zend extension of the profile (OPcache).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZendExtension {
    pub name: String,
    /// From this minor on the extension is compiled in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_in_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A PECL extension of the profile (msgpack).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pecl {
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_template: Option<String>,
}

/// `profile.json` (schema version 1). The fields are declared in the order
/// of the file; unknown keys are kept in `extra` (written at the end).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<OrderedMap>,
    #[serde(default)]
    pub paths: OrderedMap,
    #[serde(default)]
    pub extensions: Vec<String>,
    /// `{"gd": {"<8.0": "gd2"}}`.
    #[serde(default)]
    pub extension_name_by_version: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    pub zend_extensions: Vec<ZendExtension>,
    #[serde(default)]
    pub pecl: Vec<Pecl>,
    #[serde(default)]
    pub settings: OrderedMap,
    #[serde(default)]
    pub comment_out: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ini_base: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
    /// Extensions an override turns on (php.ini names), set only in an
    /// effective profile ([`crate::php::overrides::effective`]). The php.ini
    /// generator enables their template line where it is, after the profile
    /// ones, so the position matches turning them on by hand.
    #[serde(skip)]
    pub added_extensions: Vec<String>,
}

/// Reads a profile file.
pub fn load(path: &Path) -> Result<Profile> {
    let text = fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    parse(&text).map_err(|e| Error::Json {
        path: path.to_path_buf(),
        source: e,
    })
}

pub fn parse(text: &str) -> std::result::Result<Profile, serde_json::Error> {
    serde_json::from_str(text)
}

/// The profile as `profile.json` text (key order kept, style of the file).
pub fn to_text(p: &Profile) -> String {
    crate::util::jsonfmt::to_text(p).expect("a profile always serializes")
}

/// Names of the profile extensions: regular, PECL and Zend (lowercase).
pub fn extension_names(p: &Profile) -> Vec<String> {
    p.extensions
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .chain(p.pecl.iter().map(|x| x.name.to_ascii_lowercase()))
        .chain(
            p.zend_extensions
                .iter()
                .map(|z| z.name.to_ascii_lowercase()),
        )
        .collect()
}

/// The profile asks for the extension `file` (php.ini name for `v`), and it
/// needs a line in php.ini (Zend extensions compiled into `v` do not).
pub fn wants_extension(p: &Profile, v: &PhpVersion, file: &str) -> bool {
    p.extensions
        .iter()
        .any(|e| extension_file(p, v, e) == file || e.eq_ignore_ascii_case(file))
        || p.pecl.iter().any(|x| x.name.eq_ignore_ascii_case(file))
        || p.zend_extensions
            .iter()
            .any(|z| z.name.eq_ignore_ascii_case(file) && !zend_built_in_for(z, v))
}

/// `<8.0`, `>=8.5`, `8.4` applied to the major.minor of `v`.
/// Unknown rules never match.
pub fn version_rule_matches(v: &PhpVersion, rule: &str) -> bool {
    let rule = rule.trim();
    let (op, rest) = ["<=", ">=", "<", ">", "="]
        .iter()
        .find_map(|op| rule.strip_prefix(op).map(|r| (*op, r.trim())))
        .unwrap_or(("=", rule));
    let Some((a, b)) = rest.split_once('.') else {
        return false;
    };
    let (Ok(a), Ok(b)) = (a.parse::<u16>(), b.parse::<u16>()) else {
        return false;
    };
    let ord = v.cmp_minor(a, b);
    match op {
        "<" => ord.is_lt(),
        "<=" => ord.is_le(),
        ">" => ord.is_gt(),
        ">=" => ord.is_ge(),
        _ => ord.is_eq(),
    }
}

/// Name of a profile extension in php.ini for one version (`gd` -> `gd2`
/// before 8.0), lowercase.
pub fn extension_file(p: &Profile, v: &PhpVersion, name: &str) -> String {
    p.extension_name_by_version
        .get(name)
        .and_then(|rules| {
            rules
                .iter()
                .find(|(rule, _)| version_rule_matches(v, rule))
                .map(|(_, file)| file.clone())
        })
        .unwrap_or_else(|| name.to_string())
        .to_ascii_lowercase()
}

/// True when the Zend extension is compiled into this version (`builtInFrom`).
pub fn zend_built_in_for(z: &ZendExtension, v: &PhpVersion) -> bool {
    z.built_in_from
        .as_deref()
        .is_some_and(|from| version_rule_matches(v, &format!(">={from}")))
}

/// What the profile asks of one build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Expected {
    /// `(profile name, file name for this version)`: `("gd", "gd2")` on 7.4.
    pub extensions: Vec<(String, String)>,
    /// Zend extensions that need a `zend_extension=` line.
    pub zend: Vec<String>,
    /// Zend extensions compiled in: must NOT have a `zend_extension=` line.
    pub zend_built_in: Vec<String>,
    /// `paths` (expanded) and `settings`.
    pub values: BTreeMap<String, String>,
}

/// Applies the version rules of the profile to one build.
pub fn expected_for(p: &Profile, layout: &Layout, install: &PhpInstall) -> Expected {
    let v = &install.build.version;
    let mut extensions = Vec::new();
    for e in p.extensions.iter().chain(p.pecl.iter().map(|x| &x.name)) {
        extensions.push((e.to_ascii_lowercase(), extension_file(p, v, e)));
    }
    let (mut zend, mut zend_built_in) = (Vec::new(), Vec::new());
    for z in &p.zend_extensions {
        let name = z.name.to_ascii_lowercase();
        if zend_built_in_for(z, v) {
            zend_built_in.push(name);
        } else {
            zend.push(name);
        }
    }
    let mut values = BTreeMap::new();
    for (k, t) in &p.paths {
        values.insert(k.clone(), layout.expand(t, &install.dir));
    }
    for (k, s) in &p.settings {
        values.insert(k.clone(), s.clone());
    }
    Expected {
        extensions,
        zend,
        zend_built_in,
        values,
    }
}

/// One difference between a php.ini and the profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Deviation {
    IniMissing,
    MissingExtension {
        name: String,
    },
    MissingZendExtension {
        name: String,
    },
    /// `zend_extension=` for something compiled in (PHP warns at startup).
    BuiltInZendExtension {
        name: String,
    },
    ValueDiffers {
        key: String,
        expected: String,
        found: Option<String>,
    },
    ShouldBeCommented {
        key: String,
        value: String,
    },
    /// An active extension the profile does not list (informational).
    ExtraExtension {
        name: String,
    },
    /// A setting of the build's override (informational).
    OverrideSetting {
        key: String,
        value: String,
        /// The value of the profile (`None`: the profile does not set it).
        profile: Option<String>,
    },
    /// An extension turned on or off by the build's override (informational).
    OverrideExtension {
        name: String,
        on: bool,
    },
}

impl Deviation {
    /// Informational deviations do not mean the build is out of profile.
    pub fn is_info(&self) -> bool {
        matches!(
            self,
            Deviation::ExtraExtension { .. }
                | Deviation::OverrideSetting { .. }
                | Deviation::OverrideExtension { .. }
        )
    }
}

impl fmt::Display for Deviation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Deviation::IniMissing => write!(f, "php.ini not found"),
            Deviation::MissingExtension { name } => write!(f, "extension {name} is not enabled"),
            Deviation::MissingZendExtension { name } => {
                write!(f, "zend_extension {name} is not enabled")
            }
            Deviation::BuiltInZendExtension { name } => {
                write!(f, "zend_extension={name} is set, but {name} is compiled in")
            }
            Deviation::ValueDiffers {
                key,
                expected,
                found: Some(found),
            } => write!(f, "{key} = {found} (profile: {expected})"),
            Deviation::ValueDiffers {
                key,
                expected,
                found: None,
            } => write!(f, "{key} is not set (profile: {expected})"),
            Deviation::ShouldBeCommented { key, value } => {
                write!(f, "{key} = {value} should be commented out")
            }
            Deviation::ExtraExtension { name } => {
                write!(f, "extension {name} is enabled but not in the profile")
            }
            Deviation::OverrideSetting {
                key,
                value,
                profile: Some(p),
            } => write!(f, "override: {key} = {value} (profile: {p})"),
            Deviation::OverrideSetting {
                key,
                value,
                profile: None,
            } => write!(f, "override: {key} = {value} (not in the profile)"),
            Deviation::OverrideExtension { name, on } => write!(
                f,
                "override: extension {name} {}",
                if *on { "on" } else { "off" }
            ),
        }
    }
}

/// Comparison key of an ini value: no quotes, `/` for `\`, lowercase, and
/// On/Yes/True = `1`, Off/No/False/None = empty.
pub fn normalize_value(v: &str) -> String {
    let v = v.trim().trim_matches('"').replace('\\', "/").to_lowercase();
    match v.as_str() {
        "on" | "yes" | "true" => "1".into(),
        "off" | "no" | "false" | "none" => String::new(),
        _ => v,
    }
}

/// Compares a parsed php.ini with the profile. `builtins` are the modules
/// compiled into the build (`php -n -m`, lowercase): they need no ini line.
pub fn compare(
    p: &Profile,
    layout: &Layout,
    install: &PhpInstall,
    ini: &Ini,
    builtins: &[String],
) -> Vec<Deviation> {
    let exp = expected_for(p, layout, install);
    let enabled = ini.extensions();
    let zend = ini.zend_extensions();
    let has_builtin = |n: &str| builtins.iter().any(|b| b == n);
    let mut out = Vec::new();

    for (name, file) in &exp.extensions {
        if !enabled.contains(file) && !has_builtin(name) && !has_builtin(file) {
            out.push(Deviation::MissingExtension { name: file.clone() });
        }
    }
    for z in &exp.zend {
        let module = format!("zend {z}");
        if !zend.contains(z) && !has_builtin(&module) && !has_builtin(z) {
            out.push(Deviation::MissingZendExtension { name: z.clone() });
        }
    }
    for z in &exp.zend_built_in {
        if zend.contains(z) {
            out.push(Deviation::BuiltInZendExtension { name: z.clone() });
        }
    }
    for (key, expected) in &exp.values {
        let found = ini.get(key);
        if found.map(normalize_value) != Some(normalize_value(expected)) {
            out.push(Deviation::ValueDiffers {
                key: key.clone(),
                expected: expected.clone(),
                found: found.map(str::to_string),
            });
        }
    }
    for key in &p.comment_out {
        if let Some(v) = ini.get(key) {
            out.push(Deviation::ShouldBeCommented {
                key: key.clone(),
                value: v.to_string(),
            });
        }
    }
    let known: Vec<&String> = exp.extensions.iter().map(|(_, f)| f).collect();
    for e in &enabled {
        if !known.contains(&e) {
            out.push(Deviation::ExtraExtension { name: e.clone() });
        }
    }
    out
}

/// Lists the modules compiled into a build.
pub trait ModuleProbe {
    fn builtins(&self, install: &PhpInstall) -> Result<Vec<String>>;
}

/// Runs `php.exe -n -m` (no php.ini, so only compiled-in modules show up).
pub struct PhpModuleProbe;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl ModuleProbe for PhpModuleProbe {
    fn builtins(&self, install: &PhpInstall) -> Result<Vec<String>> {
        let exe = install.exe();
        let out = Command::new(&exe)
            .args(["-n", "-m"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| Error::io(&exe, e))?;
        Ok(parse_modules(&String::from_utf8_lossy(&out.stdout)))
    }
}

/// Parses `php -m` output: one module per line, `[...]` headers skipped.
pub fn parse_modules(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('['))
        .map(str::to_lowercase)
        .collect()
}

/// Where a profile extension comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExtensionKind {
    /// `extension=` from the `extensions` list.
    Regular,
    /// `zend_extension=` (OPcache).
    Zend,
    /// A PECL extension (msgpack).
    Pecl,
}

/// State of one profile extension in one build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExtensionState {
    /// Enabled by a line in php.ini.
    Enabled,
    /// Compiled in: no php.ini line needed.
    BuiltIn,
    /// Compiled in, but php.ini still has a `zend_extension=` line for it.
    BuiltInWithLine,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtensionStatus {
    /// Name in the profile (`gd`).
    pub name: String,
    /// Name in php.ini for this version (`gd2` on 7.4).
    pub file: String,
    pub kind: ExtensionKind,
    pub state: ExtensionState,
}

/// One build against the profile, for the version card of the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildReport {
    pub ini: std::path::PathBuf,
    pub ini_exists: bool,
    /// Every extension of the profile, in profile order (regular, PECL, Zend).
    pub extensions: Vec<ExtensionStatus>,
    /// Enabled extensions the profile does not list.
    pub extra: Vec<String>,
    /// The other deviations (values, lines to comment out, php.ini missing).
    pub deviations: Vec<Deviation>,
}

impl BuildReport {
    /// True when nothing but extra extensions differs from the profile.
    pub fn in_profile(&self) -> bool {
        self.deviations.is_empty()
            && self
                .extensions
                .iter()
                .all(|e| matches!(e.state, ExtensionState::Enabled | ExtensionState::BuiltIn))
    }
}

/// Compares one build with the profile, extension by extension. Runs the
/// probe (`php -n -m`) once.
pub fn build_report(
    p: &Profile,
    layout: &Layout,
    install: &PhpInstall,
    probe: &dyn ModuleProbe,
) -> Result<BuildReport> {
    let path = install.ini();
    let text = match fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::io(&path, e)),
    };
    let builtins = probe.builtins(install)?;
    let parsed = ini::parse(text.as_deref().unwrap_or(""));
    Ok(report_from(
        p,
        layout,
        install,
        &parsed,
        text.is_some(),
        &builtins,
    ))
}

fn report_from(
    p: &Profile,
    layout: &Layout,
    install: &PhpInstall,
    ini: &Ini,
    ini_exists: bool,
    builtins: &[String],
) -> BuildReport {
    let exp = expected_for(p, layout, install);
    let enabled = ini.extensions();
    let zend = ini.zend_extensions();
    let has_builtin = |n: &str| builtins.iter().any(|b| b == n);
    let is_pecl = |n: &str| p.pecl.iter().any(|x| x.name.eq_ignore_ascii_case(n));
    let mut extensions = Vec::new();
    for (name, file) in &exp.extensions {
        let state = if enabled.contains(file) {
            ExtensionState::Enabled
        } else if has_builtin(name) || has_builtin(file) {
            ExtensionState::BuiltIn
        } else {
            ExtensionState::Missing
        };
        let kind = if is_pecl(name) {
            ExtensionKind::Pecl
        } else {
            ExtensionKind::Regular
        };
        extensions.push(ExtensionStatus {
            name: name.clone(),
            file: file.clone(),
            kind,
            state,
        });
    }
    for z in &exp.zend {
        let state = if zend.contains(z) {
            ExtensionState::Enabled
        } else if has_builtin(&format!("zend {z}")) || has_builtin(z) {
            ExtensionState::BuiltIn
        } else {
            ExtensionState::Missing
        };
        extensions.push(ExtensionStatus {
            name: z.clone(),
            file: z.clone(),
            kind: ExtensionKind::Zend,
            state,
        });
    }
    for z in &exp.zend_built_in {
        let state = if zend.contains(z) {
            ExtensionState::BuiltInWithLine
        } else {
            ExtensionState::BuiltIn
        };
        extensions.push(ExtensionStatus {
            name: z.clone(),
            file: z.clone(),
            kind: ExtensionKind::Zend,
            state,
        });
    }
    let (mut extra, mut deviations) = (Vec::new(), Vec::new());
    if !ini_exists {
        deviations.push(Deviation::IniMissing);
    } else {
        for d in compare(p, layout, install, ini, builtins) {
            match d {
                Deviation::ExtraExtension { name } => extra.push(name),
                Deviation::MissingExtension { .. }
                | Deviation::MissingZendExtension { .. }
                | Deviation::BuiltInZendExtension { .. } => {}
                other => deviations.push(other),
            }
        }
    }
    BuildReport {
        ini: install.ini(),
        ini_exists,
        extensions,
        extra,
        deviations,
    }
}

/// Reads the php.ini of a build and compares it with the profile.
pub fn check_install(
    p: &Profile,
    layout: &Layout,
    install: &PhpInstall,
    probe: &dyn ModuleProbe,
) -> Result<Vec<Deviation>> {
    let path = install.ini();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(vec![Deviation::IniMissing]);
        }
        Err(e) => return Err(Error::io(&path, e)),
    };
    let builtins = probe.builtins(install)?;
    Ok(compare(p, layout, install, &ini::parse(&text), &builtins))
}

#[cfg(test)]
mod tests;

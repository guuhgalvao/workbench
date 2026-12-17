//! Reads a file from outside: size and shape first, then every value. What
//! could run code, reach outside the root or take over a domain refuses the
//! whole file; what is only unknown or of another PC is left out, with a note.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::*;
use crate::error::{Error, Result};
use crate::setup::Item;
use crate::web::sites::{self, SitesFile};

/// Something the import says: `code` is translated by the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    pub code: &'static str,
    pub subject: String,
}

pub fn note(code: &'static str, subject: impl Into<String>) -> Note {
    Note {
        code,
        subject: subject.into(),
    }
}

pub(super) fn refuse(code: &'static str, subject: impl Into<String>) -> Error {
    let mut subject: String = subject.into();
    subject = subject
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    Error::Import { code, subject }
}

/// Reads at most [`MAX_BYTES`].
pub fn read_file(path: &Path) -> Result<(Document, Vec<Note>)> {
    let f = fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut bytes = Vec::new();
    f.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io(path, e))?;
    parse(&bytes)
}

/// The keys of an object that this version does not know are noted and taken
/// out.
fn keep(v: &mut Value, at: &str, known: &[&str], notes: &mut Vec<Note>) {
    let Some(o) = v.as_object_mut() else { return };
    let unknown: Vec<String> = o
        .keys()
        .filter(|k| !known.contains(&k.as_str()))
        .cloned()
        .collect();
    for k in unknown {
        o.remove(&k);
        let name: String = k.chars().filter(|c| !c.is_control()).take(40).collect();
        notes.push(note("import-unknown-key", format!("{at}{name}")));
    }
}

fn keep_in(v: &mut Value, key: &str, at: &str, known: &[&str], notes: &mut Vec<Note>) {
    if let Some(x) = v.get_mut(key) {
        keep(x, at, known, notes);
    }
}

fn keep_each(v: &mut Value, key: &str, at: &str, known: &[&str], notes: &mut Vec<Note>) {
    if let Some(o) = v.get_mut(key).and_then(Value::as_object_mut) {
        for x in o.values_mut() {
            keep(x, at, known, notes);
        }
    }
}

fn unknown_keys(v: &mut Value, notes: &mut Vec<Note>) {
    keep(
        v,
        "",
        &[
            "format",
            "version",
            "exportedBy",
            "exportedAt",
            "tools",
            "php",
            "sites",
            "app",
            "integration",
            "leftOut",
        ],
        notes,
    );
    keep_each(v, "tools", "tools.", &["versions", "active"], notes);
    keep_in(v, "php", "php.", &["profile", "overrides"], notes);
    if let Some(p) = v.get_mut("php") {
        keep_in(
            p,
            "profile",
            "php.profile.",
            &["extensions", "pecl", "settings", "commentOut"],
            notes,
        );
        keep_each(
            p,
            "overrides",
            "php.overrides.",
            &["extensions", "settings"],
            notes,
        );
    }
    keep_in(
        v,
        "sites",
        "sites.",
        &["schemaVersion", "roots", "sites", "hidden"],
        notes,
    );
    if let Some(s) = v.get_mut("sites") {
        keep_each(
            s,
            "sites",
            "sites.",
            &[
                "root",
                "domains",
                "php",
                "https",
                "clientMaxBodySize",
                "localhost",
                "listen",
            ],
            notes,
        );
    }
    keep_in(
        v,
        "integration",
        "integration.",
        &["userPath", "autostart", "shellHook"],
        notes,
    );
    let Some(app) = v.get_mut("app") else { return };
    keep(
        app,
        "app.",
        &[
            "accent",
            "language",
            "theme",
            "dashboard",
            "services",
            "web",
            "dns",
            "cleanup",
            "databases",
            "node",
        ],
        notes,
    );
    for (key, known) in [
        ("dashboard", &["order", "hidden"][..]),
        ("services", &["mysql", "mailpit", "nginx", "postgresql"]),
        (
            "web",
            &[
                "httpPort",
                "httpsPort",
                "phpPortBase",
                "phpChildren",
                "phpMaxRequests",
                "sharePortBase",
            ],
        ),
        ("dns", &["enabled", "address", "port"]),
        (
            "cleanup",
            &["roots", "exclude", "idleDays", "backupDays", "reminderGb"],
        ),
        ("databases", &["userPerDatabase"]),
        ("node", &["packageManager"]),
    ] {
        keep_in(app, key, &format!("app.{key}."), known, notes);
    }
    if let Some(s) = app.get_mut("services") {
        keep_in(
            s,
            "mysql",
            "app.services.mysql.",
            &["autostart", "port"],
            notes,
        );
        keep_in(
            s,
            "mailpit",
            "app.services.mailpit.",
            &["autostart", "smtpPort", "httpPort"],
            notes,
        );
        keep_in(s, "nginx", "app.services.nginx.", &["autostart"], notes);
        keep_in(
            s,
            "postgresql",
            "app.services.postgresql.",
            &["autostart", "port"],
            notes,
        );
    }
}

fn check_tools(d: &mut Document, notes: &mut Vec<Note>) -> Result<()> {
    let unknown: Vec<String> = d
        .tools
        .keys()
        .filter(|k| Item::parse(k).is_none())
        .cloned()
        .collect();
    for k in unknown {
        d.tools.remove(&k);
        let name: String = k.chars().filter(|c| !c.is_control()).take(40).collect();
        notes.push(note("import-unknown-key", format!("tools.{name}")));
    }
    for (name, t) in &d.tools {
        if t.versions.len() > MAX_LIST {
            return Err(refuse("import-too-large", name.clone()));
        }
        if let Some(v) = t
            .versions
            .iter()
            .chain(&t.active)
            .find(|v| !valid_version(v))
        {
            return Err(refuse("import-bad-value", format!("{name} {v}")));
        }
    }
    Ok(())
}

fn check_settings<'a>(map: impl Iterator<Item = (&'a String, &'a String)>) -> Result<()> {
    for (n, (k, v)) in map.enumerate() {
        if n >= MAX_LIST {
            return Err(refuse("import-too-large", "settings"));
        }
        if !safe_setting(k, v) {
            return Err(refuse("import-profile-refused", k.clone()));
        }
    }
    Ok(())
}

fn check_php(p: &PhpPart) -> Result<()> {
    let profile = &p.profile;
    if profile.extensions.len() > MAX_LIST
        || profile.comment_out.len() > MAX_LIST
        || profile.pecl.len() > MAX_LIST
        || p.overrides.len() > MAX_LIST
    {
        return Err(refuse("import-too-large", "php"));
    }
    if let Some(e) = profile.extensions.iter().find(|e| !valid_extension(e)) {
        return Err(refuse("import-profile-refused", e.clone()));
    }
    if let Some(k) = profile.comment_out.iter().find(|k| !valid_key(k)) {
        return Err(refuse("import-profile-refused", k.clone()));
    }
    if let Some(x) = profile
        .pecl
        .iter()
        .find(|x| !valid_extension(&x.name) || !valid_pecl_version(&x.version))
    {
        return Err(refuse("import-profile-refused", x.name.clone()));
    }
    check_settings(profile.settings.iter())?;
    for (line, o) in &p.overrides {
        if !line
            .split_once('.')
            .is_some_and(|(a, b)| a.parse::<u16>().is_ok() && b.parse::<u16>().is_ok())
        {
            return Err(refuse("import-bad-value", format!("php.overrides {line}")));
        }
        if let Some(e) = o.extensions.keys().find(|e| !valid_extension(e)) {
            return Err(refuse("import-profile-refused", e.clone()));
        }
        check_settings(o.settings.iter())?;
    }
    Ok(())
}

/// Only the shape: the folders are checked against the root that imports.
fn check_sites(f: &SitesFile) -> Result<()> {
    if f.sites.len() > MAX_SITES || f.hidden.len() > MAX_SITES || f.roots.len() > MAX_LIST {
        return Err(refuse("import-too-large", "sites"));
    }
    if let Some(n) = f.sites.keys().chain(&f.hidden).find(|n| !safe_site_name(n)) {
        return Err(refuse("import-bad-value", format!("site {n}")));
    }
    for (name, e) in &f.sites {
        let long = e.domains.as_ref().is_some_and(|d| d.len() > 20) || e.listen.len() > 20;
        if long {
            return Err(refuse("import-too-large", name.clone()));
        }
        if let Some(d) = e
            .domains
            .iter()
            .flatten()
            .find(|d| d.len() > 100 || !sites::valid_domain(d))
        {
            return Err(refuse("import-bad-value", format!("domain {d}")));
        }
        // The folder is replaced by a safe one: this checks the rest.
        let mut e = e.clone();
        e.root = None;
        let one = SitesFile {
            sites: [(name.clone(), e)].into(),
            ..SitesFile::default()
        };
        sites::validate(&one).map_err(|x| refuse("import-bad-value", x.to_string()))?;
    }
    Ok(())
}

/// The `php` part read straight from the text: a `Value` would lose the order
/// of the settings, which is the one of the php.ini.
#[derive(Deserialize)]
struct Ordered {
    #[serde(default)]
    php: PhpPart,
}

/// The whole file, or why not.
pub fn parse(bytes: &[u8]) -> Result<(Document, Vec<Note>)> {
    if bytes.len() > MAX_BYTES {
        return Err(refuse("import-too-large", "1 MB"));
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut v: Value =
        serde_json::from_slice(bytes).map_err(|e| refuse("import-not-settings", e.to_string()))?;
    if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(refuse("import-not-settings", "format"));
    }
    match v.get("version").and_then(Value::as_u64) {
        Some(n) if n > u64::from(FORMAT_VERSION) => {
            return Err(refuse("import-newer", n.to_string()));
        }
        Some(n) if n >= 1 => {}
        _ => return Err(refuse("import-not-settings", "version")),
    }
    let mut notes = Vec::new();
    unknown_keys(&mut v, &mut notes);
    // `sites.json` always has its schema version; a hand written file may not.
    if let Some(s) = v.get_mut("sites").and_then(Value::as_object_mut) {
        s.entry("schemaVersion").or_insert(1.into());
    }
    let mut d: Document =
        serde_json::from_value(v).map_err(|e| refuse("import-not-settings", e.to_string()))?;
    d.php = serde_json::from_slice::<Ordered>(bytes)
        .map_err(|e| refuse("import-not-settings", e.to_string()))?
        .php;
    check_tools(&mut d, &mut notes)?;
    check_php(&d.php)?;
    check_sites(&d.sites)?;
    super::check_app(&d.app)?;
    Ok((d, notes))
}

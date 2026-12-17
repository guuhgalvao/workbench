//! Importing: a plan with diffs, parts to choose and conflicts that keep what
//! is here unless asked. Nothing is removed; what changes is backed up in
//! `data\backup\<ts>-import`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::*;
use crate::appsettings::{self, AppSettings, Dns};
use crate::db::mysql_data;
use crate::error::{Error, Result};
use crate::install::download::{self, Fetcher, Trash};
use crate::layout::Layout;
use crate::php::catalog::{self, Refresh};
use crate::php::profile::{self, Pecl, Profile};
use crate::php::profile_edit::{self, Level};
use crate::php::{self, discovery, overrides};
use crate::platform::vcredist;
use crate::root;
use crate::setup::{self, Item};
use crate::tools::{self, Tool};
use crate::util::semver::Version;
use crate::util::textdiff::{self, Hunk};
use crate::web::sites::{self, SitesFile};

/// How old a catalog on disk may be.
const CATALOG_AGE: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Tools,
    Php,
    Sites,
    App,
    Integration,
}

impl Part {
    pub const ALL: [Part; 5] = [
        Part::Tools,
        Part::Php,
        Part::Sites,
        Part::App,
        Part::Integration,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Part::Tools => "tools",
            Part::Php => "php",
            Part::Sites => "sites",
            Part::App => "app",
            Part::Integration => "integration",
        }
    }

    pub fn parse(s: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.key() == s)
    }
}

/// What the person chose.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choices {
    /// Empty: all of them.
    pub parts: BTreeSet<Part>,
    /// The conflicts to take from the file (their `id`).
    pub replace: BTreeSet<String>,
}

impl Choices {
    pub fn has(&self, p: Part) -> bool {
        self.parts.is_empty() || self.parts.contains(&p)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    /// Already here.
    Keep,
    /// Not in the catalog.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStep {
    pub item: Item,
    /// The version in the file.
    pub asked: String,
    /// The one of this PC or of the catalog.
    pub version: Option<String>,
    /// The folder name.
    pub name: Option<String>,
    pub action: Action,
    /// Make it the active one.
    pub activate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflict {
    pub id: String,
    pub here: String,
    pub there: String,
    /// The file wins.
    pub replace: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileChange {
    /// Relative to the root.
    pub name: String,
    pub hunks: Vec<Hunk>,
    #[serde(skip)]
    pub path: PathBuf,
    #[serde(skip)]
    pub before: Option<String>,
    #[serde(skip)]
    pub after: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    /// A root that was never configured: the file is taken as it is.
    pub fresh: bool,
    pub parts: BTreeSet<Part>,
    pub tools: Vec<ToolStep>,
    pub files: Vec<FileChange>,
    pub overrides: Vec<overrides::OverrideChange>,
    pub conflicts: Vec<Conflict>,
    pub notes: Vec<Note>,
    pub integration: Integration,
    pub effects: Effects,
    /// MySQL and PostgreSQL that will be here without a data folder: the
    /// import makes it with the password of the databases (never in the
    /// file), as "Começar do zero" does.
    pub databases: Vec<Item>,
}

impl ImportPlan {
    /// The password of the databases is asked for.
    pub fn needs_password(&self) -> bool {
        !self.databases.is_empty()
    }
}

/// The data folder of the server of `t` is there.
pub(super) fn has_data(layout: &Layout, t: &ToolStep) -> bool {
    match t.item {
        Item::Mysql => layout.mysql_data_dir(tools::mysql::SERIES).exists(),
        _ => match t
            .version
            .as_deref()
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
        {
            Some(major) => layout.postgres_data_dir(major).exists(),
            None => fs::read_dir(layout.data_dir().join("postgresql"))
                .is_ok_and(|mut d| d.any(|e| e.is_ok_and(|e| e.path().is_dir()))),
        },
    }
}

/// What has to read the new files after applying.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Effects {
    /// Nginx and the PHP groups (sites or ports).
    pub web: bool,
    pub dns: bool,
    /// Services whose port changed.
    pub restart: Vec<&'static str>,
}

impl ImportPlan {
    pub fn is_noop(&self) -> bool {
        self.files.is_empty()
            && self.overrides.is_empty()
            && self
                .tools
                .iter()
                .all(|t| t.action != Action::Install && !t.activate)
            && !self.integration.user_path
            && !self.integration.autostart
    }
}

// ------------------------------------------------------------------ settings of the app

const PORTS: [&str; 7] = [
    "services.mysql.port",
    "services.postgresql.port",
    "services.mailpit.smtpPort",
    "services.mailpit.httpPort",
    "web.httpPort",
    "web.httpsPort",
    "dns.port",
];

/// Checks the values of the `app` part that are there.
pub fn check_app(app: &Map<String, Value>) -> Result<()> {
    let bad = |what: &str| refuse("import-bad-value", format!("app.{what}"));
    let mut all = app.clone();
    all.insert("schemaVersion".into(), 1.into());
    let s: AppSettings =
        serde_json::from_value(Value::Object(all)).map_err(|e| bad(&e.to_string()))?;
    let language =
        s.language == appsettings::SYSTEM_LANGUAGE || matches!(s.language.as_str(), "pt-BR" | "en");
    if !language {
        return Err(bad("language"));
    }
    if s.dashboard.order.len() + s.dashboard.hidden.len() > MAX_LIST
        || s.dashboard
            .order
            .iter()
            .chain(&s.dashboard.hidden)
            .any(|id| id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    {
        return Err(bad("dashboard"));
    }
    let paths = s.cleanup.roots.len() + s.cleanup.exclude.as_ref().map_or(0, Vec::len);
    if paths > MAX_LIST {
        return Err(bad("cleanup"));
    }
    for (path, low, high) in [
        ("web.phpChildren", 1, 32),
        ("web.phpMaxRequests", 1, 100_000),
        ("web.phpPortBase", 1024, 60_000),
        ("web.sharePortBase", 1024, 65_000),
        ("cleanup.idleDays", 0, 3650),
        ("cleanup.backupDays", 1, 3650),
        ("cleanup.reminderGb", 0, 100_000),
    ] {
        if let Some(v) = lookup(app, path)
            && !v.as_u64().is_some_and(|n| (low..=high).contains(&n))
        {
            return Err(bad(path));
        }
    }
    for path in PORTS {
        if let Some(v) = lookup(app, path)
            && !v
                .as_u64()
                .is_some_and(|n| matches!(n, 53 | 80 | 443) || (1024..=65535).contains(&n))
        {
            return Err(bad(path));
        }
    }
    // The DNS of the file stays on IPv4 loopback.
    if let Some(a) = lookup(app, "dns.address")
        && !a
            .as_str()
            .and_then(|a| a.parse::<std::net::Ipv4Addr>().ok())
            .is_some_and(|a| a.is_loopback())
    {
        return Err(bad("dns.address"));
    }
    Dns {
        port: s.dns.port,
        address: s.dns.address.clone(),
        enabled: s.dns.enabled,
    }
    .socket_addr()
    .map_err(|e| bad(&e.to_string()))?;
    Ok(())
}

/// The services listening on `127.0.0.1` cannot share a port.
fn check_ports(s: &AppSettings) -> Result<()> {
    let ports = [
        s.services.mysql.port,
        s.services.postgresql.port,
        s.services.mailpit.smtp_port,
        s.services.mailpit.http_port,
        s.web.http_port,
        s.web.https_port,
        s.web.share_port_base,
    ];
    let mut seen = BTreeSet::new();
    match ports.iter().find(|p| !seen.insert(**p)) {
        Some(p) => Err(refuse("import-bad-value", format!("port {p} twice"))),
        None => Ok(()),
    }
}

fn lookup<'a>(map: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let first = map.get(parts.next()?)?;
    parts.try_fold(first, |v, k| v.get(k))
}

/// Sets (`Some`) or takes out (`None`) the value at a dotted path.
fn set_at(map: &mut Map<String, Value>, path: &str, value: Option<Value>) {
    match path.split_once('.') {
        Some((head, rest)) => {
            if let Some(Value::Object(inner)) = map.get_mut(head) {
                set_at(inner, rest, value);
            }
        }
        None => match value {
            Some(v) => {
                map.insert(path.into(), v);
            }
            None => {
                map.remove(path);
            }
        },
    }
}

fn merge(into: &mut Map<String, Value>, from: &Map<String, Value>) {
    for (k, v) in from {
        match (into.get_mut(k), v) {
            (Some(Value::Object(a)), Value::Object(b)) => merge(a, b),
            _ => {
                into.insert(k.clone(), v.clone());
            }
        }
    }
}

// ------------------------------------------------------------------ plan

fn json_error(path: &Path) -> impl FnOnce(serde_json::Error) -> Error + use<> {
    let path = path.to_path_buf();
    move |source| Error::Json { path, source }
}

fn read_text(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn file_change(
    layout: &Layout,
    path: PathBuf,
    before: Option<String>,
    after: String,
) -> FileChange {
    FileChange {
        name: path
            .strip_prefix(&layout.root)
            .unwrap_or(&path)
            .display()
            .to_string(),
        hunks: textdiff::hunks(before.as_deref().unwrap_or(""), &after, 3),
        path,
        before,
        after,
    }
}

fn step(item: Item, asked: &str, version: String, name: String, action: Action) -> ToolStep {
    ToolStep {
        item,
        asked: asked.into(),
        version: Some(version),
        name: Some(name),
        action,
        activate: false,
    }
}

fn skipped(item: Item, asked: &str) -> ToolStep {
    ToolStep {
        item,
        asked: asked.into(),
        version: None,
        name: None,
        action: Action::Skip,
        activate: false,
    }
}

struct Planner<'a> {
    layout: &'a Layout,
    doc: &'a Document,
    choices: &'a Choices,
    fresh: bool,
    notes: Vec<Note>,
    conflicts: Vec<Conflict>,
    effects: Effects,
    /// What the file changes in the profile, and the new one: those items
    /// leave the adjustments of each build (the profile prevails).
    profile_change: Option<(Vec<overrides::Item>, Profile)>,
}

impl Planner<'_> {
    /// True when the file wins.
    fn conflict(&mut self, id: String, here: String, there: String) -> bool {
        let replace = self.choices.replace.contains(&id);
        self.conflicts.push(Conflict {
            id,
            here,
            there,
            replace,
        });
        replace
    }

    fn replaced(&mut self, what: &str, asked: &str, version: &str) {
        if asked != version {
            self.notes.push(note(
                "import-version-replaced",
                format!("{what} {asked} → {version}"),
            ));
        }
    }

    fn php_versions(&mut self, asked: &[String], fetcher: &dyn Fetcher) -> Result<Vec<ToolStep>> {
        let found = discovery::discover(self.layout)?;
        let mut cat = None;
        let mut out = Vec::new();
        for a in asked {
            if let Some(i) = found
                .installs
                .iter()
                .find(|i| i.build.version.to_string() == *a)
            {
                out.push(step(Item::Php, a, a.clone(), i.name.clone(), Action::Keep));
                continue;
            }
            let cat = cat.get_or_insert_with(|| {
                catalog::load(self.layout, fetcher, Refresh::IfOlder(CATALOG_AGE))
            });
            let Ok(c) = cat else {
                self.notes.push(note("import-catalog-unavailable", "php"));
                out.push(skipped(Item::Php, a));
                continue;
            };
            let installable = || c.releases.iter().filter(|r| r.installable());
            let line: Vec<&str> = a.split('.').take(2).collect();
            let release = installable()
                .find(|r| r.version.to_string() == *a)
                .or_else(|| {
                    installable()
                        .filter(|r| r.version.matches(&line.join(".")))
                        .max_by(|x, y| x.version.cmp(&y.version))
                });
            let Some(r) = release else {
                self.notes
                    .push(note("import-version-missing", format!("php {a}")));
                out.push(skipped(Item::Php, a));
                continue;
            };
            let version = r.version.to_string();
            self.replaced("php", a, &version);
            let action = if found.installs.iter().any(|i| i.name == r.name) {
                Action::Keep
            } else {
                Action::Install
            };
            out.push(step(Item::Php, a, version, r.name.clone(), action));
        }
        Ok(out)
    }

    fn tool_versions(
        &mut self,
        item: Item,
        tool: Tool,
        asked: &[String],
        fetcher: &dyn Fetcher,
    ) -> Result<Vec<ToolStep>> {
        let found = tools::discover(self.layout, tool)?;
        let single = tool.spec().hooks.single_version();
        let mut cat = None;
        let mut out = Vec::new();
        for a in asked {
            if let Some(i) = found
                .installs
                .iter()
                .find(|i| i.version.to_string() == *a)
                .or_else(|| found.installs.first().filter(|_| single))
            {
                let version = i.version.to_string();
                out.push(step(item, a, version, i.name.clone(), Action::Keep));
                continue;
            }
            let cat = cat.get_or_insert_with(|| {
                tools::load_catalog(self.layout, tool, fetcher, Refresh::IfOlder(CATALOG_AGE))
            });
            let Ok(c) = cat else {
                self.notes
                    .push(note("import-catalog-unavailable", item.key()));
                out.push(skipped(item, a));
                continue;
            };
            let v = Version::parse_with_update(a)
                .or_else(|| Version::parse_short(a))
                .or_else(|| Version::parse(a));
            let release = c
                .releases
                .iter()
                .find(|r| r.version.to_string() == *a)
                .or_else(|| {
                    let v = v?;
                    c.releases.iter().find(|r| {
                        r.channel != tools::Channel::Mainline && tool.same_line(&r.version, &v)
                    })
                });
            let Some(r) = release else {
                self.notes.push(note(
                    "import-version-missing",
                    format!("{} {a}", item.key()),
                ));
                out.push(skipped(item, a));
                continue;
            };
            let version = r.version.to_string();
            self.replaced(item.key(), a, &version);
            let action = if found.installs.iter().any(|i| i.name == r.name) {
                Action::Keep
            } else {
                Action::Install
            };
            out.push(step(item, a, version, r.name.clone(), action));
        }
        Ok(out)
    }

    /// The folder and version the junction points to.
    fn active(&self, item: Item) -> Result<Option<(String, String)>> {
        Ok(match item.tool() {
            Some(tool) => {
                let found = tools::discover(self.layout, tool)?;
                tools::active(self.layout, &found)?
                    .install()
                    .map(|i| (i.name.clone(), i.version.to_string()))
            }
            None => {
                let found = discovery::discover(self.layout)?;
                php::active(self.layout, &found)?
                    .install()
                    .map(|i| (i.name.clone(), i.build.version.to_string()))
            }
        })
    }

    fn tools(&mut self, fetcher: &dyn Fetcher) -> Result<Vec<ToolStep>> {
        let doc = self.doc;
        let mut all: Vec<ToolStep> = Vec::new();
        for item in Item::ALL {
            let Some(t) = doc.tools.get(item.key()) else {
                continue;
            };
            if item == Item::Postgis {
                let here = tools::discover(self.layout, Tool::Postgres)?
                    .installs
                    .iter()
                    .any(|i| tools::postgis::read_record(&i.dir).is_some());
                all.push(ToolStep {
                    item,
                    asked: String::new(),
                    version: None,
                    name: None,
                    action: if here { Action::Keep } else { Action::Install },
                    activate: false,
                });
                continue;
            }
            let mut asked = t.versions.clone();
            if let Some(a) = &t.active
                && !asked.contains(a)
            {
                asked.push(a.clone());
            }
            let mut steps = match item.tool() {
                Some(tool) => self.tool_versions(item, tool, &asked, fetcher)?,
                None => self.php_versions(&asked, fetcher)?,
            };
            let wanted = t
                .active
                .as_ref()
                .and_then(|a| steps.iter().position(|s| &s.asked == a && s.name.is_some()));
            if let Some(n) = wanted {
                let name = steps[n].name.clone().unwrap_or_default();
                let version = steps[n].version.clone().unwrap_or_default();
                steps[n].activate = match self.active(item)? {
                    None => true,
                    Some((here, _)) if here == name => false,
                    Some((_, here)) => {
                        self.fresh || self.conflict(format!("active:{}", item.key()), here, version)
                    }
                };
            }
            // Two versions of the file may end up as one.
            for s in steps {
                match all
                    .iter_mut()
                    .find(|x| s.name.is_some() && x.item == s.item && x.name == s.name)
                {
                    Some(x) => x.activate |= s.activate,
                    None => all.push(s),
                }
            }
        }
        Ok(all)
    }

    fn profile(&mut self) -> Result<Option<FileChange>> {
        let part = &self.doc.php.profile;
        if *part == ProfilePart::default() {
            return Ok(None);
        }
        let path = self.layout.profile_path();
        let current = read_text(&path)?;
        let shipped = profile::parse(root::DEFAULT_PROFILE).map_err(json_error(&path))?;
        let base = match &current {
            Some(t) => profile::parse(t).map_err(json_error(&path))?,
            None => shipped.clone(),
        };
        // The address a PECL is downloaded from is never taken from the file.
        let pecl = |x: &PeclPart| -> Result<Pecl> {
            let known = base
                .pecl
                .iter()
                .chain(&shipped.pecl)
                .find(|k| k.name.eq_ignore_ascii_case(&x.name))
                .ok_or_else(|| refuse("import-profile-refused", x.name.clone()))?;
            Ok(Pecl {
                version: x.version.clone(),
                ..known.clone()
            })
        };
        let new = merged_profile(&base, part, self.fresh, &pecl)?;
        if let Some(i) = profile_edit::validate(&new, &[])
            .into_iter()
            .find(|i| i.level == Level::Error)
        {
            return Err(refuse("import-profile-refused", i.message));
        }
        if current.is_some() && new == base {
            return Ok(None);
        }
        if current.is_some() {
            self.profile_change = Some((overrides::changed_items(&base, &new), new.clone()));
        }
        let after = profile::to_text(&new);
        Ok(Some(file_change(self.layout, path, current, after)))
    }

    fn overrides(&mut self, tools: &[ToolStep]) -> Result<Vec<overrides::OverrideChange>> {
        let found = discovery::discover(self.layout)?;
        let mut out = Vec::new();
        let mut done = BTreeSet::new();
        for (line, part) in &self.doc.php.overrides {
            let of_line = |v: &str| v.starts_with(&format!("{line}."));
            let build = found
                .installs
                .iter()
                .find(|i| of_line(&i.build.version.to_string()))
                .map(|i| i.name.clone())
                .or_else(|| {
                    tools
                        .iter()
                        .filter(|s| s.item == Item::Php && s.action == Action::Install)
                        .find(|s| s.version.as_deref().is_some_and(of_line))
                        .and_then(|s| s.name.clone())
                });
            let Some(build) = build else {
                self.notes.push(note("import-override-later", line.clone()));
                continue;
            };
            // The checks of the profile, on this PC's one with these values: a
            // key of its `paths` is never taken from a file.
            let mut with = profile::load(&self.layout.profile_path())
                .or_else(|_| profile::parse(root::DEFAULT_PROFILE))
                .map_err(json_error(&self.layout.profile_path()))?;
            for (k, v) in &part.settings {
                with.settings.insert(k.clone(), v.clone());
            }
            if let Some(bad) = profile_edit::validate(&with, &[])
                .into_iter()
                .find(|i| i.level == Level::Error && part.settings.get(&i.key).is_some())
            {
                return Err(refuse("import-profile-refused", bad.key));
            }
            let change = overrides::plan_change(self.layout, &build, |o| {
                if let Some((changed, new)) = &self.profile_change {
                    overrides::drop_items(o, changed, new);
                }
                o.extensions
                    .extend(part.extensions.iter().map(|(k, v)| (k.clone(), *v)));
                for (k, v) in &part.settings {
                    o.settings.insert(k.clone(), v.clone());
                }
            })?;
            out.extend(change);
            done.insert(build);
        }
        if let Some((changed, new)) = &self.profile_change {
            let rest: Vec<String> = found
                .installs
                .iter()
                .map(|i| i.name.clone())
                .filter(|n| !done.contains(n))
                .collect();
            out.extend(overrides::plan_drop(self.layout, &rest, changed, new)?.0);
        }
        Ok(out)
    }

    fn sites(&mut self) -> Result<Option<FileChange>> {
        let part = &self.doc.sites;
        let path = self.layout.sites_path();
        let current = read_text(&path)?;
        let old = sites::load(self.layout)?;
        let mut new = old.clone();
        for r in &part.roots {
            match from_token(self.layout, r).filter(|_| !protected(r)) {
                Some(r) => {
                    if !new.roots.iter().any(|x| x.eq_ignore_ascii_case(&r)) {
                        new.roots.push(r);
                    }
                }
                None => self.notes.push(note("import-path-outside", r.clone())),
            }
        }
        for (name, e) in &part.sites {
            let mut e = e.clone();
            if let Some(r) = &e.root {
                match from_token(self.layout, r).filter(|_| !protected(r)) {
                    Some(r) => e.root = Some(r),
                    None => {
                        self.notes.push(note("import-path-outside", name.clone()));
                        continue;
                    }
                }
            }
            let replace = match new.sites.get(name) {
                None => true,
                Some(here) if *here == e => false,
                Some(here) => {
                    let show = |s: &sites::SiteEntry| serde_json::to_string(s).unwrap_or_default();
                    let (here, there) = (show(here), show(&e));
                    self.fresh || self.conflict(format!("site:{name}"), here, there)
                }
            };
            if replace {
                new.sites.insert(name.clone(), e);
            }
        }
        for h in &part.hidden {
            if !new.hidden.contains(h) {
                new.hidden.push(h.clone());
            }
        }
        if new == old {
            return Ok(None);
        }
        sites::validate(&new).map_err(|e| refuse("import-bad-value", e.to_string()))?;
        let after = crate::util::jsonfmt::to_text::<SitesFile>(&new).map_err(json_error(&path))?;
        self.effects.web = true;
        Ok(Some(file_change(self.layout, path, current, after)))
    }

    fn app(&mut self) -> Result<Vec<FileChange>> {
        if self.doc.app.is_empty() {
            return Ok(Vec::new());
        }
        let path = self.layout.settings_path();
        let current = read_text(&path)?;
        let old = appsettings::load(self.layout)?;
        let mut incoming = self.doc.app.clone();
        for key in ["cleanup.roots", "cleanup.exclude"] {
            let Some(Value::Array(list)) = lookup(&incoming, key).cloned() else {
                continue;
            };
            let mut kept = Vec::new();
            for v in list {
                let text = v.as_str().unwrap_or_default();
                let allowed = key != "cleanup.roots" || !protected(text);
                match from_token(self.layout, text).filter(|_| allowed) {
                    Some(p) => kept.push(Value::String(p)),
                    None => self.notes.push(note("import-path-outside", text)),
                }
            }
            set_at(&mut incoming, key, Some(kept.into()));
        }
        // The ports and the address of this PC stay, unless asked. These
        // parts are always written whole, so the value here is the effective
        // one, default or not.
        let mut effective = Map::new();
        for (key, value) in [
            ("services", serde_json::to_value(&old.services)),
            ("web", serde_json::to_value(&old.web)),
            ("dns", serde_json::to_value(&old.dns)),
        ] {
            effective.insert(key.into(), value.map_err(json_error(&path))?);
        }
        for key in PORTS.iter().copied().chain(["dns.address"]) {
            let (Some(there), Some(here)) = (lookup(&incoming, key), lookup(&effective, key))
            else {
                continue;
            };
            let (there, here) = (there.clone(), here.clone());
            if there != here
                && !self.fresh
                && !self.conflict(
                    format!("setting:{key}"),
                    here.to_string(),
                    there.to_string(),
                )
            {
                set_at(&mut incoming, key, None);
            }
        }
        let mut all = match serde_json::to_value(&old).map_err(json_error(&path))? {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        merge(&mut all, &incoming);
        let new: AppSettings = serde_json::from_value(Value::Object(all))
            .map_err(|e| refuse("import-bad-value", e.to_string()))?;
        check_ports(&new)?;
        if new == old {
            return Ok(Vec::new());
        }
        self.effects.web |= new.web != old.web;
        self.effects.dns = new.dns != old.dns;
        let (a, b) = (&old.services, &new.services);
        for (key, changed) in [
            ("mysql", a.mysql.port != b.mysql.port),
            ("postgresql", a.postgresql.port != b.postgresql.port),
            (
                "mailpit",
                a.mailpit.smtp_port != b.mailpit.smtp_port
                    || a.mailpit.http_port != b.mailpit.http_port,
            ),
        ] {
            if changed {
                self.effects.restart.push(key);
                self.notes.push(note("import-restart", key));
            }
        }
        let after = crate::util::jsonfmt::to_text(&new).map_err(json_error(&path))?;
        let mut changes = vec![file_change(self.layout, path, current, after)];
        // The server reads the port from `my.ini` when there is one.
        let ini = self.layout.mysql_ini();
        if b.mysql.port != a.mysql.port
            && let Some(before) = read_text(&ini)?
        {
            let config = mysql_data::plan_config(self.layout, Some(b.mysql.port))?;
            changes.push(file_change(self.layout, ini, Some(before), config.text));
        }
        Ok(changes)
    }
}

fn merged_profile(
    base: &Profile,
    part: &ProfilePart,
    fresh: bool,
    pecl: &dyn Fn(&PeclPart) -> Result<Pecl>,
) -> Result<Profile> {
    let mut new = base.clone();
    if fresh {
        new.extensions.clear();
        new.pecl.clear();
        new.settings = Default::default();
        new.comment_out.clear();
    }
    for e in &part.extensions {
        if !new.extensions.iter().any(|x| x.eq_ignore_ascii_case(e)) {
            new.extensions.push(e.clone());
        }
    }
    for x in &part.pecl {
        let p = pecl(x)?;
        match new
            .pecl
            .iter_mut()
            .find(|k| k.name.eq_ignore_ascii_case(&p.name))
        {
            Some(k) => k.version = p.version,
            None => new.pecl.push(p),
        }
    }
    for (k, v) in &part.settings {
        new.settings.insert(k.clone(), v.clone());
    }
    for k in &part.comment_out {
        if !new.comment_out.contains(k) && (fresh || !new.settings.contains_key(k)) {
            new.comment_out.push(k.clone());
        }
    }
    Ok(new)
}

/// What importing `doc` would do. Only the catalogs are read from outside.
pub fn plan_import(
    layout: &Layout,
    doc: &Document,
    notes: Vec<Note>,
    choices: &Choices,
    here: &Here,
    fetcher: &dyn Fetcher,
) -> Result<ImportPlan> {
    let mut p = Planner {
        layout,
        doc,
        choices,
        fresh: setup::needed(layout),
        notes,
        conflicts: Vec::new(),
        effects: Effects::default(),
        profile_change: None,
    };
    let tools = if choices.has(Part::Tools) {
        p.tools(fetcher)?
    } else {
        Vec::new()
    };
    let mut files = Vec::new();
    let mut overrides = Vec::new();
    if choices.has(Part::Php) {
        files.extend(p.profile()?);
        overrides = p.overrides(&tools)?;
    }
    if choices.has(Part::Sites) {
        files.extend(p.sites()?);
    }
    if choices.has(Part::App) {
        files.extend(p.app()?);
    }
    let mut integration = if choices.has(Part::Integration) {
        doc.integration.clone()
    } else {
        Integration::default()
    };
    // Switching the integrated root asks for its own ok, never an import.
    if here.other_root && (integration.user_path || integration.autostart) {
        integration.user_path = false;
        integration.autostart = false;
        p.notes.push(note("import-other-root", ""));
    }
    integration.user_path &= !here.integration.user_path;
    integration.autostart &= !here.integration.autostart;
    let installs_php = tools
        .iter()
        .any(|s| s.item == Item::Php && s.action == Action::Install);
    if installs_php && layout.is_real() && matches!(vcredist::installed_x64(), Ok(None)) {
        p.notes.push(note("import-vcredist", ""));
    }
    if files.iter().any(|f| f.path == layout.profile_path())
        && discovery::discover(layout).is_ok_and(|d| !d.installs.is_empty())
    {
        p.notes.push(note("import-php-ini", ""));
    }
    if !integration.shell_hook.is_empty() {
        p.notes.push(note("import-shell-hook", ""));
    }
    let databases = tools
        .iter()
        .filter(|t| {
            t.action != Action::Skip
                && matches!(t.item, Item::Mysql | Item::Postgresql)
                && !has_data(layout, t)
        })
        .map(|t| t.item)
        .collect();
    Ok(ImportPlan {
        fresh: p.fresh,
        parts: Part::ALL.into_iter().filter(|x| choices.has(*x)).collect(),
        databases,
        tools,
        files,
        overrides,
        conflicts: p.conflicts,
        notes: p.notes,
        integration,
        effects: p.effects,
    })
}

// ------------------------------------------------------------------ apply

/// What applying uses: [`setup::System`] on the real PC.
pub trait ImportHost {
    /// Folders, profile and `cacert.pem` of an empty root.
    fn prepare(&self) -> Result<()>;
    fn install(&self, item: Item, name: &str) -> Result<()>;
    fn activate(&self, item: Item, name: &str) -> Result<()>;
    fn integrate(&self) -> Result<()>;
    fn autostart(&self) -> Result<()>;
    fn trash(&self) -> &dyn Trash;
    /// Makes the data folders of `items`, starts their servers and gives
    /// `root` of a MySQL made here the password of the databases. Without
    /// a password (the CLI), nothing is made: `wb mysql|postgres init`.
    fn databases(&self, _items: &[Item]) -> Result<()> {
        Ok(())
    }
    /// Before step `done + 1` of `total`: an install or the databases.
    fn progress(&self, _step: setup::Step, _done: usize, _total: usize) {}
    fn cancelled(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    pub item: Item,
    pub version: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub backup_dir: Option<PathBuf>,
    pub installed: Vec<String>,
    pub failed: Vec<Failed>,
    pub cancelled: bool,
}

/// Applies a plan. A version that fails is reported and the rest goes on:
/// importing the same file again continues from there.
pub fn apply_import(
    layout: &Layout,
    plan: &ImportPlan,
    host: &dyn ImportHost,
) -> Result<ImportOutcome> {
    for f in &plan.files {
        if read_text(&f.path)? != f.before {
            return Err(Error::FileChanged {
                path: f.path.clone(),
            });
        }
    }
    if plan.fresh {
        host.prepare()?;
    }
    let mut out = ImportOutcome::default();
    if !plan.files.is_empty() || !plan.overrides.is_empty() {
        let dir = layout.new_backup_dir("import");
        fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        for f in &plan.files {
            if let Some(before) = &f.before {
                let copy = dir.join(f.path.file_name().unwrap_or_default());
                fs::write(&copy, before).map_err(|e| Error::io(&copy, e))?;
            }
        }
        for o in &plan.overrides {
            overrides::apply_change(o, host.trash(), &dir)?;
        }
        for f in &plan.files {
            if let Some(parent) = f.path.parent() {
                fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
            }
            download::write_replace(&f.path, f.after.as_bytes())?;
        }
        out.backup_dir = Some(dir);
    }
    // The installs, then one step for the databases.
    let total = plan
        .tools
        .iter()
        .filter(|s| s.action == Action::Install)
        .count()
        + usize::from(!plan.databases.is_empty());
    let mut done = 0;
    for s in &plan.tools {
        if host.cancelled() {
            out.cancelled = true;
            return Ok(out);
        }
        let name = s.name.clone().unwrap_or_default();
        let version = s.version.clone().unwrap_or_default();
        if s.action == Action::Install {
            host.progress(setup::Step::Install { item: s.item }, done, total);
            done += 1;
            if let Err(e) = host.install(s.item, &name) {
                out.failed.push(Failed {
                    item: s.item,
                    version,
                    message: e.to_string(),
                });
                continue;
            }
            out.installed
                .push(format!("{} {version}", s.item.key()).trim_end().to_string());
        }
        if s.activate
            && let Err(e) = host.activate(s.item, &name)
        {
            out.failed.push(Failed {
                item: s.item,
                version,
                message: e.to_string(),
            });
        }
    }
    if plan.integration.user_path {
        host.integrate()?;
    }
    if plan.integration.autostart {
        host.autostart()?;
    }
    // Only the servers that were installed: a failed download has no data
    // to make.
    let databases: Vec<Item> = plan
        .databases
        .iter()
        .copied()
        .filter(|i| !out.failed.iter().any(|f| f.item == *i))
        .collect();
    if !databases.is_empty() {
        if host.cancelled() {
            out.cancelled = true;
            return Ok(out);
        }
        host.progress(
            setup::Step::Database { item: databases[0] },
            total - 1,
            total,
        );
        if let Err(e) = host.databases(&databases) {
            out.failed.push(Failed {
                item: databases[0],
                version: String::new(),
                message: e.to_string(),
            });
        }
    }
    if plan.fresh && out.failed.is_empty() {
        setup::finish(layout)?;
    }
    Ok(out)
}

impl ImportHost for setup::System<'_> {
    fn prepare(&self) -> Result<()> {
        root::ensure_structure(self.layout)?;
        root::fetch_cacert(self.layout, &self.tools)?;
        Ok(())
    }

    fn install(&self, item: Item, name: &str) -> Result<()> {
        let l = self.layout;
        let age = Refresh::IfOlder(CATALOG_AGE);
        match item.tool() {
            Some(tool) if !tools::discover(l, tool)?.installs.is_empty() => {
                let c = tools::load_catalog(l, tool, self.tools.fetcher, age)?;
                let plan = tools::plan_install(l, &c, name)?;
                let ins = tools::ToolInstaller {
                    layout: l,
                    tools: self.installer_tools(),
                    runner: self.runner,
                };
                tools::install(&ins, &plan)?;
                Ok(())
            }
            None if item == Item::Php && !discovery::discover(l)?.installs.is_empty() => {
                let c = catalog::load(l, self.tools.fetcher, age)?;
                let plan = php::install::plan_install(l, &c, name)?;
                let ins = php::install::Installer {
                    layout: l,
                    tools: self.installer_tools(),
                    php: self.php,
                };
                php::install::install(&ins, &plan)?;
                Ok(())
            }
            // The first version of a tool: what "Começar do zero" does.
            _ => {
                let request = setup::Request {
                    picks: vec![setup::Pick {
                        item,
                        version: Some(name.to_string()),
                    }],
                    ..Default::default()
                };
                setup::Host::step(self, setup::Step::Install { item }, &request)
            }
        }
    }

    fn activate(&self, item: Item, name: &str) -> Result<()> {
        match item.tool() {
            Some(tool) => {
                tools::use_version(self.layout, tool, name)?;
            }
            None => {
                php::use_version(self.layout, name)?;
            }
        }
        Ok(())
    }

    fn integrate(&self) -> Result<()> {
        setup::Host::step(self, setup::Step::Integrate, &Default::default())
    }

    fn autostart(&self) -> Result<()> {
        setup::Host::step(self, setup::Step::Autostart, &Default::default())
    }

    fn trash(&self) -> &dyn Trash {
        self.tools.trash
    }

    /// The steps of the setup: the data folders, the servers, then the
    /// password of `root` on a MySQL made here.
    fn databases(&self, items: &[Item]) -> Result<()> {
        if self.password.is_none() {
            return Ok(());
        }
        let request = setup::Request {
            picks: items
                .iter()
                .map(|&item| setup::Pick {
                    item,
                    version: None,
                })
                .collect(),
            ..Default::default()
        };
        let mysql_made = items.contains(&Item::Mysql)
            && !self.layout.mysql_data_dir(tools::mysql::SERIES).exists();
        for &item in items {
            setup::Host::step(self, setup::Step::Database { item }, &request)?;
        }
        setup::Host::step(self, setup::Step::Services, &request)?;
        if mysql_made {
            setup::Host::step(self, setup::Step::MysqlRoot, &request)?;
        }
        Ok(())
    }
}

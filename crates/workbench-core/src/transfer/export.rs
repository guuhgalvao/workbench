//! Builds the file from the root. Read-only.

use std::fs;
use std::io::Write;
use std::path::Path;

use super::*;
use crate::appsettings;
use crate::error::{Error, Result};
use crate::integration;
use crate::integration::root_repair;
use crate::layout::Layout;
use crate::php::{self, discovery, overrides, profile};
use crate::platform::autostart::{self, Autostart};
use crate::platform::env::{self, EnvKey};
use crate::setup::Item;
use crate::shell::{self, ShellEnv};
use crate::tools;
use crate::util::semver::Version;
use crate::web::sites::{self, SitesFile};

fn count(left: &mut Vec<LeftOut>, kind: &str, n: usize) {
    if n == 0 {
        return;
    }
    match left.iter_mut().find(|l| l.kind == kind) {
        Some(l) => l.count += n,
        None => left.push(LeftOut {
            kind: kind.into(),
            count: n,
        }),
    }
}

fn tool_versions(layout: &Layout) -> Result<std::collections::BTreeMap<String, ToolVersions>> {
    let mut out = std::collections::BTreeMap::new();
    let found = discovery::discover(layout)?;
    let mut v = ToolVersions::default();
    for i in &found.installs {
        let s = i.build.version.to_string();
        if !v.versions.contains(&s) {
            v.versions.push(s);
        }
    }
    v.active = php::active(layout, &found)?
        .install()
        .map(|i| i.build.version.to_string());
    if !v.versions.is_empty() {
        out.insert(Item::Php.key().to_string(), v);
    }
    for item in Item::ALL {
        let Some(tool) = item.tool() else { continue };
        let found = tools::discover(layout, tool)?;
        let versions: Vec<String> = found
            .installs
            .iter()
            .map(|i| i.version.to_string())
            .filter(|s| valid_version(s))
            .collect();
        if versions.is_empty() {
            continue;
        }
        let active = tools::active(layout, &found)?
            .install()
            .map(|i: &tools::ToolInstall| Version::to_string(&i.version));
        out.insert(item.key().to_string(), ToolVersions { versions, active });
    }
    // PostGIS lives inside the active PostgreSQL.
    let pg = tools::discover(layout, tools::Tool::Postgres)?;
    if pg
        .installs
        .iter()
        .any(|i| tools::postgis::read_record(&i.dir).is_some())
    {
        out.insert(Item::Postgis.key().to_string(), ToolVersions::default());
    }
    Ok(out)
}

/// The settings that may travel, with `{root}` in place of the root.
fn settings_of(
    layout: &Layout,
    settings: &profile::OrderedMap,
    left: &mut Vec<LeftOut>,
) -> profile::OrderedMap {
    let mut out = profile::OrderedMap::default();
    let root = sites::slashes(&layout.root);
    for (k, v) in settings {
        let v = v
            .replace(&layout.root.display().to_string(), ROOT_TOKEN)
            .replace(&root, ROOT_TOKEN);
        if safe_setting(k, &v) {
            out.insert(k.clone(), v);
        } else {
            count(left, "profile-setting", 1);
        }
    }
    out
}

fn php_part(layout: &Layout, left: &mut Vec<LeftOut>) -> Result<PhpPart> {
    let path = layout.profile_path();
    if !path.is_file() {
        return Ok(PhpPart::default());
    }
    let p = profile::load(&path)?;
    let mut out = PhpPart {
        profile: ProfilePart {
            extensions: p
                .extensions
                .iter()
                .filter(|e| valid_extension(e))
                .cloned()
                .collect(),
            pecl: p
                .pecl
                .iter()
                .filter(|x| valid_extension(&x.name) && valid_pecl_version(&x.version))
                .map(|x| PeclPart {
                    name: x.name.clone(),
                    version: x.version.clone(),
                })
                .collect(),
            settings: settings_of(layout, &p.settings, left),
            comment_out: p
                .comment_out
                .iter()
                .filter(|k| valid_key(k))
                .cloned()
                .collect(),
        },
        ..PhpPart::default()
    };
    // Newest first: the override of the newest build of a line wins.
    for i in &discovery::discover(layout)?.installs {
        let line = format!("{}.{}", i.build.version.major, i.build.version.minor);
        if out.overrides.contains_key(&line) {
            continue;
        }
        let Some(o) = overrides::load(layout, &i.name)? else {
            continue;
        };
        let part = OverridePart {
            extensions: o
                .extensions
                .into_iter()
                .filter(|(e, _)| valid_extension(e))
                .collect(),
            settings: settings_of(layout, &o.settings, left),
        };
        out.overrides.insert(line, part);
    }
    Ok(out)
}

fn sites_part(layout: &Layout, left: &mut Vec<LeftOut>) -> Result<SitesFile> {
    // Without the file, the root in use is still `www`.
    let f = sites::load(layout)?;
    let mut out = SitesFile {
        hidden: f
            .hidden
            .iter()
            .filter(|n| safe_site_name(n))
            .cloned()
            .collect(),
        ..SitesFile::default()
    };
    for r in &f.roots {
        match to_token(layout, r).filter(|t| !protected(t)) {
            Some(t) => out.roots.push(t),
            None => count(left, "path-outside", 1),
        }
    }
    for (name, e) in &f.sites {
        let mut e = e.clone();
        if let Some(r) = &e.root {
            match to_token(layout, r).filter(|t| !protected(t)) {
                Some(t) => e.root = Some(t),
                None => {
                    count(left, "site-outside", 1);
                    continue;
                }
            }
        }
        if safe_site_name(name) {
            out.sites.insert(name.clone(), e);
        } else {
            count(left, "site-outside", 1);
        }
    }
    Ok(out)
}

/// Leaves out the values the import would refuse (a hand edited
/// `settings.json`): one at a time, so only that one goes.
fn drop_refused(map: &mut serde_json::Map<String, serde_json::Value>, left: &mut Vec<LeftOut>) {
    use serde_json::{Map, Value};
    let single = |k: &str, v: Value| {
        let mut one = Map::new();
        one.insert(k.into(), v);
        check_app(&one).is_ok()
    };
    let keys: Vec<String> = map.keys().cloned().collect();
    for k in keys {
        match map.get_mut(&k) {
            Some(Value::Object(inner)) => {
                let names: Vec<String> = inner.keys().cloned().collect();
                for n in names {
                    let mut part = Map::new();
                    part.insert(n.clone(), inner[&n].clone());
                    if !single(&k, part.into()) {
                        inner.remove(&n);
                        count(left, "app-setting", 1);
                    }
                }
            }
            Some(v) if !single(&k, v.clone()) => {
                map.remove(&k);
                count(left, "app-setting", 1);
            }
            _ => {}
        }
    }
}

fn app_part(
    layout: &Layout,
    left: &mut Vec<LeftOut>,
) -> Result<serde_json::Map<String, serde_json::Value>> {
    let mut s = appsettings::load(layout)?;
    let mut inside = |paths: &[String]| -> Vec<String> {
        let kept: Vec<String> = paths.iter().filter_map(|p| to_token(layout, p)).collect();
        count(left, "path-outside", paths.len() - kept.len());
        kept
    };
    let mut roots = std::mem::take(&mut s.cleanup.roots);
    let before = roots.len();
    roots.retain(|r| to_token(layout, r).is_none_or(|t| !protected(&t)));
    let own = before - roots.len();
    s.cleanup.roots = inside(&roots);
    s.cleanup.exclude = s.cleanup.exclude.as_deref().map(&mut inside);
    let value = serde_json::to_value(&s).map_err(|source| Error::Json {
        path: layout.settings_path(),
        source,
    })?;
    let serde_json::Value::Object(mut map) = value else {
        return Ok(Default::default());
    };
    map.remove("schemaVersion");
    count(left, "path-outside", own);
    drop_refused(&mut map, left);
    Ok(map)
}

/// The file of this root. `integration` is what the caller reads of the
/// registry and of the PowerShell profiles.
pub fn export(
    layout: &Layout,
    integration: Integration,
    app_version: &str,
    now: &str,
) -> Result<Document> {
    let mut left = Vec::new();
    let tools = tool_versions(layout)?;
    let php = php_part(layout, &mut left)?;
    let sites = sites_part(layout, &mut left)?;
    let app = app_part(layout, &mut left)?;
    let extra = fs::read_dir(layout.root.join(r"etc\nginx\extra"))
        .map(|d| d.flatten().filter(|e| e.path().is_file()).count())
        .unwrap_or(0);
    count(&mut left, "nginx-extra", extra);
    left.push(LeftOut {
        kind: "secrets".into(),
        count: 0,
    });
    Ok(Document {
        format: FORMAT.into(),
        version: FORMAT_VERSION,
        exported_by: app_version.into(),
        exported_at: now.into(),
        tools,
        php,
        sites,
        app,
        integration,
        left_out: left,
    })
}

pub fn to_text(d: &Document) -> String {
    crate::util::jsonfmt::to_text(d).expect("a document always serializes")
}

/// Writes a new file: an existing one is never overwritten.
pub fn write_new(path: &Path, d: &Document) -> Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| Error::io(path, e))?;
    f.write_all(to_text(d).as_bytes())
        .map_err(|e| Error::io(path, e))
}

/// What is already done on this PC, so that an import only offers the rest.
#[derive(Debug, Clone, Default)]
pub struct Here {
    pub integration: Integration,
    /// The integrated root is another one (its `bin\wb` comes in the PATH).
    pub other_root: bool,
}

pub fn read_here(layout: &Layout, user: &EnvKey, run_key: &EnvKey) -> Here {
    let integration = read_integration(layout, user, run_key, None);
    let ours = layout.wb_dir().display().to_string();
    let entries = env::read_path(user)
        .map(|v| v.entries())
        .unwrap_or_default();
    let other_path = entries
        .iter()
        .map(|e| e.trim().trim_end_matches('\\'))
        .find(|dir| {
            dir.to_ascii_lowercase().ends_with(r"\bin\wb")
                && Path::new(dir).join("wb.exe").is_file()
        })
        .is_some_and(|first| !first.eq_ignore_ascii_case(&ours));
    // Like the PATH: it counts only when that executable exists. The value
    // left by this root before it was moved is not another root.
    let moved_from = root_repair::status(layout, &root_repair::Identity::current());
    let other_run = match autostart::status(run_key, &layout.workbench_exe()) {
        Ok(Autostart::Other { command }) => {
            let exe = root_repair::run_exe(&command);
            exe.is_file()
                && moved_from.from().is_none_or(|old| {
                    root_repair::rebase_path(&exe, old, &layout.root).is_none()
                        || matches!(moved_from, root_repair::Status::Copied { .. })
                })
        }
        _ => false,
    };
    Here {
        other_root: other_path || other_run,
        integration,
    }
}

/// What this PC has integrated, read from the user registry and the
/// PowerShell profiles. A test root without them reads nothing.
pub fn read_integration(
    layout: &Layout,
    user: &EnvKey,
    run_key: &EnvKey,
    shell_env: Option<&ShellEnv>,
) -> Integration {
    let bin = layout.wb_dir().display().to_string();
    let user_path = integration::status(layout, user).is_ok_and(|s| {
        s.items
            .iter()
            .any(|i| i.present && i.name.eq_ignore_ascii_case(&bin))
    });
    let autostart = matches!(
        autostart::status(run_key, &layout.workbench_exe()),
        Ok(Autostart::On)
    );
    let shell_hook = shell_env
        .and_then(|env| shell::hook_status(layout, env).ok())
        .map(|s| {
            s.hosts
                .iter()
                .filter(|h| h.installed)
                .map(|h| h.host.key().to_string())
                .collect()
        })
        .unwrap_or_default();
    Integration {
        user_path,
        autostart,
        shell_hook,
    }
}

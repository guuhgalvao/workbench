//! What the Composer screen and `wb composer info` show: the global
//! packages, the cache and the kinds and hosts of `auth.json` (never a
//! token or a password).

use std::fs;

use super::*;
use crate::php::remove::dir_size;

/// A package of `data\composer\composer.json` (`composer global require`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Global {
    pub name: String,
    pub constraint: String,
}

/// One credential of `auth.json`: the kind (`github-oauth`, `http-basic`…)
/// and the host it is for. The value is never read into this type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthEntry {
    pub kind: String,
    pub host: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposerInfo {
    pub standing: Standing,
    pub launchers: LauncherState,
    pub home: PathBuf,
    pub cache_dir: PathBuf,
    pub cache_bytes: u64,
    pub globals: Vec<Global>,
    /// The programs of `data\composer\vendor\bin` (`laravel`, `carbon`).
    pub bins: Vec<String>,
    pub auth: Vec<AuthEntry>,
    /// `data\composer\auth.json` exists (the file is never shown).
    pub auth_file: bool,
}

/// The packages of the global `composer.json`, by name.
pub fn globals(layout: &Layout) -> Vec<Global> {
    let path = layout.composer_home().join("composer.json");
    let Some(v) = fs::read_to_string(&path).ok().and_then(|t| {
        serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()
    }) else {
        return Vec::new();
    };
    let mut out: Vec<Global> = v
        .get("require")
        .and_then(|r| r.as_object())
        .map(|o| {
            o.iter()
                .map(|(name, c)| Global {
                    name: name.clone(),
                    constraint: c.as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The programs of `vendor\bin`, without the `.bat` twin.
pub fn bins(layout: &Layout) -> Vec<String> {
    let Ok(rd) = fs::read_dir(layout.composer_vendor_bin()) else {
        return Vec::new();
    };
    let mut out: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.to_ascii_lowercase().ends_with(".bat"))
        .collect();
    out.sort();
    out
}

/// The kinds and hosts of `auth.json`. Only the keys are read: the
/// values (tokens, passwords) are dropped as soon as they are parsed.
pub fn auth_entries(layout: &Layout) -> Vec<AuthEntry> {
    let path = layout.composer_home().join("auth.json");
    let Some(v) = fs::read_to_string(&path).ok().and_then(|t| {
        serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(top) = v.as_object() {
        for (kind, hosts) in top {
            if let Some(h) = hosts.as_object() {
                for host in h.keys() {
                    out.push(AuthEntry {
                        kind: kind.clone(),
                        host: host.clone(),
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.kind, &a.host).cmp(&(&b.kind, &b.host)));
    out
}

/// What the manifest says about the phar of the active version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Integrity {
    /// No active version, or the manifest has no hash for it.
    Unknown,
    /// The phar is the one that was verified.
    Ok,
    /// The phar is not the one that was verified (a `self-update`, or a
    /// change behind Workbench's back).
    Modified {
        version: String,
        found: String,
        expected: String,
    },
}

/// Compares the phar of `current` with the hash the manifest recorded when
/// the version was installed (or migrated). Reads one file.
pub fn verify_current(layout: &Layout) -> Result<Integrity> {
    let found = tools::discover(layout, Tool::Composer)?;
    let active = tools::active(layout, &found)?;
    let Some(i) = active.install() else {
        return Ok(Integrity::Unknown);
    };
    let download = Tool::Composer
        .downloads_dir(layout)
        .join(i.version.to_string())
        .join(SPEC.exe);
    let manifest = crate::install::download::Manifest::load(layout)?;
    let Some(entry) = manifest.get(layout, &download) else {
        return Ok(Integrity::Unknown);
    };
    let sha = crate::install::download::sha256_file(&i.exe())?;
    Ok(if sha == entry.sha256 {
        Integrity::Ok
    } else {
        Integrity::Modified {
            version: i.version.to_string(),
            found: sha,
            expected: entry.sha256.clone(),
        }
    })
}

/// Everything the screen shows (reads only).
pub fn info(layout: &Layout) -> Result<ComposerInfo> {
    let cache_dir = layout.composer_home().join("cache");
    let (cache_bytes, _) = dir_size(&cache_dir);
    Ok(ComposerInfo {
        standing: standing(layout)?,
        launchers: launcher_state(layout),
        home: layout.composer_home(),
        cache_dir,
        cache_bytes,
        globals: globals(layout),
        bins: bins(layout),
        auth: auth_entries(layout),
        auth_file: layout.composer_home().join("auth.json").is_file(),
    })
}

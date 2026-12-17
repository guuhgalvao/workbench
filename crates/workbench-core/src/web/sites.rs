//! The sites served by Nginx (phase 9): `etc\sites.json` is the source of
//! truth, edited by the window and by `wb site`.
//!
//! - **Automatic:** every folder of the `roots` (by default `www`) is a site
//!   `<folder>.test` (+ `*.<folder>.test`). Its document root is `public\`
//!   when there is one (Laravel and friends), the folder otherwise.
//! - **Adjusted:** an entry in `sites` with the name of an automatic site
//!   changes it (PHP version, HTTPS, domains, an extra `listen`…).
//! - **Manual:** an entry with a `root` is a site of its own (any folder).
//! - `hidden` leaves automatic sites out.
//! - **PHP:** `"active"` (the default: the target of `bin\php\current`) or a
//!   line `x.y`, resolved to the newest installed build of that line. Each
//!   line used by a site is a group of `php-cgi.exe` (see [`crate::web`]).
//! - **Domains:** only `.test` and `.localhost` (the local CA is limited to
//!   them), lowercase letters, digits, `-` and `_` (Laragon had two sites
//!   with `_`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;
use crate::php;
use crate::php::discovery::{self, Discovery, PhpInstall};
use crate::util::semver::{Range, Version};

mod laragon;

pub use laragon::*;

/// `etc\sites.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SitesFile {
    pub schema_version: u32,
    /// Folders whose subfolders are automatic sites, with forward slashes.
    #[serde(default)]
    pub roots: Vec<String>,
    /// Adjustments of automatic sites and manual sites, by name.
    #[serde(default)]
    pub sites: BTreeMap<String, SiteEntry>,
    /// Automatic sites left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
}

/// One entry of `sites` (every field optional: only what differs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteEntry {
    /// The document root of a manual site (an automatic site with a root
    /// becomes manual).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Replaces `<name>.test` (the `*.` of each domain is added).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domains: Option<Vec<String>>,
    /// `"active"` or `x.y`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub php: Option<String>,
    /// Default: true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub https: Option<bool>,
    /// `client_max_body_size` of the site (`50M`); the default is the global 2000M.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_max_body_size: Option<String>,
    /// `<name>.localhost` (and `*.<name>.localhost`): on by default since
    /// phase 10; `false` takes the alias out of this site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub localhost: Option<bool>,
    /// Extra listeners (Laragon's `127.0.0.1:8000` for the Android emulator).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listen: Vec<Listen>,
}

impl SiteEntry {
    pub fn is_empty(&self) -> bool {
        *self == SiteEntry::default()
    }
}

/// An extra listener of a site: its own `server` block on `address`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listen {
    /// `127.0.0.1:8000` (loopback only).
    pub address: String,
    #[serde(default)]
    pub https: bool,
    /// `default_server`: answers any name on that address.
    #[serde(default)]
    pub default: bool,
}

impl Default for SitesFile {
    fn default() -> Self {
        SitesFile {
            schema_version: 1,
            roots: Vec::new(),
            sites: BTreeMap::new(),
            hidden: Vec::new(),
        }
    }
}

/// Forward slashes, as written in `sites.json` and in the Nginx config.
pub fn slashes(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

/// Reads `etc\sites.json`. Without it: the root `www` and no entries.
pub fn load(layout: &Layout) -> Result<SitesFile> {
    let path = layout.sites_path();
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| Error::Json { path, source: e }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SitesFile {
            roots: vec![slashes(&layout.www_dir())],
            ..SitesFile::default()
        }),
        Err(e) => Err(Error::io(&path, e)),
    }
}

/// The file exists (the Diagnosis shows the Web group with it).
pub fn exists(layout: &Layout) -> bool {
    layout.sites_path().is_file()
}

/// Writes `etc\sites.json` (validated first), with the previous one in
/// `data\backup\<ts>-sites\`. Returns the backup folder, when there was a file.
pub fn save(layout: &Layout, f: &SitesFile) -> Result<Option<PathBuf>> {
    validate(f)?;
    let path = layout.sites_path();
    let mut backup = None;
    if path.is_file() {
        let dir = layout.new_backup_dir("sites");
        fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        fs::copy(&path, dir.join("sites.json")).map_err(|e| Error::io(&path, e))?;
        backup = Some(dir);
    }
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    let text = crate::util::jsonfmt::to_text(f).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    download::write_replace(&path, text.as_bytes())?;
    Ok(backup)
}

// ------------------------------------------------------------------ checks

fn site_err(name: &str, message: impl Into<String>) -> Error {
    Error::Site {
        name: name.to_string(),
        message: message.into(),
    }
}

/// A site name (and a domain label): lowercase letters, digits, `-`, `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// `x.test`, `a.b.test`, `x.localhost` or `localhost`.
pub fn valid_domain(d: &str) -> bool {
    if d == "localhost" {
        return true;
    }
    let Some(rest) = d
        .strip_suffix(".test")
        .or_else(|| d.strip_suffix(".localhost"))
    else {
        return false;
    };
    !rest.is_empty() && rest.split('.').all(valid_name)
}

/// A PHP choice: `active` or `x.y`.
pub fn valid_php(p: &str) -> bool {
    p == "active" || parse_line(p).is_some()
}

fn parse_line(p: &str) -> Option<(u16, u16)> {
    let (a, b) = p.split_once('.')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// `50M`, `2G`, `1024k`, `0`.
fn valid_size(s: &str) -> bool {
    let digits = s.trim_end_matches(['k', 'K', 'm', 'M', 'g', 'G']);
    !digits.is_empty() && digits.len() + 1 >= s.len() && digits.chars().all(|c| c.is_ascii_digit())
}

/// `127.0.0.1:8000` or `[::1]:8000`.
fn valid_address(a: &str) -> bool {
    let port = a
        .strip_prefix("127.0.0.1:")
        .or_else(|| a.strip_prefix("[::1]:"));
    port.and_then(|p| p.parse::<u16>().ok())
        .is_some_and(|p| p > 0)
}

/// Characters that would change the meaning of a path in the Nginx config.
fn safe_path(p: &str) -> bool {
    !p.chars()
        .any(|c| matches!(c, '"' | '$' | '{' | '}' | ';' | '\n' | '\r' | '\''))
}

/// Refuses what would make a broken or unsafe configuration.
pub fn validate(f: &SitesFile) -> Result<()> {
    for r in &f.roots {
        if !safe_path(r) || !Path::new(r).is_absolute() {
            return Err(site_err(
                r,
                "a root must be an absolute folder without \" $ { } ;",
            ));
        }
    }
    for (name, e) in &f.sites {
        if !valid_name(name) {
            return Err(site_err(
                name,
                "the name must have only lowercase letters, digits, - and _",
            ));
        }
        if let Some(r) = &e.root
            && (!safe_path(r) || !Path::new(r).is_absolute())
        {
            return Err(site_err(
                name,
                "the root must be an absolute folder without \" $ { } ;",
            ));
        }
        if let Some(ds) = &e.domains {
            if ds.is_empty() {
                return Err(site_err(name, "a site needs a domain"));
            }
            if let Some(d) = ds.iter().find(|d| !valid_domain(d)) {
                return Err(site_err(
                    name,
                    format!(
                        "{d}: only .test and .localhost domains (the local CA is limited to them)"
                    ),
                ));
            }
        }
        if let Some(p) = &e.php
            && !valid_php(p)
        {
            return Err(site_err(
                name,
                format!("PHP {p}: use active or a line like 8.4"),
            ));
        }
        if let Some(s) = &e.client_max_body_size
            && !valid_size(s)
        {
            return Err(site_err(
                name,
                format!("upload limit {s}: use a size like 50M or 2G"),
            ));
        }
        if let Some(l) = e.listen.iter().find(|l| !valid_address(&l.address)) {
            return Err(site_err(
                name,
                format!(
                    "listen {}: only 127.0.0.1:<port> or [::1]:<port>",
                    l.address
                ),
            ));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ sites

/// Where a site comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Auto,
    Manual,
}

/// The PHP build of a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SitePhp {
    /// `8.4`: the group (and its port).
    pub line: String,
    pub major: u16,
    pub minor: u16,
    /// `8.4.28`.
    pub version: String,
    /// The build folder.
    pub name: String,
    pub dir: PathBuf,
}

impl SitePhp {
    fn of(i: &PhpInstall) -> SitePhp {
        let v = i.build.version;
        SitePhp {
            line: v.minor_str(),
            major: v.major,
            minor: v.minor,
            version: v.release_str(),
            name: i.name.clone(),
            dir: i.dir.clone(),
        }
    }

    /// The `php-cgi.exe` of the build.
    pub fn cgi(&self) -> PathBuf {
        self.dir.join("php-cgi.exe")
    }
}

/// Why a site cannot be served as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum Problem {
    /// The folder does not exist.
    RootMissing,
    /// The PHP line is not installed (or no PHP at all).
    PhpMissing { php: String },
    /// Another site has the same domain (the first one keeps it).
    DomainDuplicate { domain: String, other: String },
    /// A folder whose name cannot be a domain (left out).
    BadName,
}

/// A site, resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub name: String,
    pub kind: Kind,
    /// The project folder (for an automatic site, the folder in the root).
    pub folder: PathBuf,
    /// The document root (`public\` when there is one).
    pub root: PathBuf,
    /// The domains (without the `*.`), the first is the main one.
    pub domains: Vec<String>,
    /// `active` or `x.y`, as chosen.
    pub php_choice: String,
    pub php: Option<SitePhp>,
    pub https: bool,
    pub client_max_body_size: Option<String>,
    pub listen: Vec<Listen>,
    /// `require.php` of the `composer.json` of the folder.
    pub composer_php: Option<String>,
    pub problems: Vec<Problem>,
}

impl Site {
    /// `https://<main domain>/` (or `http://` without HTTPS).
    pub fn url(&self) -> String {
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{}/", self.domains[0])
    }

    /// The site can be served (folder and PHP present).
    pub fn servable(&self) -> bool {
        !self
            .problems
            .iter()
            .any(|p| matches!(p, Problem::RootMissing | Problem::BadName))
    }
}

/// The `require.php` of `<folder>\composer.json`.
pub fn composer_php(folder: &Path) -> Option<String> {
    let t = fs::read_to_string(folder.join("composer.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    v.get("require")?.get("php")?.as_str().map(str::to_string)
}

/// The PHP builds a site can use: the active one and the newest of each line.
pub struct PhpChoices {
    pub active: Option<SitePhp>,
    pub lines: BTreeMap<String, SitePhp>,
}

impl PhpChoices {
    pub fn load(layout: &Layout) -> Result<PhpChoices> {
        let found = discovery::discover(layout)?;
        let active = php::active(layout, &found)?.install().map(SitePhp::of);
        Ok(PhpChoices::of(&found, active))
    }

    pub fn of(found: &Discovery, active: Option<SitePhp>) -> PhpChoices {
        let mut lines = BTreeMap::new();
        // `installs` is newest first: the first of each line wins.
        for i in found.installs.iter().filter(|i| i.build.is_supported()) {
            lines
                .entry(i.build.version.minor_str())
                .or_insert_with(|| SitePhp::of(i));
        }
        PhpChoices { active, lines }
    }

    pub fn resolve(&self, choice: &str) -> Option<SitePhp> {
        if choice == "active" {
            self.active.clone()
        } else {
            self.lines.get(choice).cloned()
        }
    }
}

/// The automatic sites of a root: its subfolders (no reparse points), by name.
fn scan_root(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .collect();
    out.sort_by_key(|a| a.0.to_ascii_lowercase());
    out
}

/// `public\` when the folder has one.
pub fn document_root(folder: &Path) -> PathBuf {
    let p = folder.join("public");
    if p.is_dir() { p } else { folder.to_path_buf() }
}

/// The favicon files looked for in the document root, in order, with their
/// media type. The vector and the larger sizes first: the window shows them
/// at 20 px on screens with scaling.
const FAVICONS: &[(&str, &str)] = &[
    ("favicon.svg", "image/svg+xml"),
    ("favicon.png", "image/png"),
    ("favicon-96x96.png", "image/png"),
    ("favicon-32x32.png", "image/png"),
    ("favicon.ico", "image/x-icon"),
    ("favicon.webp", "image/webp"),
    ("favicon.jpeg", "image/jpeg"),
    ("favicon.jpg", "image/jpeg"),
    ("favicon.gif", "image/gif"),
    ("favicon-16x16.png", "image/png"),
];

/// Larger files are not taken as a favicon.
pub const FAVICON_MAX: u64 = 512 * 1024;

/// The favicon of a site, read from its document root (only the files: the
/// site is not requested). Empty files (the `favicon.ico` of a new Laravel
/// project) and files over [`FAVICON_MAX`] are skipped. `None`: the window
/// keeps its own icon.
pub fn favicon(root: &Path) -> Option<(&'static str, Vec<u8>)> {
    FAVICONS.iter().find_map(|(name, mime)| {
        let path = root.join(name);
        let len = fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
        if len == 0 || len > FAVICON_MAX {
            return None;
        }
        let bytes = fs::read(&path).ok().filter(|b| !b.is_empty())?;
        Some((*mime, bytes))
    })
}

/// The favicon of a site as a `data:` URL for the window.
pub fn favicon_data_url(root: &Path) -> Option<String> {
    let (mime, bytes) = favicon(root)?;
    Some(format!("data:{mime};base64,{}", base64(&bytes)))
}

/// Standard base64 with padding (RFC 4648), for the `data:` URLs.
fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Resolves the file into the list of sites, sorted by name. The roots are
/// scanned in order; a name found in two roots keeps the first.
pub fn resolve(f: &SitesFile, php: &PhpChoices) -> Vec<Site> {
    let hidden: BTreeSet<&str> = f.hidden.iter().map(String::as_str).collect();
    let mut by_name: BTreeMap<String, Site> = BTreeMap::new();
    let mut bad: Vec<Site> = Vec::new();
    for root in &f.roots {
        for (folder_name, folder) in scan_root(Path::new(root)) {
            let name = folder_name.to_ascii_lowercase();
            if hidden.contains(name.as_str()) || by_name.contains_key(&name) {
                continue;
            }
            let mut s = site(&name, Kind::Auto, folder.clone(), document_root(&folder));
            if !valid_name(&name) {
                s.problems.push(Problem::BadName);
                bad.push(s);
                continue;
            }
            by_name.insert(name, s);
        }
    }
    for (name, e) in &f.sites {
        let entry = match (&e.root, by_name.get_mut(name)) {
            (Some(r), _) => {
                let root = PathBuf::from(r.replace('/', "\\"));
                let folder = if root
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("public"))
                {
                    root.parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| root.clone())
                } else {
                    root.clone()
                };
                by_name.insert(name.clone(), site(name, Kind::Manual, folder, root));
                by_name.get_mut(name).expect("inserted")
            }
            (None, Some(s)) => s,
            // An adjustment of an automatic site that is not there (any more).
            (None, None) => continue,
        };
        apply_entry(entry, e);
    }
    // Every site also answers on `<name>.localhost` (phase 10), unless its
    // entry says `"localhost": false`.
    for (name, s) in &mut by_name {
        if f.sites.get(name).and_then(|e| e.localhost) == Some(false) {
            continue;
        }
        let alias = format!("{name}.localhost");
        if !s.domains.contains(&alias) {
            s.domains.push(alias);
        }
    }
    let mut out: Vec<Site> = by_name.into_values().collect();
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for s in &mut out {
        s.php = php.resolve(&s.php_choice);
        if s.php.is_none() {
            s.problems.push(Problem::PhpMissing {
                php: s.php_choice.clone(),
            });
        }
        if !s.root.is_dir() {
            s.problems.push(Problem::RootMissing);
        }
        s.composer_php = composer_php(&s.folder);
        let mut kept = Vec::new();
        for d in std::mem::take(&mut s.domains) {
            match owner.get(&d) {
                Some(other) => s.problems.push(Problem::DomainDuplicate {
                    domain: d,
                    other: other.clone(),
                }),
                None => {
                    owner.insert(d.clone(), s.name.clone());
                    kept.push(d);
                }
            }
        }
        s.domains = kept;
    }
    // A site left without any domain cannot be served.
    out.retain(|s| !s.domains.is_empty());
    out.extend(bad);
    out
}

fn site(name: &str, kind: Kind, folder: PathBuf, root: PathBuf) -> Site {
    Site {
        name: name.to_string(),
        kind,
        folder,
        root,
        domains: vec![format!("{name}.test")],
        php_choice: "active".into(),
        php: None,
        https: true,
        client_max_body_size: None,
        listen: Vec::new(),
        composer_php: None,
        problems: Vec::new(),
    }
}

fn apply_entry(s: &mut Site, e: &SiteEntry) {
    if let Some(ds) = &e.domains {
        s.domains = ds.clone();
    }
    if let Some(p) = &e.php {
        s.php_choice = p.clone();
    }
    if let Some(h) = e.https {
        s.https = h;
    }
    s.client_max_body_size = e.client_max_body_size.clone();
    s.listen = e.listen.clone();
}

/// Loads and resolves the sites of this PC.
pub fn list(layout: &Layout) -> Result<Vec<Site>> {
    Ok(resolve(&load(layout)?, &PhpChoices::load(layout)?))
}

/// The PHP lines used by the servable sites (each is a group), sorted.
pub fn php_lines(sites: &[Site]) -> Vec<SitePhp> {
    let mut m: BTreeMap<String, SitePhp> = BTreeMap::new();
    for s in sites.iter().filter(|s| s.servable()) {
        if let Some(p) = &s.php {
            m.entry(p.line.clone()).or_insert_with(|| p.clone());
        }
    }
    m.into_values().collect()
}

/// A composer constraint (`^8.2`, `^7.4|^8.0`, `>=8.1`, `8.2.*`) as a range.
pub fn composer_range(c: &str) -> Option<Range> {
    let mut s = String::new();
    let mut prev = ' ';
    for ch in c.chars() {
        match ch {
            '|' if prev != '|' => s.push_str("||"),
            '|' => {}
            ',' => s.push(' '),
            '*' => s.push('x'),
            _ => s.push(ch),
        }
        prev = ch;
    }
    Range::parse(s.trim())
}

/// The names the `hosts` file must have: the `.test` domains of the
/// servable sites (`.localhost` resolves by itself in the browsers).
pub fn hosts_names(sites: &[Site]) -> Vec<String> {
    let set: BTreeSet<String> = sites
        .iter()
        .filter(|s| s.servable())
        .flat_map(|s| s.domains.iter())
        .filter(|d| d.ends_with(".test"))
        .cloned()
        .collect();
    set.into_iter().collect()
}

#[cfg(test)]
mod tests;

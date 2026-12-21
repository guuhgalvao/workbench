//! Settings of the app in `data\settings.json` (never `%APPDATA%`).
//!
//! - The accent color: the brand color of the icon (default) or the accent
//!   color of Windows.
//! - The services (phase 8): "Start with Workbench" and the ports of MySQL
//!   and Mailpit. Written only when they differ from the defaults.
//! - The DNS of the local domains (phase 10, [`Dns`]).
//! - The language and the theme of the interface (phase 17): written only
//!   when they differ from the defaults (the ones of Windows).
//! - The order and the hidden cards of the dashboard (phase 17,
//!   [`Dashboard`]): written only after "Personalizar" changes them.
//! - The update of Workbench itself (phase 24, [`Update`]): off by default.
//! - The areas in use (phase 25, [`features`]): written by the app once,
//!   from what is installed, then changed by the person and by an install.
//!
//! Keys of a newer version stay in the file (`appsettings/unknown.rs`).

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;

pub mod features;
mod unknown;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Accent {
    /// The brand color, taken from the gradient of the icon.
    #[default]
    Brand,
    /// The accent color of Windows (`UISettings`).
    System,
}

/// The language of the interface (phase 17): "system" (the one of Windows,
/// the default) or the tag of a catalog of the app (`pt-BR`, `en`). A
/// string and not an enum, so a file written by a newer Workbench, with a
/// language this one does not have, still reads (it falls back to Windows).
pub const SYSTEM_LANGUAGE: &str = "system";

fn system_language() -> String {
    SYSTEM_LANGUAGE.to_string()
}

fn is_system_language(l: &str) -> bool {
    l == SYSTEM_LANGUAGE
}

/// The theme of the window (phase 17).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    /// The theme of Windows (light or dark), followed live.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    fn is_default(&self) -> bool {
        *self == Theme::System
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub schema_version: u32,
    #[serde(default)]
    pub accent: Accent,
    #[serde(
        default = "system_language",
        skip_serializing_if = "is_system_language"
    )]
    pub language: String,
    #[serde(default, skip_serializing_if = "Theme::is_default")]
    pub theme: Theme,
    #[serde(default, skip_serializing_if = "Dashboard::is_default")]
    pub dashboard: Dashboard,
    #[serde(default, skip_serializing_if = "Services::is_default")]
    pub services: Services,
    #[serde(default, skip_serializing_if = "Web::is_default")]
    pub web: Web,
    #[serde(default, skip_serializing_if = "Dns::is_default")]
    pub dns: Dns,
    #[serde(default, skip_serializing_if = "Cleanup::is_default")]
    pub cleanup: Cleanup,
    #[serde(default, skip_serializing_if = "Databases::is_default")]
    pub databases: Databases,
    #[serde(default, skip_serializing_if = "NodeSettings::is_default")]
    pub node: NodeSettings,
    #[serde(default, skip_serializing_if = "Update::is_default")]
    pub update: Update,
    /// The areas in use (phase 25): area id → on. An area missing is on
    /// ([`features::Areas`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub features: BTreeMap<String, bool>,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            schema_version: 1,
            accent: Accent::Brand,
            language: system_language(),
            theme: Theme::System,
            dashboard: Dashboard::default(),
            services: Services::default(),
            web: Web::default(),
            dns: Dns::default(),
            cleanup: Cleanup::default(),
            databases: Databases::default(),
            node: NodeSettings::default(),
            update: Update::default(),
            features: BTreeMap::new(),
        }
    }
}

/// The dashboard (phase 17): the order of its cards and the hidden ones,
/// by id. Empty is the order of the app. The ids are strings the app
/// defines: an id this version does not know is kept and ignored by the
/// screen, and a card missing from `order` goes to its default place.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dashboard {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
}

impl Dashboard {
    pub fn is_default(&self) -> bool {
        self.order.is_empty() && self.hidden.is_empty()
    }
}

/// The screen "Bancos" (decided on 2026-12-01): by default one user of
/// Workbench for all the databases of each server (`workbench`); a user
/// for each new database is an option.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Databases {
    pub user_per_database: bool,
}

impl Databases {
    pub fn is_default(&self) -> bool {
        *self == Databases::default()
    }
}

/// A package manager of Node projects (phase 19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageManager {
    Pnpm,
    Npm,
    Yarn,
    Bun,
}

impl PackageManager {
    pub const ALL: [PackageManager; 4] = [
        PackageManager::Pnpm,
        PackageManager::Npm,
        PackageManager::Yarn,
        PackageManager::Bun,
    ];

    pub fn key(self) -> &'static str {
        match self {
            PackageManager::Pnpm => "pnpm",
            PackageManager::Npm => "npm",
            PackageManager::Yarn => "yarn",
            PackageManager::Bun => "bun",
        }
    }

    pub fn parse(s: &str) -> Option<PackageManager> {
        let s = s.trim().to_ascii_lowercase();
        PackageManager::ALL.into_iter().find(|m| m.key() == s)
    }
}

/// The Node settings (phase 19): the default package manager. `None` is
/// "Automatic", the behavior before phase 19: apps use pnpm, the kits of
/// Laravel use npm and a project without a lockfile runs with npm. Written
/// only when chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NodeSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_manager: Option<PackageManager>,
}

impl NodeSettings {
    pub fn is_default(&self) -> bool {
        *self == NodeSettings::default()
    }
}

/// Which releases of Workbench are offered (phase 24).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChannel {
    Pre,
    /// Also what a channel this version does not know reads as.
    #[default]
    #[serde(other)]
    Stable,
}

/// The update of Workbench itself (phase 24). Looking for a version by itself
/// is off until the person turns it on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Update {
    pub auto: bool,
    pub channel: UpdateChannel,
}

impl Update {
    pub fn is_default(&self) -> bool {
        *self == Update::default()
    }
}

/// The Cleanup (phase 11): extra project roots, folders left out, the days
/// of the filter "idle for N days", the retention of the backups and the
/// reminder of the dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cleanup {
    /// Roots besides those of the sites, `www` and `apps`.
    pub roots: Vec<String>,
    /// Folders left out; `None`: the repository of the Workbench
    /// (`apps\workbench`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude: Option<Vec<String>>,
    pub idle_days: u32,
    pub backup_days: u32,
    /// The dashboard card stands out above this many GB (0: never).
    pub reminder_gb: u32,
}

impl Default for Cleanup {
    fn default() -> Self {
        Cleanup {
            roots: Vec::new(),
            exclude: None,
            idle_days: 30,
            backup_days: 30,
            reminder_gb: 5,
        }
    }
}

impl Cleanup {
    pub fn is_default(&self) -> bool {
        *self == Cleanup::default()
    }

    /// The folders left out, as paths.
    pub fn excluded(&self, layout: &Layout) -> Vec<std::path::PathBuf> {
        match &self.exclude {
            Some(v) => v
                .iter()
                .map(|s| std::path::PathBuf::from(s.replace('/', "\\")))
                .collect(),
            None => vec![layout.root.join(r"apps\workbench")],
        }
    }
}

/// The DNS of the local domains (phase 10): part of the tray, answering
/// only `*.test` and `*.localhost`, on a loopback address. The tests use a
/// high port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dns {
    pub enabled: bool,
    /// `127.0.0.53`: the address of the Windows rule (NRPT).
    pub address: String,
    pub port: u16,
}

impl Default for Dns {
    fn default() -> Self {
        Dns {
            enabled: true,
            address: "127.0.0.53".into(),
            port: 53,
        }
    }
}

impl Dns {
    pub fn is_default(&self) -> bool {
        *self == Dns::default()
    }

    /// The socket address, refused unless it is a loopback address
    /// (`127.0.0.0/8` or `::1`).
    pub fn socket_addr(&self) -> Result<std::net::SocketAddr> {
        let ip: std::net::IpAddr = self.address.trim().parse().map_err(|_| Error::Service {
            name: "dns".into(),
            message: format!("'{}' is not an IP address", self.address),
        })?;
        if !ip.is_loopback() {
            return Err(Error::Service {
                name: "dns".into(),
                message: format!("{ip} is not a loopback address (127.0.0.0/8 or ::1)"),
            });
        }
        if self.port == 0 {
            return Err(Error::Service {
                name: "dns".into(),
                message: "the port cannot be 0".into(),
            });
        }
        Ok(std::net::SocketAddr::new(ip, self.port))
    }
}

/// The ports of Nginx and the PHP groups of the sites (phase 9). The tests
/// use high ports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Web {
    pub http_port: u16,
    pub https_port: u16,
    /// The group of PHP `x.y` listens on `base + 10 * x + y` (8.4: 9084).
    pub php_port_base: u16,
    /// `PHP_FCGI_CHILDREN`: the processes of each group.
    pub php_children: u16,
    /// `PHP_FCGI_MAX_REQUESTS`: a process is recycled after this many requests.
    pub php_max_requests: u32,
    /// The listeners of the shared sites (phase 13) take the first free
    /// ports from here, on `127.0.0.1`.
    pub share_port_base: u16,
}

impl Default for Web {
    fn default() -> Self {
        Web {
            http_port: 80,
            https_port: 443,
            php_port_base: 9000,
            php_children: 4,
            php_max_requests: 500,
            share_port_base: 8900,
        }
    }
}

impl Web {
    pub fn is_default(&self) -> bool {
        *self == Web::default()
    }

    /// The port of the PHP group of `major.minor`.
    pub fn php_port(&self, major: u16, minor: u16) -> u16 {
        self.php_port_base
            .saturating_add(major.saturating_mul(10))
            .saturating_add(minor)
    }
}

/// The settings of the services.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Services {
    #[serde(default)]
    pub mysql: MysqlSettings,
    #[serde(default)]
    pub mailpit: MailpitSettings,
    #[serde(default)]
    pub nginx: NginxSettings,
    #[serde(default)]
    pub postgresql: PostgresSettings,
}

impl Services {
    pub fn is_default(&self) -> bool {
        *self == Services::default()
    }

    /// "Start with Workbench" of a service (the PHP groups follow Nginx).
    pub fn autostart(&self, key: &str) -> bool {
        match key {
            "mysql" => self.mysql.autostart,
            "mailpit" => self.mailpit.autostart,
            "nginx" => self.nginx.autostart,
            "postgresql" => self.postgresql.autostart,
            _ => false,
        }
    }

    pub fn set_autostart(&mut self, key: &str, on: bool) -> bool {
        match key {
            "mysql" => self.mysql.autostart = on,
            "mailpit" => self.mailpit.autostart = on,
            "nginx" => self.nginx.autostart = on,
            "postgresql" => self.postgresql.autostart = on,
            _ => return false,
        }
        true
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NginxSettings {
    #[serde(default)]
    pub autostart: bool,
}

fn mysql_port() -> u16 {
    3306
}
fn postgres_port() -> u16 {
    5432
}
fn smtp_port() -> u16 {
    1025
}
fn http_port() -> u16 {
    8025
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MysqlSettings {
    #[serde(default)]
    pub autostart: bool,
    #[serde(default = "mysql_port")]
    pub port: u16,
}

impl Default for MysqlSettings {
    fn default() -> Self {
        MysqlSettings {
            autostart: false,
            port: mysql_port(),
        }
    }
}

/// The PostgreSQL of Workbench (phase 12): the port is passed on the
/// command line of `postgres.exe`, so it wins over `postgresql.conf`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostgresSettings {
    #[serde(default)]
    pub autostart: bool,
    #[serde(default = "postgres_port")]
    pub port: u16,
}

impl Default for PostgresSettings {
    fn default() -> Self {
        PostgresSettings {
            autostart: false,
            port: postgres_port(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailpitSettings {
    #[serde(default)]
    pub autostart: bool,
    #[serde(default = "smtp_port")]
    pub smtp_port: u16,
    #[serde(default = "http_port")]
    pub http_port: u16,
}

impl Default for MailpitSettings {
    fn default() -> Self {
        MailpitSettings {
            autostart: false,
            smtp_port: smtp_port(),
            http_port: http_port(),
        }
    }
}

/// Reads `data\settings.json`; the defaults when it does not exist.
pub fn load(layout: &Layout) -> Result<AppSettings> {
    let path = layout.settings_path();
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| Error::Json { path, source: e }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AppSettings::default()),
        Err(e) => Err(Error::io(&path, e)),
    }
}

/// Writes `data\settings.json` (replaced atomically).
pub fn save(layout: &Layout, s: &AppSettings) -> Result<()> {
    let path = layout.settings_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    // What a newer version wrote stays.
    let kept = fs::read_to_string(&path)
        .ok()
        .and_then(|old| unknown::with_unknown(&old, s));
    let text = match &kept {
        Some(merged) => crate::util::jsonfmt::to_text(merged),
        None => crate::util::jsonfmt::to_text(s),
    }
    .map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    download::write_replace(&path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    #[test]
    fn defaults_save_and_load() {
        let t = TestDir::new("appsettings");
        let l = t.layout();
        assert_eq!(load(&l).unwrap().accent, Accent::Brand);
        let s = AppSettings {
            accent: Accent::System,
            ..AppSettings::default()
        };
        save(&l, &s).unwrap();
        assert_eq!(load(&l).unwrap(), s);
        assert_eq!(
            fs::read_to_string(l.settings_path()).unwrap(),
            "{\n  \"schemaVersion\": 1,\n  \"accent\": \"system\"\n}\n"
        );
        fs::write(l.settings_path(), "{").unwrap();
        assert!(load(&l).is_err());

        // The services: defaults when missing, written only when changed.
        fs::write(
            l.settings_path(),
            r#"{"schemaVersion":1,"services":{"mysql":{"port":47306}}}"#,
        )
        .unwrap();
        let s = load(&l).unwrap();
        assert_eq!(s.services.mysql.port, 47306);
        assert!(!s.services.mysql.autostart);
        assert_eq!(s.services.mailpit.smtp_port, 1025);
        assert_eq!(s.services.mailpit.http_port, 8025);
        let mut s = AppSettings::default();
        assert!(s.services.set_autostart("mailpit", true));
        assert!(!s.services.set_autostart("redis", true));
        save(&l, &s).unwrap();
        assert!(load(&l).unwrap().services.autostart("mailpit"));
    }

    #[test]
    fn the_default_package_manager_is_written_only_when_chosen() {
        let t = TestDir::new("appsettings-pm");
        let l = t.layout();
        // An old file: Automatic, and saving it adds nothing.
        fs::create_dir_all(l.settings_path().parent().unwrap()).unwrap();
        fs::write(l.settings_path(), r#"{"schemaVersion":1,"theme":"dark"}"#).unwrap();
        let s = load(&l).unwrap();
        assert_eq!(s.node.package_manager, None);
        save(&l, &s).unwrap();
        assert!(
            !fs::read_to_string(l.settings_path())
                .unwrap()
                .contains("node")
        );
        let mut s = s;
        s.node.package_manager = Some(PackageManager::Yarn);
        save(&l, &s).unwrap();
        assert!(
            fs::read_to_string(l.settings_path())
                .unwrap()
                .contains(r#""node": {"#)
        );
        assert_eq!(
            load(&l).unwrap().node.package_manager,
            Some(PackageManager::Yarn)
        );
        assert_eq!(PackageManager::parse(" PnPm "), Some(PackageManager::Pnpm));
        assert_eq!(PackageManager::parse("deno"), None);
    }

    #[test]
    fn the_keys_of_a_newer_version_stay() {
        let t = TestDir::new("appsettings-unknown");
        let l = t.layout();
        fs::create_dir_all(l.settings_path().parent().unwrap()).unwrap();
        fs::write(
            l.settings_path(),
            r#"{"schemaVersion":1,"accent":"system","future":{"b":1,"a":[true,{"z":1,"y":null}]},
               "dns":{"enabled":false,"cache":7},"services":{"mysql":{"port":47306,"tls":true},"redis":{"port":1}},
               "cleanup":{"later":"x"},"node":{"packageManager":"yarn"}}"#,
        )
        .unwrap();
        let mut s = load(&l).unwrap();
        s.theme = Theme::Dark;
        // Back to the defaults: the known keys go, the unknown ones stay.
        s.dns = Dns::default();
        s.node.package_manager = None;
        save(&l, &s).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(l.settings_path()).unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "schemaVersion": 1, "accent": "system", "theme": "dark",
                "future": {"b": 1, "a": [true, {"z": 1, "y": null}]},
                "dns": {"cache": 7},
                "services": {
                    "mysql": {"autostart": false, "port": 47306, "tls": true},
                    "mailpit": {"autostart": false, "smtpPort": 1025, "httpPort": 8025},
                    "nginx": {"autostart": false},
                    "postgresql": {"autostart": false, "port": 5432},
                    "redis": {"port": 1}
                },
                "cleanup": {"later": "x"}
            })
        );
        let text = fs::read_to_string(l.settings_path()).unwrap();
        // The order of the unknown keys is the one they had.
        assert!(
            text.find("\"b\"").unwrap() < text.find("\"a\"").unwrap(),
            "{text}"
        );
        assert_eq!(load(&l).unwrap(), s);
        save(&l, &s).unwrap();
        assert_eq!(fs::read_to_string(l.settings_path()).unwrap(), text);
    }

    #[test]
    fn the_update_settings_are_off_and_not_written() {
        let t = TestDir::new("appsettings-update");
        let l = t.layout();
        let s = AppSettings::default();
        assert!(!s.update.auto);
        assert_eq!(s.update.channel, UpdateChannel::Stable);
        save(&l, &s).unwrap();
        assert!(
            !fs::read_to_string(l.settings_path())
                .unwrap()
                .contains("update")
        );
        let mut s = s;
        s.update = Update {
            auto: true,
            channel: UpdateChannel::Pre,
        };
        save(&l, &s).unwrap();
        assert_eq!(load(&l).unwrap(), s);
        fs::write(
            l.settings_path(),
            r#"{"schemaVersion":1,"update":{"channel":"nightly"}}"#,
        )
        .unwrap();
        assert_eq!(load(&l).unwrap().update.channel, UpdateChannel::Stable);
    }

    #[test]
    fn dns_defaults_and_loopback_only() {
        let d = Dns::default();
        assert!(d.enabled);
        assert_eq!(d.socket_addr().unwrap().to_string(), "127.0.0.53:53");
        let s: AppSettings =
            serde_json::from_str(r#"{"schemaVersion":1,"dns":{"port":47053}}"#).unwrap();
        assert_eq!(s.dns.address, "127.0.0.53");
        assert_eq!(s.dns.port, 47053);
        for bad in ["0.0.0.0", "192.168.0.10", "::", "x"] {
            let d = Dns {
                address: bad.into(),
                ..Dns::default()
            };
            assert!(d.socket_addr().is_err(), "{bad}");
        }
        let d = Dns {
            address: "::1".into(),
            ..Dns::default()
        };
        assert_eq!(d.socket_addr().unwrap().to_string(), "[::1]:53");
        // Not written while it is the default.
        assert!(
            !crate::util::jsonfmt::to_text(&AppSettings::default())
                .unwrap()
                .contains("dns")
        );
    }

    #[test]
    fn language_and_theme() {
        let t = TestDir::new("appsettings-language");
        let l = t.layout();
        // An old file: Windows decides both, and saving it changes nothing.
        let old = "{\n  \"schemaVersion\": 1,\n  \"accent\": \"brand\"\n}\n";
        save(&l, &AppSettings::default()).unwrap();
        fs::write(l.settings_path(), old).unwrap();
        let s = load(&l).unwrap();
        assert_eq!(s.language, SYSTEM_LANGUAGE);
        assert_eq!(s.theme, Theme::System);
        save(&l, &s).unwrap();
        assert_eq!(fs::read_to_string(l.settings_path()).unwrap(), old);

        let s = AppSettings {
            language: "en".into(),
            theme: Theme::Dark,
            ..AppSettings::default()
        };
        save(&l, &s).unwrap();
        assert_eq!(load(&l).unwrap(), s);
        assert_eq!(
            fs::read_to_string(l.settings_path()).unwrap(),
            "{\n  \"schemaVersion\": 1,\n  \"accent\": \"brand\",\n  \"language\": \"en\",\n  \"theme\": \"dark\"\n}\n"
        );

        // A language this version does not know is kept as it is.
        fs::write(l.settings_path(), r#"{"schemaVersion":1,"language":"fr"}"#).unwrap();
        assert_eq!(load(&l).unwrap().language, "fr");
    }

    #[test]
    fn dashboard_order_round_trip() {
        let t = TestDir::new("appsettings-dashboard");
        let l = t.layout();
        // An old file reads the order of the app, and saving it writes no key.
        let old = "{
  \"schemaVersion\": 1,
  \"accent\": \"brand\"
}
";
        save(&l, &AppSettings::default()).unwrap();
        fs::write(l.settings_path(), old).unwrap();
        let s = load(&l).unwrap();
        assert!(s.dashboard.is_default());
        save(&l, &s).unwrap();
        assert_eq!(fs::read_to_string(l.settings_path()).unwrap(), old);

        // The order and the hidden cards survive closing and opening,
        // with an id this version does not know kept as it is.
        let s = AppSettings {
            dashboard: Dashboard {
                order: vec!["versions".into(), "services".into(), "future-card".into()],
                hidden: vec!["windows".into()],
            },
            ..AppSettings::default()
        };
        save(&l, &s).unwrap();
        assert_eq!(load(&l).unwrap(), s);
        let text = fs::read_to_string(l.settings_path()).unwrap();
        assert!(text.contains("\"dashboard\""), "{text}");
        assert!(text.contains("\"future-card\""), "{text}");

        // Only hidden cards: the order is not written.
        let s = AppSettings {
            dashboard: Dashboard {
                order: vec![],
                hidden: vec!["dns".into()],
            },
            ..AppSettings::default()
        };
        save(&l, &s).unwrap();
        let text = fs::read_to_string(l.settings_path()).unwrap();
        assert!(!text.contains("order"), "{text}");
        assert_eq!(load(&l).unwrap(), s);
    }
}

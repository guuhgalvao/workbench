//! WordPress for "Novo projeto" (phase 13).
//!
//! - **Version:** `api.wordpress.org/core/version-check/1.7/?locale=<lang>`
//!   (the newest release).
//! - **Package:** the official zip, `wordpress.org/wordpress-<v>.zip`
//!   (en_US) or `br.wordpress.org/wordpress-<v>-pt_BR.zip` (pt_BR, the
//!   default), in `data\downloads\wordpress\<v>\`. WordPress publishes MD5
//!   and SHA-1 only: the `.md5` next to the zip is checked and the SHA-256
//!   of the first download is recorded in the manifest (as MySQL).
//! - **`wp-config.php`:** from `wp-config-sample.php`: the database of the
//!   user `workbench` on `127.0.0.1:<port>`, the 8 keys generated here
//!   (`BCryptGenRandom`, never fetched), and the address built from the
//!   `Host` of the request, so the site opens as `.test`, `.localhost` and
//!   through a tunnel ("Compartilhar").
//! - **E-mail:** a must-use plugin sends `wp_mail()` to the SMTP of Mailpit.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::db::scram;
use crate::error::{Error, Result};
use crate::install::download::{self, Expect, Fetched, Tools};
use crate::layout::Layout;
use crate::platform::secret::Password;

/// The languages offered.
pub const LANGS: [&str; 2] = ["pt_BR", "en_US"];

/// The API that says the newest version.
pub fn version_url(lang: &str) -> String {
    format!("https://api.wordpress.org/core/version-check/1.7/?locale={lang}")
}

/// The zip of a version (`lang`: `pt_BR` or `en_US`).
pub fn zip_url(version: &str, lang: &str) -> String {
    match lang {
        "pt_BR" => format!("https://br.wordpress.org/wordpress-{version}-pt_BR.zip"),
        _ => format!("https://wordpress.org/wordpress-{version}.zip"),
    }
}

#[derive(Deserialize)]
struct Check {
    offers: Vec<Offer>,
}

#[derive(Deserialize)]
struct Offer {
    #[serde(default)]
    response: String,
    #[serde(default)]
    current: String,
}

/// The newest version in the answer of the API.
pub fn parse_version(text: &str) -> Result<String> {
    let c: Check = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: "api.wordpress.org".into(),
        message: e.to_string(),
    })?;
    c.offers
        .iter()
        .find(|o| o.response == "upgrade" || o.response == "latest")
        .or(c.offers.first())
        .map(|o| o.current.clone())
        .filter(|v| {
            !v.is_empty()
                && v.split('.')
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        })
        .ok_or_else(|| Error::BadData {
            what: "api.wordpress.org".into(),
            message: "no version in the answer".into(),
        })
}

/// The MD5 in a `.md5` file (the hash alone, or `<hash>  <file>`).
pub fn parse_md5(text: &str) -> Option<String> {
    let h = text.split_whitespace().next()?.to_ascii_lowercase();
    download::is_md5(&h).then_some(h)
}

/// Where a zip is kept: `data\downloads\wordpress\<v>\<file>`.
pub fn zip_path(layout: &Layout, version: &str, lang: &str) -> PathBuf {
    let url = zip_url(version, lang);
    let file = url
        .rsplit('/')
        .next()
        .unwrap_or("wordpress.zip")
        .to_string();
    layout
        .downloads_dir()
        .join("wordpress")
        .join(version)
        .join(file)
}

/// Downloads (or reuses) the newest WordPress in `lang`, checked by its
/// `.md5`. Returns the version and the zip.
pub fn fetch(layout: &Layout, tools: &Tools<'_>, lang: &str) -> Result<(String, Fetched)> {
    let lang = if LANGS.contains(&lang) { lang } else { "pt_BR" };
    let version = parse_version(&tools.fetcher.text(&version_url(lang))?)?;
    let url = zip_url(&version, lang);
    let md5_url = format!("{url}.md5");
    let md5 = parse_md5(&tools.fetcher.text(&md5_url)?).ok_or_else(|| Error::BadData {
        what: md5_url.clone(),
        message: "not an MD5".into(),
    })?;
    let dest = zip_path(layout, &version, lang);
    let f = download::fetch_verified(
        layout,
        tools,
        &url,
        &dest,
        &Expect::Md5 {
            md5,
            source: "the .md5 of wordpress.org".into(),
        },
    )?;
    Ok((version, f))
}

/// What goes into `wp-config.php`.
pub struct Config<'a> {
    pub database: &'a str,
    pub user: &'a str,
    pub password: &'a Password,
    pub port: u16,
}

fn php_string(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The 8 keys and salts of WordPress.
pub const KEYS: [&str; 8] = [
    "AUTH_KEY",
    "SECURE_AUTH_KEY",
    "LOGGED_IN_KEY",
    "NONCE_KEY",
    "AUTH_SALT",
    "SECURE_AUTH_SALT",
    "LOGGED_IN_SALT",
    "NONCE_SALT",
];

/// `wp-config.php` from the text of `wp-config-sample.php`.
pub fn config_text(sample: &str, c: &Config<'_>) -> Result<String> {
    let mut out = String::with_capacity(sample.len() + 1024);
    let mut done_keys = 0;
    let mut extra = false;
    for line in sample.split_inclusive('\n') {
        let t = line.trim_start();
        let define = |name: &str| t.starts_with("define(") && t.contains(&format!("'{name}'"));
        let value = if define("DB_NAME") {
            Some(("DB_NAME".to_string(), php_string(c.database)))
        } else if define("DB_USER") {
            Some(("DB_USER".to_string(), php_string(c.user)))
        } else if define("DB_PASSWORD") {
            Some(("DB_PASSWORD".to_string(), php_string(c.password.as_str())))
        } else if define("DB_HOST") {
            Some((
                "DB_HOST".to_string(),
                php_string(&format!("127.0.0.1:{}", c.port)),
            ))
        } else if let Some(k) = KEYS.iter().find(|k| define(k)) {
            done_keys += 1;
            Some((k.to_string(), php_string(&scram::random_password(64)?)))
        } else {
            None
        };
        match value {
            Some((name, v)) => {
                let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
                out.push_str(&format!("define( '{name}', {v} );{eol}"));
            }
            None => {
                if !extra && t.starts_with("/* That's all, stop editing!") {
                    out.push_str(EXTRA);
                    extra = true;
                }
                out.push_str(line);
            }
        }
    }
    if done_keys != KEYS.len() || !extra {
        return Err(Error::BadData {
            what: "wp-config-sample.php".into(),
            message: "the sample is not the one this version of Workbench knows".into(),
        });
    }
    Ok(out)
}

const EXTRA: &str = "/* Workbench: the address comes from the request (.test, .localhost or the\n * public link of \"Compartilhar\"), always on HTTPS except plain HTTP on the\n * loopback. */\nif ( isset( $_SERVER['HTTP_HOST'] ) ) {\n\t$workbench_https = ( ! empty( $_SERVER['HTTPS'] ) && 'off' !== $_SERVER['HTTPS'] );\n\tdefine( 'WP_HOME', ( $workbench_https ? 'https://' : 'http://' ) . $_SERVER['HTTP_HOST'] );\n\tdefine( 'WP_SITEURL', WP_HOME );\n}\ndefine( 'WP_ENVIRONMENT_TYPE', 'local' );\n\n";

/// The must-use plugin that sends `wp_mail()` to Mailpit.
pub fn mailpit_plugin(smtp_port: u16) -> String {
    format!(
        "<?php\n/**\n * Plugin Name: Workbench Mailpit\n * Description: Sends wp_mail() to the Mailpit of the Workbench (127.0.0.1:{smtp_port}).\n */\nadd_action( 'phpmailer_init', function ( $mailer ) {{\n\t$mailer->isSMTP();\n\t$mailer->Host        = '127.0.0.1';\n\t$mailer->Port        = {smtp_port};\n\t$mailer->SMTPAuth    = false;\n\t$mailer->SMTPAutoTLS = false;\n}} );\n"
    )
}

/// Writes `wp-config.php` and the plugin of Mailpit into `dir`.
pub fn configure(dir: &Path, c: &Config<'_>, smtp_port: u16) -> Result<()> {
    let sample_path = dir.join("wp-config-sample.php");
    let sample = fs::read_to_string(&sample_path).map_err(|e| Error::io(&sample_path, e))?;
    let cfg = dir.join("wp-config.php");
    download::write_replace(&cfg, config_text(&sample, c)?.as_bytes())?;
    let mu = dir.join(r"wp-content\mu-plugins");
    fs::create_dir_all(&mu).map_err(|e| Error::io(&mu, e))?;
    download::write_replace(
        &mu.join("workbench-mailpit.php"),
        mailpit_plugin(smtp_port).as_bytes(),
    )
}

/// The sample of the tests (for the tests of `newproject`).
#[cfg(test)]
pub fn tests_sample() -> &'static str {
    tests::SAMPLE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of `wp-config-sample.php` that matter (WordPress 6.x-7.x).
    pub const SAMPLE: &str = "<?php\n/** The name of the database for WordPress */\ndefine( 'DB_NAME', 'database_name_here' );\n\n/** Database username */\ndefine( 'DB_USER', 'username_here' );\n\n/** Database password */\ndefine( 'DB_PASSWORD', 'password_here' );\n\n/** Database hostname */\ndefine( 'DB_HOST', 'localhost' );\n\ndefine( 'DB_CHARSET', 'utf8mb4' );\n\ndefine( 'AUTH_KEY',         'put your unique phrase here' );\ndefine( 'SECURE_AUTH_KEY',  'put your unique phrase here' );\ndefine( 'LOGGED_IN_KEY',    'put your unique phrase here' );\ndefine( 'NONCE_KEY',        'put your unique phrase here' );\ndefine( 'AUTH_SALT',        'put your unique phrase here' );\ndefine( 'SECURE_AUTH_SALT', 'put your unique phrase here' );\ndefine( 'LOGGED_IN_SALT',   'put your unique phrase here' );\ndefine( 'NONCE_SALT',       'put your unique phrase here' );\n\n$table_prefix = 'wp_';\n\ndefine( 'WP_DEBUG', false );\n\n/* Add any custom values between this line and the \"stop editing\" line. */\n\n\n\n/* That's all, stop editing! Happy publishing. */\n\nif ( ! defined( 'ABSPATH' ) ) {\n\tdefine( 'ABSPATH', __DIR__ . '/' );\n}\n\nrequire_once ABSPATH . 'wp-settings.php';\n";

    #[test]
    fn the_config_has_the_database_fresh_keys_and_the_host_address() {
        let pw = Password::new("p'w\\x".into());
        let c = Config {
            database: "blog",
            user: "workbench",
            password: &pw,
            port: 47306,
        };
        let t = config_text(SAMPLE, &c).unwrap();
        assert!(t.contains("define( 'DB_NAME', 'blog' );\n"), "{t}");
        assert!(t.contains("define( 'DB_USER', 'workbench' );\n"));
        assert!(t.contains(r"define( 'DB_PASSWORD', 'p\'w\\x' );"), "{t}");
        assert!(t.contains("define( 'DB_HOST', '127.0.0.1:47306' );\n"));
        assert!(!t.contains("put your unique phrase here"));
        assert!(!t.contains("database_name_here"));
        // Each key is its own.
        let keys: Vec<&str> = t
            .lines()
            .filter(|l| KEYS.iter().any(|k| l.contains(&format!("'{k}'"))))
            .collect();
        assert_eq!(keys.len(), 8);
        let mut uniq = keys.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), 8);
        let home = t.find("WP_HOME").unwrap();
        assert!(home < t.find("/* That's all, stop editing!").unwrap());
        assert!(t.contains("HTTP_HOST"));
        // The host-built address is what "Compartilhar" looks for.
        assert!(config_text("<?php\n", &c).is_err());
        // Another run makes other keys.
        assert_ne!(t, config_text(SAMPLE, &c).unwrap());
    }

    #[test]
    fn the_version_and_the_md5_are_read() {
        let api = r#"{"offers":[{"response":"upgrade","download":"https://downloads.wordpress.org/release/pt_BR/wordpress-7.1.5.zip","locale":"pt_BR","current":"7.1.5","version":"7.1.5"},{"response":"autoupdate","current":"7.1.5"}],"translations":[]}"#;
        assert_eq!(parse_version(api).unwrap(), "7.1.5");
        assert!(parse_version(r#"{"offers":[{"response":"upgrade","current":"x<y"}]}"#).is_err());
        assert_eq!(
            parse_md5("0123456789abcdef0123456789ABCDEF\n").as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(parse_md5("nope"), None);
        for u in [
            version_url("pt_BR"),
            zip_url("7.1.5", "pt_BR"),
            format!("{}.md5", zip_url("7.1.5", "pt_BR")),
            zip_url("7.1.5", "en_US"),
            format!("{}.md5", zip_url("7.1.5", "en_US")),
        ] {
            assert!(download::check_url(&u).is_ok(), "{u}");
        }
        assert!(download::check_url("https://wordpress.org/plugins/x.zip").is_err());
        assert!(download::check_url("https://api.wordpress.org/secret-key/1.1/salt/").is_err());
    }

    #[test]
    fn the_mail_plugin_goes_to_mailpit() {
        let p = mailpit_plugin(47025);
        assert!(p.starts_with("<?php"));
        assert!(p.contains("$mailer->Port        = 47025;"));
        assert!(p.contains("'127.0.0.1'"));
    }
}

//! Mailpit (phase 8): the local mailbox (MIT, `axllent/mailpit`), the
//! successor of MailHog and what Laragon already used (1.22.3).
//!
//! - **Catalog:** the GitHub releases (API), asset `mailpit-windows-amd64.zip`.
//!   No release publishes a checksum file: the SHA-256 is the `digest` of
//!   the asset (as for pnpm); releases without it are not installable.
//! - **Folders:** `bin\mailpit\mailpit-<x.y.z>-win-x64` and the
//!   `bin\mailpit\current` junction (the version the service runs). Not in
//!   the PATH: on Windows PHP ignores `sendmail_path`.
//! - **Service:** SMTP on `127.0.0.1:1025`, the web page and the API on
//!   `127.0.0.1:8025` (Mailpit listens on `0.0.0.0` by default, so both go
//!   explicit), the messages in `data\mailpit\mailpit.db`, and no version
//!   check on the network.
//! - **Check:** `mailpit version` always asks GitHub for a newer version, so
//!   the install checks `mailpit -h` (the options the service uses must be
//!   there) and the version written in the program.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::install::github;
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{self, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check};
use crate::util::semver::Version;

/// The releases of `axllent/mailpit` (newest first).
pub const RELEASES_URL: &str = "https://api.github.com/repos/axllent/mailpit/releases?per_page=100";
/// The Windows x64 asset of a release.
pub const ASSET: &str = "mailpit-windows-amd64.zip";

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "mailpit",
    label: "Mailpit",
    exe: "mailpit.exe",
    prefix: "mailpit-",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: false,
    version_resource: false,
    minor_lines: false,
    hooks: &MailpitHooks,
};

/// The options of [`server_args`]: `mailpit -h` must list them.
pub const OPTIONS: [&str; 7] = [
    "--database",
    "--smtp",
    "--listen",
    "--smtp-auth-accept-any",
    "--smtp-auth-allow-insecure",
    "--disable-version-check",
    "--max",
];

/// The arguments of the service.
pub fn server_args(layout: &Layout, smtp_port: u16, http_port: u16) -> Vec<String> {
    vec![
        "--database".into(),
        layout
            .mailpit_data()
            .join("mailpit.db")
            .display()
            .to_string(),
        "--smtp".into(),
        format!("127.0.0.1:{smtp_port}"),
        "--listen".into(),
        format!("127.0.0.1:{http_port}"),
        "--smtp-auth-accept-any".into(),
        "--smtp-auth-allow-insecure".into(),
        "--disable-version-check".into(),
        "--max".into(),
        "500".into(),
    ]
}

/// Parses the GitHub API answer into releases, newest first.
pub fn parse_releases(text: &str) -> Result<Vec<ToolRelease>> {
    Ok(github::assets(text, RELEASES_URL, ASSET)?
        .into_iter()
        .map(|a| tools::release_of(Tool::Mailpit, ASSET, a))
        .collect())
}

/// Loads the Mailpit catalog (cache `data\downloads\catalog\mailpit\releases.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Mailpit.catalog_dir(layout),
        "releases.json",
        RELEASES_URL,
        fetcher,
        refresh,
        |t| parse_releases(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Mailpit,
        releases: match &c.text {
            Some(t) => parse_releases(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `mailpit.exe` exists, says `v<version>` inside, and `mailpit -h` lists
/// every option of the service.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("mailpit.exe");
    if !exe.is_file() {
        return Err(check(name, "mailpit.exe not found in the zip"));
    }
    let bytes = fs::read(&exe).map_err(|e| Error::io(&exe, e))?;
    let want = format!("v{v}");
    if !bytes.windows(want.len()).any(|w| w == want.as_bytes()) {
        return Err(check(name, format!("mailpit.exe does not say {want}")));
    }
    let out = runner.run(&exe, &["-h".into()], &[])?;
    let help = format!("{}{}", out.stdout, out.stderr);
    let missing = missing_options(&help);
    if out.code != 0 || !missing.is_empty() {
        return Err(check(
            name,
            format!("mailpit -h does not list {}", missing.join(", ")),
        ));
    }
    Ok(want)
}

/// The options of [`OPTIONS`] that the help of `mailpit -h` does not list.
/// An option is a run of letters, digits and hyphens: the help shows
/// `--smtp string`, `-d, --database string` and, for the switches,
/// `--disable-version-check[=true|false]`.
pub fn missing_options(help: &str) -> Vec<&'static str> {
    OPTIONS
        .iter()
        .copied()
        .filter(|o| {
            !help
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .any(|w| w == *o)
        })
        .collect()
}

struct MailpitHooks;

impl Hooks for MailpitHooks {
    /// The service runs the active version.
    fn running(&self, dir: &Path, last: bool) -> Vec<u32> {
        if !last {
            return Vec::new();
        }
        crate::platform::winproc::running_under(dir, &["mailpit.exe"])
    }

    fn in_use_hint(&self) -> &'static str {
        "the Mailpit service is running: stop it first (wb service stop mailpit)"
    }

    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn verifiable(&self, r: &ToolRelease) -> bool {
        r.sha256.is_some()
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, r: &ToolRelease) -> Result<(Expect, String)> {
        tools::digest_expect(r)
    }

    fn arrange(&self, _r: &ToolRelease, staging: &Path) -> Result<()> {
        tools::flatten_single_folder(staging, SPEC.exe)
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|v| (v, None))
    }
}

// ------------------------------------------------------------------ counter

/// The messages in the box (`GET /api/v1/messages?limit=1`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    pub total: u64,
    pub unread: u64,
}

#[derive(Deserialize)]
struct Summary {
    #[serde(default)]
    total: u64,
    #[serde(default)]
    unread: u64,
}

/// Reads the counter of the Mailpit on `127.0.0.1:<port>`. Only that
/// address: this client is not the download client and never leaves the PC.
pub fn counter(http_port: u16) -> Result<Counter> {
    let url = format!("http://127.0.0.1:{http_port}/api/v1/messages?limit=1");
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| Error::Network {
            url: url.clone(),
            message: e.to_string(),
        })?;
    let resp = client.get(&url).send().map_err(|e| Error::Network {
        url: url.clone(),
        message: e.to_string(),
    })?;
    if !resp.status().is_success() {
        return Err(Error::Http {
            url,
            status: resp.status().as_u16(),
        });
    }
    let text = resp.text().map_err(|e| Error::Network {
        url: url.clone(),
        message: e.to_string(),
    })?;
    let s: Summary = serde_json::from_str(&text).map_err(|e| Error::BadData {
        what: url,
        message: e.to_string(),
    })?;
    Ok(Counter {
        total: s.total,
        unread: s.unread,
    })
}

/// The address of the mailbox page.
pub fn web_url(http_port: u16) -> String {
    format!("http://127.0.0.1:{http_port}/")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of the help of Mailpit 1.34.0 (`mailpit -h`, 2026-11-24).
    const HELP_1_34: &str = r#"Flags:
  -d, --database string                                Database to store persistent data
      --disable-version-check[=true|false]             Disable version update checking
  -m, --max int                                        Max number of messages to store (default 500)
  -l, --listen string                                  HTTP bind interface & port for UI (default "[::]:8025")
  -s, --smtp string                                    SMTP bind interface and port (default "[::]:1025")
      --smtp-auth-file string                          A password file for SMTP authentication
      --smtp-auth-accept-any[=true|false]              Accept any SMTP username and password, including none
      --smtp-auth-allow-insecure[=true|false]          Allow insecure PLAIN & LOGIN SMTP authentication
"#;

    #[test]
    fn reads_the_options_in_the_real_help() {
        assert!(
            missing_options(HELP_1_34).is_empty(),
            "{:?}",
            missing_options(HELP_1_34)
        );
        let without = HELP_1_34.replace("--smtp-auth-accept-any", "--other");
        assert_eq!(missing_options(&without), ["--smtp-auth-accept-any"]);
        // A prefix is not the option: --smtp-auth-file does not count as --smtp.
        assert_eq!(missing_options("--smtp-auth-file x").len(), OPTIONS.len());
    }

    #[test]
    fn parses_releases_with_a_digest_only() {
        let text = r#"[
 {"tag_name":"v1.34.0","prerelease":false,"published_at":"2026-11-17T06:57:50Z","assets":[
   {"name":"mailpit-windows-arm64.zip","browser_download_url":"https://github.com/axllent/mailpit/releases/download/v1.34.0/mailpit-windows-arm64.zip","size":1,"digest":"sha256:59ccb08fb30660e9f0e3f8a721abc32a4aca88ba37cea004ec69940245d8554e"},
   {"name":"mailpit-windows-amd64.zip","browser_download_url":"https://github.com/axllent/mailpit/releases/download/v1.34.0/mailpit-windows-amd64.zip","size":11288840,"digest":"sha256:8f080d41374bf22686606374a0a483c8563c1bf29ae078179792392ff8c911d7"}]},
 {"tag_name":"v1.22.3","prerelease":false,"published_at":"2025-02-15T00:00:00Z","assets":[
   {"name":"mailpit-windows-amd64.zip","browser_download_url":"https://github.com/axllent/mailpit/releases/download/v1.22.3/mailpit-windows-amd64.zip","size":10000000,"digest":null}]}
]"#;
        let r = parse_releases(text).unwrap();
        crate::testing::assert_package_owner(&r);
        assert_eq!(r.len(), 1, "1.22.3 has no digest");
        assert_eq!(r[0].name, "mailpit-1.34.0-win-x64");
        assert_eq!(r[0].file, "1.34.0/mailpit-windows-amd64.zip");
        assert_eq!(r[0].date, "2026-11-17");
        assert!(crate::install::download::check_url(&r[0].url).is_ok());
        assert!(crate::install::download::check_url(RELEASES_URL).is_ok());
    }

    #[test]
    fn the_service_listens_only_on_localhost() {
        let l = Layout::new(r"C:\workbench");
        let a = server_args(&l, 1025, 8025);
        assert!(a.contains(&"127.0.0.1:1025".to_string()));
        assert!(a.contains(&"127.0.0.1:8025".to_string()));
        assert!(a.contains(&r"C:\workbench\data\mailpit\mailpit.db".to_string()));
        assert!(!a.iter().any(|x| x.contains("0.0.0.0")));
        for o in OPTIONS {
            assert!(a.iter().any(|x| x == o), "{o}");
        }
    }

    #[test]
    fn the_counter_is_read_from_the_local_api() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(req.starts_with("GET /api/v1/messages?limit=1 "), "{req}");
            let body = r#"{"total":7,"unread":2,"messages_count":7,"messages_unread":2,"start":0,"tags":[],"messages":[]}"#;
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        assert_eq!(
            counter(port).unwrap(),
            Counter {
                total: 7,
                unread: 2
            }
        );
        assert!(counter(1).is_err());
    }
}

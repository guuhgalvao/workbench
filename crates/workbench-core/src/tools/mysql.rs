//! MySQL 8.4 LTS (phase 8): versions, `etc\mysql\my.ini` and the data.
//!
//! - **Versions:** the tags `mysql-8.4.*` of the official repository
//!   `mysql/mysql-server` (GitHub API, one `git/matching-refs` call), cached
//!   in `data\downloads\catalog\mysql\tags.json`. The download pages of
//!   `dev.mysql.com` and `downloads.mysql.com` refuse automatic clients
//!   (HTTP 403, seen on 2026-11-24): they are not used.
//! - **Zip and checksum:** from the official CDN. The newest version is in
//!   `cdn.mysql.com/Downloads/MySQL-8.4/`, the older ones in
//!   `cdn.mysql.com/archives/mysql-8.4/`; next to each zip, `<zip>.md5` has
//!   the same MD5 as the download page. On install the `.md5` is read (the
//!   current folder first, then the archives) and cached with the URL where
//!   it was found; a tag without a Windows zip there is not installable.
//! - **Checksum** (decided on 2026-11-24, option a): the MD5 is checked and
//!   the SHA-256 of the first download goes to the manifest.
//! - **Folders:** `bin\mysql\mysql-<x.y.z[.u]>-winx64` (the zip's top
//!   folder), the `bin\mysql\current` junction (the version the service
//!   runs), the data in `data\mysql\8.4`, apart from the binaries.
//! - **`my.ini`:** generated ([`my_ini`]); compared item by item with the
//!   one of Laragon in the phase 8 report.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download::{self, Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
    first_line,
};
use crate::util::semver::Version;

/// The series whose data Workbench keeps (`data\mysql\8.4`).
pub const SERIES: &str = "8.4";
/// The tags of the 8.4 series in the official repository.
pub const TAGS_URL: &str =
    "https://api.github.com/repos/mysql/mysql-server/git/matching-refs/tags/mysql-8.4";
/// The folder of the newest version on the CDN.
pub const CDN_CURRENT: &str = "https://cdn.mysql.com/Downloads/MySQL-8.4/";
/// The folder of the older versions on the CDN.
pub const CDN_ARCHIVES: &str = "https://cdn.mysql.com/archives/mysql-8.4/";
/// The event a `mysqld` started from the console stops cleanly on.
pub const SHUTDOWN_EVENT: &str = "mysqld{pid}_shutdown";

/// `mysql-8.4.13.1-winx64.zip`.
pub fn zip_name(v: &Version) -> String {
    format!("mysql-{v}-winx64.zip")
}

/// The zip of a version in the current folder of the CDN (the newest
/// version is there; the others are found in the archives on install).
pub fn zip_url(v: &Version) -> String {
    format!("{CDN_CURRENT}{}", zip_name(v))
}

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "mysql",
    label: "MySQL",
    exe: r"bin\mysqld.exe",
    prefix: "mysql-",
    suffix: "-winx64",
    four_numbers: true,
    two_numbers: false,
    strip_root: true,
    version_resource: true,
    minor_lines: false,
    hooks: &MysqlHooks,
};

// ------------------------------------------------------------------ catalog

#[derive(Debug, Deserialize)]
struct GitRef {
    #[serde(rename = "ref")]
    name: String,
}

/// The 8.4 versions among the tags (`refs/tags/mysql-8.4.13.1`), newest
/// first. Other tags (`mysql-8.4.0-fc40`, previews) are left out.
pub fn parse_tags(text: &str) -> Result<Vec<Version>> {
    let refs: Vec<GitRef> = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: TAGS_URL.into(),
        message: e.to_string(),
    })?;
    let mut v: Vec<Version> = refs
        .iter()
        .filter_map(|r| {
            let tag = r.name.strip_prefix("refs/tags/mysql-")?;
            let v = Version::parse_with_update(tag)?;
            (v.major == 8 && v.minor == 4).then_some(v)
        })
        .collect();
    v.sort_by_key(|v| std::cmp::Reverse(*v));
    v.dedup();
    Ok(v)
}

fn release(v: Version, md5: Option<String>, url: String) -> ToolRelease {
    ToolRelease {
        tool: Tool::Mysql,
        version: v,
        name: Tool::Mysql.folder_name(&v),
        url,
        file: format!("{v}/{}", zip_name(&v)),
        date: String::new(),
        channel: Channel::Lts,
        lts: Some(format!("{SERIES} LTS")),
        security: false,
        npm: None,
        size: None,
        sha256: None,
        md5,
        min_php: None,
        until: None,
        integrity: None,
    }
}

/// `data\downloads\catalog\mysql\md5\<version>.txt`: `<md5> <zip url>`.
fn md5_cache(layout: &Layout, v: &Version) -> PathBuf {
    Tool::Mysql
        .catalog_dir(layout)
        .join("md5")
        .join(format!("{v}.txt"))
}

/// The MD5 and the URL of the zip of `v`, as cached on an earlier install.
fn cached_source(layout: &Layout, v: &Version) -> Option<(String, String)> {
    let t = fs::read_to_string(md5_cache(layout, v)).ok()?;
    let (md5, url) = t.trim().split_once(' ')?;
    let md5 = md5.to_ascii_lowercase();
    (download::is_md5(&md5) && download::check_url(url).is_ok()).then(|| (md5, url.to_string()))
}

/// Loads the MySQL catalog (see the module docs).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Mysql.catalog_dir(layout),
        "tags.json",
        TAGS_URL,
        fetcher,
        refresh,
        |t| match parse_tags(t)? {
            v if v.is_empty() => Err(Error::BadData {
                what: TAGS_URL.into(),
                message: "no MySQL 8.4 tag".into(),
            }),
            _ => Ok(()),
        },
    )?;
    let versions = match &c.text {
        Some(t) => parse_tags(t)?,
        None => Vec::new(),
    };
    Ok(ToolCatalog {
        tool: Tool::Mysql,
        releases: versions
            .into_iter()
            .map(|v| match cached_source(layout, &v) {
                Some((md5, url)) => release(v, Some(md5), url),
                None => release(v, None, zip_url(&v)),
            })
            .collect(),
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// The MD5 in a `.md5` file of the CDN (`<md5>  <file>`), for `file`.
pub fn md5_from_file(text: &str, file: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (md5, name) = (it.next()?, it.next()?);
        (name.eq_ignore_ascii_case(file) && download::is_md5(md5)).then(|| md5.to_ascii_lowercase())
    })
}

/// Where the zip of `r` is, and its MD5: the `.md5` next to it in the
/// current folder of the CDN, else in the archives (cached: a published
/// version never changes). `Error::NoChecksum` when neither has it.
pub fn resolve_source(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    r: &ToolRelease,
) -> Result<(String, String)> {
    if let Some(s) = cached_source(layout, &r.version) {
        return Ok(s);
    }
    let file = zip_name(&r.version);
    for base in [CDN_CURRENT, CDN_ARCHIVES] {
        let url = format!("{base}{file}");
        match fetcher.text(&format!("{url}.md5")) {
            Ok(text) => {
                let md5 = md5_from_file(&text, &file).ok_or_else(|| Error::BadData {
                    what: format!("{url}.md5"),
                    message: format!("no MD5 for {file}"),
                })?;
                download::write_replace(
                    &md5_cache(layout, &r.version),
                    format!("{md5} {url}").as_bytes(),
                )?;
                return Ok((md5, url));
            }
            Err(Error::Http { status: 404, .. }) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(Error::NoChecksum {
        name: r.name.clone(),
    })
}

/// The source label of the checksum.
pub const MD5_SOURCE: &str = "MD5 from cdn.mysql.com (.md5)";

// ------------------------------------------------------------------ hooks

struct MysqlHooks;

/// The programs a MySQL folder must have.
const PROGRAMS: [&str; 4] = ["mysqld.exe", "mysql.exe", "mysqldump.exe", "mysqladmin.exe"];

/// `bin\mysqld.exe` and the clients exist, the version resource and
/// `mysqld --version` name `v`.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    for p in PROGRAMS {
        if !dir.join("bin").join(p).is_file() {
            return Err(check(name, format!("bin\\{p} not found in the zip")));
        }
    }
    let exe = dir.join(r"bin\mysqld.exe");
    match runner.file_version(&exe)? {
        Some(found) => {
            if let Some(found) = tools::version_resource_mismatch(v, found) {
                return Err(check(
                    name,
                    format!("mysqld.exe version resource is {found}"),
                ));
            }
        }
        None => return Err(check(name, "mysqld.exe has no version resource")),
    }
    let out = runner.run(&exe, &["--version".into()], &[])?;
    let text = first_line(&out);
    let three = format!("Ver {}.{}.{}", v.major, v.minor, v.patch);
    let ok = text
        .split_once(&three)
        .is_some_and(|(_, rest)| rest.starts_with(' ') || rest.starts_with('.') || rest.is_empty());
    if out.code != 0 || !ok {
        return Err(check(
            name,
            format!("unexpected mysqld --version: {text} {}", out.stderr.trim()),
        ));
    }
    Ok(text)
}

impl Hooks for MysqlHooks {
    fn running(&self, dir: &Path, _last: bool) -> Vec<u32> {
        crate::platform::winproc::running_under(dir, &["mysqld.exe"])
    }

    fn in_use_hint(&self) -> &'static str {
        "its server is running: stop it first (wb service stop mysql)"
    }

    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn expect(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        r: &ToolRelease,
    ) -> Result<(Expect, String)> {
        let (md5, _url) = resolve_source(layout, fetcher, r)?;
        Ok((
            Expect::Md5 {
                md5,
                source: MD5_SOURCE.into(),
            },
            MD5_SOURCE.into(),
        ))
    }

    fn download_url(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        r: &ToolRelease,
    ) -> Result<String> {
        resolve_source(layout, fetcher, r).map(|(_, url)| url)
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

// ------------------------------------------------------------------ my.ini

/// `C:/workbench/...`: the style of paths in `my.ini`.
fn forward(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// The `etc\mysql\my.ini` of Workbench, for the server on `port`.
pub fn my_ini(layout: &Layout, port: u16) -> String {
    let lines = [
        "# Generated by Workbench (wb mysql config). Do not edit by hand: it is",
        "# generated again, with a diff and a dated backup, by `wb mysql config`.",
        "# Item by item against the my.ini of Laragon: docs/reports/phase-8.md.",
        "",
        "[mysqld]",
        &format!("datadir=\"{}\"", forward(&layout.mysql_data_dir(SERIES))),
        &format!("port={port}"),
        "# Only local: IPv4 and IPv6 loopback (no Firewall prompt; `localhost`",
        "# connects at once).",
        "bind-address=127.0.0.1,::1",
        "# The X Protocol (33060) is not used.",
        "mysqlx=OFF",
        &format!("tmpdir=\"{}\"", forward(&layout.mysql_tmp())),
        "character-set-server=utf8mb4",
        "collation-server=utf8mb4_0900_ai_ci",
        "# The same values as the my.ini of Laragon:",
        "key_buffer_size=256M",
        "max_allowed_packet=512M",
        "table_open_cache=256",
        "sort_buffer_size=1M",
        "read_buffer_size=1M",
        "read_rnd_buffer_size=4M",
        "myisam_sort_buffer_size=64M",
        "thread_cache_size=8",
        "secure-file-priv=\"\"",
        "explicit_defaults_for_timestamp=1",
        "",
        "[mysqldump]",
        "quick",
        "max_allowed_packet=512M",
        "",
    ];
    lines.join("\r\n")
}

/// The arguments of the service: `--defaults-file` must come first.
pub fn server_args(layout: &Layout) -> Vec<String> {
    vec![
        format!("--defaults-file={}", layout.mysql_ini().display()),
        "--console".into(),
    ]
}

// ------------------------------------------------------------------ data

/// One entry of `mysql_upgrade_history`.
#[derive(Debug, Clone, Deserialize)]
struct UpgradeEntry {
    version: String,
}

#[derive(Debug, Clone, Deserialize)]
struct UpgradeHistory {
    #[serde(default)]
    upgrade_history: Vec<UpgradeEntry>,
}

/// The last version that ran on a data folder (`mysql_upgrade_history`).
pub fn data_version(dir: &Path) -> Option<Version> {
    let text = fs::read_to_string(dir.join("mysql_upgrade_history")).ok()?;
    let h: UpgradeHistory = serde_json::from_str(&text).ok()?;
    h.upgrade_history
        .last()
        .and_then(|e| Version::parse_with_update(&e.version))
}

/// How the last server on a data folder ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutdownCheck {
    /// The data folder.
    pub dir: PathBuf,
    /// `<host>.pid` files left in it (removed by a clean stop).
    pub pid_files: Vec<String>,
    /// The error log read (the newest `*.err` or `*.log` in the folder, or
    /// `log` when given).
    pub log: Option<PathBuf>,
    /// The last "ready for connections" comes after the last "Shutdown
    /// complete".
    pub log_says_running: bool,
    /// Every sign says the last stop was clean.
    pub clean: bool,
}

fn newest_log(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            (n.ends_with(".err") || n.ends_with(".log")) && e.path().is_file()
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Reads the signs of a clean stop in `dir` (and in `log`, when the error
/// log is elsewhere, as with Workbench: `data\logs\mysql.log`).
pub fn shutdown_check(dir: &Path, log: Option<&Path>) -> ShutdownCheck {
    let pid_files: Vec<String> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.to_ascii_lowercase().ends_with(".pid"))
                .collect()
        })
        .unwrap_or_default();
    let log = log.map(Path::to_path_buf).or_else(|| newest_log(dir));
    let text = log
        .as_ref()
        .and_then(|l| fs::read(l).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let ready = text.rfind("ready for connections");
    let down = text.rfind("Shutdown complete");
    let log_says_running = match (ready, down) {
        (Some(r), Some(d)) => r > d,
        (Some(_), None) => true,
        _ => false,
    };
    ShutdownCheck {
        dir: dir.to_path_buf(),
        clean: pid_files.is_empty() && !log_says_running,
        pid_files,
        log,
        log_says_running,
    }
}

/// The state of the data folder of Workbench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataState {
    pub dir: PathBuf,
    pub exists: bool,
    /// The last version that ran on it.
    pub version: Option<String>,
}

pub fn data_state(layout: &Layout) -> DataState {
    let dir = layout.mysql_data_dir(SERIES);
    DataState {
        exists: dir.join("mysql.ibd").is_file() || dir.join("mysql").is_dir(),
        version: data_version(&dir).map(|v| v.to_string()),
        dir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    /// The answer of the GitHub API on 2026-11-24 (trimmed to the fields read).
    const TAGS: &str = r#"[
 {"ref":"refs/tags/mysql-8.4.0","object":{"sha":"a"}},
 {"ref":"refs/tags/mysql-8.4.0-fc40","object":{"sha":"b"}},
 {"ref":"refs/tags/mysql-8.4.1-labs-mrs8-preview-release","object":{"sha":"c"}},
 {"ref":"refs/tags/mysql-8.4.10","object":{"sha":"d"}},
 {"ref":"refs/tags/mysql-8.4.13","object":{"sha":"e"}},
 {"ref":"refs/tags/mysql-8.4.13.1","object":{"sha":"f"}},
 {"ref":"refs/tags/mysql-8.4.3","object":{"sha":"g"}},
 {"ref":"refs/tags/mysql-8.40.0","object":{"sha":"h"}}
]"#;

    #[test]
    fn the_package_of_a_release_names_its_folder() {
        let v = Version::parse_with_update("8.4.13.1").unwrap();
        crate::testing::assert_package_owner(&[release(v, None, String::new())]);
    }

    #[test]
    fn reads_the_tags_and_the_md5_files() {
        let v: Vec<String> = parse_tags(TAGS)
            .unwrap()
            .iter()
            .map(|v| v.to_string())
            .collect();
        assert_eq!(v, ["8.4.13.1", "8.4.13", "8.4.10", "8.4.3", "8.4.0"]);
        assert!(parse_tags("{}").is_err());
        // The .md5 files of the CDN, as served on 2026-11-24.
        assert_eq!(
            md5_from_file(
                "d05e97a33b1bb0f49d88f09447bc3f9c  mysql-8.4.13.1-winx64.zip\n",
                "mysql-8.4.13.1-winx64.zip"
            )
            .as_deref(),
            Some("d05e97a33b1bb0f49d88f09447bc3f9c")
        );
        assert_eq!(
            md5_from_file(
                "28c56dda41e66c07512f2de5d0b9c8dc  mysql-8.4.3-winx64.zip",
                "mysql-8.4.13.1-winx64.zip"
            ),
            None,
            "the MD5 of another file"
        );
        assert_eq!(md5_from_file("<html>not found</html>", "x.zip"), None);
    }

    #[test]
    fn names_urls_and_folders() {
        let v = Version::parse_with_update("8.4.13.1").unwrap();
        assert_eq!(Tool::Mysql.folder_name(&v), "mysql-8.4.13.1-winx64");
        assert_eq!(
            Tool::Mysql.parse_folder("mysql-8.4.3-winx64"),
            Version::parse("8.4.3")
        );
        assert_eq!(
            zip_url(&v),
            "https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip"
        );
        assert!(download::check_url(&zip_url(&v)).is_ok());
        assert!(download::check_url(&format!("{}.md5", zip_url(&v))).is_ok());
        assert!(download::check_url(&format!("{CDN_ARCHIVES}mysql-8.4.3-winx64.zip.md5")).is_ok());
        assert!(download::check_url(TAGS_URL).is_ok());
    }

    #[test]
    fn my_ini_is_local_and_in_the_workbench_folders() {
        let l = Layout::new(r"C:\workbench");
        let ini = my_ini(&l, 3306);
        for want in [
            "datadir=\"C:/workbench/data/mysql/8.4\"\r\n",
            "port=3306\r\n",
            "bind-address=127.0.0.1,::1\r\n",
            "mysqlx=OFF\r\n",
            "tmpdir=\"C:/workbench/tmp/mysql\"\r\n",
            "character-set-server=utf8mb4\r\n",
            "max_allowed_packet=512M\r\n",
        ] {
            assert!(ini.contains(want), "{want}");
        }
        assert!(!ini.contains("password"));
        assert!(!ini.contains("0.0.0.0"));
        assert_eq!(
            server_args(&l)[0],
            r"--defaults-file=C:\workbench\etc\mysql\my.ini"
        );
    }

    #[test]
    fn reads_how_the_last_server_ended() {
        let t = TestDir::new("mysql-shutdown");
        let d = &t.path;
        fs::write(
            d.join("mysql_upgrade_history"),
            r#"{"file_format":"1","upgrade_history":[{"date":"2025-05-27 18:15:08","version":"8.4.3","maturity":"LTS","initialize":true}]}"#,
        )
        .unwrap();
        assert_eq!(data_version(d).unwrap().to_string(), "8.4.3");
        fs::write(d.join("PC.pid"), "11116").unwrap();
        fs::write(
            d.join("mysqld.log"),
            "x Shutdown complete (mysqld 8.4.3)\ny ready for connections. Version: '8.4.3'\n",
        )
        .unwrap();
        let c = shutdown_check(d, None);
        assert!(!c.clean && c.log_says_running);
        assert_eq!(c.pid_files, ["PC.pid"]);
        fs::remove_file(d.join("PC.pid")).unwrap();
        fs::write(
            d.join("mysqld.log"),
            "y ready for connections.\nx Normal shutdown.\nx Shutdown complete (mysqld 8.4.3)\n",
        )
        .unwrap();
        assert!(shutdown_check(d, None).clean);
    }
}

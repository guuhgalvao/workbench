//! Nginx (phase 9): the web server of the sites, the official Windows zip
//! of `nginx.org`.
//!
//! - **Catalog:** the directory listing `https://nginx.org/download/` (an
//!   autoindex with every `nginx-<x.y.z>.zip`, its date and size). A line
//!   with an even minor is **stable** (1.30), an odd one is **mainline**
//!   (1.31), the nginx convention. Only lines from [`MIN_LINE`] on.
//! - **Checksum:** nginx.org publishes only PGP signatures (`.asc`), no
//!   SHA-256 nor MD5: the SHA-256 of the first download goes to the manifest
//!   and is checked on the next ones (as for PECL), and the size must be the
//!   one of the listing.
//! - **Folders:** `bin\nginx\nginx-<x.y.z>` (the zip's top folder is
//!   dropped) and the `bin\nginx\current` junction (the version the service
//!   runs). Not in the PATH.
//! - **Check:** `nginx -v` (on stderr) names the version.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
};
use crate::util::semver::Version;

/// The directory listing with every zip.
pub const LIST_URL: &str = "https://nginx.org/download/";
/// The oldest line listed (older ones stay installable by an exact query
/// only if already in the cache: they are left out of the list).
pub const MIN_LINE: (u32, u32) = (1, 26);

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "nginx",
    label: "Nginx",
    exe: "nginx.exe",
    prefix: "nginx-",
    suffix: "",
    four_numbers: false,
    two_numbers: false,
    strip_root: true,
    version_resource: false,
    minor_lines: true,
    hooks: &NginxHooks,
};

/// The line of a version: stable (even minor) or mainline (odd minor).
pub fn channel_of(v: &Version) -> Channel {
    if v.minor.is_multiple_of(2) {
        Channel::Stable
    } else {
        Channel::Mainline
    }
}

static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"href="nginx-(\d+\.\d+\.\d+)\.zip">[^<]*</a>\s+(\d{2})-([A-Za-z]{3})-(\d{4})\s+\d{2}:\d{2}\s+(\d+)"#,
    )
    .expect("valid regex")
});

fn month(m: &str) -> Option<u32> {
    let i = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|x| x.eq_ignore_ascii_case(m))?;
    Some(i as u32 + 1)
}

/// The release of `v` (with the date and size of the listing).
pub fn release(v: Version, date: String, size: Option<u64>) -> ToolRelease {
    ToolRelease {
        tool: Tool::Nginx,
        version: v,
        name: Tool::Nginx.folder_name(&v),
        url: format!("{LIST_URL}nginx-{v}.zip"),
        file: format!("nginx-{v}.zip"),
        date,
        channel: channel_of(&v),
        lts: None,
        security: false,
        npm: None,
        size,
        sha256: None,
        md5: None,
        min_php: None,
        until: None,
        integrity: None,
    }
}

/// The Windows zips of the listing, newest first, from [`MIN_LINE`] on.
/// A listing without any zip is an error (the page changed).
pub fn parse_listing(text: &str) -> Result<Vec<ToolRelease>> {
    let mut out: Vec<ToolRelease> = ROW
        .captures_iter(text)
        .filter_map(|c| {
            let v = Version::parse(&c[1])?;
            if (v.major, v.minor) < MIN_LINE {
                return None;
            }
            let date = format!("{}-{:02}-{}", &c[4], month(&c[3])?, &c[2]);
            Some(release(v, date, c[5].parse().ok()))
        })
        .collect();
    if out.is_empty() {
        return Err(Error::BadData {
            what: LIST_URL.into(),
            message: "no nginx-<version>.zip in the listing".into(),
        });
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.version));
    out.dedup_by_key(|r| r.version);
    Ok(out)
}

/// Loads the Nginx catalog (cache `data\downloads\catalog\nginx\download.html`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Nginx.catalog_dir(layout),
        "download.html",
        LIST_URL,
        fetcher,
        refresh,
        |t| parse_listing(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Nginx,
        releases: match &c.text {
            Some(t) => parse_listing(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `nginx.exe` and `conf\mime.types` exist, and `nginx -v` names `v`.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("nginx.exe");
    if !exe.is_file() {
        return Err(check(name, "nginx.exe not found in the zip"));
    }
    for f in ["mime.types", "fastcgi.conf"] {
        if !dir.join("conf").join(f).is_file() {
            return Err(check(name, format!("conf\\{f} not found in the zip")));
        }
    }
    let out = runner.run(&exe, &["-v".into()], &[])?;
    let text = format!("{}{}", out.stdout, out.stderr);
    let want = format!("nginx/{v}");
    let line = text.lines().next().unwrap_or("").trim().to_string();
    let ok = text
        .split_once(&want)
        .is_some_and(|(_, rest)| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.'));
    if out.code != 0 || !ok {
        return Err(check(name, format!("unexpected nginx -v: {line}")));
    }
    Ok(line)
}

struct NginxHooks;

impl Hooks for NginxHooks {
    fn running(&self, dir: &Path, _last: bool) -> Vec<u32> {
        crate::platform::winproc::running_under(dir, &["nginx.exe"])
    }

    fn in_use_hint(&self) -> &'static str {
        "its server is running: stop it first (wb service stop nginx)"
    }

    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog> {
        load_catalog(layout, fetcher, refresh)
    }

    fn expect(&self, _: &Layout, _: &dyn Fetcher, _: &ToolRelease) -> Result<(Expect, String)> {
        Ok((Expect::Tofu, crate::install::download::TOFU_SOURCE.into()))
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        if let Some(size) = r.size {
            let zip = r.zip_path(ins.layout);
            let got = fs::metadata(&zip).map_err(|e| Error::io(&zip, e))?.len();
            if got != size {
                return Err(check(
                    &r.name,
                    format!("the zip has {got} bytes, the listing of nginx.org says {size}"),
                ));
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"<html>
<head><title>Index of /download/</title></head>
<body>
<h1>Index of /download/</h1><hr><pre><a href="../">../</a>
<a href="nginx-1.24.0.zip">nginx-1.24.0.zip</a>                                   11-Apr-2023 16:10             1912891
<a href="nginx-1.26.3.zip">nginx-1.26.3.zip</a>                                   05-Feb-2025 13:35             2155296
<a href="nginx-1.30.8.zip">nginx-1.30.8.zip</a>                                   19-Nov-2026 12:01             2775867
<a href="nginx-1.30.8.zip.asc">nginx-1.30.8.zip.asc</a>                           19-Nov-2026 12:01                 898
<a href="nginx-1.31.10.zip">nginx-1.31.10.zip</a>                                 23-Nov-2026 13:54             2797066
<a href="nginx-1.31.10.tar.gz">nginx-1.31.10.tar.gz</a>                           23-Nov-2026 13:54             1297066
</pre><hr></body>
</html>"#;

    #[test]
    fn the_listing_gives_the_zips_with_their_line() {
        let r = parse_listing(LISTING).unwrap();
        crate::testing::assert_package_owner(&r);
        let names: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
        assert_eq!(names, ["1.31.10", "1.30.8", "1.26.3"]);
        assert_eq!(r[0].channel, Channel::Mainline);
        assert_eq!(r[1].channel, Channel::Stable);
        assert_eq!(r[1].date, "2026-11-19");
        assert_eq!(r[1].size, Some(2775867));
        assert_eq!(r[1].url, "https://nginx.org/download/nginx-1.30.8.zip");
        assert_eq!(r[1].name, "nginx-1.30.8");
        assert!(parse_listing("<html>nothing</html>").is_err());
    }

    #[test]
    fn latest_is_the_newest_stable() {
        let c = ToolCatalog {
            tool: Tool::Nginx,
            releases: parse_listing(LISTING).unwrap(),
            fetched_at: None,
            refresh_error: None,
        };
        assert_eq!(c.find("latest").unwrap().version.to_string(), "1.30.8");
        assert_eq!(c.find("1.31").unwrap().version.to_string(), "1.31.10");
        // An update stays in its line: 1.30.x never becomes 1.31.
        let v = Version::parse("1.30.1").unwrap();
        assert_eq!(c.latest_patch(&v).unwrap().version.to_string(), "1.30.8");
        let v = Version::parse("1.26.3").unwrap();
        assert!(c.latest_patch(&v).is_none());
    }
}

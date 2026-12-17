//! PostgreSQL (phase 12): versions, `workbench.conf` and the data.
//!
//! - **Versions:** the binaries page of EDB
//!   (`www.enterprisedb.com/download-postgresql-binaries`), which links a
//!   `.sha256` next to every Windows x86-64 zip
//!   (`get.enterprisedb.com/postgresql/postgresql-<x.y>-<build>-windows-x64-binaries.zip`).
//!   The listing of `get.enterprisedb.com/postgresql/` answers 403, so the
//!   versions come from the links of that page. Cached in
//!   `data\downloads\catalog\postgresql\binaries.html`.
//! - **Checksum** (decided on 2026-11-30): the published `.sha256`, read on
//!   install and cached in `data\downloads\catalog\postgresql\sha256\<v>.txt`.
//! - **Folders:** `bin\postgresql\postgresql-<x.y>-windows-x64` (the zip's
//!   `pgsql` top folder is dropped; pgAdmin 4, StackBuilder, the docs and
//!   the debug symbols are not extracted), the `bin\postgresql\current`
//!   junction (the version the service runs) and the cluster in
//!   `data\postgresql\<major>`, apart from the binaries.
//! - **Lines:** a major version (18); an update stays in it. Moving the data
//!   to another major is a dump and a restore, never an update.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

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

/// The page that links every Windows zip and its `.sha256`.
pub const LIST_URL: &str = "https://www.enterprisedb.com/download-postgresql-binaries";
/// Where the zips and the `.sha256` files are.
pub const ZIP_BASE: &str = "https://get.enterprisedb.com/postgresql/";
/// The oldest major listed.
pub const MIN_MAJOR: u32 = 16;
/// The source label of the checksum.
pub const SHA_SOURCE: &str = "SHA-256 from get.enterprisedb.com (.sha256)";
/// The default port of the service.
pub const DEFAULT_PORT: u16 = 5432;

pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "postgresql",
    label: "PostgreSQL",
    exe: r"bin\postgres.exe",
    prefix: "postgresql-",
    suffix: "-windows-x64",
    four_numbers: false,
    two_numbers: true,
    strip_root: true,
    version_resource: false,
    minor_lines: false,
    hooks: &PostgresHooks,
};

/// The top folders of the zip that are not extracted (about 300 MB of the
/// 18 zip: the pgAdmin 4 desktop app, StackBuilder, the HTML docs and the
/// `.pdb` debug symbols).
pub const SKIPPED: [&str; 4] = ["pgAdmin 4", "StackBuilder", "doc", "symbols"];

/// The programs a PostgreSQL folder must have.
pub const PROGRAMS: [&str; 9] = [
    "postgres.exe",
    "pg_ctl.exe",
    "initdb.exe",
    "psql.exe",
    "pg_dump.exe",
    "pg_dumpall.exe",
    "pg_restore.exe",
    "pg_isready.exe",
    "pg_controldata.exe",
];

// ------------------------------------------------------------------ catalog

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"https://get\.enterprisedb\.com/postgresql/postgresql-(\d+\.\d+)-(\d+)-windows-x64-binaries\.zip\.sha256",
    )
    .expect("valid regex")
});

/// `postgresql-18.7-2-windows-x64-binaries.zip`.
pub fn zip_name(v: &Version, build: u32) -> String {
    format!("postgresql-{v}-{build}-windows-x64-binaries.zip")
}

/// The release of `v`, EDB build `build`.
pub fn release(v: Version, build: u32) -> ToolRelease {
    let file = zip_name(&v, build);
    ToolRelease {
        tool: Tool::Postgres,
        version: v,
        name: Tool::Postgres.folder_name(&v),
        url: format!("{ZIP_BASE}{file}"),
        file,
        date: String::new(),
        channel: Channel::Release,
        lts: None,
        security: false,
        npm: None,
        size: None,
        sha256: None,
        md5: None,
        min_php: None,
        until: None,
        integrity: None,
    }
}

/// The Windows x86-64 zips linked by the page, newest first, from
/// [`MIN_MAJOR`] on; for a version with more than one build, the newest
/// build. A page without any is an error (it changed).
pub fn parse_page(text: &str) -> Result<Vec<ToolRelease>> {
    let mut found: Vec<(Version, u32)> = LINK
        .captures_iter(text)
        .filter_map(|c| {
            let v = Version::parse_short(&c[1])?;
            let build: u32 = c[2].parse().ok()?;
            (v.major >= MIN_MAJOR).then_some((v, build))
        })
        .collect();
    if found.is_empty() {
        return Err(Error::BadData {
            what: LIST_URL.into(),
            message: "no Windows x86-64 zip (postgresql-<x.y>-<build>-windows-x64-binaries.zip.sha256) on the page".into(),
        });
    }
    found.sort_by(|a, b| b.cmp(a));
    found.dedup_by_key(|(v, _)| *v);
    Ok(found.into_iter().map(|(v, b)| release(v, b)).collect())
}

/// Loads the PostgreSQL catalog (see the module docs).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Postgres.catalog_dir(layout),
        "binaries.html",
        LIST_URL,
        fetcher,
        refresh,
        |t| parse_page(t).map(|_| ()),
    )?;
    let mut releases = match &c.text {
        Some(t) => parse_page(t)?,
        None => Vec::new(),
    };
    for r in &mut releases {
        r.sha256 = cached_sha(layout, r);
    }
    Ok(ToolCatalog {
        tool: Tool::Postgres,
        releases,
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// `data\downloads\catalog\postgresql\sha256\<zip>.txt`.
fn sha_cache(layout: &Layout, r: &ToolRelease) -> PathBuf {
    Tool::Postgres
        .catalog_dir(layout)
        .join("sha256")
        .join(format!("{}.txt", r.file))
}

fn cached_sha(layout: &Layout, r: &ToolRelease) -> Option<String> {
    let t = fs::read_to_string(sha_cache(layout, r)).ok()?;
    let s = t.trim().to_ascii_lowercase();
    download::is_sha256(&s).then_some(s)
}

/// The SHA-256 of `file` in a `.sha256` file (`<sha256>  <file>`, the
/// layout of `sha256sum`).
pub fn sha_from_file(text: &str, file: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (sha, name) = (it.next()?, it.next()?);
        let name = name.trim_start_matches('*');
        (name.eq_ignore_ascii_case(file) && download::is_sha256(sha))
            .then(|| sha.to_ascii_lowercase())
    })
}

/// The published SHA-256 of the zip of `r` (cached: a published zip never
/// changes).
pub fn resolve_sha(layout: &Layout, fetcher: &dyn Fetcher, r: &ToolRelease) -> Result<String> {
    if let Some(s) = cached_sha(layout, r) {
        return Ok(s);
    }
    let url = format!("{}.sha256", r.url);
    let text = match fetcher.text(&url) {
        Ok(t) => t,
        Err(Error::Http { status: 404, .. }) => {
            return Err(Error::NoChecksum {
                name: r.name.clone(),
            });
        }
        Err(e) => return Err(e),
    };
    let sha = sha_from_file(&text, &r.file).ok_or_else(|| Error::BadData {
        what: url.clone(),
        message: format!("no SHA-256 for {}", r.file),
    })?;
    download::write_replace(&sha_cache(layout, r), sha.as_bytes())?;
    Ok(sha)
}

// ------------------------------------------------------------------ server

/// The major version of a cluster (its `PG_VERSION` file).
pub fn data_major(data: &Path) -> Option<u32> {
    fs::read_to_string(data.join("PG_VERSION"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The command line of the server. What makes it safe is here, and not in
/// `postgresql.conf`: on the command line it wins over the file and over
/// `ALTER SYSTEM`.
/// - only the loopback (`127.0.0.1` and `::1`), on `port`;
/// - the log on stderr, which the supervisor writes and rotates
///   (`data\logs\postgresql.log`), in English (`lc_messages=C`), so the
///   clean stop can be checked ("database system is shut down").
pub fn server_args(data: &Path, port: u16) -> Vec<String> {
    let mut a = vec![
        "-D".to_string(),
        data.to_string_lossy().into_owned(),
        "-p".to_string(),
        port.to_string(),
    ];
    for (k, v) in [
        ("listen_addresses", "127.0.0.1,::1"),
        ("logging_collector", "off"),
        ("log_destination", "stderr"),
        ("lc_messages", "C"),
    ] {
        a.push("-c".into());
        a.push(format!("{k}={v}"));
    }
    a
}

/// `postgis-bundle-pg18-3.7.0x64.zip` -> 18.
fn data_major_of_name(file: &str) -> Option<u32> {
    let rest = file.strip_prefix("postgis-bundle-pg")?;
    rest.split('-').next()?.parse().ok()
}

/// The line the server writes when it accepts sessions.
pub const READY: &str = "database system is ready to accept connections";

/// The line the server writes when it stopped cleanly.
pub const SHUT_DOWN: &str = "database system is shut down";

// ------------------------------------------------------------------ checks

/// The programs exist and `postgres --version` names `v`
/// (`postgres (PostgreSQL) 18.7`).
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
    if !dir.join(r"share\postgresql.conf.sample").is_file() {
        return Err(check(
            name,
            "share\\postgresql.conf.sample not found in the zip",
        ));
    }
    let exe = dir.join(r"bin\postgres.exe");
    let out = runner.run(&exe, &["--version".into()], &[])?;
    let text = first_line(&out);
    if out.code != 0 || !version_line_names(&text, v) {
        return Err(check(
            name,
            format!(
                "unexpected postgres --version: {text} {}",
                out.stderr.trim()
            ),
        ));
    }
    Ok(text)
}

/// `postgres (PostgreSQL) 18.7` names 18.7, and not 18.70.
pub fn version_line_names(line: &str, v: &Version) -> bool {
    let want = format!("(PostgreSQL) {v}");
    line.split_once(&want)
        .is_some_and(|(_, rest)| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
}

struct PostgresHooks;

impl Hooks for PostgresHooks {
    fn running(&self, dir: &Path, _last: bool) -> Vec<u32> {
        crate::platform::winproc::running_under(dir, &["postgres.exe"])
    }

    fn in_use_hint(&self) -> &'static str {
        "its server is running: stop it first (wb service stop postgresql)"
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
        let sha256 = resolve_sha(layout, fetcher, r)?;
        Ok((
            Expect::Sha256 {
                sha256,
                source: SHA_SOURCE.into(),
            },
            SHA_SOURCE.into(),
        ))
    }

    fn skip_entry(&self, rel: &Path) -> bool {
        rel.components().next().is_some_and(|c| {
            let c = c.as_os_str().to_string_lossy();
            SKIPPED.iter().any(|s| s.eq_ignore_ascii_case(&c))
        })
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    /// An update keeps PostGIS: the version it replaces had one, the new
    /// one gets the same bundle (from `data\downloads`, else downloaded).
    fn carries_config(&self) -> bool {
        true
    }

    fn configure(
        &self,
        ins: &ToolInstaller<'_>,
        staging: &Path,
        carry: Option<&Path>,
    ) -> Result<()> {
        let Some(rec) = carry.and_then(crate::tools::postgis::read_record) else {
            return Ok(());
        };
        let Some(v) = Version::parse(&rec.version) else {
            return Ok(());
        };
        let major = if rec.major > 0 {
            rec.major
        } else {
            data_major_of_name(&rec.file).unwrap_or(0)
        };
        let b = crate::tools::postgis::Bundle::new(major, v);
        crate::tools::postgis::install(ins.layout, &ins.tools, &b, staging).map(|_| ())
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

    /// Pieces of the real page (2026-11-30): the links are in the HTML and
    /// again in the JSON of the Next.js payload.
    const PAGE: &str = r#"<div class="italic mt-16 mb-5">Binaries from installer<span class="font-semibold pl-1">Version <!-- -->18.7</span>
<a href="https://sbp.enterprisedb.com/getfile.jsp?fileid=1260725"><img alt="Windows x86-64"/></a><a class="link-default font-bold" target="_blank" rel="noopener noreferrer" href="https://get.enterprisedb.com/postgresql/postgresql-18.7-2-windows-x64-binaries.zip.sha256">checksum</a>
<a class="link-default font-bold" href="https://get.enterprisedb.com/postgresql/postgresql-18.7-1-windows-x64-binaries.zip.sha256">checksum</a>
<a href="https://get.enterprisedb.com/postgresql/postgresql-19.0-2-windows-x64-binaries.zip.sha256">checksum</a>
<a href="https://get.enterprisedb.com/postgresql/postgresql-17.12-2-windows-x64-binaries.zip.sha256">checksum</a>
<a href="https://get.enterprisedb.com/postgresql/postgresql-14.25-2-windows-x64-binaries.zip.sha256">checksum</a>
{\"href\":\"https://get.enterprisedb.com/postgresql/postgresql-18.7-2-windows-x64-binaries.zip.sha256\",\"children\":\"checksum\"}
<span>checksum unavailable</span>"#;

    #[test]
    fn the_page_gives_the_zips_with_their_build() {
        let r = parse_page(PAGE).unwrap();
        crate::testing::assert_package_owner(&r);
        let names: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
        assert_eq!(names, ["19.0", "18.7", "17.12"]);
        assert_eq!(
            r[1].url,
            "https://get.enterprisedb.com/postgresql/postgresql-18.7-2-windows-x64-binaries.zip"
        );
        assert_eq!(r[1].name, "postgresql-18.7-windows-x64");
        assert_eq!(r[1].file, "postgresql-18.7-2-windows-x64-binaries.zip");
        assert!(parse_page("<html>nothing</html>").is_err());
    }

    #[test]
    fn versions_have_two_numbers() {
        let v = Version::parse_short("18.7").unwrap();
        assert_eq!(v.to_string(), "18.7");
        assert!(Version::parse_short("18.7.1").is_none());
        assert_eq!(
            Tool::Postgres.parse_folder("postgresql-18.7-windows-x64"),
            Some(v)
        );
        assert!(v < Version::parse_short("18.10").unwrap());
        assert!(v.matches("18") && v.matches("18.7") && !v.matches("18.8"));
    }

    #[test]
    fn an_update_stays_in_the_major() {
        let c = ToolCatalog {
            tool: Tool::Postgres,
            releases: parse_page(PAGE).unwrap(),
            fetched_at: None,
            refresh_error: None,
        };
        assert_eq!(c.find("18").unwrap().version.to_string(), "18.7");
        let v = Version::parse_short("18.5").unwrap();
        assert_eq!(c.latest_patch(&v).unwrap().version.to_string(), "18.7");
        let v = Version::parse_short("18.7").unwrap();
        assert!(c.latest_patch(&v).is_none());
    }

    #[test]
    fn the_sha256_file_and_the_version_line() {
        let f = "520c8c6f19abb3b31fa83ec5e486e2f769eedd7593d94e60a7cda8a5bfb4df91  postgresql-17.12-2-windows-x64-binaries.zip\n";
        assert_eq!(
            sha_from_file(f, "postgresql-17.12-2-windows-x64-binaries.zip").unwrap(),
            "520c8c6f19abb3b31fa83ec5e486e2f769eedd7593d94e60a7cda8a5bfb4df91"
        );
        assert!(sha_from_file(f, "other.zip").is_none());
        let v = Version::parse_short("18.7").unwrap();
        assert!(version_line_names("postgres (PostgreSQL) 18.7", &v));
        assert!(!version_line_names("postgres (PostgreSQL) 18.70", &v));
        assert!(!version_line_names("postgres (PostgreSQL) 18.1", &v));
    }

    #[test]
    fn pgadmin_and_the_docs_are_not_extracted() {
        let h = PostgresHooks;
        assert!(h.skip_entry(Path::new(r"pgAdmin 4\runtime\pgAdmin4.exe")));
        assert!(h.skip_entry(Path::new(r"StackBuilder\bin\stackbuilder.exe")));
        assert!(h.skip_entry(Path::new(r"doc\postgresql\html\index.html")));
        assert!(!h.skip_entry(Path::new(r"bin\postgres.exe")));
        assert!(!h.skip_entry(Path::new(r"share\postgresql.conf.sample")));
    }
}

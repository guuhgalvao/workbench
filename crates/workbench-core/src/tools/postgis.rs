//! PostGIS for the PostgreSQL of Workbench (phase 12, approved on
//! 2026-11-30): projects with geographic data use it, and the EDB zip does
//! not bring it.
//!
//! - **Origin:** the Windows bundles of `download.osgeo.org`, only in
//!   `/postgis/windows/pg18/` (an autoindex with
//!   `postgis-bundle-pg18-<x.y.z>x64.zip` and its `.md5`, `<md5> *<file>`).
//! - **Checksum:** the published MD5 is checked, and the SHA-256 of the
//!   first download goes to the manifest (as for MySQL).
//! - **Install:** the bundle is extracted in `tmp\staging` and copied over
//!   the version folder of PostgreSQL (`bin`, `lib`, `share`, `gdal-data`,
//!   `utils`…), the way the installer of StackBuilder does it. A file it
//!   replaces is first copied to `data\backup\<ts>-postgis\`; the list of
//!   what was written goes to `<version>\postgis.json`. Only with the server
//!   stopped (its DLLs would be in use).
//! - **Updates of PostgreSQL:** a new minor version gets the same PostGIS
//!   (the `configure` hook of [`crate::tools::postgres`], from the cached zip).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::archive;
use crate::install::download::{self, Expect, Fetcher, Tools};
use crate::layout::Layout;
use crate::util::semver::Version;

/// The majors whose bundles may be downloaded (the approved path).
pub const MAJORS: [u32; 1] = [18];
/// The source label of the checksum.
pub const MD5_SOURCE: &str = "MD5 from download.osgeo.org (.md5)";
/// The file written in the version folder.
pub const RECORD: &str = "postgis.json";

/// `https://download.osgeo.org/postgis/windows/pg18/`.
pub fn list_url(major: u32) -> String {
    format!("https://download.osgeo.org/postgis/windows/pg{major}/")
}

/// `postgis-bundle-pg18-3.7.0x64.zip`.
pub fn zip_name(major: u32, v: &Version) -> String {
    format!("postgis-bundle-pg{major}-{v}x64.zip")
}

/// A bundle that can be installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub major: u32,
    pub version: Version,
    pub file: String,
    pub url: String,
}

impl Bundle {
    pub fn new(major: u32, version: Version) -> Bundle {
        let file = zip_name(major, &version);
        Bundle {
            url: format!("{}{file}", list_url(major)),
            major,
            version,
            file,
        }
    }

    /// `data\downloads\postgis\<file>`.
    pub fn zip_path(&self, layout: &Layout) -> PathBuf {
        layout.downloads_dir().join("postgis").join(&self.file)
    }
}

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"href="postgis-bundle-pg(\d+)-(\d+\.\d+\.\d+)x64\.zip""#).expect("valid regex")
});

/// The zips of the listing of `major`, newest first.
pub fn parse_listing(text: &str, major: u32) -> Vec<Bundle> {
    let mut v: Vec<Bundle> = LINK
        .captures_iter(text)
        .filter_map(|c| {
            let m: u32 = c[1].parse().ok()?;
            let v = Version::parse(&c[2])?;
            (m == major).then(|| Bundle::new(m, v))
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.version));
    v.dedup_by_key(|b| b.version);
    v
}

fn refuse_major(major: u32) -> Result<()> {
    if MAJORS.contains(&major) {
        Ok(())
    } else {
        Err(Error::Service {
            name: "PostGIS".into(),
            message: format!(
                "the bundles for PostgreSQL {major} are not an approved origin (only pg{})",
                MAJORS[0]
            ),
        })
    }
}

/// The bundles available for `major`, newest first.
pub fn available(fetcher: &dyn Fetcher, major: u32) -> Result<Vec<Bundle>> {
    refuse_major(major)?;
    let text = fetcher.text(&list_url(major))?;
    let v = parse_listing(&text, major);
    if v.is_empty() {
        return Err(Error::BadData {
            what: list_url(major),
            message: "no postgis-bundle-pg<major>-<x.y.z>x64.zip in the listing".into(),
        });
    }
    Ok(v)
}

/// The MD5 in a `.md5` file (`<md5> *<file>` or `<md5>  <file>`).
pub fn md5_from_file(text: &str, file: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let md5 = it.next()?;
        let name = it.next().map(|n| n.trim_start_matches('*'));
        let ok = name.is_none_or(|n| n.eq_ignore_ascii_case(file));
        (ok && download::is_md5(md5)).then(|| md5.to_ascii_lowercase())
    })
}

/// `data\downloads\catalog\postgis\<file>.md5.txt`.
fn md5_cache(layout: &Layout, b: &Bundle) -> PathBuf {
    layout
        .catalog_dir()
        .join("postgis")
        .join(format!("{}.md5.txt", b.file))
}

/// The published MD5 of `b` (cached: a published zip never changes).
pub fn resolve_md5(layout: &Layout, fetcher: &dyn Fetcher, b: &Bundle) -> Result<String> {
    if let Ok(t) = fs::read_to_string(md5_cache(layout, b)) {
        let t = t.trim().to_ascii_lowercase();
        if download::is_md5(&t) {
            return Ok(t);
        }
    }
    let url = format!("{}.md5", b.url);
    let text = fetcher.text(&url)?;
    let md5 = md5_from_file(&text, &b.file).ok_or_else(|| Error::BadData {
        what: url.clone(),
        message: format!("no MD5 for {}", b.file),
    })?;
    download::write_replace(&md5_cache(layout, b), md5.as_bytes())?;
    Ok(md5)
}

/// What `<version>\postgis.json` keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    #[serde(default)]
    pub major: u32,
    pub version: String,
    pub file: String,
    pub sha256: String,
    /// The files written, relative to the version folder.
    pub files: Vec<String>,
    /// Files of PostgreSQL the bundle replaced (their old copy is in
    /// `backup`).
    pub replaced: Vec<String>,
    pub backup: Option<PathBuf>,
}

/// The PostGIS of a version folder, if any (`postgis.json`, else the
/// `default_version` of `share\extension\postgis.control`).
pub fn installed(dir: &Path) -> Option<String> {
    if let Ok(t) = fs::read_to_string(dir.join(RECORD))
        && let Ok(r) = serde_json::from_str::<Record>(&t)
    {
        return Some(r.version);
    }
    let control = fs::read_to_string(dir.join(r"share\extension\postgis.control")).ok()?;
    control.lines().find_map(|l| {
        let v = l.trim().strip_prefix("default_version")?;
        Some(
            v.trim_start_matches([' ', '='])
                .trim()
                .trim_matches('\'')
                .to_string(),
        )
    })
}

pub fn read_record(dir: &Path) -> Option<Record> {
    serde_json::from_str(&fs::read_to_string(dir.join(RECORD)).ok()?).ok()
}

/// Downloads (or finds in `data\downloads`) the zip of `b`, checked.
pub fn fetch(layout: &Layout, tools: &Tools<'_>, b: &Bundle) -> Result<download::Fetched> {
    refuse_major(b.major)?;
    let md5 = resolve_md5(layout, tools.fetcher, b)?;
    download::fetch_verified(
        layout,
        tools,
        &b.url,
        &b.zip_path(layout),
        &Expect::Md5 {
            md5,
            source: MD5_SOURCE.into(),
        },
    )
}

/// The single top folder of a zip (`postgis-bundle-pg18-3.7.0x64`), when
/// every entry is under one.
fn single_top(zip: &Path) -> Result<bool> {
    let f = fs::File::open(zip).map_err(|e| Error::io(zip, e))?;
    let mut a = ::zip::ZipArchive::new(f).map_err(|e| archive::zip_err(zip, e))?;
    let mut top: Option<String> = None;
    for i in 0..a.len() {
        let e = a.by_index(i).map_err(|e| archive::zip_err(zip, e))?;
        let name = e
            .name()
            .map_err(|err| archive::zip_err(zip, err))?
            .replace('\\', "/");
        let first = name.split('/').next().unwrap_or("").to_string();
        if !name.contains('/') && !e.is_dir() {
            return Ok(false);
        }
        match &top {
            None => top = Some(first),
            Some(t) if t.eq_ignore_ascii_case(&first) => {}
            Some(_) => return Ok(false),
        }
    }
    Ok(top.is_some())
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in fs::read_dir(dir).map_err(|e| Error::io(dir, e))?.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, out)?;
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}

fn same_content(a: &Path, b: &Path) -> bool {
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => {
            download::sha256_file(a).ok() == download::sha256_file(b).ok()
        }
        _ => false,
    }
}

/// Copies the bundle `zip` over the version folder `dir` (see the module
/// docs); `backup_root` receives the files it replaces.
pub fn overlay(
    layout: &Layout,
    tools: &Tools<'_>,
    zip: &Path,
    sha256: &str,
    b: &Bundle,
    dir: &Path,
) -> Result<Record> {
    let staging = layout
        .staging_dir()
        .join(format!("postgis-{}-pg{}", b.version, b.major));
    if staging.exists() {
        tools.trash.trash(&staging)?;
    }
    fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;
    archive::extract_all(zip, &staging, tools, single_top(zip)?)?;
    if !staging.join(r"share\extension\postgis.control").is_file() {
        return Err(Error::BuildCheck {
            name: b.file.clone(),
            message: "share\\extension\\postgis.control not found in the zip".into(),
        });
    }
    let mut files = Vec::new();
    walk(&staging, &staging, &mut files)?;
    files.sort();
    let mut replaced = Vec::new();
    let mut backup = None;
    for rel in &files {
        let to = dir.join(rel);
        if to.is_file() && !same_content(&staging.join(rel), &to) {
            let bdir = backup
                .get_or_insert_with(|| layout.new_backup_dir("postgis"))
                .clone();
            let keep = bdir.join(rel);
            if let Some(p) = keep.parent() {
                fs::create_dir_all(p).map_err(|e| Error::io(p, e))?;
            }
            fs::copy(&to, &keep).map_err(|e| Error::io(&keep, e))?;
            replaced.push(rel.display().to_string());
        }
    }
    for rel in &files {
        let from = staging.join(rel);
        let to = dir.join(rel);
        if let Some(p) = to.parent() {
            fs::create_dir_all(p).map_err(|e| Error::io(p, e))?;
        }
        match fs::copy(&from, &to) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                return Err(Error::Service {
                    name: "PostGIS".into(),
                    message: format!(
                        "{} is in use (stop PostgreSQL first); the files copied so far stay, the replaced ones are in {}",
                        to.display(),
                        backup
                            .as_ref()
                            .map(|b| b.display().to_string())
                            .unwrap_or_else(|| "no backup".into())
                    ),
                });
            }
            Err(e) => return Err(Error::io(&to, e)),
        }
    }
    let record = Record {
        major: b.major,
        version: b.version.to_string(),
        file: b.file.clone(),
        sha256: sha256.to_string(),
        files: files.iter().map(|p| p.display().to_string()).collect(),
        replaced,
        backup,
    };
    let text = serde_json::to_string_pretty(&record).map_err(|e| Error::Json {
        path: dir.join(RECORD),
        source: e,
    })?;
    download::write_replace(&dir.join(RECORD), text.as_bytes())?;
    tools.trash.trash(&staging)?;
    Ok(record)
}

/// Downloads and installs `b` into the version folder `dir`.
pub fn install(layout: &Layout, tools: &Tools<'_>, b: &Bundle, dir: &Path) -> Result<Record> {
    let f = fetch(layout, tools, b)?;
    overlay(layout, tools, &f.path, &f.sha256, b, dir)
}

/// The environment of the server for PostGIS: the GDAL data of the bundle
/// (raster) and the PROJ data (`ST_Transform`), when present.
pub fn server_env(dir: &Path) -> Vec<(String, String)> {
    let mut env = Vec::new();
    let gdal = dir.join("gdal-data");
    if gdal.is_dir() {
        env.push(("GDAL_DATA".into(), gdal.display().to_string()));
    }
    if let Ok(rd) = fs::read_dir(dir.join(r"share\contrib")) {
        let mut projs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path().join("proj"))
            .filter(|p| p.join("proj.db").is_file())
            .collect();
        projs.sort();
        if let Some(p) = projs.pop() {
            env.push(("PROJ_DATA".into(), p.display().to_string()));
            env.push(("PROJ_LIB".into(), p.display().to_string()));
        }
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
    use crate::testing::{TestDir, write_zip};

    const LISTING: &str = r#"<tr><td class="link"><a href="postgis-bundle-pg18-3.7.0x64.zip" title="x">postgis-bundle-pg18-3.7.0x64.zip</a></td></tr>
<tr><td class="link"><a href="postgis-bundle-pg18-3.7.0x64.zip.md5">x</a></td></tr>
<tr><td class="link"><a href="postgis-bundle-pg18-3.6.2x64.zip">x</a></td></tr>
<tr><td class="link"><a href="postgis-bundle-pg18x64-setup-3.7.0-3.exe">x</a></td></tr>"#;

    #[test]
    fn the_listing_and_the_md5() {
        let v = parse_listing(LISTING, 18);
        let names: Vec<String> = v.iter().map(|b| b.version.to_string()).collect();
        assert_eq!(names, ["3.7.0", "3.6.2"]);
        assert_eq!(
            v[0].url,
            "https://download.osgeo.org/postgis/windows/pg18/postgis-bundle-pg18-3.7.0x64.zip"
        );
        assert!(parse_listing(LISTING, 17).is_empty());
        let f = "41338f5310a8f3ad26e903f8aaacd83 *postgis-bundle-pg18-3.7.0x64.zip\n";
        assert!(
            md5_from_file(f, "postgis-bundle-pg18-3.7.0x64.zip").is_none(),
            "31 digits"
        );
        let f = "41338f5310a8f3ad26e903f8aaaccd83 *postgis-bundle-pg18-3.7.0x64.zip\n";
        assert_eq!(
            md5_from_file(f, "postgis-bundle-pg18-3.7.0x64.zip").as_deref(),
            Some("41338f5310a8f3ad26e903f8aaaccd83")
        );
        assert!(md5_from_file(f, "other.zip").is_none());
        assert!(refuse_major(17).is_err());
        assert!(download::check_url(&list_url(18)).is_ok());
        assert!(
            download::check_url(&list_url(17)).is_err(),
            "only pg18 is approved"
        );
    }

    #[test]
    fn the_bundle_goes_over_the_version_with_a_backup() {
        let t = TestDir::new("postgis-overlay");
        let l = t.layout();
        let dir = crate::testing::fake_postgres_install(&l, "18.7");
        fs::write(dir.join(r"lib\libxml2.dll"), b"old").unwrap();
        let server = t.path.join("server");
        let b = Bundle::new(18, Version::parse("3.7.0").unwrap());
        let zip = server.join(r"postgis\windows\pg18").join(&b.file);
        write_zip(
            &zip,
            &[
                (
                    "postgis-bundle-pg18-3.7.0x64/share/extension/postgis.control".into(),
                    b"default_version = '3.7.0'\n".to_vec(),
                ),
                (
                    "postgis-bundle-pg18-3.7.0x64/lib/postgis-3.dll".into(),
                    b"dll".to_vec(),
                ),
                (
                    "postgis-bundle-pg18-3.7.0x64/lib/libxml2.dll".into(),
                    b"new".to_vec(),
                ),
                (
                    "postgis-bundle-pg18-3.7.0x64/gdal-data/gdalvrt.xsd".into(),
                    b"x".to_vec(),
                ),
                (
                    "postgis-bundle-pg18-3.7.0x64/share/contrib/postgis-3.7/proj/proj.db".into(),
                    b"db".to_vec(),
                ),
            ],
        );
        let md5 = download::hash_file(&zip, true).unwrap().1.unwrap();
        fs::write(
            zip.with_file_name(format!("{}.md5", b.file)),
            format!("{md5} *{}\n", b.file),
        )
        .unwrap();
        let fetcher = DirFetcher { dir: server };
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        let tools = Tools {
            fetcher: &fetcher,
            trash: &trash,
            progress: &NoProgress,
        };
        assert_eq!(installed(&dir), None);
        let r = install(&l, &tools, &b, &dir).unwrap();
        assert_eq!(r.replaced, [r"lib\libxml2.dll"]);
        let keep = r.backup.as_ref().unwrap().join(r"lib\libxml2.dll");
        assert_eq!(fs::read(keep).unwrap(), b"old");
        assert_eq!(fs::read(dir.join(r"lib\libxml2.dll")).unwrap(), b"new");
        assert!(dir.join(r"lib\postgis-3.dll").is_file());
        assert_eq!(installed(&dir).as_deref(), Some("3.7.0"));
        let env = server_env(&dir);
        assert!(env.iter().any(|(k, _)| k == "GDAL_DATA"));
        assert!(
            env.iter()
                .any(|(k, v)| k == "PROJ_DATA" && v.ends_with("proj"))
        );
        // Again: nothing differs any more, nothing is replaced.
        let r = install(&l, &tools, &b, &dir).unwrap();
        assert!(r.replaced.is_empty());
        // A wrong MD5: refused.
        let b2 = Bundle::new(18, Version::parse("3.7.1").unwrap());
        let zip2 = fetcher.dir.join(r"postgis\windows\pg18").join(&b2.file);
        fs::copy(&zip, &zip2).unwrap();
        fs::write(
            zip2.with_file_name(format!("{}.md5", b2.file)),
            format!("{} *{}\n", "0".repeat(32), b2.file),
        )
        .unwrap();
        assert!(matches!(
            install(&l, &tools, &b2, &dir),
            Err(Error::Md5Mismatch { .. })
        ));
    }
}

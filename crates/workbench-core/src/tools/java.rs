//! Java (phase 20, approved on 2026-12-09): the Temurin JDK of Adoptium.
//!
//! - Catalog: `api.adoptium.net` (only queried): the release lines, then the
//!   newest GA build of each LTS line and of the newest feature release, with
//!   its SHA-256 (`checksum`) and the zip in the GitHub releases of
//!   `adoptium/temurin<N>-binaries`. Cached in `data\downloads\catalog\java`.
//! - Folders: `bin\java\jdk-<x.y.z[.p]>-win-x64` (the zip has a top folder)
//!   and the `bin\java\current` junction. A line is the major (17, 21, 25).
//!   LTS lines from 17 are listed; 8 and 11 and the non-LTS only with `--all`.
//! - Environment (user, by "Integrate this PC", only with a JDK of Workbench
//!   installed): `JAVA_HOME = bin\java\current`, and `current\bin` in the PATH.
//!   `GRADLE_USER_HOME` and `ANDROID_USER_HOME` are never touched.
//! - The Authenticode signature of `java.exe` is checked on install, and the
//!   `release` file of the JDK.
//! - A version with a `java.exe` running from it (a Gradle daemon) is not
//!   removed.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::platform::winproc;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
};
use crate::util::semver::Version;

/// `bin\java\jdk-<x.y.z[.p]>-win-x64`.
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "java",
    label: "Java",
    exe: r"bin\java.exe",
    prefix: "jdk-",
    suffix: "-win-x64",
    four_numbers: true,
    two_numbers: false,
    strip_root: true,
    version_resource: false,
    minor_lines: false,
    hooks: &JavaHooks,
};

/// The release lines Adoptium has.
pub const AVAILABLE_URL: &str = "https://api.adoptium.net/v3/info/available_releases";
/// The lines from this one are listed without `--all`; the older LTS ones
/// (8, 11) are for old Gradle and Android projects.
pub const FIRST_LISTED_LTS: u32 = 17;
/// The oldest line offered at all.
const OLDEST_LINE: u32 = 8;

pub const HOME_VAR: &str = "JAVA_HOME";

/// The elevated script that takes the Java of the system out of the system
/// PATH (and its `JAVA_HOME`).
pub const SYSTEM_SCRIPT: &str = "wb admin run java-system --apply";

/// Names of the publisher in the Authenticode signature of `java.exe`.
pub const SIGNERS: [&str; 2] = ["Eclipse", "Adoptium"];

/// The newest GA build of a line.
pub fn assets_url(line: u32) -> String {
    format!(
        "https://api.adoptium.net/v3/assets/latest/{line}/hotspot\
         ?architecture=x64&image_type=jdk&os=windows&vendor=eclipse"
    )
}

struct JavaHooks;

impl Hooks for JavaHooks {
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
        let sha256 = r.sha256.clone().ok_or_else(|| Error::NoChecksum {
            name: r.name.clone(),
        })?;
        let source = "api.adoptium.net".to_string();
        Ok((
            Expect::Sha256 {
                sha256,
                source: source.clone(),
            },
            source,
        ))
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

    fn running(&self, dir: &Path, _last: bool) -> Vec<u32> {
        running_from(dir)
    }

    fn in_use_hint(&self) -> &'static str {
        "probably a Gradle daemon: stop them first (gradlew --stop)"
    }
}

/// The user variable Java needs, with the Workbench value.
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    vec![(HOME_VAR, layout.java_current_link())]
}

#[derive(Deserialize)]
struct Available {
    available_lts_releases: Vec<u32>,
    most_recent_feature_release: u32,
}

#[derive(Deserialize)]
struct Asset {
    version: AssetVersion,
    binary: Binary,
}

#[derive(Deserialize)]
struct AssetVersion {
    major: u32,
    #[serde(default)]
    minor: u32,
    #[serde(default)]
    security: u32,
    #[serde(default)]
    patch: u32,
}

#[derive(Deserialize)]
struct Binary {
    architecture: String,
    image_type: String,
    os: String,
    #[serde(default)]
    updated_at: String,
    package: Package,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    link: String,
    checksum: String,
    #[serde(default)]
    size: Option<u64>,
}

fn bad(url: &str, message: impl Into<String>) -> Error {
    Error::BadData {
        what: url.to_string(),
        message: message.into(),
    }
}

/// The lines to list, oldest first, and whether each is an LTS.
pub fn parse_available(text: &str) -> Result<Vec<(u32, bool)>> {
    let a: Available = serde_json::from_str(text).map_err(|e| bad(AVAILABLE_URL, e.to_string()))?;
    let mut lines: Vec<(u32, bool)> = a
        .available_lts_releases
        .iter()
        .filter(|n| **n >= OLDEST_LINE)
        .map(|n| (*n, true))
        .collect();
    let newest = a.most_recent_feature_release;
    if newest >= OLDEST_LINE && !a.available_lts_releases.contains(&newest) {
        lines.push((newest, false));
    }
    if lines.is_empty() {
        return Err(bad(AVAILABLE_URL, "no release line"));
    }
    lines.sort_unstable();
    Ok(lines)
}

/// The zip of line `n` must be the JDK of `adoptium/temurin<n>-binaries`:
/// `…/releases/download/jdk…/OpenJDK<n>U-jdk_x64_windows_hotspot_….zip`.
fn is_temurin_zip(line: u32, url: &str, name: &str) -> bool {
    let prefix = format!("https://github.com/adoptium/temurin{line}-binaries/releases/download/");
    let Some(rest) = url.strip_prefix(&prefix) else {
        return false;
    };
    let Some((tag, file)) = rest.split_once('/') else {
        return false;
    };
    tag.starts_with("jdk")
        && !tag.contains(['?', '#'])
        && file == name
        && file.starts_with(&format!("OpenJDK{line}U-jdk_x64_windows_hotspot_"))
        && file.ends_with(".zip")
        && !file.contains(['/', '\\', '?', '#'])
}

/// The GA builds in the answer of [`assets_url`] for `line`.
pub fn parse_assets(text: &str, line: u32, lts: bool) -> Result<Vec<ToolRelease>> {
    let url = assets_url(line);
    let assets: Vec<Asset> = serde_json::from_str(text).map_err(|e| bad(&url, e.to_string()))?;
    let channel = match (lts, line >= FIRST_LISTED_LTS) {
        (true, true) => Channel::Lts,
        (true, false) => Channel::Release,
        (false, _) => Channel::Current,
    };
    Ok(assets
        .into_iter()
        .filter(|a| {
            a.version.major == line
                && a.binary.os == "windows"
                && a.binary.architecture == "x64"
                && a.binary.image_type == "jdk"
                && is_temurin_zip(line, &a.binary.package.link, &a.binary.package.name)
                && a.binary.package.checksum.len() == 64
                && a.binary
                    .package
                    .checksum
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit())
        })
        .map(|a| {
            let mut version = Version::new(a.version.major, a.version.minor, a.version.security);
            version.update = a.version.patch;
            ToolRelease {
                tool: Tool::Java,
                version,
                name: Tool::Java.folder_name(&version),
                url: a.binary.package.link,
                file: format!("{version}/{}", a.binary.package.name),
                date: a.binary.updated_at.chars().take(10).collect(),
                channel,
                lts: lts.then(|| "LTS".to_string()),
                security: false,
                npm: None,
                size: a.binary.package.size,
                sha256: Some(a.binary.package.checksum),
                md5: None,
                min_php: None,
                until: None,
                integrity: None,
            }
        })
        .collect())
}

/// Loads the Java catalog: the lines, then the newest build of each. A line
/// that fails is left out and reported in `refresh_error`.
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let dir = Tool::Java.catalog_dir(layout);
    let available = tools::cached_text(
        &dir,
        "available.json",
        AVAILABLE_URL,
        fetcher,
        refresh,
        |t| parse_available(t).map(|_| ()),
    )?;
    let mut releases = Vec::new();
    let mut refresh_error = available.refresh_error;
    let lines = match &available.text {
        Some(t) => parse_available(t)?,
        None => Vec::new(),
    };
    let mut first_error = None;
    for (line, lts) in &lines {
        let c = tools::cached_text(
            &dir.join(line.to_string()),
            "assets.json",
            &assets_url(*line),
            fetcher,
            refresh,
            |t| parse_assets(t, *line, *lts).map(|_| ()),
        );
        match c {
            Ok(c) => {
                refresh_error = refresh_error.or(c.refresh_error);
                if let Some(t) = &c.text {
                    releases.extend(parse_assets(t, *line, *lts)?);
                }
            }
            Err(e) => {
                refresh_error = refresh_error.or_else(|| Some(format!("Java {line}: {e}")));
                first_error.get_or_insert(e);
            }
        }
    }
    if releases.is_empty()
        && let Some(e) = first_error
    {
        return Err(e);
    }
    releases.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(ToolCatalog {
        tool: Tool::Java,
        releases,
        fetched_at: available.fetched_at,
        refresh_error,
    })
}

/// The `KEY="value"` lines of the `release` file of a JDK.
pub fn read_release(dir: &Path) -> Option<HashMap<String, String>> {
    let text = fs::read_to_string(dir.join("release")).ok()?;
    Some(
        text.lines()
            .filter_map(|l| {
                let (k, v) = l.split_once('=')?;
                Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
            })
            .collect(),
    )
}

/// `17.0.21.1`, `25`, `1.8.0_514` (Java 8) as a [`Version`] of the folder.
pub fn parse_java_version(s: &str) -> Option<Version> {
    if let Some(update) = s.strip_prefix("1.8.0_") {
        let n = update.split(['-', '+']).next()?;
        return Version::parse(&format!("8.0.{n}"));
    }
    let core = s.split(['-', '+']).next()?;
    let parts: Vec<&str> = core.split('.').collect();
    match parts.len() {
        1 => Version::parse(&format!("{}.0.0", parts[0])),
        2 => Version::parse(&format!("{}.{}.0", parts[0], parts[1])),
        _ => Version::parse_with_update(core),
    }
}

/// The version `java -version` prints (`openjdk version "17.0.21.1" …`),
/// skipping the "Picked up JAVA_TOOL_OPTIONS" lines.
fn printed_version(text: &str) -> Option<&str> {
    let line = text.lines().find(|l| l.contains(" version \""))?;
    line.split('"').nth(1)
}

/// `bin\java.exe` and `bin\javac.exe` run, print `v`, and the `release` file
/// says a Temurin JDK for x64. Returns the full version (`17.0.21.1+2`).
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let java = dir.join(r"bin\java.exe");
    let javac = dir.join(r"bin\javac.exe");
    for (exe, label) in [(&java, r"bin\java.exe"), (&javac, r"bin\javac.exe")] {
        if !exe.is_file() {
            return Err(check(name, format!("{label} not found in the zip")));
        }
    }
    if (9..25).contains(&v.major) && !dir.join("jmods").is_dir() {
        return Err(check(name, "the jmods folder is missing"));
    }
    match runner.signer(&java)? {
        Some(s) if SIGNERS.iter().any(|n| s.contains(n)) => {}
        Some(s) => {
            return Err(check(
                name,
                format!("java.exe is signed by {s}, not by the publisher of Temurin"),
            ));
        }
        None => return Err(check(name, "java.exe has no valid Authenticode signature")),
    }
    let release = read_release(dir).ok_or_else(|| check(name, "the release file is missing"))?;
    let expect = |key: &str, ok: &[&str]| match release.get(key) {
        Some(found) if !ok.iter().any(|o| found.contains(o)) => Err(check(
            name,
            format!("unexpected {key} in the release file: {found}"),
        )),
        _ => Ok(()),
    };
    expect("IMPLEMENTOR", &["Adoptium", "Temurin", "Eclipse"])?;
    expect("IMAGE_TYPE", &["JDK"])?;
    expect("OS_ARCH", &["x86_64", "amd64"])?;

    let out = runner.run(&java, &["-version".into()], &[])?;
    let text = format!("{}\n{}", out.stderr, out.stdout);
    let printed = printed_version(&text);
    if out.code != 0 || printed.and_then(parse_java_version) != Some(*v) {
        return Err(check(
            name,
            format!(
                "unexpected java -version: {}",
                printed.unwrap_or_else(|| text.trim())
            ),
        ));
    }
    let out = runner.run(&javac, &["-version".into()], &[])?;
    if out.code != 0 {
        return Err(check(
            name,
            format!("javac -version failed: {}", out.stderr.trim()),
        ));
    }
    Ok(match release.get("JAVA_RUNTIME_VERSION") {
        Some(r) => r.trim_end_matches("-LTS").to_string(),
        None => printed.unwrap_or_default().to_string(),
    })
}

/// The PIDs of the `java.exe` and `javaw.exe` running from `dir` (a Gradle
/// daemon, a Metro server). Paths are compared after resolving junctions: a
/// process started through `current` runs from the version folder.
pub fn running_from(dir: &Path) -> Vec<u32> {
    winproc::running_under(dir, &["java.exe", "javaw.exe"])
}

#[cfg(test)]
mod tests;

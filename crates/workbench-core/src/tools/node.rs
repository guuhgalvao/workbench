//! Node: the catalog of `nodejs.org`, the checks of an install and npm.
//!
//! - Catalog: `https://nodejs.org/dist/index.json`, only stable versions with
//!   a `win-x64-zip`, from Node [`MIN_MAJOR`]. LTS lines and the "Current"
//!   line (newer than every LTS line) are listed; older lines that never
//!   became LTS are not.
//! - SHA-256: the line of the zip in the `SHASUMS256.txt` of the version,
//!   cached in `data\downloads\catalog\node\shasums\`.
//! - npm: the zip has no built-in npmrc, so the npm `prefix` is the folder of
//!   `node.exe`: global packages are per version (through the junction,
//!   `bin\node\current`). The cache goes to `data\npm\cache`, set in the
//!   global npmrc of that prefix, `<version>\etc\npmrc` (it survives an
//!   `npm i -g npm`, which replaces `node_modules\npm`).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::install::download::{self, Expect, Fetcher};
use crate::layout::Layout;
use crate::php::catalog::Refresh;
use crate::platform::exec::Runner;
use crate::platform::pathvar;
use crate::tools::{
    self, Channel, Hooks, Tool, ToolCatalog, ToolInstaller, ToolRelease, ToolSpec, check,
    first_line,
};
use crate::util::semver::Version;

/// `https://nodejs.org/dist/`.
pub const DIST: &str = "https://nodejs.org/dist/";
/// The index of every release.
pub const INDEX_URL: &str = "https://nodejs.org/dist/index.json";
/// Oldest major line listed.
pub const MIN_MAJOR: u32 = 16;

/// `bin\node\node-v<x.y.z>-win-x64` (the zip has that top folder).
pub(crate) static SPEC: ToolSpec = ToolSpec {
    key: "node",
    label: "Node",
    exe: "node.exe",
    prefix: "node-v",
    suffix: "-win-x64",
    four_numbers: false,
    two_numbers: false,
    strip_root: true,
    version_resource: true,
    minor_lines: false,
    hooks: &NodeHooks,
};

struct NodeHooks;

impl Hooks for NodeHooks {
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
        let (sha256, source) = resolve_sha256(layout, fetcher, r)?;
        Ok((
            Expect::Sha256 {
                sha256,
                source: source.to_string(),
            },
            source.to_string(),
        ))
    }

    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()> {
        check_build(ins.runner, &r.name, &r.version, dir).map(|_| ())
    }

    fn configure(
        &self,
        ins: &ToolInstaller<'_>,
        staging: &Path,
        carry: Option<&Path>,
    ) -> Result<()> {
        write_npmrc(ins.layout, staging, carry)
    }

    fn validate(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, staging: &Path) -> Result<()> {
        check_npm(ins.layout, ins.runner, &r.name, staging).map(|_| ())
    }

    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)> {
        check_final(ins.layout, ins.runner, &r.name, &r.version, dir)
    }

    fn carries_config(&self) -> bool {
        true
    }

    fn globals(&self, dir: &Path) -> Vec<String> {
        globals(dir)
    }
}

#[derive(Debug, Deserialize)]
struct IndexEntry {
    version: String,
    date: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    lts: serde_json::Value,
    #[serde(default)]
    security: bool,
    npm: Option<String>,
}

/// Parses `index.json` into releases, newest first.
pub fn parse_index(text: &str) -> Result<Vec<ToolRelease>> {
    let rows: Vec<IndexEntry> = serde_json::from_str(text).map_err(|e| Error::BadData {
        what: INDEX_URL.into(),
        message: e.to_string(),
    })?;
    let mut picked: Vec<(Version, IndexEntry)> = rows
        .into_iter()
        .filter_map(|r| {
            let v = Version::parse(&r.version)?;
            (v.major >= MIN_MAJOR && r.files.iter().any(|f| f == "win-x64-zip")).then_some((v, r))
        })
        .collect();
    picked.sort_by_key(|p| std::cmp::Reverse(p.0));
    // The codename of each LTS line (from its newest LTS release).
    let mut codename: HashMap<u32, String> = HashMap::new();
    for (v, r) in &picked {
        if let Some(name) = r.lts.as_str()
            && !codename.contains_key(&v.major)
        {
            codename.insert(v.major, name.to_string());
        }
    }
    let newest_lts = codename.keys().copied().max().unwrap_or(0);
    Ok(picked
        .into_iter()
        .map(|(v, r)| {
            let lts = codename.get(&v.major).cloned();
            let channel = if lts.is_some() {
                Channel::Lts
            } else if v.major > newest_lts {
                Channel::Current
            } else {
                Channel::Old
            };
            let file = format!("node-v{v}-win-x64.zip");
            ToolRelease {
                tool: Tool::Node,
                version: v,
                name: Tool::Node.folder_name(&v),
                url: format!("{DIST}v{v}/{file}"),
                file,
                date: r.date,
                channel,
                lts,
                security: r.security,
                npm: r.npm,
                size: None,
                sha256: None,
                md5: None,
                min_php: None,
                until: None,
                integrity: None,
            }
        })
        .collect())
}

/// Loads the Node catalog (cache: `data\downloads\catalog\node\index.json`).
pub fn load_catalog(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    refresh: Refresh,
) -> Result<ToolCatalog> {
    let c = tools::cached_text(
        &Tool::Node.catalog_dir(layout),
        "index.json",
        INDEX_URL,
        fetcher,
        refresh,
        |t| parse_index(t).map(|_| ()),
    )?;
    Ok(ToolCatalog {
        tool: Tool::Node,
        releases: match &c.text {
            Some(t) => parse_index(t)?,
            None => Vec::new(),
        },
        fetched_at: c.fetched_at,
        refresh_error: c.refresh_error,
    })
}

/// The SHA-256 of `file` in a `SHASUMS256.txt`.
pub fn sha_from_shasums(text: &str, file: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (hash, name) = (it.next()?, it.next()?);
        (name.eq_ignore_ascii_case(file) && download::is_sha256(hash))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// The SHA-256 of the zip of a release, from its `SHASUMS256.txt` (cached:
/// a published version never changes).
pub fn resolve_sha256(
    layout: &Layout,
    fetcher: &dyn Fetcher,
    r: &ToolRelease,
) -> Result<(String, &'static str)> {
    let dir = Tool::Node.catalog_dir(layout).join("shasums");
    let cache = dir.join(format!("v{}.txt", r.version));
    let url = format!("{DIST}v{}/SHASUMS256.txt", r.version);
    let text = match fs::read_to_string(&cache) {
        Ok(t) if sha_from_shasums(&t, &r.file).is_some() => t,
        _ => {
            let t = fetcher.text(&url)?;
            if sha_from_shasums(&t, &r.file).is_some() {
                download::write_replace(&cache, t.as_bytes())?;
            }
            t
        }
    };
    let sha = sha_from_shasums(&text, &r.file).ok_or_else(|| Error::NoChecksum {
        name: r.name.clone(),
    })?;
    Ok((sha, "SHASUMS256.txt"))
}

/// `node.exe` exists, its version resource and `node -v` say `v`.
pub(crate) fn check_build(
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("node.exe");
    if !exe.is_file() {
        return Err(check(name, "node.exe not found in the zip"));
    }
    match runner.file_version(&exe)? {
        Some((a, b, c, _))
            if (u32::from(a), u32::from(b), u32::from(c)) == (v.major, v.minor, v.patch) => {}
        Some((a, b, c, _)) => {
            return Err(check(
                name,
                format!("node.exe version resource is {a}.{b}.{c}"),
            ));
        }
        None => return Err(check(name, "node.exe has no version resource")),
    }
    let out = runner.run(&exe, &["-v".into()], &[])?;
    let first = first_line(&out);
    if out.code != 0 || first != format!("v{v}") {
        return Err(check(
            name,
            format!("unexpected node -v: {first} {}", out.stderr.trim()),
        ));
    }
    Ok(first)
}

/// `<version>\etc\npmrc`: the global npmrc of the version's prefix.
pub fn npmrc_path(dir: &Path) -> std::path::PathBuf {
    dir.join(r"etc\npmrc")
}

/// The key of an npmrc line (`cache = x` -> `cache`), lowercase.
fn npmrc_key(line: &str) -> Option<String> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#']) {
        return None;
    }
    Some(t.split('=').next()?.trim().to_ascii_lowercase())
}

/// The npmrc text: the lines of `carry` (the old version's npmrc) except
/// `cache`, then `cache=<root>\data\npm\cache`.
pub fn npmrc_text(layout: &Layout, carry: Option<&str>) -> String {
    let mut out = String::from(
        "; Written by Workbench: the npm cache of every Node version is data\\npm\\cache.\r\n",
    );
    for l in carry.unwrap_or("").lines() {
        if l.starts_with("; Written by Workbench") {
            continue;
        }
        if npmrc_key(l).as_deref() == Some("cache") {
            continue;
        }
        out.push_str(l.trim_end());
        out.push_str("\r\n");
    }
    out.push_str(&format!("cache={}\r\n", layout.npm_cache().display()));
    out
}

/// Writes `<dir>\etc\npmrc` (carrying the own lines of the version in
/// `carry_from`) and creates `data\npm\cache`.
pub(crate) fn write_npmrc(layout: &Layout, dir: &Path, carry_from: Option<&Path>) -> Result<()> {
    let carry = carry_from.and_then(|d| fs::read_to_string(npmrc_path(d)).ok());
    let path = npmrc_path(dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    fs::write(&path, npmrc_text(layout, carry.as_deref())).map_err(|e| Error::io(&path, e))?;
    let cache = layout.npm_cache();
    fs::create_dir_all(&cache).map_err(|e| Error::io(&cache, e))
}

fn npm_args(dir: &Path, rest: &[&str]) -> Vec<String> {
    let mut a = vec![
        dir.join(r"node_modules\npm\bin\npm-cli.js")
            .display()
            .to_string(),
    ];
    a.extend(rest.iter().map(|s| s.to_string()));
    a.push("--no-update-notifier".into());
    a
}

/// `npm -v` works and `npm config get cache` is `data\npm\cache`. Returns
/// the npm version.
pub(crate) fn check_npm(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    dir: &Path,
) -> Result<String> {
    let exe = dir.join("node.exe");
    let cli = dir.join(r"node_modules\npm\bin\npm-cli.js");
    if !cli.is_file() {
        return Err(check(name, "npm is not in the zip (node_modules\\npm)"));
    }
    let out = runner.run(&exe, &npm_args(dir, &["-v"]), &[])?;
    let npm = first_line(&out);
    if out.code != 0 || Version::parse(&npm).is_none() {
        return Err(check(
            name,
            format!("unexpected npm -v: {npm} {}", out.stderr.trim()),
        ));
    }
    let out = runner.run(&exe, &npm_args(dir, &["config", "get", "cache"]), &[])?;
    let cache = first_line(&out);
    let want = layout.npm_cache().display().to_string();
    if out.code != 0 || pathvar::normalize(&cache) != pathvar::normalize(&want) {
        return Err(check(
            name,
            format!("npm config get cache is {cache}, not {want}"),
        ));
    }
    Ok(npm)
}

/// `node -v` and `npm -v` in the final folder.
pub(crate) fn check_final(
    layout: &Layout,
    runner: &dyn Runner,
    name: &str,
    v: &Version,
    dir: &Path,
) -> Result<(String, Option<String>)> {
    let node = check_build(runner, name, v, dir)?;
    let npm = check_npm(layout, runner, name, dir)?;
    Ok((node, Some(npm)))
}

/// Global npm packages of a version (`node_modules` without `npm` and
/// `corepack`), scoped ones as `@scope/name`.
pub fn globals(dir: &Path) -> Vec<String> {
    let nm = dir.join("node_modules");
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(&nm) else {
        return out;
    };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with('.') || n.eq_ignore_ascii_case("npm") || n.eq_ignore_ascii_case("corepack")
        {
            continue;
        }
        if n.starts_with('@') {
            if let Ok(sub) = fs::read_dir(e.path()) {
                for s in sub.flatten() {
                    out.push(format!("{n}/{}", s.file_name().to_string_lossy()));
                }
            }
        } else {
            out.push(n);
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"[
 {"version":"v27.0.0-alpha.0.1.1","date":"2026-11-16","files":["win-x64-zip"],"npm":"12.2.2","lts":false,"security":false},
 {"version":"v26.13.1","date":"2026-11-10","files":["win-x64-zip","win-x64-msi"],"npm":"11.20.0","lts":"Lithium","security":true},
 {"version":"v26.1.0","date":"2026-05-01","files":["win-x64-zip"],"npm":"11.13.0","lts":false,"security":false},
 {"version":"v25.9.0","date":"2026-03-31","files":["win-x64-zip"],"npm":"11.12.0","lts":false,"security":false},
 {"version":"v24.22.3","date":"2026-11-10","files":["win-x64-zip"],"npm":"11.13.0","lts":"Krypton","security":true},
 {"version":"v16.20.2","date":"2023-08-08","files":["win-x64-zip"],"npm":"8.19.4","lts":"Gallium","security":true},
 {"version":"v15.14.0","date":"2021-04-06","files":["win-x64-zip"],"npm":"7.7.6","lts":false,"security":false},
 {"version":"v0.12.18","date":"2017-02-22","files":["win-x64-exe"],"npm":"2.15.11","lts":false,"security":false}
]"#;

    #[test]
    fn parses_the_index() {
        let r = parse_index(INDEX).unwrap();
        crate::testing::assert_package_owner(&r);
        let names: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
        assert_eq!(names, ["26.13.1", "26.1.0", "25.9.0", "24.22.3", "16.20.2"]);
        assert_eq!(r[0].channel, Channel::Lts);
        assert_eq!(
            r[1].lts.as_deref(),
            Some("Lithium"),
            "the whole line is LTS"
        );
        assert_eq!(r[2].channel, Channel::Old);
        assert_eq!(r[3].lts.as_deref(), Some("Krypton"));
        assert_eq!(
            r[0].url,
            "https://nodejs.org/dist/v26.13.1/node-v26.13.1-win-x64.zip"
        );
        assert_eq!(r[0].name, "node-v26.13.1-win-x64");
    }

    #[test]
    fn a_current_line_newer_than_lts() {
        let text = r#"[{"version":"v27.1.0","date":"2027-05-01","files":["win-x64-zip"],"lts":false},
                       {"version":"v26.13.1","date":"2026-11-10","files":["win-x64-zip"],"lts":"Lithium"}]"#;
        let r = parse_index(text).unwrap();
        assert_eq!(r[0].channel, Channel::Current);
    }

    #[test]
    fn shasums() {
        let t = "aa  node-v1.zip\n\
                 e2edda75bfb089654705cf65a13b58933bfd5f57148e8ebda916f58a2474f1f7  node-v26.13.1-win-x64.zip\n";
        assert_eq!(
            sha_from_shasums(t, "node-v26.13.1-win-x64.zip").as_deref(),
            Some("e2edda75bfb089654705cf65a13b58933bfd5f57148e8ebda916f58a2474f1f7")
        );
        assert_eq!(sha_from_shasums(t, "node-v1.zip"), None);
    }

    #[test]
    fn npmrc_keeps_own_lines_and_sets_the_cache() {
        let l = Layout::new(r"C:\workbench");
        let t = npmrc_text(
            &l,
            Some("; Written by Workbench: x\r\nregistry=https://r.example/\r\ncache = D:\\old\r\n"),
        );
        assert_eq!(
            t,
            "; Written by Workbench: the npm cache of every Node version is data\\npm\\cache.\r\n\
             registry=https://r.example/\r\n\
             cache=C:\\workbench\\data\\npm\\cache\r\n"
        );
    }
}

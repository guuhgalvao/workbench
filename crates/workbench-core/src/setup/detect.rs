//! What is already on the PC. Read-only: nothing outside the root is changed,
//! copied or removed.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::*;
use crate::layout::Layout;
use crate::platform::env::{self, EnvKey};
use crate::platform::exec::Runner;
use crate::platform::pathvar;

/// Where Laragon keeps its tools.
const LARAGON_BIN: &str = r"C:\laragon\bin";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub item: Item,
    /// The folder where it was found.
    pub folder: PathBuf,
    pub version: Option<String>,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    SystemPath,
    UserPath,
    Laragon,
}

/// The program that says an item is there, and how it tells its version.
/// A `.bat` or `.cmd` is never run (it needs a shell): no version then.
fn probes(item: Item) -> &'static [(&'static str, Option<&'static str>)] {
    match item {
        Item::Php => &[("php.exe", Some("-v"))],
        Item::Composer => &[("composer.bat", None), ("composer.phar", None)],
        Item::Node => &[("node.exe", Some("--version"))],
        Item::Pnpm => &[("pnpm.exe", Some("--version")), ("pnpm.cmd", None)],
        Item::Yarn => &[("yarn.cmd", None)],
        Item::Bun => &[("bun.exe", Some("--version"))],
        Item::Deno => &[("deno.exe", Some("--version"))],
        Item::Python => &[("python.exe", Some("--version"))],
        Item::Uv => &[("uv.exe", Some("--version"))],
        Item::Java => &[("java.exe", Some("-version"))],
        Item::Git => &[("git.exe", Some("--version"))],
        Item::Sqlite => &[("sqlite3.exe", Some("--version"))],
        Item::Nginx => &[("nginx.exe", Some("-v"))],
        Item::Share => &[("cloudflared.exe", Some("--version"))],
        Item::Mysql => &[("mysqld.exe", Some("--version"))],
        Item::Postgresql => &[("psql.exe", Some("--version"))],
        Item::Postgis => &[],
        Item::Mailpit => &[("mailpit.exe", Some("version"))],
    }
}

/// The first `x.y[.z…]` of a text.
pub(super) fn first_version(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|s| s.trim_matches('.'))
        .find(|s| s.contains('.') && s.split('.').all(|p| !p.is_empty()))
        .map(str::to_string)
}

fn find_in(entry: &str, item: Item) -> Option<(PathBuf, Option<&'static str>)> {
    // Entries with %VARS% are not expanded; the Store aliases of
    // `WindowsApps` are not an installed program.
    if entry.is_empty()
        || entry.contains('%')
        || pathvar::normalize(entry).contains("\\windowsapps")
    {
        return None;
    }
    probes(item).iter().find_map(|(name, arg)| {
        let exe = Path::new(entry).join(name);
        exe.is_file().then_some((exe, *arg))
    })
}

/// Looks in the system PATH (what wins), then the user PATH, then Laragon
/// (only for a real root).
pub fn detect(
    layout: &Layout,
    user: &EnvKey,
    system: &EnvKey,
    runner: &dyn Runner,
) -> Vec<Detected> {
    let entries = |key: &EnvKey| env::read_path(key).map(|v| v.entries()).unwrap_or_default();
    let places: Vec<(String, Source)> = entries(system)
        .into_iter()
        .map(|e| (e, Source::SystemPath))
        .chain(entries(user).into_iter().map(|e| (e, Source::UserPath)))
        .filter(|(e, _)| !pathvar::is_within(e, &layout.root))
        .collect();
    let mut out = Vec::new();
    for item in Item::ALL {
        let hit = places
            .iter()
            .find_map(|(e, source)| find_in(e, item).map(|(exe, arg)| (exe, arg, *source)));
        if let Some((exe, arg, source)) = hit {
            let version = arg.and_then(|a| {
                let o = runner.run(&exe, &[a.to_string()], &[]).ok()?;
                first_version(&o.stdout).or_else(|| first_version(&o.stderr))
            });
            out.push(Detected {
                item,
                folder: exe.parent().map(Path::to_path_buf).unwrap_or_default(),
                version,
                source,
            });
        }
    }
    if layout.is_real() {
        laragon(Path::new(LARAGON_BIN), &mut out);
    }
    out
}

/// `bin\<tool>\<folder>` of Laragon: the version is in the folder name.
pub(super) fn laragon(bin: &Path, out: &mut Vec<Detected>) {
    for (dir, item) in [
        ("php", Item::Php),
        ("nginx", Item::Nginx),
        ("mysql", Item::Mysql),
        ("nodejs", Item::Node),
        ("postgresql", Item::Postgresql),
    ] {
        if out.iter().any(|d| d.item == item) {
            continue;
        }
        let Ok(read) = std::fs::read_dir(bin.join(dir)) else {
            continue;
        };
        let newest = read
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                let v = first_version(&e.file_name().to_string_lossy())?;
                let key: Vec<u64> = v.split('.').filter_map(|p| p.parse().ok()).collect();
                Some((key, v, e.path()))
            })
            .max();
        if let Some((_, version, folder)) = newest {
            out.push(Detected {
                item,
                folder,
                version: Some(version),
                source: Source::Laragon,
            });
        }
    }
}

/// The line of a detected version, as the catalogs take it: `8.3`, `22`.
pub fn line_of(item: Item, version: &str) -> String {
    let parts: Vec<&str> = version.split('.').collect();
    let majors = matches!(
        item,
        Item::Node | Item::Pnpm | Item::Java | Item::Postgresql | Item::Deno | Item::Yarn
    );
    // Java before 9 says 1.8.
    if item == Item::Java && parts.first() == Some(&"1") && parts.len() > 1 {
        return parts[1].to_string();
    }
    let n = if majors { 1 } else { 2 };
    parts.into_iter().take(n).collect::<Vec<_>>().join(".")
}

/// What is marked at start: the detected items in their lines, or the
/// suggestion when nothing was found.
pub fn suggested(found: &[Detected]) -> Vec<Pick> {
    if found.is_empty() {
        return Item::SUGGESTED
            .into_iter()
            .map(|item| Pick {
                item,
                version: None,
            })
            .collect();
    }
    let picks: Vec<Pick> = found
        .iter()
        .map(|d| Pick {
            item: d.item,
            version: d.version.as_deref().map(|v| line_of(d.item, v)),
        })
        .collect();
    resolve(&picks).0
}

//! The Node version a project asks for: `.nvmrc`, `.node-version` or
//! `package.json` > `engines.node`, in the folder or the closest parent.
//!
//! Accepted: `v20.11.1`, `20.11`, `20`, ranges (`>=18 <21`, `^20`, `18 || 20`),
//! `lts/*`, `lts/<codename>` and `node` (the newest). The newest installed
//! version that fits is used; when none fits, the newest fitting version of
//! the catalog is suggested.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::projects::versions;
use crate::tools::{Channel, Found, ToolCatalog, ToolInstall, ToolRelease};
use crate::util::semver::{Range, Version};

/// Where the version came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// `.workbench.json` (phase 22).
    Workbench,
    Nvmrc,
    NodeVersion,
    Engines,
}

/// The version a project asks for, as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spec {
    pub file: PathBuf,
    pub source: Source,
    pub raw: String,
}

/// What a spec means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Want {
    Range(Range),
    /// `lts/*` (`None`) or `lts/<codename>`.
    Lts(Option<String>),
    /// `node`, `latest`, `current`, `stable`.
    Latest,
}

/// The first meaningful line of a `.nvmrc` / `.node-version`.
fn version_line(text: &str) -> Option<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

pub(super) fn engines_node(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let s = v.get("engines")?.get("node")?.as_str()?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// The spec of `dir`: `.workbench.json`, `.nvmrc`, `.node-version`, then
/// `engines.node`, in `dir` and then in each parent.
pub fn detect(dir: &Path) -> Option<Spec> {
    dir.ancestors().find_map(|d| {
        versions::pin_at(d, versions::Runtime::Node)
            .map(|(file, raw)| Spec {
                file,
                source: Source::Workbench,
                raw,
            })
            .or_else(|| at(d))
    })
}

/// [`detect`] without `.workbench.json`: what the files of Node ask.
pub fn detect_files(dir: &Path) -> Option<Spec> {
    dir.ancestors().find_map(at)
}

/// The files of one folder.
fn at(d: &Path) -> Option<Spec> {
    for (name, source) in [
        (".nvmrc", Source::Nvmrc),
        (".node-version", Source::NodeVersion),
    ] {
        let f = d.join(name);
        if let Ok(t) = fs::read_to_string(&f)
            && let Some(raw) = version_line(&t)
        {
            return Some(Spec {
                file: f,
                source,
                raw,
            });
        }
    }
    let f = d.join("package.json");
    let raw = engines_node(&fs::read_to_string(&f).ok()?)?;
    Some(Spec {
        file: f,
        source: Source::Engines,
        raw,
    })
}

/// Parses a spec. `None` when it is not understood.
pub fn parse(raw: &str) -> Option<Want> {
    let r = raw.trim();
    let lower = r.to_ascii_lowercase();
    if matches!(lower.as_str(), "node" | "latest" | "current" | "stable") {
        return Some(Want::Latest);
    }
    if lower == "lts/*" || lower == "lts" {
        return Some(Want::Lts(None));
    }
    if let Some(name) = lower.strip_prefix("lts/") {
        return Some(Want::Lts(Some(name.to_string())));
    }
    Range::parse(r).map(Want::Range)
}

/// The resolution of a spec on this PC.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub spec: Spec,
    /// The spec was understood.
    pub understood: bool,
    /// The newest installed version that fits.
    pub installed: Option<ToolInstall>,
    /// When nothing installed fits: the newest fitting release of the catalog.
    pub suggestion: Option<ToolRelease>,
}

/// LTS codename of a major line: from the catalog, or `None`.
fn codename(catalog: Option<&ToolCatalog>, major: u32) -> Option<String> {
    catalog?
        .releases
        .iter()
        .find(|r| r.version.major == major)
        .and_then(|r| r.lts.clone())
}

/// The major line is LTS: from the catalog; without one, the even lines.
fn is_lts(catalog: Option<&ToolCatalog>, major: u32) -> bool {
    match catalog {
        Some(c) if c.releases.iter().any(|r| r.version.major == major) => {
            codename(Some(c), major).is_some()
        }
        _ => major.is_multiple_of(2),
    }
}

fn fits(want: &Want, v: &Version, catalog: Option<&ToolCatalog>) -> bool {
    match want {
        Want::Range(r) => r.test(v),
        Want::Latest => true,
        Want::Lts(None) => is_lts(catalog, v.major),
        Want::Lts(Some(name)) => {
            codename(catalog, v.major).is_some_and(|c| c.eq_ignore_ascii_case(name))
        }
    }
}

/// Resolves `spec` against the installed versions and the catalog.
pub fn resolve(spec: Spec, found: &Found, catalog: Option<&ToolCatalog>) -> Resolution {
    let Some(want) = parse(&spec.raw) else {
        return Resolution {
            spec,
            understood: false,
            installed: None,
            suggestion: None,
        };
    };
    // `installs` and `releases` are newest first.
    let installed = found
        .installs
        .iter()
        .find(|i| fits(&want, &i.version, catalog))
        .cloned();
    let suggestion = if installed.is_some() {
        None
    } else {
        catalog.and_then(|c| {
            c.releases
                .iter()
                .filter(|r| r.channel != Channel::Old || matches!(want, Want::Range(_)))
                .find(|r| fits(&want, &r.version, catalog))
                .cloned()
        })
    };
    Resolution {
        spec,
        understood: true,
        installed,
        suggestion,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    #[test]
    fn detects_in_the_folder_and_its_parents() {
        let t = TestDir::new("node-project");
        let app = t.path.join(r"apps\site");
        let deep = app.join(r"src\pages");
        fs::create_dir_all(&deep).unwrap();
        assert_eq!(detect(&deep), None);

        fs::write(
            app.join("package.json"),
            r#"{"engines":{"node":">=20 <25"}}"#,
        )
        .unwrap();
        let s = detect(&deep).unwrap();
        assert_eq!((s.source, s.raw.as_str()), (Source::Engines, ">=20 <25"));

        fs::write(app.join(".node-version"), "22.11.0\n").unwrap();
        assert_eq!(detect(&deep).unwrap().source, Source::NodeVersion);

        fs::write(app.join(".nvmrc"), "# project\nlts/iron # comment\n").unwrap();
        let s = detect(&deep).unwrap();
        assert_eq!((s.source, s.raw.as_str()), (Source::Nvmrc, "lts/iron"));
    }

    #[test]
    fn parses_specs() {
        assert_eq!(parse("node"), Some(Want::Latest));
        assert_eq!(parse("lts/*"), Some(Want::Lts(None)));
        assert_eq!(parse("lts/Iron"), Some(Want::Lts(Some("iron".into()))));
        assert!(matches!(parse("v20.11.1"), Some(Want::Range(_))));
        assert_eq!(parse("system"), None);
    }
}

//! The versions a folder asks for, resolved once for everybody (phase 22):
//! the Projetos screen, `wb project versions`, the `which` commands, the
//! terminal of the app and the terminal hook.
//!
//! The optional `.workbench.json` of a folder comes before the file each
//! tool already reads; the closest folder wins. The PHP of a site is only
//! the one of `etc\sites.json`. Nothing is downloaded or installed here, and
//! nothing of a repository is run: its files are read as data.

mod pins;

pub use pins::{PIN_FILE, PIN_LIMIT, PinFile, PinPlan, apply_pin, pin_of, plan_pin, read_pins};

pub(super) use pins::pin_at;

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::layout::Layout;
use crate::php::discovery::{self, PhpInstall};
use crate::tools::{self, Found, Tool, ToolInstall};
use crate::util::semver::{Range, Version};
use crate::web::sites::{self, Site};
use crate::{Result, projects::java_project, projects::node_project, projects::python_project};

/// What a project can ask a version of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runtime {
    Php,
    Node,
    Python,
    Java,
    Bun,
    Deno,
}

impl Runtime {
    pub const ALL: [Runtime; 6] = [
        Runtime::Php,
        Runtime::Node,
        Runtime::Python,
        Runtime::Java,
        Runtime::Bun,
        Runtime::Deno,
    ];

    /// The key in `.workbench.json`.
    pub fn key(self) -> &'static str {
        match self {
            Runtime::Php => "php",
            Runtime::Node => "node",
            Runtime::Python => "python",
            Runtime::Java => "java",
            Runtime::Bun => "bun",
            Runtime::Deno => "deno",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Runtime::Php => "PHP",
            Runtime::Node => "Node",
            Runtime::Python => "Python",
            Runtime::Java => "Java",
            Runtime::Bun => "Bun",
            Runtime::Deno => "Deno",
        }
    }

    /// The tool of the runtime (PHP has its own model).
    pub fn tool(self) -> Option<Tool> {
        match self {
            Runtime::Php => None,
            Runtime::Node => Some(Tool::Node),
            Runtime::Python => Some(Tool::Python),
            Runtime::Java => Some(Tool::Java),
            Runtime::Bun => Some(Tool::Bun),
            Runtime::Deno => Some(Tool::Deno),
        }
    }

    /// The command that installs what was asked.
    pub fn install_command(self, raw: &str) -> String {
        let line: String = raw
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let line = line.trim_end_matches('.');
        match self {
            Runtime::Php => "wb php available".to_string(),
            _ if line.is_empty() => format!("wb {} available", self.key()),
            _ => format!("wb {} install {line} --apply", self.key()),
        }
    }
}

/// One version a folder asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub runtime: Runtime,
    /// As written.
    pub raw: String,
    pub file: PathBuf,
    /// `workbench`, `site`, `php-version`, `require-php`, `nvmrc`,
    /// `node-version`, `engines`, `python-version`, `requires-python`,
    /// `java-version`, `sdkmanrc`, `tool-versions`, `toolchain`,
    /// `source-compatibility`, `agp`, `react-native`, `bun-version`,
    /// `package-manager` or `dvmrc`.
    pub source: &'static str,
    pub understood: bool,
    /// The installed version that answers.
    pub version: Option<String>,
    /// Its folder (a version folder of Workbench).
    pub dir: Option<PathBuf>,
}

impl Entry {
    /// Asked, understood and nothing installed answers.
    pub fn missing(&self) -> bool {
        self.understood && self.dir.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// `workbench-json-invalid`, `workbench-json-outside-range`,
    /// `workbench-json-differs`, `site-php-workbench-json`, `php-missing`,
    /// `bun-version-missing` or `deno-version-missing`.
    pub code: &'static str,
    /// Parts separated by `|`.
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Versions {
    pub dir: PathBuf,
    /// The site the folder is in.
    pub site: Option<String>,
    /// Only what something asks for.
    pub entries: Vec<Entry>,
    pub notes: Vec<Note>,
}

impl Versions {
    pub fn entry(&self, runtime: Runtime) -> Option<&Entry> {
        self.entries.iter().find(|e| e.runtime == runtime)
    }
}

/// What the files of a folder (not `.workbench.json`) ask, before any
/// installed version is looked at.
#[derive(Debug, Clone)]
struct Asked {
    raw: String,
    file: PathBuf,
    source: &'static str,
}

fn read_small(path: &Path) -> Option<String> {
    let m = fs::metadata(path).ok()?;
    if !m.is_file() || m.len() > 1024 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

fn first_line(text: &str) -> Option<&str> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .find(|l| !l.is_empty())
}

fn package_bun(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let pm = v.get("packageManager")?.as_str()?;
    let version = pm.strip_prefix("bun@")?.split('+').next()?.trim();
    (!version.is_empty()).then(|| version.to_string())
}

/// The file of one folder that asks for a PHP, a Bun or a Deno.
fn asked_at(runtime: Runtime, d: &Path) -> Option<Asked> {
    let from = |name: &str, source: &'static str| {
        let file = d.join(name);
        let raw = first_line(&read_small(&file)?)?.to_string();
        Some(Asked { raw, file, source })
    };
    match runtime {
        Runtime::Php => from(".php-version", "php-version").or_else(|| {
            let file = d.join("composer.json");
            sites::composer_php(d).map(|raw| Asked {
                raw,
                file,
                source: "require-php",
            })
        }),
        Runtime::Bun => from(".bun-version", "bun-version").or_else(|| {
            let file = d.join("package.json");
            let raw = package_bun(&read_small(&file)?)?;
            Some(Asked {
                raw,
                file,
                source: "package-manager",
            })
        }),
        Runtime::Deno => from(".dvmrc", "dvmrc"),
        _ => None,
    }
}

/// PHP, Bun and Deno: `.workbench.json` and then their files, folder by
/// folder.
fn asked(runtime: Runtime, dir: &Path) -> Option<Asked> {
    let mut cur = Some(dir);
    while let Some(d) = cur {
        if let Some((file, raw)) = pins::pin_at(d, runtime) {
            return Some(Asked {
                raw,
                file,
                source: "workbench",
            });
        }
        if let Some(a) = asked_at(runtime, d) {
            return Some(a);
        }
        cur = d.parent();
    }
    None
}

/// `8`, `8.3`, `8.3.36`, `v1.2` or a range (`^8.2`, `>=8.1`).
fn range_of(runtime: Runtime, raw: &str) -> Option<Range> {
    match runtime {
        Runtime::Php => sites::composer_range(raw.trim_start_matches(['v', 'V'])),
        _ => Range::parse(raw.trim()),
    }
}

fn php_semver(i: &PhpInstall) -> Option<Version> {
    Version::parse(&i.build.version.release_str())
}

/// The newest supported PHP that fits.
fn newest_php<'a>(installs: &'a [PhpInstall], range: &Range) -> Option<&'a PhpInstall> {
    installs
        .iter()
        .filter(|i| i.build.is_supported())
        .find(|i| php_semver(i).is_some_and(|v| range.test(&v)))
}

/// The site `dir` is in (the deepest, when one is inside another).
pub fn site_of<'a>(sites: &'a [Site], dir: &Path) -> Option<&'a Site> {
    let norm = |p: &Path| crate::platform::pathvar::normalize(&p.to_string_lossy());
    let d = norm(dir);
    sites
        .iter()
        .filter(|s| {
            let f = norm(&s.folder);
            d == f || d.strip_prefix(&f).is_some_and(|r| r.starts_with('\\'))
        })
        .max_by_key(|s| norm(&s.folder).len())
}

/// What is installed, read once for any number of folders.
pub struct Installed {
    php: Vec<PhpInstall>,
    node: Found,
    python: Found,
    java: Found,
    java_active: Option<ToolInstall>,
    bun: Found,
    deno: Found,
}

impl Installed {
    pub fn load(layout: &Layout) -> Result<Installed> {
        let java = tools::discover(layout, Tool::Java)?;
        // A junction being rewritten by the tray is not an error here.
        let java_active = tools::active(layout, &java)
            .ok()
            .and_then(|a| a.install().cloned());
        Ok(Installed {
            php: discovery::discover(layout)?.installs,
            node: tools::discover(layout, Tool::Node)?,
            python: tools::discover(layout, Tool::Python)?,
            java,
            java_active,
            bun: tools::discover(layout, Tool::Bun)?,
            deno: tools::discover(layout, Tool::Deno)?,
        })
    }
}

fn entry(runtime: Runtime, a: Asked) -> Entry {
    Entry {
        runtime,
        raw: a.raw,
        file: a.file,
        source: a.source,
        understood: true,
        version: None,
        dir: None,
    }
}

fn php_entry(layout: &Layout, dir: &Path, site: Option<&Site>, have: &Installed) -> Option<Entry> {
    if let Some(s) = site {
        let mut e = entry(
            Runtime::Php,
            Asked {
                raw: s.php_choice.clone(),
                file: layout.sites_path(),
                source: "site",
            },
        );
        if let Some(p) = &s.php {
            e.version = Some(p.version.clone());
            e.dir = Some(p.dir.clone());
        }
        return Some(e);
    }
    let a = asked(Runtime::Php, dir)?;
    let range = range_of(Runtime::Php, &a.raw);
    let mut e = entry(Runtime::Php, a);
    match range {
        None => e.understood = false,
        Some(r) => {
            if let Some(i) = newest_php(&have.php, &r) {
                e.version = php_semver(i).map(|v| v.to_string());
                e.dir = Some(i.dir.clone());
            }
        }
    }
    Some(e)
}

/// Bun and Deno: the newest installed version that fits.
fn plain_entry(runtime: Runtime, dir: &Path, found: &Found) -> Option<Entry> {
    let a = asked(runtime, dir)?;
    let range = range_of(runtime, &a.raw);
    let mut e = entry(runtime, a);
    match range {
        Some(r) => {
            if let Some(i) = found.installs.iter().find(|i| r.test(&i.version)) {
                e.version = Some(i.version.to_string());
                e.dir = Some(i.dir.clone());
            }
        }
        None => e.understood = false,
    }
    Some(e)
}

/// The name serde gives a source of the readers of Node, Python and Java.
fn source_name<T: Serialize>(source: T) -> &'static str {
    const NAMES: [&str; 12] = [
        "workbench",
        "nvmrc",
        "node-version",
        "engines",
        "python-version",
        "requires-python",
        "java-version",
        "sdkmanrc",
        "tool-versions",
        "toolchain",
        "source-compatibility",
        "agp",
    ];
    let text = serde_json::to_value(source)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    NAMES
        .into_iter()
        .find(|n| *n == text)
        .unwrap_or("react-native")
}

fn node_entry(dir: &Path, have: &Installed) -> Option<Entry> {
    let spec = node_project::detect(dir)?;
    let mut e = entry(
        Runtime::Node,
        Asked {
            raw: spec.raw.clone(),
            file: spec.file.clone(),
            source: source_name(spec.source),
        },
    );
    let r = node_project::resolve(spec, &have.node, None);
    e.understood = r.understood;
    if let Some(i) = r.installed {
        e.version = Some(i.version.to_string());
        e.dir = Some(i.dir);
    }
    Some(e)
}

fn python_entry(dir: &Path, have: &Installed) -> Option<Entry> {
    let spec = python_project::detect(dir)?;
    let mut e = entry(
        Runtime::Python,
        Asked {
            raw: spec.raw.clone(),
            file: spec.file.clone(),
            source: source_name(spec.source),
        },
    );
    let r = python_project::resolve(spec, &have.python, None);
    e.understood = r.understood;
    if let Some(i) = r.installed {
        e.version = Some(i.version.to_string());
        e.dir = Some(i.dir);
    }
    Some(e)
}

fn java_entry(dir: &Path, have: &Installed) -> Option<Entry> {
    let spec = java_project::detect(dir)?;
    let mut e = entry(
        Runtime::Java,
        Asked {
            raw: spec.raw.clone(),
            file: spec.file.clone(),
            source: source_name(spec.source),
        },
    );
    match spec.want {
        None => e.understood = false,
        Some(want) => {
            if let Some(i) = java_project::resolve(want, &have.java, have.java_active.as_ref()) {
                e.version = Some(i.version.to_string());
                e.dir = Some(i.dir.clone());
            }
        }
    }
    Some(e)
}

/// The range a folder declares, which a choice should stay inside:
/// `engines.node`, `require.php` or `requires-python`.
fn declared_range(runtime: Runtime, dir: &Path) -> Option<(String, PathBuf)> {
    let mut cur = Some(dir);
    while let Some(d) = cur {
        let hit = match runtime {
            Runtime::Php => sites::composer_php(d).map(|r| (r, d.join("composer.json"))),
            Runtime::Node => {
                let file = d.join("package.json");
                read_small(&file)
                    .and_then(|t| node_project::engines_node(&t))
                    .map(|r| (r, file))
            }
            Runtime::Python => {
                let file = d.join("pyproject.toml");
                read_small(&file)
                    .and_then(|t| python_project::requires_python(&t))
                    .map(|r| (r, file))
            }
            _ => None,
        };
        if hit.is_some() {
            return hit;
        }
        cur = d.parent();
    }
    None
}

fn fits_range(runtime: Runtime, range: &str, version: &Version) -> Option<bool> {
    match runtime {
        Runtime::Php => sites::composer_range(range).map(|r| r.test(version)),
        Runtime::Node => Range::parse(range).map(|r| r.test(version)),
        Runtime::Python => python_project::parse(&python_project::Spec {
            file: PathBuf::new(),
            source: python_project::Source::RequiresPython,
            raw: range.to_string(),
        })
        .map(|w| w.test(version)),
        _ => None,
    }
}

/// What the file of the tool itself says, when it names a version (not a
/// range of the manifest).
fn exact_file(runtime: Runtime, dir: &Path) -> Option<(String, PathBuf)> {
    match runtime {
        Runtime::Node => node_project::detect_files(dir)
            .filter(|s| s.source != node_project::Source::Engines)
            .map(|s| (s.raw, s.file)),
        Runtime::Python => python_project::detect_files(dir)
            .filter(|s| s.source == python_project::Source::PythonVersion)
            .map(|s| (s.raw, s.file)),
        Runtime::Java => java_project::version_files(dir).map(|s| (s.raw, s.file)),
        _ => {
            let mut cur = Some(dir);
            while let Some(d) = cur {
                if let Some(a) = asked_at(runtime, d)
                    && matches!(a.source, "php-version" | "bun-version" | "dvmrc")
                {
                    return Some((a.raw, a.file));
                }
                cur = d.parent();
            }
            None
        }
    }
}

fn says(runtime: Runtime, raw: &str, version: &Version) -> Option<bool> {
    match runtime {
        Runtime::Node => match node_project::parse(raw)? {
            node_project::Want::Range(r) => Some(r.test(version)),
            _ => None,
        },
        Runtime::Python => python_project::parse(&python_project::Spec {
            file: PathBuf::new(),
            source: python_project::Source::PythonVersion,
            raw: raw.to_string(),
        })
        .map(|w| w.test(version)),
        Runtime::Java => java_project::parse_line(raw).map(|l| version.major == l),
        _ => range_of(runtime, raw).map(|r| r.test(version)),
    }
}

fn notes(dir: &Path, site: Option<&Site>, entries: &[Entry]) -> Vec<Note> {
    let mut out = Vec::new();
    let mut note = |code: &'static str, detail: String| out.push(Note { code, detail });
    let name = |p: &Path| {
        p.strip_prefix(dir)
            .unwrap_or(p)
            .to_string_lossy()
            .into_owned()
    };
    for file in pins::invalid_files(dir) {
        note("workbench-json-invalid", name(&file));
    }
    if site.is_some()
        && let Some((file, raw)) = pins::pin_of(dir, Runtime::Php)
    {
        note("site-php-workbench-json", format!("{raw}|{}", name(&file)));
    }
    for e in entries {
        if e.missing() && e.source != "site" {
            let code = match e.runtime {
                Runtime::Php => Some("php-missing"),
                Runtime::Bun => Some("bun-version-missing"),
                Runtime::Deno => Some("deno-version-missing"),
                // Node, Python and Java have their own issues.
                _ => None,
            };
            if let Some(code) = code {
                note(code, format!("{}|{}", e.raw, name(&e.file)));
            }
        }
        if e.source != "workbench" {
            continue;
        }
        let Some(version) = e.version.as_deref().and_then(version_of) else {
            continue;
        };
        if let Some((range, file)) = declared_range(e.runtime, dir)
            && fits_range(e.runtime, &range, &version) == Some(false)
        {
            note(
                "workbench-json-outside-range",
                format!("{}|{version}|{range}|{}", e.runtime.label(), name(&file)),
            );
        }
        if let Some((raw, file)) = exact_file(e.runtime, dir)
            && says(e.runtime, &raw, &version) == Some(false)
        {
            note(
                "workbench-json-differs",
                format!("{}|{version}|{raw}|{}", e.runtime.label(), name(&file)),
            );
        }
    }
    out
}

/// `1.2.3` of a version that may have a fourth number.
fn version_of(text: &str) -> Option<Version> {
    Version::parse_with_update(text)
}

/// What `dir` asks for, against what is installed.
pub fn resolve(layout: &Layout, dir: &Path) -> Result<Versions> {
    let all = sites::list(layout).unwrap_or_default();
    Ok(resolve_with(layout, dir, &all, &Installed::load(layout)?))
}

/// [`resolve`] with the sites and the versions already read (a list of
/// projects).
pub fn resolve_with(layout: &Layout, dir: &Path, all: &[Site], have: &Installed) -> Versions {
    let site = site_of(all, dir);
    let entries: Vec<Entry> = [
        php_entry(layout, dir, site, have),
        node_entry(dir, have),
        python_entry(dir, have),
        java_entry(dir, have),
        plain_entry(Runtime::Bun, dir, &have.bun),
        plain_entry(Runtime::Deno, dir, &have.deno),
    ]
    .into_iter()
    .flatten()
    .collect();
    let notes = notes(dir, site, &entries);
    Versions {
        dir: dir.to_path_buf(),
        site: site.map(|s| s.name.clone()),
        entries,
        notes,
    }
}

#[cfg(test)]
mod tests;

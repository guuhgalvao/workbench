//! The projects of this PC (02/12/2026): every folder of the roots of the
//! sites (`www`) and of `apps`, with what can be told from its files, for
//! the screen "Projetos" and `wb project list`. Read-only, except
//! [`set_node`] (the `.nvmrc` of a project, asked by you).
//!
//! - **Kind:** Laravel (its version from `composer.lock`), WordPress,
//!   Next.js, Expo, Nuxt, Astro, Vite (React, Vue, Svelte), Node, PHP or a
//!   static folder, from `composer.json`, `package.json` and a few files.
//! - **Node:** the `.nvmrc`, `.node-version` or `engines.node` and the
//!   installed version that fits ([`crate::projects::node_project`]).
//! - **Git:** the branch and how many files changed, by `git
//!   --no-optional-locks` (it never refreshes the index), only when the
//!   folder has its own `.git`.
//! - **Database:** the engine and the name of the `.env`; never a password.
//! - **Python** (phase 14): the `.python-version` or `requires-python`, the
//!   installed version that fits ([`crate::projects::python_project`]) and where the
//!   `home` of each venv (`.venv`, `venv`) points.
//! - **Java** (phase 20): the JDK asked for and the Gradle of the wrapper
//!   ([`crate::projects::java_project`]), against the active JDK of Workbench.

pub mod java_project;
pub mod manager;
pub mod newproject;
pub mod node_project;
pub mod python_project;
pub mod wordpress;

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::projects::java_project::Source as JavaSource;
pub use crate::projects::manager::{package_manager, script_command};
use crate::projects::python_project::{Home, Venv};
use crate::tools::{self, Tool};
use crate::util::semver::Version;
use crate::web::sites::{self, Site};

/// Where a project lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Location {
    /// A root of the sites (`www`): each folder is a site.
    Www,
    /// `apps`: front ends, mobile apps, the rest.
    Apps,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSite {
    pub name: String,
    pub url: String,
    pub php: Option<String>,
    /// The folder of the PHP build of the site (for a terminal).
    #[serde(skip)]
    pub php_dir: Option<PathBuf>,
}

/// Something about a project to look at (02/12/2026): shown first when its
/// row opens. `detail` is plain data (a count, a version, a name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// `git-changes`, `node-missing`, `node-not-understood`,
    /// `lockfiles-multiple`, `yarn-version-missing`, `yarn-missing`, `bun-missing`,
    /// `deno-missing`,
    /// `java-missing`, `java-not-active`, `java-not-understood`,
    /// `java-gradle-incompatible`,
    /// `python-missing`, `python-not-understood`, `venv-on-current`,
    /// `venv-on-patch`, `venv-broken`, `site-root-missing`,
    /// `site-php-missing`, `site-domain-duplicate`, `site-bad-name`.
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectNode {
    /// What the project asks (`24`, `>=20`).
    pub wants: String,
    /// The file that says it (`.nvmrc`, `package.json`).
    pub file: String,
    /// The installed version that fits (`24.22.3`), with its folder name.
    pub installed: Option<String>,
    pub installed_name: Option<String>,
    /// The ask was understood (a version or a range).
    pub understood: bool,
    #[serde(skip)]
    pub installed_dir: Option<PathBuf>,
}

/// The Python of a project (phase 14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPython {
    /// What the project asks (`3.12`, `>=3.11,<3.13`); `None` without a file.
    pub wants: Option<String>,
    /// The file that says it (`.python-version`, `pyproject.toml`).
    pub file: Option<String>,
    /// The installed version that fits, with its folder name.
    pub installed: Option<String>,
    pub installed_name: Option<String>,
    pub understood: bool,
    #[serde(skip)]
    pub installed_dir: Option<PathBuf>,
    /// The venvs at the root of the project.
    pub venvs: Vec<Venv>,
}

/// The Java of a project (phase 20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectJava {
    /// What the project asks (`17`, `17+`); `None` when nothing says it.
    pub wants: Option<String>,
    /// The file that says it, relative to the project when inside it.
    pub file: Option<String>,
    /// Where it came from; `react-native` is only inferred.
    pub source: Option<JavaSource>,
    /// The text of a version file that is not a version.
    pub unknown: Option<String>,
    /// The Gradle of the wrapper (`9.4.1`).
    pub gradle: Option<String>,
    /// The installed JDK that fits (the active one when it does), with its
    /// folder name.
    pub installed: Option<String>,
    pub installed_name: Option<String>,
    #[serde(skip)]
    pub want: Option<java_project::Want>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGit {
    pub branch: String,
    /// Files changed, added or not tracked.
    pub changed: usize,
}

/// A project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub name: String,
    pub folder: PathBuf,
    pub location: Location,
    /// `laravel`, `wordpress`, `next`, `expo`, `nuxt`, `astro`,
    /// `vite-react`, `vite-vue`, `vite-svelte`, `vite`, `node`, `django`,
    /// `python`, `java`, `php`, `static`.
    pub kind: String,
    /// The version of the framework (`13.38.0`, `^16.0.0`).
    pub version: Option<String>,
    pub site: Option<ProjectSite>,
    pub node: Option<ProjectNode>,
    pub python: Option<ProjectPython>,
    pub java: Option<ProjectJava>,
    /// `pnpm`, `npm`, `yarn`, `bun` (by the lockfile), `composer`, `uv`,
    /// `poetry`, `pipenv`, `pip`.
    pub package_manager: Option<String>,
    /// The scripts of `package.json` (or of `composer.json`).
    pub scripts: Vec<String>,
    /// How to start it in development (`pnpm dev`, `composer run dev`).
    pub dev_command: Option<String>,
    /// `MySQL loja`, `PostgreSQL loja`, `SQLite` (from the `.env`).
    pub database: Option<String>,
    pub git: Option<ProjectGit>,
    /// The Compose file at the root of the folder (`compose.yaml`...), only
    /// by its presence (phase 25).
    pub compose: Option<String>,
    /// What the folder asks a version of, tool by tool (phase 22).
    pub versions: Vec<versions::Entry>,
    /// The last change that can be seen cheaply (Unix seconds): the git
    /// index, else the folder.
    pub modified: Option<u64>,
    /// What to look at, first in its row.
    pub issues: Vec<Issue>,
}

fn read_json(p: &Path) -> Option<Value> {
    fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// The dependencies (and dev dependencies) of a `package.json`.
fn has_dep(pkg: &Value, name: &str) -> Option<String> {
    ["dependencies", "devDependencies"].iter().find_map(|k| {
        pkg.get(k)
            .and_then(|d| d.get(name))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    })
}

/// The version of a package in `composer.lock`.
fn locked_version(lock: &Value, name: &str) -> Option<String> {
    lock.get("packages")?
        .as_array()?
        .iter()
        .find(|p| p.get("name").and_then(|n| n.as_str()) == Some(name))
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .map(|v| v.trim_start_matches('v').to_string())
}

/// The kind and the version of the framework of a folder.
pub fn kind_of(dir: &Path) -> (String, Option<String>) {
    let composer = read_json(&dir.join("composer.json"));
    let pkg = read_json(&dir.join("package.json"));
    if let Some(c) = &composer
        && c.get("require")
            .and_then(|r| r.get("laravel/framework"))
            .is_some()
    {
        let v = read_json(&dir.join("composer.lock"))
            .and_then(|l| locked_version(&l, "laravel/framework"))
            .or_else(|| {
                c["require"]["laravel/framework"]
                    .as_str()
                    .map(str::to_string)
            });
        return ("laravel".into(), v);
    }
    let wp = dir.join("wp-config.php").is_file()
        || dir.join("wp-includes").is_dir()
        || dir.join(r"public\wp-includes").is_dir();
    if wp {
        let v = fs::read_to_string(dir.join(r"wp-includes\version.php"))
            .ok()
            .and_then(|t| {
                t.lines().find_map(|l| {
                    let l = l.trim();
                    l.strip_prefix("$wp_version = '")
                        .and_then(|r| r.split('\'').next())
                        .map(str::to_string)
                })
            });
        return ("wordpress".into(), v);
    }
    if let Some(p) = &pkg {
        for (dep, kind) in [
            ("next", "next"),
            ("expo", "expo"),
            ("nuxt", "nuxt"),
            ("astro", "astro"),
        ] {
            if let Some(v) = has_dep(p, dep) {
                return (kind.into(), Some(v));
            }
        }
        if let Some(v) = has_dep(p, "vite") {
            let kind = if has_dep(p, "react").is_some() {
                "vite-react"
            } else if has_dep(p, "vue").is_some() {
                "vite-vue"
            } else if has_dep(p, "svelte").is_some() {
                "vite-svelte"
            } else {
                "vite"
            };
            return (kind.into(), Some(v));
        }
        return ("node".into(), None);
    }
    if is_python(dir) {
        let kind = if dir.join("manage.py").is_file() {
            "django"
        } else {
            "python"
        };
        return (kind.into(), None);
    }
    // Gradle or Maven without a package.json (phase 20).
    if java_project::is_java_project(dir) {
        return ("java".into(), None);
    }
    if composer.is_some()
        || dir.join("index.php").is_file()
        || dir.join(r"public\index.php").is_file()
    {
        return ("php".into(), None);
    }
    ("static".into(), None)
}

/// The files that make a folder a Python project.
const PYTHON_MARKERS: [&str; 7] = [
    "pyproject.toml",
    "requirements.txt",
    "uv.lock",
    "poetry.lock",
    "Pipfile",
    "setup.py",
    "manage.py",
];

/// The folder is a Python project (a marker, or a `requirements-*.txt`).
pub fn is_python(dir: &Path) -> bool {
    PYTHON_MARKERS.iter().any(|f| dir.join(f).is_file())
        || fs::read_dir(dir).is_ok_and(|rd| {
            rd.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                n.starts_with("requirements") && n.ends_with(".txt")
            })
        })
}

/// The Python package manager of a folder, by its lockfile.
pub fn python_manager(dir: &Path) -> Option<&'static str> {
    [
        ("uv.lock", "uv"),
        ("poetry.lock", "poetry"),
        ("Pipfile.lock", "pipenv"),
        ("Pipfile", "pipenv"),
        ("requirements.txt", "pip"),
    ]
    .iter()
    .find(|(f, _)| dir.join(f).is_file())
    .map(|(_, m)| *m)
}

/// How a Django project starts in development.
fn python_dev(dir: &Path) -> Option<String> {
    if !dir.join("manage.py").is_file() {
        return None;
    }
    Some(if dir.join("uv.lock").is_file() {
        "uv run python manage.py runserver".into()
    } else {
        "python manage.py runserver".into()
    })
}

/// The tasks of a `deno.json` or `deno.jsonc` (the comments of whole lines
/// are dropped before it is read).
fn deno_tasks(dir: &Path) -> Vec<String> {
    for name in ["deno.json", "deno.jsonc"] {
        let Ok(text) = fs::read_to_string(dir.join(name)) else {
            continue;
        };
        let plain: String = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        if let Ok(v) = serde_json::from_str::<Value>(&plain)
            && let Some(t) = v.get("tasks").and_then(|t| t.as_object())
        {
            return t.keys().cloned().collect();
        }
    }
    Vec::new()
}

/// The scripts of a project and how to start it in development.
fn scripts(dir: &Path, pm: Option<&str>, default_pm: &str) -> (Vec<String>, Option<String>) {
    let names = |v: Option<Value>| -> Vec<String> {
        v.and_then(|j| j.get("scripts").and_then(|s| s.as_object()).cloned())
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default()
    };
    let node = names(read_json(&dir.join("package.json")));
    let php = names(read_json(&dir.join("composer.json")));
    let deno = if pm == Some("deno") || (node.is_empty() && php.is_empty()) {
        deno_tasks(dir)
    } else {
        Vec::new()
    };
    let dev = if php.iter().any(|s| s == "dev") {
        Some("composer run dev".to_string())
    } else if deno.iter().any(|s| s == "dev") {
        Some(script_command("deno", "dev"))
    } else if deno.iter().any(|s| s == "start") {
        Some(script_command("deno", "start"))
    } else if node.iter().any(|s| s == "dev") {
        Some(script_command(
            pm.filter(|m| *m != "composer").unwrap_or(default_pm),
            "dev",
        ))
    } else if node.iter().any(|s| s == "start") {
        Some(script_command(
            pm.filter(|m| *m != "composer").unwrap_or(default_pm),
            "start",
        ))
    } else {
        python_dev(dir)
    };
    let mut all = node;
    all.extend(deno);
    all.extend(
        php.into_iter()
            .filter(|s| !s.starts_with("post-") && !s.starts_with("pre-")),
    );
    all.sort();
    all.dedup();
    (all, dev)
}

/// The database of the `.env`, without any secret.
fn database(dir: &Path) -> Option<String> {
    let env = fs::read_to_string(dir.join(".env")).ok()?;
    let conn = crate::web::share::env_value(&env, "DB_CONNECTION")?;
    let name = crate::web::share::env_value(&env, "DB_DATABASE").unwrap_or("");
    Some(match conn {
        "mysql" | "mariadb" => format!("MySQL {name}"),
        "pgsql" => format!("PostgreSQL {name}"),
        "sqlite" => "SQLite".to_string(),
        other => format!("{other} {name}"),
    })
    .map(|s| s.trim().to_string())
}

fn git_of(dir: &Path) -> Option<ProjectGit> {
    if !dir.join(".git").exists() {
        return None;
    }
    let (code, branch) = crate::cleanup::git(dir, &["rev-parse", "--abbrev-ref", "HEAD"], None)?;
    if code != 0 {
        return None;
    }
    let changed = crate::cleanup::git(dir, &["status", "--porcelain"], None)
        .filter(|(c, _)| *c == 0)
        .map(|(_, out)| out.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
    Some(ProjectGit {
        branch: branch.trim().to_string(),
        changed,
    })
}

/// The [`Issue`]s of a project, the problems first.
fn issues_of(
    site: Option<&Site>,
    node: Option<&ProjectNode>,
    python: Option<&ProjectPython>,
    git: Option<&ProjectGit>,
) -> Vec<Issue> {
    let mut out = Vec::new();
    let issue = |code: &str, detail: String| Issue {
        code: code.into(),
        detail,
    };
    if let Some(s) = site {
        for p in &s.problems {
            out.push(match p {
                sites::Problem::RootMissing => issue("site-root-missing", String::new()),
                sites::Problem::PhpMissing { php } => issue("site-php-missing", php.clone()),
                sites::Problem::DomainDuplicate { domain, other } => {
                    issue("site-domain-duplicate", format!("{domain}|{other}"))
                }
                sites::Problem::BadName => issue("site-bad-name", String::new()),
            });
        }
    }
    if let Some(n) = node {
        if !n.understood {
            out.push(issue(
                "node-not-understood",
                format!("{}|{}", n.wants, n.file),
            ));
        } else if n.installed.is_none() {
            out.push(issue("node-missing", format!("{}|{}", n.wants, n.file)));
        }
    }
    if let Some(py) = python {
        if let (Some(w), Some(f)) = (&py.wants, &py.file) {
            if !py.understood {
                out.push(issue("python-not-understood", format!("{w}|{f}")));
            } else if py.installed.is_none() {
                out.push(issue("python-missing", format!("{w}|{f}")));
            }
        }
        for v in &py.venvs {
            let name = v
                .dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match &v.state {
                Home::Current => out.push(issue("venv-on-current", name)),
                Home::Patch { name: patch } => {
                    out.push(issue("venv-on-patch", format!("{name}|{patch}")))
                }
                Home::Broken => {
                    out.push(issue("venv-broken", format!("{name}|{}", v.home.display())))
                }
                Home::Line { .. } | Home::Other => {}
            }
        }
    }
    if let Some(g) = git
        && g.changed > 0
    {
        out.push(issue("git-changes", format!("{}|{}", g.changed, g.branch)));
    }
    out
}

/// The Java of a folder, when it has anything of it.
fn java_of(
    dir: &Path,
    found: Option<&tools::Found>,
    active: Option<&tools::ToolInstall>,
) -> Option<ProjectJava> {
    let spec = java_project::detect(dir);
    let gradle = java_project::gradle_version(dir);
    if spec.is_none() && gradle.is_none() && !java_project::is_java_project(dir) {
        return None;
    }
    let want = spec.as_ref().and_then(|s| s.want);
    let installed = want
        .zip(found)
        .and_then(|(w, f)| java_project::resolve(w, f, active));
    Some(ProjectJava {
        wants: want.map(java_project::Want::label),
        file: spec.as_ref().map(|s| {
            s.file
                .strip_prefix(dir)
                .unwrap_or(&s.file)
                .display()
                .to_string()
        }),
        source: spec.as_ref().map(|s| s.source),
        unknown: spec.filter(|s| s.want.is_none()).map(|s| s.raw),
        gradle,
        installed: installed.map(|i| i.version.to_string()),
        installed_name: installed.map(|i| i.name.clone()),
        want,
    })
}

/// The issues of the JDK of a project (only with a JDK of Workbench).
fn java_issues(java: Option<&ProjectJava>, active: Option<&Version>) -> Vec<Issue> {
    let mut out = Vec::new();
    let Some(j) = java else {
        return out;
    };
    let mut issue = |code: &str, detail: String| {
        out.push(Issue {
            code: code.into(),
            detail,
        })
    };
    let file = j.file.as_deref().unwrap_or_default();
    if let Some(raw) = &j.unknown {
        issue("java-not-understood", format!("{raw}|{file}"));
    }
    if let (Some(want), Some(label)) = (j.want, &j.wants) {
        if j.installed.is_none() {
            issue("java-missing", format!("{label}|{file}"));
        } else if let Some(v) = active
            && !want.satisfied_by(v)
        {
            issue("java-not-active", format!("{label}|{v}|{file}"));
        }
    }
    if let (Some(gradle), Some(v)) = (&j.gradle, active)
        && java_project::gradle_cannot_run_on(gradle, v.major)
    {
        issue("java-gradle-incompatible", format!("{gradle}|{v}"));
    }
    out
}

/// The issues of the package manager of a folder (phase 19): two
/// lockfiles, and a Yarn that is missing or not the one asked for.
fn manager_issues(layout: &Layout, dir: &Path, pm: Option<&str>, have: &Have) -> Vec<Issue> {
    let mut out = Vec::new();
    if let Some(files) = manager::conflicting_lockfiles(dir) {
        out.push(Issue {
            code: "lockfiles-multiple".into(),
            detail: files.join(", "),
        });
    }
    if pm == Some("yarn") {
        if !have.yarn {
            out.push(Issue {
                code: "yarn-missing".into(),
                detail: String::new(),
            });
        } else {
            use crate::tools::yarn::{Choice, Refusal};
            match crate::tools::yarn::resolve(layout, dir) {
                Ok(Choice::SameMajor { requested, .. })
                | Err(Refusal::NotInstalled { requested, .. }) => out.push(Issue {
                    code: "yarn-version-missing".into(),
                    detail: requested,
                }),
                _ => {}
            }
        }
    }
    // Bun and Deno: only whether they are there (their version per project
    // is read, not switched).
    match pm {
        Some("bun") if !have.bun => out.push(Issue {
            code: "bun-missing".into(),
            detail: String::new(),
        }),
        Some("deno") if !have.deno => out.push(Issue {
            code: "deno-missing".into(),
            detail: String::new(),
        }),
        _ => {}
    }
    out
}

/// The managers Workbench has (read once for a list of projects).
struct Have {
    yarn: bool,
    bun: bool,
    deno: bool,
}

fn modified(dir: &Path) -> Option<u64> {
    let m = fs::metadata(dir.join(r".git\index"))
        .or_else(|_| fs::metadata(dir))
        .ok()?
        .modified()
        .ok()?;
    m.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

fn same(a: &Path, b: &Path) -> bool {
    crate::platform::pathvar::normalize(&a.to_string_lossy())
        == crate::platform::pathvar::normalize(&b.to_string_lossy())
}

/// The folders of a root (no hidden ones, no reparse points), by name.
fn folders(root: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    out.sort_by_key(|p| p.to_string_lossy().to_ascii_lowercase());
    out
}

/// The Python of a project: only for a Python folder, or one with a venv.
fn python_of(
    layout: &Layout,
    dir: &Path,
    pythons: Option<&tools::Found>,
    catalog: Option<&tools::ToolCatalog>,
) -> Option<ProjectPython> {
    let venvs = python_project::venvs(layout, dir);
    if venvs.is_empty() && !is_python(dir) {
        return None;
    }
    let spec = python_project::detect(dir).filter(|s| s.file.starts_with(dir));
    let mut out = ProjectPython {
        wants: None,
        file: None,
        installed: None,
        installed_name: None,
        understood: true,
        installed_dir: None,
        venvs,
    };
    if let Some(spec) = spec {
        out.file = spec
            .file
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        out.wants = Some(spec.raw.clone());
        if let Some(f) = pythons {
            let r = python_project::resolve(spec, f, catalog);
            out.understood = r.understood;
            if let Some(i) = r.installed {
                out.installed = Some(i.version.to_string());
                out.installed_dir = Some(i.dir.clone());
                out.installed_name = Some(i.name);
            }
        }
    }
    Some(out)
}

/// Every project of the roots of the sites and of `apps`.
fn located(layout: &Layout, file: &sites::SitesFile) -> Vec<(PathBuf, Location)> {
    let mut dirs: Vec<(PathBuf, Location)> = Vec::new();
    for r in &file.roots {
        for d in folders(Path::new(&r.replace('/', "\\"))) {
            dirs.push((d, Location::Www));
        }
    }
    for d in folders(&layout.apps_dir()) {
        if !dirs.iter().any(|(x, _)| same(x, &d)) {
            dirs.push((d, Location::Apps));
        }
    }
    dirs
}

/// The project folders with where each one is, without reading them.
pub(crate) fn located_dirs(layout: &Layout) -> Result<Vec<(PathBuf, Location)>> {
    let file = sites::load(layout)?;
    Ok(located(layout, &file))
}

/// The project folders (the site roots and `apps`), without reading them.
pub fn dirs(layout: &Layout) -> Result<Vec<PathBuf>> {
    let file = sites::load(layout)?;
    Ok(located(layout, &file).into_iter().map(|(d, _)| d).collect())
}

pub fn list(layout: &Layout) -> Result<Vec<Project>> {
    let file = sites::load(layout)?;
    let sites_list: Vec<Site> = sites::list(layout).unwrap_or_default();
    let dirs = located(layout, &file);
    let nodes = tools::discover(layout, Tool::Node).ok();
    let offline = crate::install::download::DirFetcher {
        dir: layout.tmp_dir(),
    };
    let catalog = tools::load_catalog(
        layout,
        Tool::Node,
        &offline,
        crate::php::catalog::Refresh::Never,
    )
    .ok();
    let default_pm = manager::effective_default(layout)
        .unwrap_or_else(|| manager::automatic(layout))
        .key();
    let has = |t: Tool| tools::discover(layout, t).is_ok_and(|f| !f.installs.is_empty());
    let have = Have {
        yarn: has(Tool::Yarn),
        bun: has(Tool::Bun),
        deno: has(Tool::Deno),
    };
    let pythons = tools::discover(layout, Tool::Python).ok();
    let py_catalog = tools::load_catalog(
        layout,
        Tool::Python,
        &offline,
        crate::php::catalog::Refresh::Never,
    )
    .ok();
    // One thread per project: git runs twice in each.
    let javas = tools::discover(layout, Tool::Java).ok();
    // Read once, before the threads: reads of a junction at the same time fail.
    let active_java = javas
        .as_ref()
        .and_then(|f| tools::active(layout, f).ok())
        .and_then(|a| a.install().cloned());
    // The same for the versions each folder asks for (phase 22).
    let installed = versions::Installed::load(layout).ok();
    let projects: Vec<Project> = std::thread::scope(|s| {
        let handles: Vec<_> = dirs
            .iter()
            .map(|(dir, loc)| {
                let site = sites_list.iter().find(|x| same(&x.folder, dir)).cloned();
                let nodes = nodes.as_ref();
                let catalog = catalog.as_ref();
                let pythons = pythons.as_ref();
                let py_catalog = py_catalog.as_ref();
                let javas = javas.as_ref();
                let active_java = active_java.as_ref();
                let have = &have;
                let installed = installed.as_ref();
                let sites_list = &sites_list;
                s.spawn(move || {
                    let name = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let (kind, version) = kind_of(dir);
                    let pm = package_manager(dir)
                        .or_else(|| dir.join("composer.json").is_file().then_some("composer"))
                        .or_else(|| python_manager(dir));
                    let (scripts, dev_command) = scripts(dir, pm, default_pm);
                    let node = node_project::detect(dir)
                        .filter(|s| s.file.starts_with(dir))
                        .map(|spec| {
                            let file = spec
                                .file
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            let wants = spec.raw.clone();
                            let r = nodes.map(|f| node_project::resolve(spec, f, catalog));
                            let understood = r.as_ref().is_none_or(|r| r.understood);
                            let installed = r.and_then(|r| r.installed);
                            ProjectNode {
                                wants,
                                file,
                                installed: installed.as_ref().map(|i| i.version.to_string()),
                                installed_dir: installed.as_ref().map(|i| i.dir.clone()),
                                installed_name: installed.map(|i| i.name),
                                understood,
                            }
                        });
                    let python = python_of(layout, dir, pythons, py_catalog);
                    let git = git_of(dir);
                    let java = java_of(dir, javas, active_java);
                    let mut managers = manager_issues(layout, dir, pm, have);
                    if javas.is_some_and(|f| !f.installs.is_empty()) {
                        let active = active_java.map(|i| &i.version);
                        managers.extend(java_issues(java.as_ref(), active));
                    }
                    let mut asked =
                        installed.map(|h| versions::resolve_with(layout, dir, sites_list, h));
                    if let Some(v) = &mut asked {
                        // The screen shows what the folder itself asks; the
                        // Java also looks at the folders above (phase 20).
                        v.entries.retain(|e| {
                            e.source == "site"
                                || e.runtime == versions::Runtime::Java
                                || e.file.starts_with(dir)
                        });
                        managers.extend(v.notes.drain(..).map(|n| Issue {
                            code: n.code.into(),
                            detail: n.detail,
                        }));
                    }
                    let mut issues =
                        issues_of(site.as_ref(), node.as_ref(), python.as_ref(), git.as_ref());
                    // Before the changes of git, which stay last.
                    let at = issues
                        .iter()
                        .position(|i| i.code == "git-changes")
                        .unwrap_or(issues.len());
                    issues.splice(at..at, managers);
                    Project {
                        site: site.map(|x| ProjectSite {
                            url: format!(
                                "{}://{}/",
                                if x.https { "https" } else { "http" },
                                x.domains.first().cloned().unwrap_or_default()
                            ),
                            php: x.php.as_ref().map(|p| p.version.clone()),
                            php_dir: x.php.as_ref().map(|p| p.dir.clone()),
                            name: x.name,
                        }),
                        name,
                        folder: dir.clone(),
                        location: *loc,
                        kind,
                        version,
                        node,
                        python,
                        java,
                        package_manager: pm.map(str::to_string),
                        scripts,
                        dev_command,
                        database: database(dir),
                        git,
                        compose: crate::clis::docker::compose_file(dir),
                        versions: asked.map(|v| v.entries).unwrap_or_default(),
                        modified: modified(dir),
                        issues,
                    }
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    Ok(projects)
}

/// A project of [`list`] by its folder (the screens never act on another).
pub fn find(layout: &Layout, folder: &Path) -> Result<Project> {
    list(layout)?
        .into_iter()
        .find(|p| same(&p.folder, folder))
        .ok_or_else(|| Error::Site {
            name: folder.display().to_string(),
            message: "is not a project of www or apps".into(),
        })
}

/// Writes the `.nvmrc` of a project (`24`): the Node it asks for. Returns
/// what was there before.
pub fn set_node(layout: &Layout, folder: &Path, version: &str) -> Result<Option<String>> {
    let p = find(layout, folder)?;
    let v = version.trim();
    if v.is_empty() || !v.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err(Error::Site {
            name: p.name,
            message: format!("{v:?} is not a Node version (24, 24.22.3)"),
        });
    }
    let file = p.folder.join(".nvmrc");
    let before = fs::read_to_string(&file).ok();
    crate::install::download::write_replace(&file, format!("{v}\n").as_bytes())?;
    Ok(before)
}

pub mod delete;
pub mod versions;

#[cfg(test)]
mod tests;

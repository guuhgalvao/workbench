//! The Python a project asks for and its virtual environments (phase 14).
//!
//! - **The version:** `.python-version` (its first line: `3.12`, `3.12.4`,
//!   `cpython@3.12`, `cpython-3.12`), else `requires-python` in the
//!   `[project]` table of `pyproject.toml` (PEP 440: `>=3.11,<3.13`,
//!   `~=3.12`, `==3.12.*`, `!=3.13.0`), in the folder or the closest parent,
//!   like [`crate::projects::node_project`]. `pyproject.toml` is read line by line (no
//!   TOML library): a one-line string value.
//! - **The venvs:** `.venv` or `venv` with a `pyvenv.cfg`. A venv runs the
//!   Python of its `home`: a line junction of Workbench (`bin\python\3.13`)
//!   survives a patch update; `bin\python\current` breaks when the active
//!   line changes; a patch folder breaks when that patch is removed.
//!   [`plan_fix`] points `home` at the line junction (with a backup).

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::pathvar;
use crate::projects::versions;
use crate::tools::python;
use crate::tools::{Found, Tool, ToolCatalog, ToolInstall, ToolRelease};
use crate::util::semver::Version;

/// Where the version came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// `.workbench.json` (phase 22).
    Workbench,
    PythonVersion,
    RequiresPython,
}

/// The version a project asks for, as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spec {
    pub file: PathBuf,
    pub source: Source,
    pub raw: String,
}

/// A comparison of PEP 440 (the subset projects use).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clause {
    /// `>=`, `<=`, `>`, `<`, `==`, `!=` with a version (missing parts are 0).
    Cmp(&'static str, [u32; 3]),
    /// `==3.12.*` (`true`) or `!=3.12.*` (`false`): a prefix.
    Prefix(bool, Vec<u32>),
}

/// What a spec means: every clause must hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Want(pub Vec<Clause>);

fn nums(s: &str) -> Option<Vec<u32>> {
    let v: Option<Vec<u32>> = s.split('.').map(|p| p.trim().parse().ok()).collect();
    v.filter(|v| !v.is_empty() && v.len() <= 3)
}

fn pad(v: &[u32]) -> [u32; 3] {
    [
        v.first().copied().unwrap_or(0),
        v.get(1).copied().unwrap_or(0),
        v.get(2).copied().unwrap_or(0),
    ]
}

/// A `.python-version` line: `3.12` means any 3.12.x, `3.12.4` exactly it.
fn parse_pin(raw: &str) -> Option<Want> {
    let r = raw.trim().to_ascii_lowercase();
    let r = r
        .strip_prefix("cpython@")
        .or_else(|| r.strip_prefix("cpython-"))
        .or_else(|| r.strip_prefix("python"))
        .unwrap_or(&r)
        .trim();
    let v = nums(r)?;
    Some(Want(vec![if v.len() == 3 {
        Clause::Cmp("==", pad(&v))
    } else {
        Clause::Prefix(true, v)
    }]))
}

/// A PEP 440 specifier set (`>=3.11,<3.13`).
fn parse_specifiers(raw: &str) -> Option<Want> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (op, rest) = ["===", "~=", ">=", "<=", "==", "!=", ">", "<"]
            .iter()
            .find_map(|op| p.strip_prefix(op).map(|r| (*op, r.trim())))?;
        if let Some(prefix) = rest.strip_suffix(".*") {
            let v = nums(prefix)?;
            match op {
                "==" => out.push(Clause::Prefix(true, v)),
                "!=" => out.push(Clause::Prefix(false, v)),
                _ => return None,
            }
            continue;
        }
        let v = nums(rest)?;
        match op {
            "~=" => {
                if v.len() < 2 {
                    return None;
                }
                out.push(Clause::Cmp(">=", pad(&v)));
                out.push(Clause::Prefix(true, v[..v.len() - 1].to_vec()));
            }
            "===" => out.push(Clause::Cmp("==", pad(&v))),
            op => {
                let op: &'static str = match op {
                    ">=" => ">=",
                    "<=" => "<=",
                    ">" => ">",
                    "<" => "<",
                    "==" => "==",
                    _ => "!=",
                };
                out.push(Clause::Cmp(op, pad(&v)));
            }
        }
    }
    (!out.is_empty()).then_some(Want(out))
}

/// Parses a spec. `None` when it is not understood.
pub fn parse(spec: &Spec) -> Option<Want> {
    match spec.source {
        Source::Workbench | Source::PythonVersion => parse_pin(&spec.raw),
        Source::RequiresPython => parse_specifiers(&spec.raw),
    }
}

impl Want {
    /// `v` fits every clause.
    pub fn test(&self, v: &Version) -> bool {
        let x = [v.major, v.minor, v.patch];
        self.0.iter().all(|c| match c {
            Clause::Cmp(op, w) => match *op {
                ">=" => x >= *w,
                "<=" => x <= *w,
                ">" => x > *w,
                "<" => x < *w,
                "==" => x == *w,
                _ => x != *w,
            },
            Clause::Prefix(eq, p) => *eq == p.iter().zip(x.iter()).all(|(a, b)| a == b),
        })
    }
}

/// The first meaningful line of a `.python-version`.
fn version_line(text: &str) -> Option<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// `requires-python` of the `[project]` table (a one-line string).
pub fn requires_python(pyproject: &str) -> Option<String> {
    let mut in_project = false;
    for line in pyproject.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_project = l == "[project]";
            continue;
        }
        if !in_project {
            continue;
        }
        let Some(rest) = l.strip_prefix("requires-python") else {
            continue;
        };
        let rest = rest.trim_start().strip_prefix('=')?.trim();
        let q = rest.chars().next()?;
        if q != '"' && q != '\'' {
            return None;
        }
        let value = rest[1..].split(q).next()?.trim();
        return (!value.is_empty()).then(|| value.to_string());
    }
    None
}

/// The spec of `dir`: `.workbench.json`, `.python-version`, then
/// `requires-python`, in `dir` and then in each parent.
pub fn detect(dir: &Path) -> Option<Spec> {
    dir.ancestors().find_map(|d| {
        versions::pin_at(d, versions::Runtime::Python)
            .map(|(file, raw)| Spec {
                file,
                source: Source::Workbench,
                raw,
            })
            .or_else(|| at(d))
    })
}

/// [`detect`] without `.workbench.json`: what the files of Python ask.
pub fn detect_files(dir: &Path) -> Option<Spec> {
    dir.ancestors().find_map(at)
}

/// The files of one folder.
fn at(d: &Path) -> Option<Spec> {
    let f = d.join(".python-version");
    if let Ok(t) = fs::read_to_string(&f)
        && let Some(raw) = version_line(&t)
    {
        return Some(Spec {
            file: f,
            source: Source::PythonVersion,
            raw,
        });
    }
    let f = d.join("pyproject.toml");
    let raw = requires_python(&fs::read_to_string(&f).ok()?)?;
    Some(Spec {
        file: f,
        source: Source::RequiresPython,
        raw,
    })
}

/// The resolution of a spec on this PC.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub spec: Spec,
    pub understood: bool,
    /// The newest installed version that fits.
    pub installed: Option<ToolInstall>,
    /// When nothing installed fits: the newest fitting release of the catalog.
    pub suggestion: Option<ToolRelease>,
}

/// Resolves `spec` against the installed versions and the catalog.
pub fn resolve(spec: Spec, found: &Found, catalog: Option<&ToolCatalog>) -> Resolution {
    let Some(want) = parse(&spec) else {
        return Resolution {
            spec,
            understood: false,
            installed: None,
            suggestion: None,
        };
    };
    let installed = found
        .installs
        .iter()
        .find(|i| want.test(&i.version))
        .cloned();
    let suggestion = if installed.is_some() {
        None
    } else {
        catalog.and_then(|c| c.releases.iter().find(|r| want.test(&r.version)).cloned())
    };
    Resolution {
        spec,
        understood: true,
        installed,
        suggestion,
    }
}

// ------------------------------------------------------------------ venvs

/// Where the `home` of a venv points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Home {
    /// A line junction of Workbench (`bin\python\3.13`): survives a patch update.
    Line { line: String },
    /// `bin\python\current`: breaks when the active line changes.
    Current,
    /// A version folder of Workbench: breaks when that patch is removed.
    Patch { name: String },
    /// Outside Workbench (the Python install manager, uv in the AppData).
    Other,
    /// The folder does not exist.
    Broken,
}

/// A virtual environment of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Venv {
    /// The venv folder (`<project>\.venv`).
    pub dir: PathBuf,
    /// The `home` of its `pyvenv.cfg`.
    pub home: PathBuf,
    /// `version_info` (`3.12.13`), or `version`.
    pub version: Option<String>,
    #[serde(flatten)]
    pub state: Home,
}

/// The venv folder names looked for.
pub const VENV_NAMES: [&str; 2] = [".venv", "venv"];

fn cfg_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
    })
}

fn same(a: &Path, b: &Path) -> bool {
    pathvar::normalize(&a.to_string_lossy()) == pathvar::normalize(&b.to_string_lossy())
}

/// Where `home` points, for the root of `layout`.
pub fn classify(layout: &Layout, home: &Path) -> Home {
    if !home.is_dir() {
        return Home::Broken;
    }
    let py = layout.python_dir();
    if same(home, &layout.python_current_link()) {
        return Home::Current;
    }
    if let Some(parent) = home.parent()
        && same(parent, &py)
    {
        let name = home
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if Version::parse_short(&name).is_some() {
            return Home::Line { line: name };
        }
        if Tool::Python.parse_folder(&name).is_some() {
            return Home::Patch { name };
        }
    }
    Home::Other
}

/// Reads the venv at `dir` (a folder with a `pyvenv.cfg`).
pub fn read_venv(layout: &Layout, dir: &Path) -> Option<Venv> {
    let text = fs::read_to_string(dir.join("pyvenv.cfg")).ok()?;
    let home = PathBuf::from(cfg_value(&text, "home")?);
    let version = cfg_value(&text, "version_info")
        .or_else(|| cfg_value(&text, "version"))
        .map(str::to_string);
    Some(Venv {
        state: classify(layout, &home),
        dir: dir.to_path_buf(),
        home,
        version,
    })
}

/// The venvs at the root of a project (`.venv`, `venv`).
pub fn venvs(layout: &Layout, project: &Path) -> Vec<Venv> {
    VENV_NAMES
        .iter()
        .filter_map(|n| read_venv(layout, &project.join(n)))
        .collect()
}

/// The venvs of the projects that would break if the version folder `dir`
/// were removed: their `home` is that folder, or the line junction when it
/// is the only patch of its line, or `current` pointing at it.
pub fn venvs_using(layout: &Layout, dir: &Path, projects: &[PathBuf]) -> Vec<Venv> {
    let found = crate::tools::discover(layout, Tool::Python).ok();
    let v = python::version_of_dir(dir);
    let alone = match (&found, v) {
        (Some(f), Some(v)) => {
            f.installs
                .iter()
                .filter(|i| i.version.major == v.major && i.version.minor == v.minor)
                .count()
                <= 1
        }
        _ => true,
    };
    projects
        .iter()
        .flat_map(|p| venvs(layout, p))
        .filter(|venv| match &venv.state {
            Home::Patch { .. } => same(&venv.home, dir),
            Home::Line { .. } | Home::Current => {
                alone && python::resolve_link(&venv.home).is_some_and(|t| same(&t, dir))
            }
            Home::Other | Home::Broken => false,
        })
        .collect()
}

/// What [`apply_fix`] will write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixPlan {
    pub venv: Venv,
    /// The line junction the `home` will name (`bin\python\3.13`).
    pub new_home: PathBuf,
    /// The `pyvenv.cfg` before and after.
    pub before: String,
    pub after: String,
}

/// Plans pointing the `home` (and `executable`) of the venv at `dir` to the
/// line junction of its `version_info`. `dir` is the venv or a project with
/// one (`.venv`, then `venv`). Refuses when the line has no installed
/// version, or the venv already points at the line.
pub fn plan_fix(layout: &Layout, dir: &Path) -> Result<FixPlan> {
    let project_venv = VENV_NAMES
        .iter()
        .map(|n| dir.join(n))
        .find(|d| d.join("pyvenv.cfg").is_file());
    let dir = match project_venv {
        Some(d) if !dir.join("pyvenv.cfg").is_file() => d,
        _ => dir.to_path_buf(),
    };
    let dir = dir.as_path();
    let bad = |m: String| Error::BadData {
        what: dir.join("pyvenv.cfg").display().to_string(),
        message: m,
    };
    let venv = read_venv(layout, dir).ok_or_else(|| bad("not a venv (no pyvenv.cfg)".into()))?;
    if matches!(venv.state, Home::Line { .. }) {
        return Err(bad("the venv already uses a line junction".into()));
    }
    let v = venv
        .version
        .as_deref()
        .and_then(|s| {
            let mut it = s.split('.');
            Some(Version::new(
                it.next()?.parse().ok()?,
                it.next()?.parse().ok()?,
                0,
            ))
        })
        .ok_or_else(|| bad("no version_info".into()))?;
    let link = python::line_link(layout, &v);
    if python::resolve_link(&link).is_none() {
        return Err(bad(format!(
            "Python {} is not installed in Workbench",
            python::line_of(&v)
        )));
    }
    let before = fs::read_to_string(dir.join("pyvenv.cfg")).map_err(|e| Error::io(dir, e))?;
    let mut after = String::new();
    for line in before.split_inclusive('\n') {
        let key = line
            .split('=')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let eol = if line.ends_with("\r\n") {
            "\r\n"
        } else if line.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        match key.as_str() {
            "home" => after.push_str(&format!("home = {}{eol}", link.display())),
            "executable" => after.push_str(&format!(
                "executable = {}{eol}",
                link.join("python.exe").display()
            )),
            _ => after.push_str(line),
        }
    }
    Ok(FixPlan {
        venv,
        new_home: link,
        before,
        after,
    })
}

/// Writes a [`FixPlan`]: the old `pyvenv.cfg` goes to
/// `data\backup\<ts>-venv\<project>-pyvenv.cfg` first. Refuses a
/// `pyvenv.cfg` changed after the plan.
pub fn apply_fix(layout: &Layout, plan: &FixPlan) -> Result<PathBuf> {
    let cfg = plan.venv.dir.join("pyvenv.cfg");
    let now = fs::read_to_string(&cfg).map_err(|e| Error::io(&cfg, e))?;
    if now != plan.before {
        return Err(Error::BadData {
            what: cfg.display().to_string(),
            message: "changed after the plan".into(),
        });
    }
    let backup = layout.new_backup_dir("venv");
    fs::create_dir_all(&backup).map_err(|e| Error::io(&backup, e))?;
    let project = plan
        .venv
        .dir
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "venv".into());
    let copy = backup.join(format!("{project}-pyvenv.cfg"));
    fs::write(&copy, &plan.before).map_err(|e| Error::io(&copy, e))?;
    crate::install::download::write_replace(&cfg, plan.after.as_bytes())?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    fn spec(source: Source, raw: &str) -> Spec {
        Spec {
            file: PathBuf::new(),
            source,
            raw: raw.into(),
        }
    }

    fn fits(source: Source, raw: &str, v: &str) -> bool {
        parse(&spec(source, raw))
            .unwrap()
            .test(&Version::parse(v).unwrap())
    }

    #[test]
    fn pins_and_specifiers() {
        use Source::*;
        assert!(fits(PythonVersion, "3.12", "3.12.16"));
        assert!(!fits(PythonVersion, "3.12", "3.13.0"));
        assert!(fits(PythonVersion, "cpython@3.12.4", "3.12.4"));
        assert!(!fits(PythonVersion, "3.12.4", "3.12.5"));
        assert!(fits(RequiresPython, ">=3.11,<3.13", "3.12.16"));
        assert!(!fits(RequiresPython, ">=3.11,<3.13", "3.13.0"));
        assert!(fits(RequiresPython, "~=3.12", "3.14.1"));
        assert!(!fits(RequiresPython, "~=3.12.1", "3.13.0"));
        assert!(fits(RequiresPython, "~=3.12.1", "3.12.9"));
        assert!(fits(RequiresPython, "==3.12.*", "3.12.0"));
        assert!(!fits(RequiresPython, "!=3.13.*, >=3.12", "3.13.2"));
        assert!(parse(&spec(PythonVersion, "pypy@3.10")).is_none());
        assert!(parse(&spec(RequiresPython, ">=3")).is_some());
        assert!(parse(&spec(RequiresPython, "latest")).is_none());
    }

    #[test]
    fn reads_requires_python_of_the_project_table() {
        let t = "[tool.x]\nrequires-python = \"no\"\n[project]\nname = \"a\"\nrequires-python = \">=3.11,<3.13\"\n[build-system]\n";
        assert_eq!(requires_python(t).as_deref(), Some(">=3.11,<3.13"));
        assert_eq!(requires_python("[project]\nname='a'\n"), None);
    }

    #[test]
    fn detects_in_the_folder_and_its_parents() {
        let t = TestDir::new("py-project");
        let app = t.path.join(r"apps\media");
        let deep = app.join("src");
        fs::create_dir_all(&deep).unwrap();
        assert_eq!(detect(&deep), None);
        fs::write(
            app.join("pyproject.toml"),
            "[project]\nrequires-python = \">=3.11\"\n",
        )
        .unwrap();
        assert_eq!(detect(&deep).unwrap().source, Source::RequiresPython);
        fs::write(app.join(".python-version"), "# pin\n3.12\n").unwrap();
        let s = detect(&deep).unwrap();
        assert_eq!((s.source, s.raw.as_str()), (Source::PythonVersion, "3.12"));
    }

    #[test]
    fn classifies_and_fixes_a_venv() {
        let t = TestDir::new("py-venv");
        let l = Layout::new(&t.path);
        let ver = l.python_dir().join("python-3.12.16-win-x64");
        fs::create_dir_all(&ver).unwrap();
        crate::platform::junction::switch(&l.python_current_link(), &ver).unwrap();
        let project = t.path.join(r"apps\a");
        let venv = project.join(".venv");
        fs::create_dir_all(&venv).unwrap();
        let cfg = format!(
            "home = {}\r\ninclude-system-site-packages = false\r\nversion = 3.12.16\r\nexecutable = {}\r\n",
            l.python_current_link().display(),
            l.python_current_link().join("python.exe").display()
        );
        fs::write(venv.join("pyvenv.cfg"), &cfg).unwrap();
        let v = &venvs(&l, &project)[0];
        assert_eq!(v.state, Home::Current);
        assert_eq!(v.version.as_deref(), Some("3.12.16"));
        // No line junction yet: nothing to point at.
        assert!(plan_fix(&l, &venv).is_err());
        crate::platform::junction::switch(&l.python_dir().join("3.12"), &ver).unwrap();
        // The project folder names its venv too.
        assert_eq!(plan_fix(&l, &project).unwrap().venv.dir, venv);
        let p = plan_fix(&l, &venv).unwrap();
        assert!(p.after.contains(&format!(
            "home = {}\r\n",
            l.python_dir().join("3.12").display()
        )));
        assert!(p.after.contains("include-system-site-packages = false\r\n"));
        let backup = apply_fix(&l, &p).unwrap();
        assert!(backup.join("a-pyvenv.cfg").is_file());
        assert_eq!(
            venvs(&l, &project)[0].state,
            Home::Line {
                line: "3.12".into()
            }
        );
        // The patch folder in use by the venv (through the only patch of
        // its line).
        let using = venvs_using(&l, &ver, std::slice::from_ref(&project));
        assert_eq!(using.len(), 1);
        fs::write(venv.join("pyvenv.cfg"), "home = C:\\nowhere\\x\r\n").unwrap();
        assert_eq!(venvs(&l, &project)[0].state, Home::Broken);
    }
}

//! Python and uv (phase 14), a group of their own. Only when a version is
//! installed in `bin\python` or `bin\uv`:
//!
//! - `python-junction-missing` / `python-junction-broken` (and the `uv-`
//!   ones), `python-line-stale` (a line junction that does not point to the
//!   newest patch of its line);
//! - `python-path-missing` (`bin\python\current` or its `Scripts` not in the
//!   user PATH), `python-path-shadowed` (another `python.exe` first: in the
//!   system PATH, or before ours in the user PATH), `python-store-alias` (the
//!   aliases of `WindowsApps` before ours), `uv-path-missing`;
//! - `python-pip-missing` (no `Scripts\pip.exe` in the active version),
//!   `python-home-set` (`PYTHONHOME` or `PYTHONPATH` set);
//! - `python-env-missing` / `python-env-other` (`PIP_CACHE_DIR`,
//!   `PYTHONUSERBASE`) and `uv-env-missing` / `uv-env-other`;
//! - `python-registry-stale` (the PEP 514 keys do not match the lines);
//! - `python-venv-on-current`, `python-venv-on-patch`, `python-venv-broken`
//!   (the venvs of the projects);
//! - `python-other-installs` (a note: other Pythons of this PC, which
//!   `py.exe` and uv may also find).

use std::path::{Path, PathBuf};

use super::{DoctorEnv, Finding, Fix, Severity};
use crate::integration::layout_migrate;
use crate::layout::Layout;
use crate::platform::env;
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::projects::python_project::{self, Home};
use crate::tools::{self, Found, Tool};

/// `%NAME%` replaced by the value of this process (left as is when unset).
fn expand(entry: &str) -> String {
    let mut out = String::new();
    let mut rest = entry;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) => {
                let name = &after[..j];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[j + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The entry has a `python.exe` or `python3.exe` (an app execution alias
/// counts: it is a reparse point that `is_file` does not follow).
fn has_python(entry: &str) -> bool {
    let e = expand(entry.trim());
    !e.is_empty()
        && !e.contains('%')
        && ["python.exe", "python3.exe"]
            .iter()
            .any(|n| std::fs::symlink_metadata(Path::new(&e).join(n)).is_ok())
}

fn is_windows_apps(entry: &str) -> bool {
    pathvar::normalize(&expand(entry)).ends_with(r"\microsoft\windowsapps")
}

fn junction_findings(l: &Layout, t: Tool, found: &Found, out: &mut Vec<Finding>) {
    let link = t.current_link(l);
    let (missing, broken, sev) = if t == Tool::Python {
        (
            "python-junction-missing",
            "python-junction-broken",
            Severity::Error,
        )
    } else {
        (
            "uv-junction-missing",
            "uv-junction-broken",
            Severity::Warning,
        )
    };
    match junction::read(&link) {
        Ok(LinkState::Missing) => out.push(
            Finding::new(missing, sev, format!("{} does not exist", link.display()))
                .subject(link.display().to_string())
                .fixes(&[Fix::Integrate]),
        ),
        Ok(LinkState::Junction(target)) if found.find_by_dir(&target).is_some() => {}
        Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
            Finding::new(
                broken,
                sev,
                format!(
                    "{} points to {}, which is not a version in bin\\{}",
                    link.display(),
                    target.display(),
                    t.key()
                ),
            )
            .subject(target.display().to_string())
            .hint(format!("run: wb {} use <version>", t.cli())),
        ),
        Ok(LinkState::NotAJunction) => out.push(
            Finding::new(
                broken,
                sev,
                format!("{} exists and is not a junction", link.display()),
            )
            .subject(link.display().to_string())
            .hint("move it out of the way by hand"),
        ),
        Err(err) => out.push(Finding::new(broken, sev, err.to_string())),
    }
    for ig in &found.ignored {
        out.push(
            Finding::new(
                if t == Tool::Python {
                    "python-ignored-folder"
                } else {
                    "uv-ignored-folder"
                },
                Severity::Info,
                format!("bin\\{}\\{}: ignored ({})", t.key(), ig.name, ig.reason),
            )
            .subject(&ig.name),
        );
    }
}

pub(super) fn env_findings(
    e: &DoctorEnv,
    vars: Vec<(&'static str, PathBuf)>,
    codes: (&'static str, &'static str),
    out: &mut Vec<Finding>,
) {
    for (name, want) in vars {
        let want = want.display().to_string();
        match env::read(&e.user, name) {
            Ok(None) => out.push(
                Finding::new(
                    codes.0,
                    Severity::Warning,
                    format!("{name} is not set (expected {want})"),
                )
                .subject(name)
                .fixes(&[Fix::Integrate]),
            ),
            // The place of before phase 16: `layout-old` takes it.
            Ok(Some(v)) if layout_migrate::is_old_value(e.layout, Path::new(&want), &v.raw) => {}
            Ok(Some(v)) if pathvar::normalize(&v.raw) != pathvar::normalize(&want) => out.push(
                Finding::new(
                    codes.1,
                    Severity::Warning,
                    format!("{name} is {} (expected {want})", v.raw),
                )
                .subject(name)
                .fixes(&[Fix::Integrate]),
            ),
            _ => {}
        }
    }
}

/// Other Pythons of this PC: the Python install manager (and the old
/// installers) registered in `PythonCore`, and the Pythons of a uv of the
/// AppData.
fn other_installs() -> Vec<String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    let mut out = Vec::new();
    for (hive, name) in [(HKEY_CURRENT_USER, "HKCU"), (HKEY_LOCAL_MACHINE, "HKLM")] {
        if let Ok(k) =
            RegKey::predef(hive).open_subkey_with_flags(r"Software\Python\PythonCore", KEY_READ)
        {
            for tag in k.enum_keys().flatten() {
                out.push(format!("PythonCore {tag} ({name})"));
            }
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let uv = Path::new(&appdata).join(r"uv\python");
        if let Ok(rd) = std::fs::read_dir(&uv) {
            let n = rd
                .flatten()
                .filter(|e| {
                    e.file_type().is_ok_and(|t| t.is_dir())
                        && e.file_name().to_string_lossy().starts_with("cpython-")
                })
                .count();
            if n > 0 {
                out.push(format!("{} ({n})", uv.display()));
            }
        }
    }
    out
}

pub(super) fn check(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    let empty = |t| Found {
        tool: t,
        installs: Vec::new(),
        ignored: Vec::new(),
    };
    let python = tools::discover(l, Tool::Python).unwrap_or_else(|_| empty(Tool::Python));
    let uv = tools::discover(l, Tool::Uv).unwrap_or_else(|_| empty(Tool::Uv));
    if python.installs.is_empty() && uv.installs.is_empty() {
        return;
    }
    let user_path = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    let system_path = env::read_path(&e.system)
        .map(|v| v.entries())
        .unwrap_or_default();

    if !python.installs.is_empty() {
        junction_findings(l, Tool::Python, &python, out);
        if let Ok(lines) = crate::tools::python::stale_lines(l) {
            for line in lines {
                out.push(
                    Finding::new(
                        "python-line-stale",
                        Severity::Warning,
                        format!(
                            "{} does not point to the newest Python {} ({})",
                            line.link.display(),
                            line.line,
                            line.target
                                .as_ref()
                                .map(|t| t.display().to_string())
                                .unwrap_or_default()
                        ),
                    )
                    .subject(line.link.display().to_string())
                    .fixes(&[Fix::Integrate]),
                );
            }
        }
        let current = l.python_current_link();
        for dir in [current.clone(), l.python_scripts()] {
            if pathvar::position(&user_path, &dir).is_none() {
                out.push(
                    Finding::new(
                        "python-path-missing",
                        Severity::Error,
                        format!("user PATH does not have {}", dir.display()),
                    )
                    .subject(dir.display().to_string())
                    .fixes(&[Fix::Integrate]),
                );
            }
        }
        // The system PATH comes first: any python.exe there wins.
        let before: Vec<&String> = match pathvar::position(&user_path, &current) {
            Some(pos) => user_path[..pos].iter().collect(),
            None => Vec::new(),
        };
        for entry in system_path.iter().chain(before) {
            if !has_python(entry) {
                continue;
            }
            if is_windows_apps(entry) {
                out.push(
                    Finding::new(
                        "python-store-alias",
                        Severity::Warning,
                        format!(
                            "{entry} (the python.exe aliases of Windows) comes before {}",
                            current.display()
                        ),
                    )
                    .subject(entry)
                    .hint(
                        "turn the aliases off in Settings > Apps > Advanced app settings > App execution aliases",
                    ),
                );
            } else {
                out.push(
                    Finding::new(
                        "python-path-shadowed",
                        Severity::Warning,
                        format!(
                            "{entry} (with python.exe) comes before {}",
                            current.display()
                        ),
                    )
                    .subject(entry),
                );
            }
        }
        if let Ok(a) = tools::active(l, &python)
            && let Some(i) = a.install()
            && !i.dir.join(r"Scripts\pip.exe").is_file()
        {
            out.push(
                Finding::new(
                    "python-pip-missing",
                    Severity::Warning,
                    format!("{} has no Scripts\\pip.exe", i.name),
                )
                .subject(&i.name)
                .hint("python -m pip still works; reinstall the version to get the launchers"),
            );
        }
        for name in ["PYTHONHOME", "PYTHONPATH"] {
            for (key, scope) in [(&e.user, "user"), (&e.system, "system")] {
                if let Ok(Some(v)) = env::read(key, name) {
                    out.push(
                        Finding::new(
                            "python-home-set",
                            Severity::Warning,
                            format!("{name} is set in the {scope} environment ({})", v.raw),
                        )
                        .subject(format!("{name}|{scope}"))
                        .hint("it makes every Python read another library folder; remove it"),
                    );
                }
            }
        }
        env_findings(
            e,
            crate::tools::python::env_vars(l),
            ("python-env-missing", "python-env-other"),
            out,
        );
        registry_findings(l, &python, out);
        venv_findings(l, out);
        let others = other_installs();
        if !others.is_empty() {
            out.push(
                Finding::new(
                    "python-other-installs",
                    Severity::Info,
                    format!(
                        "other Pythons on this PC (py.exe and uv may also find them): {}",
                        others.join(", ")
                    ),
                )
                .subject(others.join(", ")),
            );
        }
    }

    if !uv.installs.is_empty() {
        junction_findings(l, Tool::Uv, &uv, out);
        for dir in [l.uv_current_link(), l.uv_tool_bin()] {
            if pathvar::position(&user_path, &dir).is_none() {
                out.push(
                    Finding::new(
                        "uv-path-missing",
                        Severity::Warning,
                        format!("user PATH does not have {}", dir.display()),
                    )
                    .subject(dir.display().to_string())
                    .fixes(&[Fix::Integrate]),
                );
            }
        }
        env_findings(
            e,
            crate::tools::uv::env_vars(l),
            ("uv-env-missing", "uv-env-other"),
            out,
        );
    }
}

/// The PEP 514 keys against the lines installed.
fn registry_findings(l: &Layout, python: &Found, out: &mut Vec<Finding>) {
    let Ok(entries) = crate::tools::pep514::read(l) else {
        return;
    };
    let mut lines: Vec<String> = python
        .installs
        .iter()
        .map(|i| crate::tools::python::line_of(&i.version))
        .collect();
    lines.sort();
    lines.dedup();
    let mut stale: Vec<String> = Vec::new();
    for line in &lines {
        let ok = entries.iter().any(|x| {
            &x.tag == line
                && pathvar::normalize(&x.install_path.to_string_lossy())
                    == pathvar::normalize(&l.python_dir().join(line).to_string_lossy())
        });
        if !ok {
            stale.push(format!("{line} (missing)"));
        }
    }
    for x in &entries {
        if !lines.contains(&x.tag) {
            stale.push(format!("{} (not installed)", x.tag));
        }
    }
    if !stale.is_empty() {
        out.push(
            Finding::new(
                "python-registry-stale",
                Severity::Warning,
                format!(
                    "the PEP 514 keys of Workbench do not match the lines: {}",
                    stale.join(", ")
                ),
            )
            .subject(stale.join(", "))
            .fixes(&[Fix::Integrate]),
        );
    }
}

/// The venvs of the projects whose `home` will break.
fn venv_findings(l: &Layout, out: &mut Vec<Finding>) {
    let Ok(dirs) = crate::projects::dirs(l) else {
        return;
    };
    for d in dirs {
        for v in python_project::venvs(l, &d) {
            let dir = v.dir.display().to_string();
            let f = match &v.state {
                Home::Current => Finding::new(
                    "python-venv-on-current",
                    Severity::Warning,
                    format!(
                        "{dir} was made by {}: it breaks when the active line changes",
                        l.python_current_link().display()
                    ),
                )
                .hint(format!("run: wb python venv fix \"{dir}\" --apply")),
                Home::Patch { name } => Finding::new(
                    "python-venv-on-patch",
                    Severity::Warning,
                    format!("{dir} uses {name}: it breaks when the patch is updated"),
                )
                .hint(format!("run: wb python venv fix \"{dir}\" --apply")),
                Home::Broken => Finding::new(
                    "python-venv-broken",
                    Severity::Warning,
                    format!("{dir} points to {}, which does not exist", v.home.display()),
                )
                .hint("recreate it (uv sync, or python -m venv and pip install -r)"),
                Home::Line { .. } | Home::Other => continue,
            };
            out.push(f.subject(dir));
        }
    }
}

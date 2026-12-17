//! The projects: dependencies (`node_modules`, `vendor`, the venvs), build
//! outputs the git ignores, `__pycache__`, and the caches of Laravel.
//!
//! The projects are the folders of the roots (the roots of the sites, `www`,
//! `apps` and the ones of the settings) and the folders of manual sites.
//! Rules (each with a test):
//! - the search never enters a link, `.git`, `node_modules`, `vendor` nor a
//!   build output;
//! - `node_modules` only with a `package.json` beside it, `vendor` only with
//!   a `composer.json` beside it; a venv is a folder with a `pyvenv.cfg`
//!   (phase 14), and every `__pycache__` outside the venvs is one item;
//! - nothing the git tracks; a build output only when the git ignores it
//!   (in a project without git, only the dependencies);
//! - without a lockfile a dependency is listed but not marked.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::walk::{self, is_link, mtime};
use super::{Category, Ctx, Item, Note, Project, Removal, Target, remove};
use crate::web::sites;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Build outputs the projects make again (`.angular` stands for
/// `.angular\cache`). `.expo`, `.cxx` and `.gradle`: Expo and React Native
/// (decision 8 of phase 11).
pub const BUILD_DIRS: &[&str] = &[
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".angular",
    ".parcel-cache",
    "coverage",
    "dist",
    "build",
    ".expo",
    ".cxx",
    ".gradle",
];

/// In the order that picks the manager (phase 19, the same as
/// `projects::NODE_LOCKFILES`): `package-lock.json` is the last one.
const NODE_LOCKS: &[(&str, &str)] = &[
    ("pnpm-lock.yaml", "pnpm install"),
    ("yarn.lock", "yarn install"),
    ("bun.lock", "bun install"),
    ("bun.lockb", "bun install"),
    ("deno.lock", "deno install"),
    ("package-lock.json", "npm ci"),
];

fn same(a: &Path, b: &Path) -> bool {
    remove::is_inside(a, b) && remove::is_inside(b, a)
}

/// The project folders, sorted, without the excluded ones.
pub(crate) fn find(ctx: &Ctx) -> Vec<(PathBuf, bool)> {
    let l = ctx.layout;
    let mut roots: Vec<PathBuf> = vec![l.www_dir(), l.root.join("apps")];
    let mut manual: Vec<PathBuf> = Vec::new();
    let mut site_folders: Vec<PathBuf> = Vec::new();
    if let Ok(f) = sites::load(l) {
        roots.extend(f.roots.iter().map(PathBuf::from));
    }
    if let Ok(list) = sites::list(l) {
        for s in list {
            if s.kind == sites::Kind::Manual {
                manual.push(s.folder.clone());
            }
            site_folders.push(s.folder);
        }
    }
    roots.extend(ctx.settings.roots.iter().map(PathBuf::from));
    let excluded = ctx.settings.excluded(l);
    let mut out: Vec<(PathBuf, bool)> = Vec::new();
    let push = |p: PathBuf, out: &mut Vec<(PathBuf, bool)>| {
        if excluded.iter().any(|e| remove::is_inside(&p, e)) {
            return;
        }
        if out.iter().any(|(q, _)| same(q, &p)) {
            return;
        }
        let site = site_folders.iter().any(|s| same(s, &p));
        out.push((p, site));
    };
    let mut seen_roots: Vec<PathBuf> = Vec::new();
    for r in roots {
        let r = PathBuf::from(r.to_string_lossy().replace('/', "\\"));
        if seen_roots.iter().any(|s| same(s, &r)) {
            continue;
        }
        seen_roots.push(r.clone());
        for (p, m) in walk::children(&r) {
            if m.is_dir() && !is_link(&m) {
                push(p, &mut out);
            }
        }
    }
    for m in manual {
        if m.is_dir() {
            push(m, &mut out);
        }
    }
    out.sort_by_key(|(p, _)| p.to_string_lossy().to_lowercase());
    out
}

/// A folder found in a project, before the checks.
struct Found {
    path: PathBuf,
    /// Relative to the project, with `/`.
    rel: String,
    kind: &'static str,
}

/// Walks a project: the candidates and the newest change of the other
/// files (not the dependencies, the outputs, `.git` nor `storage`).
fn walk_project(dir: &Path, cancel: &(dyn Fn() -> bool + Sync)) -> (Vec<Found>, u64) {
    let mut found = Vec::new();
    let mut newest = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if cancel() {
            break;
        }
        for (p, m) in walk::children(&d) {
            if is_link(&m) {
                continue;
            }
            if !m.is_dir() {
                newest = newest.max(mtime(&m));
                continue;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let lower = name.to_lowercase();
            let rel = || {
                p.strip_prefix(dir)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/")
            };
            if lower == ".git" {
                continue;
            }
            if name.contains(remove::REMOVING) {
                found.push(Found {
                    path: p.clone(),
                    rel: rel(),
                    kind: "interrupted",
                });
                continue;
            }
            if p.join("pyvenv.cfg").is_file() {
                found.push(Found {
                    path: p.clone(),
                    rel: rel(),
                    kind: "venv",
                });
                continue;
            }
            if lower == "__pycache__" {
                found.push(Found {
                    path: p.clone(),
                    rel: rel(),
                    kind: "pycache",
                });
                continue;
            }
            if lower == "node_modules" || lower == "vendor" {
                found.push(Found {
                    path: p.clone(),
                    rel: rel(),
                    kind: if lower == "vendor" {
                        "vendor"
                    } else {
                        "node-modules"
                    },
                });
                continue;
            }
            if BUILD_DIRS.contains(&lower.as_str()) {
                if lower == ".angular" {
                    let c = p.join("cache");
                    if c.is_dir() {
                        found.push(Found {
                            rel: format!("{}/cache", rel()),
                            path: c,
                            kind: "build-output",
                        });
                    }
                } else {
                    found.push(Found {
                        path: p.clone(),
                        rel: rel(),
                        kind: "build-output",
                    });
                }
                continue;
            }
            if lower == "storage" && dir.join("artisan").is_file() && d == dir {
                continue;
            }
            stack.push(p);
        }
    }
    (found, newest)
}

/// Runs git in `dir`; `None` when git is missing or `dir` is not in a
/// repository. `--no-optional-locks`: never refreshes the index.
pub(crate) fn git(dir: &Path, args: &[&str], input: Option<&str>) -> Option<(i32, String)> {
    let mut cmd = Command::new("git");
    cmd.arg("--no-optional-locks")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let code = out.status.code().unwrap_or(-1);
    if code == 128 || code == 129 {
        return None;
    }
    Some((code, String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// What the git says about `rels` (relative paths with `/`): the tracked
/// ones (something inside is tracked) and the ignored ones. `None` when
/// the project is not in a repository.
pub(crate) struct GitView {
    tracked: BTreeSet<String>,
    ignored: BTreeSet<String>,
}

impl GitView {
    pub(crate) fn tracked(&self, rel: &str) -> bool {
        self.tracked.contains(&rel.to_lowercase())
    }
    pub(crate) fn ignored(&self, rel: &str) -> bool {
        self.ignored.contains(&rel.to_lowercase())
    }
}

pub(crate) fn git_view(dir: &Path, rels: &[String]) -> Option<GitView> {
    // Is it a repository at all (and is git there)?
    let (code, _) = git(dir, &["rev-parse", "--is-inside-work-tree"], None)?;
    if code != 0 {
        return None;
    }
    let mut view = GitView {
        tracked: BTreeSet::new(),
        ignored: BTreeSet::new(),
    };
    if rels.is_empty() {
        return Some(view);
    }
    let mut args = vec!["ls-files", "-z", "--"];
    let refs: Vec<&str> = rels.iter().map(String::as_str).collect();
    args.extend(refs.iter().copied());
    let (_, out) = git(dir, &args, None)?;
    for f in out.split('\0').filter(|s| !s.is_empty()) {
        let f = f.to_lowercase();
        for r in rels {
            let r = r.to_lowercase();
            if f == r || f.starts_with(&format!("{r}/")) {
                view.tracked.insert(r);
            }
        }
    }
    let input: String = rels.iter().map(|r| format!("{r}\0")).collect();
    if let Some((_, out)) = git(dir, &["check-ignore", "-z", "--stdin"], Some(&input)) {
        for f in out.split('\0').filter(|s| !s.is_empty()) {
            view.ignored.insert(f.trim_end_matches('/').to_lowercase());
        }
    }
    Some(view)
}

/// The lockfile of a `node_modules` (beside it or in a parent, up to the
/// project) and the command that installs again.
fn node_lock(parent: &Path, project: &Path) -> Option<(PathBuf, &'static str)> {
    let mut d = Some(parent);
    while let Some(dir) = d {
        for (name, cmd) in NODE_LOCKS {
            let f = dir.join(name);
            if f.is_file() {
                return Some((f, cmd));
            }
        }
        if same(dir, project) {
            break;
        }
        d = dir.parent();
    }
    None
}

/// The command that fills a venv again, by the files of its project; `None`
/// when nothing says what it had.
fn venv_reinstall(dir: &Path) -> Option<String> {
    if dir.join("uv.lock").is_file() {
        return Some("uv sync".into());
    }
    if dir.join("poetry.lock").is_file() {
        return Some("poetry install".into());
    }
    if dir.join("Pipfile.lock").is_file() || dir.join("Pipfile").is_file() {
        return Some("pipenv install".into());
    }
    if dir.join("requirements.txt").is_file() {
        return Some("python -m venv .venv; pip install -r requirements.txt".into());
    }
    if dir.join("pyproject.toml").is_file() {
        return Some("uv sync (or pip install -e .)".into());
    }
    None
}

fn managers(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    for (name, m) in [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("deno.lock", "deno"),
        ("package-lock.json", "npm"),
        ("composer.lock", "composer"),
        ("uv.lock", "uv"),
        ("poetry.lock", "poetry"),
    ] {
        if dir.join(name).is_file() && !v.iter().any(|x| x == m) {
            v.push(m.to_string());
        }
    }
    if v.is_empty() {
        if dir.join("package.json").is_file() {
            v.push("npm".into());
        }
        if dir.join("composer.json").is_file() {
            v.push("composer".into());
        }
    }
    v
}

/// The project's items and its description.
pub(crate) fn scan_project(ctx: &Ctx, dir: &Path, site: bool) -> (Project, Vec<Item>) {
    let (found, newest) = walk_project(dir, ctx.cancel);
    let rels: Vec<String> = found.iter().map(|f| f.rel.clone()).collect();
    let laravel = dir.join("artisan").is_file() && dir.join(r"storage\framework").is_dir();
    let mut all_rels = rels.clone();
    if laravel {
        all_rels.extend(
            [
                "storage/framework/cache/data",
                "storage/framework/views",
                "storage/framework/sessions",
                "storage/logs",
            ]
            .map(String::from),
        );
    }
    let gv = git_view(dir, &all_rels);
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let idle_days = (newest > 0).then(|| (ctx.now.saturating_sub(newest) / 86_400) as u32);
    let project = Project {
        path: dir.to_path_buf(),
        name: name.clone(),
        site,
        git: gv.is_some(),
        managers: managers(dir),
        newest: (newest > 0).then_some(newest),
        idle_days,
    };
    let mut items = Vec::new();
    let mut pycache: Vec<PathBuf> = Vec::new();
    for f in found {
        if f.kind == "pycache" {
            if !gv.as_ref().is_some_and(|g| g.tracked(&f.rel)) {
                pycache.push(f.path);
            }
            continue;
        }
        let parent = f.path.parent().unwrap_or(dir).to_path_buf();
        let tracked = gv.as_ref().is_some_and(|g| g.tracked(&f.rel));
        let mut item = Item::new(
            if f.kind == "build-output" {
                Category::Build
            } else {
                Category::Deps
            },
            f.kind,
            &f.path,
            f.rel.replace('/', "\\"),
            Target::Whole,
            Removal::Permanent,
        );
        item.project = Some(dir.to_path_buf());
        match f.kind {
            "node-modules" => {
                if !parent.join("package.json").is_file() || tracked {
                    continue;
                }
                match node_lock(&parent, dir) {
                    Some((_, cmd)) => item.reinstall = Some(cmd.to_string()),
                    None => {
                        item.reinstall = Some("npm install".into());
                        item.marked = false;
                        item.note = Some(Note::new("no-lockfile", ""));
                    }
                }
            }
            "venv" => {
                if tracked {
                    continue;
                }
                match venv_reinstall(&parent) {
                    Some(cmd) => item.reinstall = Some(cmd),
                    None => {
                        item.marked = false;
                        item.note = Some(Note::new("no-lockfile", ""));
                    }
                }
            }
            "vendor" => {
                if !parent.join("composer.json").is_file() || tracked {
                    continue;
                }
                item.reinstall = Some("composer install".into());
                if !parent.join("composer.lock").is_file() {
                    item.marked = false;
                    item.note = Some(Note::new("no-lockfile", ""));
                }
            }
            "build-output" => {
                // Only what the git ignores, and nothing tracked inside.
                let Some(g) = &gv else { continue };
                if tracked || !g.ignored(&f.rel) {
                    continue;
                }
            }
            _ => {
                // An interrupted removal: what is left of it goes.
                item.category = if f.rel.to_lowercase().contains("node_modules")
                    || f.rel.to_lowercase().contains("vendor")
                {
                    Category::Deps
                } else {
                    Category::Build
                };
                item.note = Some(Note::new("interrupted", ""));
            }
        }
        items.push(item);
    }
    if !pycache.is_empty() {
        let mut item = Item::new(
            Category::Build,
            "pycache",
            dir,
            "__pycache__".into(),
            Target::Entries { paths: pycache },
            Removal::Permanent,
        );
        item.project = Some(dir.to_path_buf());
        items.push(item);
    }
    if laravel {
        let g = gv.as_ref();
        for (rel, kind, removal, marked, logs) in [
            (
                "storage/framework/cache/data",
                "laravel-cache",
                Removal::Permanent,
                true,
                false,
            ),
            (
                "storage/framework/views",
                "laravel-views",
                Removal::Permanent,
                true,
                false,
            ),
            (
                "storage/framework/sessions",
                "laravel-sessions",
                Removal::Trash,
                false,
                false,
            ),
            ("storage/logs", "laravel-logs", Removal::Trash, false, true),
        ] {
            let base = dir.join(rel.replace('/', "\\"));
            // A folder with tracked content other than `.gitignore` is left
            // alone (it is not the framework's cache).
            if !base.is_dir() || (g.is_some() && !g_has_only_gitignore(dir, rel)) {
                continue;
            }
            let entries: Vec<PathBuf> = walk::children(&base)
                .into_iter()
                .filter(|(p, m)| {
                    let n = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if n == ".gitignore" {
                        return false;
                    }
                    if logs {
                        return !m.is_dir() && n.ends_with(".log");
                    }
                    true
                })
                .map(|(p, _)| p)
                .collect();
            if entries.is_empty() {
                continue;
            }
            let mut item = Item::new(
                Category::Laravel,
                kind,
                &base,
                rel.replace('/', "\\"),
                Target::Entries { paths: entries },
                removal,
            );
            item.project = Some(dir.to_path_buf());
            item.marked = marked;
            items.push(item);
        }
    }
    (project, items)
}

/// True when the only tracked file under `rel` is a `.gitignore`.
fn g_has_only_gitignore(dir: &Path, rel: &str) -> bool {
    let Some((_, out)) = git(dir, &["ls-files", "-z", "--", rel], None) else {
        return true;
    };
    out.split('\0')
        .filter(|s| !s.is_empty())
        .all(|f| f.to_lowercase().ends_with("/.gitignore"))
}

/// Re-checks, right before a removal, that a project item is still not
/// tracked by the git (the rule "nothing tracked goes").
pub(crate) fn still_untracked(item: &Item) -> bool {
    let Some(project) = &item.project else {
        return true;
    };
    let rel = match item.path.strip_prefix(project) {
        Ok(r) => r.to_string_lossy().replace('\\', "/"),
        Err(_) => return false,
    };
    match item.kind.as_str() {
        "laravel-cache" | "laravel-views" | "laravel-sessions" | "laravel-logs" => {
            g_has_only_gitignore(project, &rel)
        }
        // Bytecode: nothing of it may be tracked.
        "pycache" => match git(
            project,
            &["ls-files", "-z", "--", ":(glob)**/__pycache__/**"],
            None,
        ) {
            Some((0, out)) => out.trim_matches('\0').is_empty(),
            Some(_) => false,
            None => fs::symlink_metadata(project.join(".git")).is_err(),
        },
        _ => match git_view(project, std::slice::from_ref(&rel)) {
            Some(g) => !g.tracked(&rel),
            // Not a repository: a dependency may go (a build output needs
            // the git); with a `.git` but no git to ask, nothing goes.
            None => {
                item.category == Category::Deps
                    && fs::symlink_metadata(project.join(".git")).is_err()
            }
        },
    }
}

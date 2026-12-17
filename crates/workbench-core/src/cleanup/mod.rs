//! Phase 11: the Cleanup. What the projects and the Workbench keep that can
//! be made again, how much it is, how much a removal frees for real, and
//! the removal of what the user marks.
//!
//! - [`scan`]: the analysis, with no effect. One source per category
//!   (`projects`, `caches`, `temp`, `backups`, `versions`, `leftovers`); the
//!   phases after this one add theirs.
//! - [`select`] and [`run`]: the removal of the chosen items, item by item:
//!   what went, what stayed and why. A file in use keeps its item and the
//!   others go on.
//! - [`walk`]: measuring without following links, with the hard links.
//!
//! Safety rules (each with a test in `tests.rs`): never follow a junction or
//! a symbolic link; a broken junction loses only the link; nothing tracked
//! by the git goes; dependencies only with a lockfile unless marked; a file
//! in use does not stop the rest; long paths (`\\?\`).

mod backups;
mod caches;
mod leftovers;
mod projects;
pub mod remove;
pub(crate) mod temp;
mod versions;
pub mod walk;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub use caches::webview_open;
pub use projects::BUILD_DIRS;
/// `git --no-optional-locks` in a folder (the screen "Projetos" too).
pub(crate) use projects::git;
pub use walk::Size;

use crate::appsettings;
use crate::error::{Error, Result};
use crate::install::download::{Progress, Stage, Trash};
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::platform::winapi;
use crate::platform::winproc::{self, LoadedModule};

mod run;

pub use run::*;

/// The categories of the Cleanup, in the order of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    /// `node_modules`, `vendor` and the venvs (phase 14).
    Deps,
    /// `.next`, `dist`, `build`… that the git ignores, and `__pycache__`.
    Build,
    /// `storage\framework` and `storage\logs`.
    Laravel,
    Npm,
    /// The store (`pnpm store prune`) and `data\pnpm\cache`.
    Pnpm,
    Composer,
    /// Phase 14: the caches of pip (`data\python\pip-cache`) and uv (`data\uv\cache`).
    Python,
    /// Phase 19: the caches of Yarn 1 (`data\yarn\cache`) and of Yarn 2+
    /// (`data\yarn\berry\cache`).
    Yarn,
    /// Phase 19: the cache of Bun (data/bun/install/cache).
    Bun,
    /// Phase 19: the module cache of Deno (data/deno/cache).
    Deno,
    Downloads,
    /// The caches of the window.
    Webview,
    Temp,
    Logs,
    Backups,
    /// Installed versions nothing uses (suggestions only).
    Versions,
    /// The certificates of removed sites.
    Leftovers,
}

impl Category {
    pub const ALL: [Category; 17] = [
        Category::Deps,
        Category::Build,
        Category::Laravel,
        Category::Npm,
        Category::Pnpm,
        Category::Composer,
        Category::Python,
        Category::Yarn,
        Category::Bun,
        Category::Deno,
        Category::Downloads,
        Category::Webview,
        Category::Temp,
        Category::Logs,
        Category::Backups,
        Category::Versions,
        Category::Leftovers,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Category::Deps => "deps",
            Category::Build => "build",
            Category::Laravel => "laravel",
            Category::Npm => "npm",
            Category::Pnpm => "pnpm",
            Category::Composer => "composer",
            Category::Python => "python",
            Category::Yarn => "yarn",
            Category::Bun => "bun",
            Category::Deno => "deno",
            Category::Downloads => "downloads",
            Category::Webview => "webview",
            Category::Temp => "temp",
            Category::Logs => "logs",
            Category::Backups => "backups",
            Category::Versions => "versions",
            Category::Leftovers => "leftovers",
        }
    }

    pub fn parse(s: &str) -> Option<Category> {
        let s = s.trim().to_ascii_lowercase();
        let s = match s.as_str() {
            "webview2" => "webview",
            "tmp" => "temp",
            other => other,
        };
        Category::ALL.into_iter().find(|c| c.key() == s)
    }

    fn of_projects(self) -> bool {
        matches!(self, Category::Deps | Category::Build | Category::Laravel)
    }
}

/// How an item goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "kebab-case")]
pub enum Removal {
    /// Deleted for good: the package manager or the build makes it again.
    Permanent,
    /// To the Recycle Bin.
    Trash,
    /// A command of the package manager, with the environment of the
    /// Workbench.
    Command {
        program: PathBuf,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    /// Only shown: the screens of the versions remove it.
    Suggestion,
}

/// What of the item goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Target {
    /// The folder or the file itself.
    Whole,
    /// These entries (files or folders).
    Entries { paths: Vec<PathBuf> },
}

/// Why an item is not marked, or cannot go now; the screens write the text
/// from `code`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// `no-lockfile`, `installed`, `interrupted`, `in-use`, `window-open`,
    /// `downloads-busy`, `mysql-running`, `wanted-by`, `unknown`.
    pub code: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

impl Note {
    pub fn new(code: &str, detail: &str) -> Note {
        Note {
            code: code.into(),
            detail: detail.into(),
        }
    }
}

/// One thing the Cleanup can remove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// `<category>:<kind>:<path>`, stable between analyses.
    pub id: String,
    pub category: Category,
    /// `node-modules`, `vendor`, `build-output`, `laravel-views`,
    /// `npm-cache`, `pnpm-store`, `downloads-old`, `backups`… (the screens
    /// write the text from it).
    pub kind: String,
    /// Short, relative to the project or the root (`android\app\build`).
    pub label: String,
    pub path: PathBuf,
    /// The project folder, for the items of a project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<PathBuf>,
    pub target: Target,
    pub removal: Removal,
    pub size: Size,
    /// The command that installs again (`pnpm install`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinstall: Option<String>,
    /// Chosen by default.
    pub marked: bool,
    /// Why it is not marked (no lockfile…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Note>,
    /// Why it cannot go now (in use, the window open…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<Note>,
    /// The version folder name, for [`Category::Versions`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Measured with the hard links (pnpm).
    #[serde(default)]
    pub links: bool,
    /// What the command removes, when it is not the whole folder (npm:
    /// `_cacache`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure_path: Option<PathBuf>,
}

impl Item {
    pub(crate) fn new(
        category: Category,
        kind: &str,
        path: &Path,
        label: String,
        target: Target,
        removal: Removal,
    ) -> Item {
        let marked = !matches!(removal, Removal::Suggestion);
        Item {
            id: format!(
                "{}:{kind}:{}",
                category.key(),
                path.to_string_lossy().replace('\\', "/").to_lowercase()
            ),
            category,
            kind: kind.into(),
            label,
            path: path.to_path_buf(),
            project: None,
            target,
            removal,
            size: Size::default(),
            reinstall: None,
            marked,
            note: None,
            blocked: None,
            version: None,
            links: category == Category::Deps,
            measure_path: None,
        }
    }

    pub(crate) fn block(&mut self, code: &str, detail: &str) {
        self.blocked = Some(Note::new(code, detail));
    }

    /// The paths the item removes.
    pub fn paths(&self) -> Vec<PathBuf> {
        match &self.target {
            Target::Whole => vec![self.path.clone()],
            Target::Entries { paths } => paths.clone(),
        }
    }

    /// It can be removed by [`run`] (not a suggestion, not blocked).
    pub fn removable(&self) -> bool {
        !matches!(self.removal, Removal::Suggestion) && self.blocked.is_none()
    }
}

/// A project of the roots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub path: PathBuf,
    pub name: String,
    /// A site of the Workbench.
    pub site: bool,
    pub git: bool,
    /// `pnpm`, `npm`, `yarn`, `composer`…
    pub managers: Vec<String>,
    /// The newest change of its files (not the dependencies, the outputs nor
    /// `.git`), in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle_days: Option<u32>,
}

/// A folder of `_archive`: only its size (it is never touched).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Archived {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
}

/// An analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub schema_version: u32,
    /// `yyyy-MM-ddTHH:mm:ss`, local.
    pub when: String,
    /// Seconds since 1970.
    pub at: u64,
    pub took_ms: u64,
    pub root: PathBuf,
    /// The categories analysed (all when complete).
    pub categories: Vec<Category>,
    /// Free bytes on the drive of the root.
    pub free_bytes: u64,
    pub items: Vec<Item>,
    pub projects: Vec<Project>,
    pub archive: Vec<Archived>,
    pub cancelled: bool,
}

impl Scan {
    /// What the marked items free (not the suggestions nor the blocked).
    pub fn marked_freeable(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.marked && i.removable())
            .map(|i| i.size.freeable)
            .sum()
    }

    /// What all the items that can be removed free.
    pub fn freeable(&self) -> u64 {
        self.items
            .iter()
            .filter(|i| i.removable())
            .map(|i| i.size.freeable)
            .sum()
    }

    pub fn project(&self, path: &Path) -> Option<&Project> {
        self.projects
            .iter()
            .find(|p| remove::is_inside(path, &p.path) && remove::is_inside(&p.path, path))
    }
}

/// What to analyse.
#[derive(Debug, Clone, Default)]
pub struct ScanOptions {
    /// Empty: all.
    pub categories: Vec<Category>,
    /// Only these projects (folders); empty: all.
    pub projects: Vec<PathBuf>,
    /// The window is open (its WebView2 caches cannot go); `None`: the lock
    /// file of `data\webview2` says.
    pub window_open: Option<bool>,
    /// An install is running (`.part` and `tmp\staging` cannot go).
    pub downloads_busy: bool,
}

/// What the sources see.
pub(crate) struct Ctx<'a> {
    pub layout: &'a Layout,
    pub settings: &'a appsettings::Cleanup,
    pub opts: &'a ScanOptions,
    pub cancel: &'a (dyn Fn() -> bool + Sync),
    /// Seconds since 1970.
    pub now: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn wanted(opts: &ScanOptions, c: Category) -> bool {
    opts.categories.is_empty() || opts.categories.contains(&c)
}

fn measure_item(item: &mut Item, cancel: &(dyn Fn() -> bool + Sync)) {
    let mut size = walk::measure_all(&item.paths(), item.links, cancel);
    if let Some(p) = &item.measure_path {
        size.freeable = walk::measure(p, item.links, cancel).freeable;
    }
    item.size = size;
}

/// The analysis: no effect on anything.
pub fn scan(layout: &Layout, opts: &ScanOptions, progress: &dyn Progress) -> Result<Scan> {
    let started = Instant::now();
    let settings = appsettings::load(layout)?.cleanup;
    let cancel = || progress.cancelled();
    let ctx = Ctx {
        layout,
        settings: &settings,
        opts,
        cancel: &cancel,
        now: now_secs(),
    };
    let report = |what: &str, done: u64, total: u64| {
        progress.report(Stage::Scanning {
            what: what.into(),
            done,
            total,
        });
    };
    let mut items: Vec<Item> = Vec::new();
    let mut projects_out: Vec<Project> = Vec::new();

    // The projects, several at a time.
    let all_projects = projects::find(&ctx);
    let chosen: Vec<(PathBuf, bool)> = all_projects
        .iter()
        .filter(|(p, _)| {
            opts.projects.is_empty() || opts.projects.iter().any(|q| remove::is_inside(p, q))
        })
        .cloned()
        .collect();
    if Category::ALL
        .iter()
        .any(|c| c.of_projects() && wanted(opts, *c))
    {
        let total = chosen.len() as u64;
        let done = std::sync::atomic::AtomicU64::new(0);
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 8);
        let chunk = chosen.len().div_ceil(n).max(1);
        let results: Vec<(Project, Vec<Item>)> = std::thread::scope(|s| {
            let hs: Vec<_> = chosen
                .chunks(chunk)
                .map(|c| {
                    let ctx = &ctx;
                    let done = &done;
                    let report = &report;
                    s.spawn(move || {
                        let mut v = Vec::new();
                        for (p, site) in c {
                            if (ctx.cancel)() {
                                break;
                            }
                            v.push(projects::scan_project(ctx, p, *site));
                            let d = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                            report(
                                &p.file_name().unwrap_or_default().to_string_lossy(),
                                d,
                                total,
                            );
                        }
                        v
                    })
                })
                .collect();
            hs.into_iter()
                .filter_map(|h| h.join().ok())
                .flatten()
                .collect()
        });
        for (p, its) in results {
            projects_out.push(p);
            items.extend(its.into_iter().filter(|i| wanted(opts, i.category)));
        }
        projects_out.sort_by_key(|p| p.path.to_string_lossy().to_lowercase());
    }

    let mut other = Vec::new();
    if [
        Category::Npm,
        Category::Pnpm,
        Category::Composer,
        Category::Python,
        Category::Yarn,
        Category::Bun,
        Category::Deno,
        Category::Downloads,
        Category::Webview,
    ]
    .iter()
    .any(|c| wanted(opts, *c))
    {
        caches::scan(&ctx, &mut other);
    }
    if wanted(opts, Category::Temp) || wanted(opts, Category::Logs) {
        temp::scan(&ctx, &mut other);
    }
    if wanted(opts, Category::Backups) {
        backups::scan(&ctx, &mut other);
    }
    if wanted(opts, Category::Versions) {
        let paths: Vec<PathBuf> = all_projects.iter().map(|(p, _)| p.clone()).collect();
        versions::scan(&ctx, &paths, &mut other);
    }
    if wanted(opts, Category::Leftovers) {
        leftovers::scan(&ctx, &mut other);
    }
    items.extend(other.into_iter().filter(|i| wanted(opts, i.category)));

    // Sizes, then what is in use.
    let total = items.len() as u64;
    for (n, item) in items.iter_mut().enumerate() {
        if cancel() {
            break;
        }
        report(&item.label, n as u64 + 1, total);
        measure_item(item, &cancel);
    }
    // Empty files (a log just created) are not worth an item.
    items.retain(|i| i.size.bytes > 0 || i.size.links > 0);
    if items
        .iter()
        .any(|i| matches!(i.category, Category::Deps | Category::Build))
    {
        let modules = winproc::loaded_modules();
        for i in items
            .iter_mut()
            .filter(|i| matches!(i.category, Category::Deps | Category::Build))
        {
            if let Some(who) = remove::loaded_under(&modules, &i.path) {
                i.block("in-use", &who);
            }
        }
    }

    let mut archive = Vec::new();
    for (p, m) in walk::children(&layout.archive_dir()) {
        if walk::is_link(&m) {
            continue;
        }
        archive.push(Archived {
            name: p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            bytes: walk::measure(&p, false, &cancel).bytes,
            path: p,
        });
    }

    Ok(Scan {
        schema_version: 1,
        when: winapi::local_iso(),
        at: now_secs(),
        took_ms: started.elapsed().as_millis() as u64,
        root: layout.root.clone(),
        categories: if opts.categories.is_empty() {
            Category::ALL.to_vec()
        } else {
            opts.categories.clone()
        },
        free_bytes: winapi::free_bytes(&layout.root).unwrap_or(0),
        items,
        projects: projects_out,
        archive,
        cancelled: cancel(),
    })
}

fn last_scan_path(layout: &Layout) -> PathBuf {
    layout.cleanup_dir().join("last-scan.json")
}

fn last_run_path(layout: &Layout) -> PathBuf {
    layout.cleanup_dir().join("last-run.json")
}

fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    let text = serde_json::to_string(v).map_err(|e| Error::Json {
        path: path.to_path_buf(),
        source: e,
    })?;
    crate::install::download::write_replace(path, text.as_bytes())
}

fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Keeps the analysis for the dashboard card (`data\cleanup\last-scan.json`).
pub fn save_scan(layout: &Layout, scan: &Scan) -> Result<()> {
    save_json(&last_scan_path(layout), scan)
}

/// The last analysis, when there is one.
pub fn load_scan(layout: &Layout) -> Option<Scan> {
    load_json(&last_scan_path(layout))
}

/// Takes the removed items out of the kept analysis (the dashboard card
/// then shows what is left), and keeps the free space measured after.
pub fn forget_removed(layout: &Layout, r: &RunReport) {
    let Some(mut s) = load_scan(layout) else {
        return;
    };
    s.items.retain(|i| {
        !r.results
            .iter()
            .any(|x| x.id == i.id && x.outcome == Outcome::Removed)
    });
    s.free_bytes = r.free_after;
    let _ = save_scan(layout, &s);
}

pub fn save_report(layout: &Layout, r: &RunReport) -> Result<()> {
    save_json(&last_run_path(layout), r)
}

pub fn load_report(layout: &Layout) -> Option<RunReport> {
    load_json(&last_run_path(layout))
}

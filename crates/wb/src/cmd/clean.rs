//! `wb clean scan|run` (phase 11): the Cleanup. Everything is a simulation
//! without `--apply`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Subcommand};
use workbench_core::cleanup::{
    Category, Item, Outcome, Removal, RunTools, Scan, ScanOptions, Selection,
};
use workbench_core::install::download::{FolderTrash, RecycleBin, Trash};
use workbench_core::platform::exec::RealRunner;
use workbench_core::{Error, Layout, cleanup};

use crate::ctx::{CliProgress, Ctx, print_json};

/// The filters of `wb clean scan` and `wb clean run`.
#[derive(Args)]
pub struct CleanFilters {
    /// Only these categories: deps, build, laravel, npm, pnpm, composer,
    /// downloads, webview, temp, logs, backups, versions, leftovers.
    #[arg(long = "category")]
    categories: Vec<String>,
    /// Only the projects in these folders.
    #[arg(long = "project")]
    projects: Vec<PathBuf>,
    /// Only the projects with no change for at least N days.
    #[arg(long)]
    idle_days: Option<u32>,
    /// The dependencies without a lockfile too (a reinstall may bring
    /// other versions).
    #[arg(long)]
    include_without_lock: bool,
    /// Exactly these items (the ids of `wb clean scan --json`), instead of
    /// the marked ones.
    #[arg(long = "item")]
    items: Vec<String>,
}

impl CleanFilters {
    fn core(&self) -> Filters {
        Filters {
            categories: self.categories.clone(),
            projects: self.projects.clone(),
            idle_days: self.idle_days,
            include_without_lock: self.include_without_lock,
            items: self.items.clone(),
        }
    }
}

#[derive(Subcommand)]
pub enum CleanCommand {
    /// The analysis: what can go, its size and what it frees ([x]: marked).
    Scan {
        #[command(flatten)]
        filters: CleanFilters,
        #[arg(long)]
        json: bool,
    },
    /// Removes the marked items of a new analysis; a simulation without
    /// --apply.
    Run {
        #[command(flatten)]
        filters: CleanFilters,
        #[arg(long)]
        apply: bool,
    },
}

pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1_073_741_824.0 {
        format!("{:.2} GB", b / 1_073_741_824.0)
    } else if b >= 1_048_576.0 {
        format!("{:.1} MB", b / 1_048_576.0)
    } else {
        format!("{:.0} KB", (b / 1024.0).ceil())
    }
}

/// The filters of `scan` and `run`.
pub struct Filters {
    pub categories: Vec<String>,
    pub projects: Vec<PathBuf>,
    pub idle_days: Option<u32>,
    pub include_without_lock: bool,
    /// Exact item ids (`scan --json`); empty: the marked ones.
    pub items: Vec<String>,
}

fn categories(names: &[String]) -> Result<Vec<Category>, Error> {
    names
        .iter()
        .map(|n| {
            Category::parse(n).ok_or_else(|| Error::BadData {
                what: format!("--category {n}"),
                message: format!(
                    "unknown category (known: {})",
                    Category::ALL.map(|c| c.key()).join(", ")
                ),
            })
        })
        .collect()
}

fn analyse(layout: &Layout, f: &Filters) -> Result<Scan, Error> {
    let opts = ScanOptions {
        categories: categories(&f.categories)?,
        projects: f
            .projects
            .iter()
            .map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()))
            .collect(),
        window_open: None,
        downloads_busy: false,
    };
    let progress = CliProgress::new();
    let s = cleanup::scan(layout, &opts, &progress)?;
    eprint!("\r{:80}\r", "");
    if s.cancelled {
        return Err(Error::Cancelled);
    }
    if opts.categories.is_empty() && opts.projects.is_empty() {
        cleanup::save_scan(layout, &s)?;
    }
    Ok(s)
}

fn how(i: &Item) -> String {
    match &i.removal {
        Removal::Permanent => "permanent".into(),
        Removal::Trash => "Recycle Bin".into(),
        Removal::Command { .. } => match i.kind.as_str() {
            "npm-cache" => "npm cache clean --force".into(),
            "pnpm-store" => "pnpm store prune".into(),
            "composer-cache" => "composer clear-cache".into(),
            _ => "by the package manager".into(),
        },
        Removal::Suggestion => "suggestion".into(),
    }
}

fn note(i: &Item) -> String {
    let mut parts = Vec::new();
    if let Some(n) = &i.note {
        parts.push(match n.code.as_str() {
            "no-lockfile" => "no lockfile: not marked (--include-without-lock)".to_string(),
            "installed" => "packages of installed versions".to_string(),
            "reused" => "read again by a later install or update: not marked".to_string(),
            "interrupted" => "left by an interrupted removal".to_string(),
            "unknown" => "not made by the Workbench: not marked".to_string(),
            "wanted-by" => format!("asked for by {}", n.detail),
            "new-project" => format!(
                "a new project that stopped ({}): not marked; wb new resume {} can still finish it",
                n.detail, n.detail
            ),
            other => other.to_string(),
        });
    }
    if let Some(b) = &i.blocked {
        parts.push(match b.code.as_str() {
            "in-use" => format!("in use by {}", b.detail),
            "window-open" => "the Workbench window is open".into(),
            "downloads-busy" => "an install is running".into(),
            "mysql-running" => "MySQL is running".into(),
            other => other.to_string(),
        });
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("  ({})", parts.join("; "))
    }
}

fn line(i: &Item, chosen: bool) {
    let mark = if chosen {
        "[x]"
    } else if i.blocked.is_some() {
        "[!]"
    } else {
        "[ ]"
    };
    let again = i
        .reinstall
        .as_deref()
        .map(|r| format!("  then: {r}"))
        .unwrap_or_default();
    println!(
        "  {mark} {:>9}  frees {:>9}  {}  [{}]{again}{}",
        size(i.size.bytes),
        size(i.size.freeable),
        i.label,
        how(i),
        note(i)
    );
}

fn print_scan(s: &Scan, chosen: &[&Item]) {
    let is_chosen = |i: &Item| chosen.iter().any(|c| c.id == i.id);
    println!(
        "Cleanup of {} ({:.1} s, {} free on the drive)",
        s.root.display(),
        s.took_ms as f64 / 1000.0,
        size(s.free_bytes)
    );
    // The projects, one block each.
    let mut by_project: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for i in s.items.iter().filter(|i| i.project.is_some()) {
        let p = i.project.as_ref().unwrap();
        by_project
            .entry(p.to_string_lossy().into_owned())
            .or_default()
            .push(i);
    }
    if !by_project.is_empty() {
        println!();
        println!("Projects (dependencies, build outputs ignored by git, Laravel caches):");
    }
    for (p, items) in &by_project {
        let info = s.project(std::path::Path::new(p));
        let idle = info
            .and_then(|i| i.idle_days)
            .map(|d| format!("idle {d} day(s)"))
            .unwrap_or_else(|| "no files".into());
        let managers = info
            .map(|i| i.managers.join(", "))
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "no package manager".into());
        let git = if info.is_some_and(|i| i.git) {
            "git"
        } else {
            "no git"
        };
        println!("  {p}  ({managers}; {git}; {idle})");
        for i in items {
            line(i, is_chosen(i));
        }
    }
    let groups: [(&str, &[Category]); 5] = [
        (
            "Workbench caches",
            &[
                Category::Npm,
                Category::Pnpm,
                Category::Composer,
                Category::Python,
                Category::Yarn,
                Category::Bun,
                Category::Deno,
                Category::Downloads,
                Category::Webview,
            ],
        ),
        ("Temporaries and logs", &[Category::Temp, Category::Logs]),
        ("Backups beyond the retention", &[Category::Backups]),
        ("Leftovers", &[Category::Leftovers]),
        (
            "Versions nothing uses (remove them with wb <tool> remove)",
            &[Category::Versions],
        ),
    ];
    for (title, cats) in groups {
        let items: Vec<&Item> = s
            .items
            .iter()
            .filter(|i| i.project.is_none() && cats.contains(&i.category))
            .collect();
        if items.is_empty() {
            continue;
        }
        println!();
        println!("{title}:");
        for i in items {
            line(i, is_chosen(i));
        }
    }
    if !s.archive.is_empty() {
        let total: u64 = s.archive.iter().map(|a| a.bytes).sum();
        println!();
        println!(
            "_archive (measured only, never touched): {} in {} folder(s)",
            size(total),
            s.archive.len()
        );
    }
    let perm: u64 = chosen
        .iter()
        .filter(|i| !matches!(i.removal, Removal::Trash))
        .map(|i| i.size.freeable)
        .sum();
    let bin: u64 = chosen
        .iter()
        .filter(|i| matches!(i.removal, Removal::Trash))
        .map(|i| i.size.freeable)
        .sum();
    println!();
    println!(
        "Marked [x]: {} item(s), frees about {} ({} permanently or by the package managers, {} to the Recycle Bin, which frees space only when it is emptied).",
        chosen.len(),
        size(perm + bin),
        size(perm),
        size(bin)
    );
    println!(
        "Hard links to the pnpm store free only what the store does not keep; [!] cannot go now."
    );
}

pub fn scan(layout: &Layout, f: &Filters, json: bool) -> Result<ExitCode, Error> {
    let s = analyse(layout, f)?;
    if json {
        print_json(&s);
        return Ok(ExitCode::SUCCESS);
    }
    let chosen = cleanup::select(&s, &selection(f)?);
    print_scan(&s, &chosen);
    Ok(ExitCode::SUCCESS)
}

fn selection(f: &Filters) -> Result<Selection, Error> {
    Ok(Selection {
        ids: f.items.clone(),
        categories: categories(&f.categories)?,
        projects: f
            .projects
            .iter()
            .map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()))
            .collect(),
        idle_days: f.idle_days,
        include_without_lock: f.include_without_lock,
    })
}

pub fn run(
    layout: &Layout,
    f: &Filters,
    trash_dir: Option<&std::path::Path>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let s = analyse(layout, f)?;
    let chosen = cleanup::select(&s, &selection(f)?);
    print_scan(&s, &chosen);
    if !apply {
        println!();
        println!(
            "Simulation: nothing was removed. Run again with --apply to remove the [x] items (permanently, by the package manager or to the Recycle Bin, as shown)."
        );
        return Ok(ExitCode::SUCCESS);
    }
    if chosen.is_empty() {
        println!();
        println!("Nothing to remove.");
        return Ok(ExitCode::SUCCESS);
    }
    let trash: Box<dyn Trash> = match trash_dir {
        Some(d) => Box::new(FolderTrash {
            dir: d.to_path_buf(),
        }),
        None => Box::new(RecycleBin),
    };
    let progress = CliProgress::new();
    let r = cleanup::run(
        layout,
        &chosen,
        &RunTools {
            trash: trash.as_ref(),
            runner: &RealRunner,
            progress: &progress,
        },
    );
    eprint!("\r{:80}\r", "");
    let _ = cleanup::save_report(layout, &r);
    // The analysis kept for the dashboard loses what went.
    cleanup::forget_removed(layout, &r);
    println!();
    let mut again: Vec<(String, String)> = Vec::new();
    for x in &r.results {
        let word = match x.outcome {
            Outcome::Removed => "removed  ",
            Outcome::Partial => "PARTIAL  ",
            Outcome::Kept => "NOT removed",
        };
        let why = x
            .reason
            .as_deref()
            .map(|w| format!("  ({w})"))
            .unwrap_or_default();
        let measured = x
            .measured
            .map(|m| format!("  freed {}", size(m)))
            .unwrap_or_default();
        println!("  {word} {}{measured}{why}", x.path.display());
        if x.outcome != Outcome::Kept
            && let (Some(p), Some(cmd)) = (&x.project, &x.reinstall)
            && !again
                .iter()
                .any(|(q, c)| q == &p.to_string_lossy() && c == cmd)
        {
            again.push((p.to_string_lossy().into_owned(), cmd.clone()));
        }
    }
    let kept = r
        .results
        .iter()
        .filter(|x| x.outcome != Outcome::Removed)
        .count();
    println!();
    println!(
        "Estimated {}; the drive gained {} ({} item(s) not removed{}).",
        size(r.estimated),
        if r.freed() >= 0 {
            size(r.freed() as u64)
        } else {
            format!("-{}", size(r.freed().unsigned_abs()))
        },
        kept,
        if r.cancelled { ", cancelled" } else { "" }
    );
    if !again.is_empty() {
        println!("To work on a project again:");
        for (p, cmd) in again {
            println!("  cd \"{p}\"; {cmd}");
        }
    }
    Ok(if kept == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

pub fn clean_command(ctx: &Ctx, cmd: &CleanCommand) -> Result<ExitCode, Error> {
    match cmd {
        CleanCommand::Scan { filters, json } => scan(&ctx.layout, &filters.core(), *json),
        CleanCommand::Run { filters, apply } => run(
            &ctx.layout,
            &filters.core(),
            ctx.trash_dir.as_deref(),
            *apply,
        ),
    }
}

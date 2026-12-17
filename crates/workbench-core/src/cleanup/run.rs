//! Running a cleanup: the selection of the items and the removal of each one,
//! with the report.

use super::*;

/// Which items to remove.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// Exactly these ids (the screen). When empty, the marked items of the
    /// filters below (the CLI).
    pub ids: Vec<String>,
    pub categories: Vec<Category>,
    pub projects: Vec<PathBuf>,
    /// Only the projects idle for at least this many days.
    pub idle_days: Option<u32>,
    /// The dependencies without a lockfile too.
    pub include_without_lock: bool,
}

/// The items of `scan` that `sel` chooses (never a suggestion nor a
/// blocked item).
pub fn select<'a>(scan: &'a Scan, sel: &Selection) -> Vec<&'a Item> {
    scan.items
        .iter()
        .filter(|i| i.removable())
        .filter(|i| {
            if !sel.ids.is_empty() {
                return sel.ids.iter().any(|id| id == &i.id);
            }
            let lockless = i.note.as_ref().is_some_and(|n| n.code == "no-lockfile");
            if !(i.marked || (lockless && sel.include_without_lock)) {
                return false;
            }
            if !sel.categories.is_empty() && !sel.categories.contains(&i.category) {
                return false;
            }
            if !sel.projects.is_empty() {
                let Some(p) = &i.project else { return false };
                if !sel.projects.iter().any(|q| remove::is_inside(p, q)) {
                    return false;
                }
            }
            if let Some(days) = sel.idle_days
                && let Some(p) = &i.project
                && let Some(idle) = scan.project(p).and_then(|p| p.idle_days)
                && idle < days
            {
                return false;
            }
            true
        })
        .collect()
}

/// What happened to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Removed,
    /// Part of it went (see `reason`).
    Partial,
    /// Nothing of it went (see `reason`).
    Kept,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemResult {
    pub id: String,
    pub category: Category,
    pub kind: String,
    pub label: String,
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<PathBuf>,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The estimate of the analysis.
    pub estimated: u64,
    /// What the folder lost (the commands), when measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinstall: Option<String>,
}

/// The result of a cleaning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub when: String,
    pub results: Vec<ItemResult>,
    pub estimated: u64,
    pub free_before: u64,
    pub free_after: u64,
    pub cancelled: bool,
}

impl RunReport {
    /// What the drive gained (negative when something else wrote meanwhile).
    pub fn freed(&self) -> i64 {
        self.free_after as i64 - self.free_before as i64
    }
}

/// What [`run`] uses.
pub struct RunTools<'a> {
    pub trash: &'a dyn Trash,
    pub runner: &'a dyn Runner,
    pub progress: &'a dyn Progress,
}

fn run_item(
    item: &Item,
    modules: &[LoadedModule],
    t: &RunTools,
) -> (Outcome, Option<String>, Option<u64>) {
    if !item.removable() {
        return (Outcome::Kept, Some("not removable now".into()), None);
    }
    let paths = item.paths();
    if paths.iter().all(|p| fs::symlink_metadata(p).is_err())
        && !matches!(item.removal, Removal::Command { .. })
    {
        return (Outcome::Removed, Some("already gone".into()), None);
    }
    if item.project.is_some() && !projects::still_untracked(item) {
        return (Outcome::Kept, Some("tracked by git".into()), None);
    }
    match &item.removal {
        Removal::Suggestion => (Outcome::Kept, Some("a suggestion only".into()), None),
        Removal::Command { program, args, env } => {
            let p = item
                .measure_path
                .clone()
                .unwrap_or_else(|| item.path.clone());
            let cancel = || false;
            let before = walk::measure(&p, false, &cancel).bytes;
            let out = match t.runner.run(program, args, env) {
                Ok(o) => o,
                Err(e) => return (Outcome::Kept, Some(e.to_string()), None),
            };
            let after = walk::measure(&p, false, &cancel).bytes;
            let measured = Some(before.saturating_sub(after));
            if out.code == 0 {
                (Outcome::Removed, None, measured)
            } else {
                let tail = out
                    .stderr
                    .lines()
                    .chain(out.stdout.lines())
                    .map(str::trim)
                    .rfind(|l| !l.is_empty())
                    .unwrap_or("")
                    .to_string();
                let o = if before > after {
                    Outcome::Partial
                } else {
                    Outcome::Kept
                };
                (o, Some(format!("exit code {}: {tail}", out.code)), measured)
            }
        }
        Removal::Permanent | Removal::Trash => {
            let mut failed: Vec<String> = Vec::new();
            let mut gone = 0usize;
            for p in &paths {
                if fs::symlink_metadata(p).is_err() {
                    gone += 1;
                    continue;
                }
                let r = if matches!(item.removal, Removal::Trash) {
                    t.trash.trash(p).map_err(|e| e.to_string())
                } else if let Some(who) = remove::loaded_under(modules, p) {
                    Err(format!("in use: a program file is loaded by {who}"))
                } else {
                    remove::remove(p).map_err(|f| f.text())
                };
                match r {
                    Ok(()) => gone += 1,
                    Err(e) => failed.push(e),
                }
            }
            if failed.is_empty() {
                (Outcome::Removed, None, None)
            } else {
                let more = if failed.len() > 1 {
                    format!(" (and {} more)", failed.len() - 1)
                } else {
                    String::new()
                };
                let o = if gone > 0 {
                    Outcome::Partial
                } else {
                    Outcome::Kept
                };
                (o, Some(format!("{}{more}", failed[0])), None)
            }
        }
    }
}

/// Removes `items`, one by one. A failure keeps that item (with the reason)
/// and the others go on; a cancel stops between items.
pub fn run(layout: &Layout, items: &[&Item], t: &RunTools) -> RunReport {
    let free_before = winapi::free_bytes(&layout.root).unwrap_or(0);
    let needs_modules = items.iter().any(|i| {
        matches!(i.removal, Removal::Permanent)
            && matches!(
                i.category,
                Category::Deps | Category::Build | Category::Laravel
            )
    });
    let modules = if needs_modules {
        winproc::loaded_modules()
    } else {
        Vec::new()
    };
    let mut results = Vec::new();
    let mut cancelled = false;
    let total = items.len() as u64;
    for (n, item) in items.iter().enumerate() {
        let (outcome, reason, measured) = if cancelled || t.progress.cancelled() {
            cancelled = true;
            (Outcome::Kept, Some("cancelled".to_string()), None)
        } else {
            t.progress.report(Stage::Cleaning {
                what: item.label.clone(),
                done: n as u64,
                total,
            });
            run_item(item, &modules, t)
        };
        results.push(ItemResult {
            id: item.id.clone(),
            category: item.category,
            kind: item.kind.clone(),
            label: item.label.clone(),
            path: item.path.clone(),
            project: item.project.clone(),
            outcome,
            reason,
            estimated: item.size.freeable,
            measured,
            reinstall: item.reinstall.clone(),
        });
    }
    RunReport {
        when: winapi::local_iso(),
        estimated: items.iter().map(|i| i.size.freeable).sum(),
        results,
        free_before,
        free_after: winapi::free_bytes(&layout.root).unwrap_or(0),
        cancelled,
    }
}

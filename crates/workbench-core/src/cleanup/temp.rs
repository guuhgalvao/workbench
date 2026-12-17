//! Temporaries and logs: `tmp\php` and, from before phase 16, `tmp\` itself
//! (the caches of Laravel Pint, the files of Symfony Process, the PHP
//! sessions), `tmp\staging`, `tmp\mysql`, the PHP error log and the rotated
//! logs of `data\logs`.

use std::path::PathBuf;

use super::walk::{self, is_link, mtime};
use super::{Category, Ctx, Item, Note, Removal, Target};
use crate::platform::winapi;

const DAY: u64 = 86_400;

pub(crate) fn is_hex32(n: &str) -> bool {
    n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `sf_proc_00.out`, `sf_proc_00.err.lock`…
pub(crate) fn is_sf_proc(n: &str) -> bool {
    n.starts_with("sf_proc_")
        && (n.ends_with(".out")
            || n.ends_with(".err")
            || n.ends_with(".out.lock")
            || n.ends_with(".err.lock"))
}

/// `mysql.3.log`, `php-8.4.1.log`: a log the supervisor rotated
/// (`<key>.<n>.log`); `php-8.4.log` is the current log of `php-8.4`.
fn is_rotated(n: &str) -> bool {
    let Some(stem) = n.strip_suffix(".log") else {
        return false;
    };
    let Some((key, num)) = stem.rsplit_once('.') else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let php_major = key.strip_prefix("php-").is_some_and(digits);
    !key.is_empty() && digits(num) && !php_major
}

/// `access-20261128-101500.log`: a log of Nginx set aside at its start.
fn is_nginx_old(n: &str) -> bool {
    let Some(stem) = n.strip_suffix(".log") else {
        return false;
    };
    let Some((name, ts)) = stem.split_once('-') else {
        return false;
    };
    matches!(name, "error" | "access")
        && ts.len() >= 15
        && ts.as_bytes()[8] == b'-'
        && ts[..8].bytes().all(|c| c.is_ascii_digit())
}

/// `new-<name>`, `new-<name>.json`, `new-<name>.lock`: a job of "Novo
/// projeto" (phase 13) in `tmp\staging`.
fn new_project_of(n: &str) -> Option<&str> {
    let rest = n.strip_prefix("new-")?;
    let name = rest
        .strip_suffix(".json")
        .or_else(|| rest.strip_suffix(".lock"))
        .unwrap_or(rest);
    (!name.is_empty()).then_some(name)
}

const KNOWN_TMP: &[&str] = &["staging", "mysql", "nginx", "php"];
/// In `tmp\` until phase 16 (now in `data\logs`): left where they are until
/// `wb layout migrate` moves them.
const KEEP_TMP_FILES: &[&str] = &["php_errors.log", "workbench-window.log"];

pub(crate) fn scan(ctx: &Ctx, out: &mut Vec<Item>) {
    let l = ctx.layout;
    let tmp = l.tmp_dir();
    let old = |m: &std::fs::Metadata, days: u64| ctx.now.saturating_sub(mtime(m)) > days * DAY;

    let (mut files, mut sessions, mut other) = (Vec::new(), Vec::new(), Vec::new());
    // `tmp\php` (phase 16) and `tmp\` (before it).
    let entries = walk::children(&tmp)
        .into_iter()
        .map(|e| (true, e))
        .chain(walk::children(&l.php_tmp()).into_iter().map(|e| (false, e)));
    for (at_root, (p, m)) in entries {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if is_link(&m) {
            continue;
        }
        if m.is_dir() {
            if !(at_root && KNOWN_TMP.contains(&n.as_str())) {
                other.push(p);
            }
            continue;
        }
        if at_root && KEEP_TMP_FILES.contains(&n.as_str()) {
            continue;
        }
        if (is_hex32(&n) || is_sf_proc(&n)) && old(&m, 1) && !winapi::in_use(&p) {
            files.push(p);
        } else if n.starts_with("sess_") && old(&m, 1) && !winapi::in_use(&p) {
            sessions.push(p);
        } else if !is_hex32(&n) && !is_sf_proc(&n) && !n.starts_with("sess_") && old(&m, 7) {
            other.push(p);
        }
    }
    let base = |kind: &str, paths: Vec<PathBuf>, removal: Removal, marked: bool| {
        let mut i = Item::new(
            Category::Temp,
            kind,
            &tmp,
            format!("tmp ({kind})"),
            Target::Entries { paths },
            removal,
        );
        i.marked = marked;
        i
    };
    if !files.is_empty() {
        out.push(base("tmp-files", files, Removal::Permanent, true));
    }
    if !sessions.is_empty() {
        out.push(base("php-sessions", sessions, Removal::Trash, true));
    }
    if !other.is_empty() {
        let mut i = base("tmp-other", other, Removal::Trash, false);
        i.note = Some(Note::new("unknown", ""));
        out.push(i);
    }

    // tmp\staging: leftovers of interrupted installs (not while installing).
    // A new project that stopped (phase 13) is an item of its own, not
    // marked: it can still be resumed in the Novo projeto screen.
    let staging = l.staging_dir();
    let mut projects: std::collections::BTreeMap<String, Vec<PathBuf>> = Default::default();
    // The update of Workbench (phase 24): its journal is what finishes or
    // undoes it, so nothing of it goes while there is one.
    let updating = crate::selfupdate::journal_path(l).exists();
    let left: Vec<PathBuf> = walk::children(&staging)
        .into_iter()
        .filter(|(p, _)| {
            !(updating
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("self-update")))
        })
        .filter(|(p, _)| !winapi::in_use(p))
        .filter_map(|(p, _)| {
            let n = p.file_name()?.to_string_lossy().to_string();
            match new_project_of(&n) {
                Some(name) => {
                    projects.entry(name.to_string()).or_default().push(p);
                    None
                }
                None => Some(p),
            }
        })
        .collect();
    for (name, paths) in projects {
        // Its lock is held while the job runs.
        if winapi::in_use(&staging.join(format!("new-{name}.lock"))) {
            continue;
        }
        let mut i = Item::new(
            Category::Leftovers,
            "new-project",
            &staging.join(format!("new-{name}")),
            format!("tmp\\staging\\new-{name}"),
            Target::Entries { paths },
            Removal::Trash,
        );
        i.marked = false;
        i.note = Some(Note::new("new-project", &name));
        out.push(i);
    }
    if !left.is_empty() {
        let mut i = Item::new(
            Category::Temp,
            "staging",
            &staging,
            "tmp\\staging".into(),
            Target::Entries { paths: left },
            Removal::Trash,
        );
        if ctx.opts.downloads_busy {
            i.block("downloads-busy", "");
        }
        out.push(i);
    }

    // tmp\mysql: only with the MySQL of this root stopped.
    let mtmp = l.mysql_tmp();
    let left: Vec<PathBuf> = walk::children(&mtmp).into_iter().map(|(p, _)| p).collect();
    if !left.is_empty() {
        let mut i = Item::new(
            Category::Temp,
            "mysql-tmp",
            &mtmp,
            "tmp\\mysql".into(),
            Target::Entries { paths: left },
            Removal::Permanent,
        );
        let running = crate::platform::winproc::processes_named("mysqld.exe")
            .unwrap_or_default()
            .iter()
            .any(|(_, p)| {
                p.as_ref()
                    .is_some_and(|p| super::remove::is_inside(p, &l.root))
            });
        if running {
            i.block("mysql-running", "");
        }
        out.push(i);
    }

    // The PHP error log (whole, to the Recycle Bin; PHP makes it again): in
    // `data\logs` since phase 16, in `tmp\` before.
    for (log, label) in [
        (l.php_error_log(), "data\\logs\\php_errors.log"),
        (tmp.join("php_errors.log"), "tmp\\php_errors.log"),
    ] {
        if let Ok(m) = std::fs::metadata(&log)
            && m.len() > 0
        {
            let mut i = Item::new(
                Category::Logs,
                "php-error-log",
                &log,
                label.into(),
                Target::Whole,
                Removal::Trash,
            );
            i.marked = false;
            out.push(i);
        }
    }

    // data\logs: the rotated logs of the services and the old ones of Nginx.
    let mut rotated = Vec::new();
    for (p, m) in walk::children(&l.logs_dir()) {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !m.is_dir() && is_rotated(&n) {
            rotated.push(p);
        } else if !m.is_dir()
            && (n.starts_with("new-") || n.starts_with("share-"))
            && n.ends_with(".log")
            && old(&m, 7)
            && !winapi::in_use(&p)
        {
            // The log of a new project, of a tunnel no longer running
            // (phase 13): a week after its last line.
            rotated.push(p);
        }
    }
    for (p, m) in walk::children(&l.nginx_logs()) {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !m.is_dir() && is_nginx_old(&n) {
            rotated.push(p);
        }
    }
    if !rotated.is_empty() {
        out.push(Item::new(
            Category::Logs,
            "old-logs",
            &l.logs_dir(),
            "data\\logs".into(),
            Target::Entries { paths: rotated },
            Removal::Trash,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_projects_in_staging() {
        assert_eq!(new_project_of("new-blog"), Some("blog"));
        assert_eq!(new_project_of("new-blog.json"), Some("blog"));
        assert_eq!(new_project_of("new-blog.lock"), Some("blog"));
        assert_eq!(new_project_of("php-8.4.28-nts-Win32-vs17-x64"), None);
        assert_eq!(new_project_of("new-"), None);
    }

    #[test]
    fn names() {
        assert!(is_hex32("02c601c17e698f627d905fdc883c6d89"));
        assert!(!is_hex32("02c601c17e698f627d905fdc883c6d8"));
        assert!(is_sf_proc("sf_proc_00.err.lock"));
        assert!(is_rotated("mysql.3.log"));
        assert!(is_rotated("php-8.4.2.log"));
        assert!(!is_rotated("mysql.log"));
        assert!(!is_rotated("php-8.4.log"));
        assert!(is_nginx_old("access-20261128-101500.log"));
        assert!(!is_nginx_old("access.log"));
    }
}

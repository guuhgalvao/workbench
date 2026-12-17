//! Removing what the cleanup lists, never following a link.
//!
//! A folder is first renamed beside itself (`<name>.wb-removing-<ts>`): the
//! rename fails while a file inside is open, the folder is the current
//! directory of a process or is watched, and then the folder stays intact.
//! Only after it the files are deleted, with long paths (`\\?\`). A junction
//! or a symbolic link is deleted as a link; its target is never entered.

use std::fs;
use std::path::{Path, PathBuf};

use crate::platform::winapi;

use super::walk::is_link;

/// The marker of a folder whose removal started.
pub const REMOVING: &str = ".wb-removing-";

/// Why something was not removed (or not entirely).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Nothing was touched: the folder or file is in use.
    InUse(String),
    /// Part of it went; what is left is in `left` (renamed).
    Partial { left: PathBuf, reason: String },
}

impl Failure {
    pub fn text(&self) -> String {
        match self {
            Failure::InUse(r) => r.clone(),
            Failure::Partial { left, reason } => {
                format!(
                    "partly removed, the rest is in {}: {reason}",
                    left.display()
                )
            }
        }
    }
}

fn os(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(32) => "in use by another process (sharing violation)".into(),
        Some(5) => "access denied (in use, or a loaded program file)".into(),
        _ => e.to_string(),
    }
}

/// Deletes the tree under `dir` (and `dir`), children first. Returns how
/// many entries could not be deleted and the first reason.
fn delete_tree(dir: &Path) -> (u64, Option<String>) {
    let mut errors = 0u64;
    let mut first: Option<String> = None;
    let mut fail = |p: &Path, e: &std::io::Error, errors: &mut u64| {
        *errors += 1;
        if first.is_none() {
            first = Some(format!("{}: {}", p.display(), os(e)));
        }
    };
    let mut stack: Vec<(PathBuf, bool)> = vec![(winapi::verbatim(dir), false)];
    while let Some((p, expanded)) = stack.pop() {
        if expanded {
            if let Err(e) = winapi::delete_entry(&p) {
                fail(&p, &e, &mut errors);
            }
            continue;
        }
        stack.push((p.clone(), true));
        let rd = match fs::read_dir(&p) {
            Ok(rd) => rd,
            Err(e) => {
                fail(&p, &e, &mut errors);
                continue;
            }
        };
        for e in rd.flatten() {
            let path = e.path();
            match e.metadata() {
                Ok(m) if m.is_dir() && !is_link(&m) => stack.push((path, false)),
                Ok(_) => {
                    if let Err(err) = winapi::delete_entry(&path) {
                        fail(&path, &err, &mut errors);
                    }
                }
                Err(err) => fail(&path, &err, &mut errors),
            }
        }
    }
    (errors, first)
}

/// A free sibling name `<name>.wb-removing-<ts>[-n]`.
fn removing_name(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ts = winapi::local_timestamp();
    let mut to = path.with_file_name(format!("{name}{REMOVING}{ts}"));
    let mut n = 2;
    while fs::symlink_metadata(&to).is_ok() {
        to = path.with_file_name(format!("{name}{REMOVING}{ts}-{n}"));
        n += 1;
    }
    to
}

/// Removes `path` for good: a file, a link (the link only) or a folder
/// (renamed first). Gone already is success.
pub fn remove(path: &Path) -> Result<(), Failure> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Failure::InUse(os(&e))),
    };
    if is_link(&meta) || !meta.is_dir() {
        return winapi::delete_entry(path).map_err(|e| Failure::InUse(os(&e)));
    }
    let interrupted = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().contains(REMOVING));
    let work = if interrupted {
        path.to_path_buf()
    } else {
        let to = removing_name(path);
        winapi::rename_no_replace(path, &to).map_err(|e| {
            Failure::InUse(match e.raw_os_error() {
                Some(5) | Some(32) => {
                    "in use: a file inside is open, or a program works in this folder".into()
                }
                _ => os(&e),
            })
        })?;
        to
    };
    match delete_tree(&work) {
        (0, _) => Ok(()),
        (n, first) => Err(Failure::Partial {
            left: work,
            reason: format!(
                "{n} entr{} left ({})",
                if n == 1 { "y" } else { "ies" },
                first.unwrap_or_default()
            ),
        }),
    }
}

/// True when `child` is `dir` or inside it (case-insensitive, `\` or `/`).
pub fn is_inside(child: &Path, dir: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
        let s = s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s);
        s.trim_end_matches('\\').to_string()
    };
    let c = norm(child);
    let d = norm(dir);
    c == d || c.starts_with(&format!("{d}\\"))
}

/// The processes that have a program file under `dir` loaded (`node.exe`
/// with a `.node` addon): such a file cannot be deleted.
pub fn loaded_under(
    modules: &[crate::platform::winproc::LoadedModule],
    dir: &Path,
) -> Option<String> {
    let mut who: Vec<String> = modules
        .iter()
        .filter(|m| is_inside(&m.path, dir))
        .map(|m| format!("{} (pid {})", m.process, m.pid))
        .collect();
    who.sort();
    who.dedup();
    (!who.is_empty()).then(|| who.join(", "))
}

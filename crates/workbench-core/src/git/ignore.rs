//! The global ignore file (`core.excludesFile`, else
//! `$XDG_CONFIG_HOME/git/ignore`, else `~/.config/git/ignore`): plain lines,
//! edited here without Git.

use std::fs;
use std::path::{Path, PathBuf};

use super::{FilePlan, GitEnv};
use crate::error::{Error, Result};
use crate::layout::Layout;

/// The ignore file Git uses: `core.excludesFile` (a leading `~` is the home)
/// or the XDG default.
pub fn ignore_path(env: &GitEnv, excludes_file: Option<&str>) -> PathBuf {
    match excludes_file.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => {
            if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
                env.home.join(rest)
            } else {
                PathBuf::from(p)
            }
        }
        None => env.default_ignore(),
    }
}

/// The patterns of the file (blank lines and comments left out).
pub fn read_patterns(path: &Path) -> Result<Vec<String>> {
    match fs::read_to_string(path) {
        Ok(t) => Ok(t
            .lines()
            .map(|l| l.trim_end().to_string())
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Error::io(path, e)),
    }
}

fn check_pattern(p: &str) -> Result<String> {
    let p = p.trim_end().trim_start_matches([' ', '\t']);
    let bad = |m: &str| Error::BadData {
        what: p.to_string(),
        message: m.to_string(),
    };
    if p.is_empty() {
        return Err(bad("the pattern is empty"));
    }
    if p.starts_with('#') {
        return Err(bad("a pattern cannot start with # (that is a comment)"));
    }
    if p.len() > 500 || p.chars().any(|c| c.is_control()) {
        return Err(bad("a pattern is one line of plain text"));
    }
    Ok(p.to_string())
}

/// Plans adding and removing patterns in the file at `path`.
pub fn plan_edit(
    layout: &Layout,
    env: &GitEnv,
    path: &Path,
    add: &[String],
    remove: &[String],
) -> Result<FilePlan> {
    let add = add
        .iter()
        .map(|p| check_pattern(p))
        .collect::<Result<Vec<_>>>()?;
    let remove = remove
        .iter()
        .map(|p| check_pattern(p))
        .collect::<Result<Vec<_>>>()?;
    env.guard(path)?;
    let current = match fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::io(path, e)),
    };
    let text = current.clone().unwrap_or_default();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    lines.retain(|l| !remove.iter().any(|r| l.trim_end() == r));
    for p in add {
        if !lines.iter().any(|l| l.trim_end() == p) {
            lines.push(p);
        }
    }
    let new = if lines.is_empty() {
        String::new()
    } else {
        format!("{}{eol}", lines.join(eol))
    };
    Ok(FilePlan::build(
        layout,
        path,
        current,
        new,
        "git-ignore",
        false,
    ))
}

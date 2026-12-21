//! What the hook does for a folder: the contract of `wb shell env --json`.
//!
//! Only folders of versions installed by Workbench go to the PATH, and the
//! only variable is `JAVA_HOME`. The files of a project are read as data: the
//! notes lose their control characters and are cut.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::Result;
use crate::layout::Layout;
use crate::platform::pathvar;
use crate::projects::versions::{self, Entry, Installed, Runtime};
use crate::web::sites;

/// The version of the contract the script understands.
pub const CONTRACT: u32 = 1;

/// The longest note printed in a terminal.
const NOTE: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookEnv {
    pub v: u32,
    pub dir: PathBuf,
    /// Version folders, to put in front of the PATH, in this order.
    pub paths: Vec<PathBuf>,
    pub java_home: Option<PathBuf>,
    /// Entries of Workbench that something else in the PATH hides.
    pub base: Option<Base>,
    pub notes: Vec<String>,
}

/// Entries to move, as they are written in the PATH, to just before the first
/// foreign entry that hides one of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Base {
    pub entries: Vec<String>,
    pub before: String,
}

impl HookEnv {
    /// ASCII only: Windows PowerShell reads the output of a program with the
    /// code page of the console.
    pub fn to_json(&self) -> String {
        let text = serde_json::to_string(self).unwrap_or_default();
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            if c.is_ascii() {
                out.push(c);
            } else {
                for u in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
        }
        out
    }
}

/// What the hook does in `dir`, for a session whose PATH is `path`.
pub fn env_for(layout: &Layout, dir: &Path, path: &str) -> Result<HookEnv> {
    let mut out = HookEnv {
        v: CONTRACT,
        dir: dir.to_path_buf(),
        paths: Vec::new(),
        java_home: None,
        base: shadowed(layout, path),
        notes: Vec::new(),
    };
    // A network folder gets no project layer.
    if dir.to_string_lossy().starts_with(r"\\") {
        return Ok(out);
    }
    let have = Installed::load(layout)?;
    let sites = sites::list(layout).unwrap_or_default();
    let v = versions::resolve_with(layout, dir, &sites, &have);
    for e in &v.entries {
        // A site with the active PHP follows the `current` junction.
        if e.source == "site" && e.raw == "active" {
            continue;
        }
        let Some(folder) = &e.dir else {
            out.notes.push(note(e));
            continue;
        };
        match e.runtime {
            Runtime::Python => {
                out.paths.push(folder.clone());
                let scripts = folder.join("Scripts");
                if scripts.is_dir() {
                    out.paths.push(scripts);
                }
            }
            Runtime::Java => {
                out.paths.push(folder.join("bin"));
                out.java_home = Some(folder.clone());
            }
            _ => out.paths.push(folder.clone()),
        }
    }
    for n in &v.notes {
        if n.code == "workbench-json-invalid" {
            out.notes.push(clean(
                &format!(".workbench.json is not valid and is ignored: {}", n.detail),
                NOTE,
            ));
        }
    }
    Ok(out)
}

fn note(e: &Entry) -> String {
    let label = e.runtime.label();
    let raw = clean(&e.raw, 40);
    let file = match e.source {
        "site" => "the site".to_string(),
        _ => e
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    let text = if e.understood {
        format!(
            "{label} {raw} ({file}) is not installed: {}",
            e.runtime.install_command(&e.raw)
        )
    } else {
        format!("{label} \"{raw}\" ({file}) is not understood")
    };
    clean(&text, NOTE)
}

/// No control characters (an escape sequence loses its `ESC`) and at most
/// `max` characters.
fn clean(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

// ------------------------------------------------------------------ the base

const EXECUTABLE: [&str; 5] = ["exe", "cmd", "bat", "com", "ps1"];

fn unquoted(entry: &str) -> &str {
    entry.trim().trim_matches('"')
}

/// The names (without extension) of what a folder runs.
fn commands(dir: &Path) -> BTreeSet<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return BTreeSet::new();
    };
    rd.flatten()
        .filter_map(|f| {
            let name = PathBuf::from(f.file_name());
            let ext = name.extension()?.to_str()?.to_ascii_lowercase();
            EXECUTABLE
                .contains(&ext.as_str())
                .then(|| name.file_stem()?.to_str().map(str::to_ascii_lowercase))
                .flatten()
        })
        .collect()
}

/// The entries of the integration that an entry from outside Workbench, before
/// them in `path`, hides.
fn shadowed(layout: &Layout, path: &str) -> Option<Base> {
    let entries: Vec<&str> = path
        .split(';')
        .filter(|e| !unquoted(e).is_empty())
        .collect();
    let ours: BTreeSet<String> = layout
        .integration_entries()
        .iter()
        .chain(&crate::clis::path_entries(layout, false))
        .map(|p| pathvar::normalize(&p.to_string_lossy()))
        .collect();
    let mut seen = BTreeSet::new();
    // (position, commands) of the entries of the integration in the PATH.
    let mine: Vec<(usize, BTreeSet<String>)> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            let n = pathvar::normalize(unquoted(e));
            ours.contains(&n) && seen.insert(n)
        })
        .map(|(i, e)| (i, commands(Path::new(unquoted(e)))))
        .collect();
    let last = mine.last().map(|(i, _)| *i)?;
    let foreign: Vec<(usize, BTreeSet<String>)> = entries
        .iter()
        .enumerate()
        .take(last)
        .filter(|(_, e)| !pathvar::is_within(unquoted(e), &layout.root))
        .map(|(i, e)| (i, commands(Path::new(unquoted(e)))))
        .collect();

    let mut moved = BTreeSet::new();
    let mut before = usize::MAX;
    for (i, names) in &mine {
        let first = foreign
            .iter()
            .take_while(|(j, _)| j < i)
            .find(|(_, theirs)| !theirs.is_disjoint(names));
        if let Some((j, _)) = first {
            moved.insert(*i);
            before = before.min(*j);
        }
    }
    // An entry that is ahead of a moved one and has a command of the same name
    // keeps its place ahead of it.
    loop {
        let more: Vec<usize> = mine
            .iter()
            .filter(|(i, names)| {
                *i > before
                    && !moved.contains(i)
                    && mine
                        .iter()
                        .any(|(j, other)| j > i && moved.contains(j) && !other.is_disjoint(names))
            })
            .map(|(i, _)| *i)
            .collect();
        if more.is_empty() {
            break;
        }
        moved.extend(more);
    }
    (!moved.is_empty()).then(|| Base {
        entries: moved.iter().map(|i| entries[*i].to_string()).collect(),
        before: entries[before].to_string(),
    })
}

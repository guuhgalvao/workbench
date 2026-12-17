//! Which SQLite files the projects have, from their `.env` and from a search
//! of their folders. Nothing here opens a database with SQLite.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::db;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::winapi;
use crate::projects::{self, Location};

const MAGIC: &[u8; 16] = b"SQLite format 3\0";
const EXTENSIONS: [&str; 4] = ["sqlite", "sqlite3", "db", "db3"];
/// Files this deep below a project are looked for (`a\b\x.db` is 3).
const DEPTH: usize = 3;
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;

/// The settings an empty database is made again with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub page_size: u32,
    pub wal: bool,
    /// 1 UTF-8, 2 UTF-16le, 3 UTF-16be.
    pub encoding: u32,
    /// 0 none, 1 full, 2 incremental.
    pub auto_vacuum: u32,
    pub application_id: u32,
}

/// What a file is, by its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Database(Header),
    /// 0 bytes: Laravel makes its database like this.
    Empty,
    Other,
}

/// Reads the header, sharing the file with whoever has it open.
pub fn content(path: &Path) -> std::io::Result<Content> {
    let mut file = File::open(path)?;
    let mut b = [0u8; 100];
    let mut n = 0;
    while n < b.len() {
        match file.read(&mut b[n..])? {
            0 => break,
            read => n += read,
        }
    }
    if n == 0 {
        return Ok(Content::Empty);
    }
    if n < b.len() || &b[..16] != MAGIC {
        return Ok(Content::Other);
    }
    let be = |at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let page = u32::from(u16::from_be_bytes([b[16], b[17]]));
    Ok(Content::Database(Header {
        page_size: if page == 1 { 65_536 } else { page },
        wal: b[18] == 2,
        encoding: be(56).clamp(1, 3),
        auto_vacuum: match (be(52), be(64)) {
            (0, _) => 0,
            (_, 0) => 1,
            _ => 2,
        },
        application_id: be(68),
    }))
}

/// A SQLite file of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqliteFile {
    pub project: String,
    pub location: Location,
    /// The folder of the project.
    pub folder: PathBuf,
    pub path: PathBuf,
    /// Below the folder of the project; the whole path when outside it.
    pub relative: String,
    pub size: u64,
    pub wal_size: u64,
    pub from_env: bool,
    /// The `.env` gives it relative to the project (PHP in `public` would
    /// resolve it elsewhere).
    pub relative_env: bool,
    pub empty: bool,
    /// Not inside the folder of its project: only backup and export.
    pub outside: bool,
    pub in_use: bool,
    /// The `-wal`, `-shm` and `-journal` there are.
    pub companions: Vec<String>,
    /// To be created by an import.
    pub missing: bool,
}

pub(super) const COMPANIONS: [&str; 3] = ["-wal", "-shm", "-journal"];

pub(super) fn companion(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// True when `path`, with junctions and `..` resolved, is below `folder`.
pub(super) fn inside(path: &Path, folder: &Path) -> bool {
    let (Ok(path), Ok(folder)) = (fs::canonicalize(path), fs::canonicalize(folder)) else {
        return false;
    };
    path.starts_with(&folder) && path != folder
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn describe(
    project: &str,
    location: Location,
    folder: &Path,
    path: &Path,
    from_env: bool,
    relative_env: bool,
) -> Option<SqliteFile> {
    let meta = fs::symlink_metadata(path).ok()?;
    // A link as the file itself is never written through.
    let link = meta.file_type().is_symlink();
    if !path.is_file() {
        return None;
    }
    let found = content(path).ok()?;
    let empty = match found {
        Content::Database(_) => false,
        Content::Empty if from_env || matches!(&*extension_of(path), "sqlite" | "sqlite3") => true,
        _ => return None,
    };
    let outside = link || !inside(path, folder);
    // The path as it is, without `..`, for showing and comparing.
    let path = if from_env {
        normalized(path)
    } else {
        path.to_path_buf()
    };
    let relative = match path.strip_prefix(folder) {
        Ok(r) if !outside => r.to_string_lossy().into_owned(),
        _ => path.to_string_lossy().into_owned(),
    };
    Some(SqliteFile {
        project: project.to_string(),
        location,
        folder: folder.to_path_buf(),
        size: fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
        wal_size: fs::metadata(companion(&path, "-wal"))
            .map(|m| m.len())
            .unwrap_or(0),
        from_env,
        relative_env,
        empty,
        outside,
        in_use: winapi::in_use(&path),
        companions: COMPANIONS
            .iter()
            .filter(|s| companion(&path, s).exists())
            .map(|s| s.to_string())
            .collect(),
        missing: false,
        relative,
        path,
    })
}

/// `a\b\..\c` as `a\c`, without touching the disk.
fn normalized(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The database the `.env` names, when its connection is SQLite.
fn env_database(folder: &Path) -> Option<(PathBuf, bool)> {
    let text = fs::read_to_string(db::env_path(folder)).ok()?;
    if db::env_value(&text, "DB_CONNECTION")? != "sqlite" {
        return None;
    }
    let value = db::env_value(&text, "DB_DATABASE").unwrap_or_default();
    // Not a file, a value built from another one, or a network share.
    if value == ":memory:" || value.contains('$') {
        return None;
    }
    let value = value.replace('/', "\\");
    if value.starts_with(r"\\") {
        return None;
    }
    if value.is_empty() {
        return Some((folder.join(r"database\database.sqlite"), false));
    }
    let given = Path::new(&value);
    Some(if given.is_absolute() {
        (given.to_path_buf(), false)
    } else {
        (folder.join(given), true)
    })
}

/// The database of the `.env` of a project, when it is a file inside its
/// folder (it goes where the folder goes): its path below it.
pub(crate) fn env_file_inside(folder: &Path) -> Option<String> {
    let path = normalized(&env_database(folder)?.0);
    if !path.is_file() || !inside(&path, folder) {
        return None;
    }
    Some(match path.strip_prefix(folder) {
        Ok(r) => r.to_string_lossy().into_owned(),
        Err(_) => path.to_string_lossy().into_owned(),
    })
}

/// Folders the search never enters: hidden ones, dependencies, build
/// outputs and venvs.
fn skipped(path: &Path, name: &str, attributes: u32) -> bool {
    name.starts_with('.')
        || attributes & FILE_ATTRIBUTE_HIDDEN != 0
        || matches!(name, "node_modules" | "vendor" | "__pycache__")
        || crate::cleanup::BUILD_DIRS.contains(&name)
        || path.join("pyvenv.cfg").is_file()
}

fn search(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        // Links and junctions are not followed.
        if kind.is_symlink() {
            continue;
        }
        let path = e.path();
        if kind.is_dir() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let attributes = e.metadata().map(|m| m.file_attributes()).unwrap_or(0);
            if depth < DEPTH && !skipped(&path, &name, attributes) {
                search(&path, depth + 1, out);
            }
        } else if EXTENSIONS.contains(&&*extension_of(&path)) {
            out.push(path);
        }
    }
}

fn project_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn key(path: &Path) -> String {
    fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase()
}

/// Every SQLite file of the projects of the site roots and of `apps`.
pub fn list(layout: &Layout) -> Result<Vec<SqliteFile>> {
    let mut found = Vec::new();
    for (folder, location) in projects::located_dirs(layout)? {
        let project = project_name(&folder);
        if let Some((path, relative)) = env_database(&folder) {
            found.extend(describe(&project, location, &folder, &path, true, relative));
        }
        let mut paths = Vec::new();
        search(&folder, 1, &mut paths);
        paths.sort();
        for path in paths {
            found.extend(describe(&project, location, &folder, &path, false, false));
        }
    }
    // One line per file: the project that holds it, then the `.env`.
    found.sort_by_key(|f| (f.outside, !f.from_env));
    let mut seen = HashSet::new();
    found.retain(|f| seen.insert(key(&f.path)));
    found.sort_by_key(|f| (f.project.to_lowercase(), f.relative.to_lowercase()));
    Ok(found)
}

fn refuse(name: &str, message: impl Into<String>) -> Error {
    Error::Sqlite {
        name: name.to_string(),
        message: message.into(),
    }
}

/// The file `spec` names: a path, `<project>` (when it has one file) or
/// `<project>:<path below it>`.
pub fn find(layout: &Layout, spec: &str, cwd: &Path) -> Result<SqliteFile> {
    let all = list(layout)?;
    let as_path = cwd.join(spec);
    if as_path.is_file() {
        let wanted = key(&as_path);
        return all
            .into_iter()
            .find(|f| key(&f.path) == wanted)
            .ok_or_else(|| {
                refuse(
                    spec,
                    "not a SQLite database of a project (wb db list --engine sqlite)",
                )
            });
    }
    // A drive letter is not a project.
    let (project, relative) = match spec.split_once(':') {
        Some((p, r)) if p.len() > 1 => (p, Some(r.replace('/', "\\"))),
        _ => (spec, None),
    };
    let mut mine: Vec<SqliteFile> = all
        .into_iter()
        .filter(|f| f.project.eq_ignore_ascii_case(project))
        .filter(|f| {
            relative
                .as_ref()
                .is_none_or(|r| f.relative.eq_ignore_ascii_case(r))
        })
        .collect();
    match mine.len() {
        1 => Ok(mine.remove(0)),
        0 => Err(refuse(
            spec,
            "no such SQLite database (wb db list --engine sqlite)",
        )),
        _ => Err(refuse(
            spec,
            format!(
                "more than one database, say which: {}",
                mine.iter()
                    .map(|f| format!("{}:{}", f.project, f.relative))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

/// Like [`find`], and a file that does not exist yet inside a project (to be
/// created by an import).
pub fn find_or_new(layout: &Layout, spec: &str, cwd: &Path) -> Result<SqliteFile> {
    let path = normalized(&cwd.join(spec));
    let extension = extension_of(&path);
    if path.exists() || !EXTENSIONS.contains(&&*extension) {
        return find(layout, spec, cwd);
    }
    let Some(parent) = path.parent().filter(|p| p.is_dir()) else {
        return find(layout, spec, cwd);
    };
    let owner = projects::located_dirs(layout)?
        .into_iter()
        .find(|(folder, _)| parent == folder || inside(parent, folder));
    let Some((folder, location)) = owner else {
        return find(layout, spec, cwd);
    };
    Ok(SqliteFile {
        project: project_name(&folder),
        location,
        relative: path
            .strip_prefix(&folder)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned(),
        folder,
        size: 0,
        wal_size: 0,
        from_env: false,
        relative_env: false,
        empty: true,
        outside: false,
        in_use: false,
        companions: Vec::new(),
        missing: true,
        path,
    })
}

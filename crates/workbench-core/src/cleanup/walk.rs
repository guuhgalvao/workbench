//! Measuring folders without following junctions or symbolic links, in
//! parallel, with what their removal frees (hard links counted).

use std::collections::HashMap;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::platform::winapi;

pub(crate) const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// The size of a folder (or a file).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Size {
    /// The apparent size of the files.
    pub bytes: u64,
    pub files: u64,
    /// What a removal frees: files with no other hard link, or whose links
    /// are all inside. Only counted with `links`; otherwise `bytes`.
    pub freeable: u64,
    /// Junctions and symbolic links found (never followed nor counted).
    pub links: u64,
    /// Folders or files that could not be read.
    pub errors: u64,
    /// The newest modification of a file, in seconds since 1970.
    pub newest: u64,
}

impl Size {
    pub fn add(&mut self, o: &Size) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.freeable += o.freeable;
        self.links += o.links;
        self.errors += o.errors;
        self.newest = self.newest.max(o.newest);
    }
}

/// True when `meta` is a junction or a symbolic link (any reparse point).
pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub(crate) fn mtime(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
}

#[derive(Default)]
struct Part {
    size: Size,
    next: Vec<PathBuf>,
    /// (volume, index) -> (links, bytes) of the files with other links.
    shared: Vec<((u32, u64), u32, u64)>,
}

fn file_into(part: &mut Part, path: &Path, meta: &fs::Metadata, links: bool) {
    let len = meta.len();
    part.size.files += 1;
    part.size.bytes += len;
    part.size.newest = part.size.newest.max(mtime(meta));
    if !links {
        part.size.freeable += len;
        return;
    }
    match winapi::file_id(path) {
        Ok(id) if id.links > 1 => part.shared.push(((id.volume, id.index), id.links, len)),
        Ok(_) => part.size.freeable += len,
        Err(_) => {
            part.size.errors += 1;
            part.size.freeable += len;
        }
    }
}

fn read_level(dirs: &[PathBuf], links: bool, cancel: &(dyn Fn() -> bool + Sync)) -> Part {
    let mut part = Part::default();
    for d in dirs {
        if cancel() {
            break;
        }
        let Ok(rd) = fs::read_dir(d) else {
            part.size.errors += 1;
            continue;
        };
        for e in rd {
            let Ok(e) = e else {
                part.size.errors += 1;
                continue;
            };
            let Ok(meta) = e.metadata() else {
                part.size.errors += 1;
                continue;
            };
            if is_link(&meta) {
                part.size.links += 1;
            } else if meta.is_dir() {
                part.next.push(e.path());
            } else {
                file_into(&mut part, &e.path(), &meta, links);
            }
        }
    }
    part
}

/// Measures `path` (a folder or a file) without following links. With
/// `links`, each file is opened to read its hard-link count (slower: about
/// 1.3 s for 65 thousand files on 8 threads); the files whose links are all
/// inside `path` count as freed. `cancel` is checked at every folder.
pub fn measure(path: &Path, links: bool, cancel: &(dyn Fn() -> bool + Sync)) -> Size {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Size::default();
    };
    if is_link(&meta) {
        return Size {
            links: 1,
            ..Size::default()
        };
    }
    let mut total = Part::default();
    if !meta.is_dir() {
        file_into(&mut total, path, &meta, links);
    } else {
        let mut level = vec![winapi::verbatim(path)];
        let n = threads();
        while !level.is_empty() && !cancel() {
            let parts: Vec<Part> = if level.len() < 4 || n == 1 {
                vec![read_level(&level, links, cancel)]
            } else {
                let chunk = level.len().div_ceil(n);
                std::thread::scope(|s| {
                    let hs: Vec<_> = level
                        .chunks(chunk)
                        .map(|c| s.spawn(move || read_level(c, links, cancel)))
                        .collect();
                    hs.into_iter().filter_map(|h| h.join().ok()).collect()
                })
            };
            level = Vec::new();
            for mut p in parts {
                total.size.add(&p.size);
                level.append(&mut p.next);
                total.shared.append(&mut p.shared);
            }
        }
    }
    let mut seen: HashMap<(u32, u64), (u32, u32, u64)> = HashMap::new();
    for (key, links, len) in total.shared {
        let e = seen.entry(key).or_insert((0, links, len));
        e.0 += 1;
    }
    for (count, links, len) in seen.into_values() {
        if count >= links {
            total.size.freeable += len;
        }
    }
    total.size
}

/// Measures several entries (files or folders) and adds them up.
pub fn measure_all(paths: &[PathBuf], links: bool, cancel: &(dyn Fn() -> bool + Sync)) -> Size {
    let mut s = Size::default();
    for p in paths {
        s.add(&measure(p, links, cancel));
    }
    s
}

/// The children of `dir` (names and metadata, links included as links).
pub(crate) fn children(dir: &Path) -> Vec<(PathBuf, fs::Metadata)> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<(PathBuf, fs::Metadata)> = rd
        .flatten()
        .filter_map(|e| e.metadata().ok().map(|m| (e.path(), m)))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

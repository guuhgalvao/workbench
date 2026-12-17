//! Zip extraction shared by the PHP, Node and pnpm installs.
//!
//! [`extract_all`] refuses entries outside the target folder (zip-slip) and
//! can drop the single top folder of the archive (the Node zip has
//! `node-v<x>-win-x64\`; the PHP zip has none).

use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::install::download::{Stage, Tools};

pub(crate) fn zip_err(path: &Path, e: impl std::fmt::Display) -> Error {
    Error::Zip {
        path: path.to_path_buf(),
        message: e.to_string(),
    }
}

/// Copies the single entry named `name` (any folder) of a zip to `to`.
pub fn extract_one(zip: &Path, name: &str, to: &Path) -> Result<()> {
    let f = File::open(zip).map_err(|e| Error::io(zip, e))?;
    let mut a = ::zip::ZipArchive::new(f).map_err(|e| zip_err(zip, e))?;
    let mut hits = Vec::new();
    for i in 0..a.len() {
        let e = a.by_index(i).map_err(|e| zip_err(zip, e))?;
        let full = e.name().map_err(|err| zip_err(zip, err))?.to_string();
        let base = full.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        if base.eq_ignore_ascii_case(name) {
            hits.push(i);
        }
    }
    let [i] = hits[..] else {
        return Err(zip_err(zip, format!("{name}: {} entries", hits.len())));
    };
    let mut e = a.by_index(i).map_err(|e| zip_err(zip, e))?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let mut out = File::create(to).map_err(|e| Error::io(to, e))?;
    io::copy(&mut e, &mut out).map_err(|e| Error::io(to, e))?;
    Ok(())
}

/// The first component of a relative path, and the rest.
fn split_top(rel: &Path) -> Option<(String, PathBuf)> {
    let mut c = rel.components();
    let top = match c.next()? {
        Component::Normal(s) => s.to_string_lossy().into_owned(),
        _ => return None,
    };
    Some((top, c.as_path().to_path_buf()))
}

/// Extracts a whole zip into `dir`, refusing entries outside it.
///
/// With `strip_top`, every entry must be under one and the same top folder,
/// which is dropped (`node-v26.13.1-win-x64\node.exe` -> `node.exe`).
pub fn extract_all(zip: &Path, dir: &Path, tools: &Tools<'_>, strip_top: bool) -> Result<()> {
    extract_filtered(zip, dir, tools, strip_top, &|_| false)
}

/// [`extract_all`], leaving out the entries `skip` names (by their path
/// relative to `dir`): parts of a zip that are not used (the pgAdmin of the
/// PostgreSQL zip) are never written.
pub fn extract_filtered(
    zip: &Path,
    dir: &Path,
    tools: &Tools<'_>,
    strip_top: bool,
    skip: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    if is_tar_gz(zip) {
        return extract_tar_gz(zip, dir, tools, strip_top, skip);
    }
    let f = File::open(zip).map_err(|e| Error::io(zip, e))?;
    let mut a = ::zip::ZipArchive::new(f).map_err(|e| zip_err(zip, e))?;
    let mut top: Option<String> = None;
    let total = a.len() as u64;
    for i in 0..a.len() {
        if tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        // Every 32 entries (and the first); the queue throttles the rest.
        if i % 32 == 0 {
            tools.progress.report(Stage::Extracting {
                done: i as u64,
                total,
            });
        }
        let mut e = a.by_index(i).map_err(|e| zip_err(zip, e))?;
        let Some(rel) = e.enclosed_name() else {
            let n = e.name().map(|n| n.to_string()).unwrap_or_default();
            return Err(zip_err(zip, format!("unsafe path in the zip: {n}")));
        };
        let rel = if strip_top {
            let Some((first, rest)) = split_top(&rel) else {
                return Err(zip_err(zip, format!("unexpected entry {}", rel.display())));
            };
            match &top {
                None => top = Some(first),
                Some(t) if t.eq_ignore_ascii_case(&first) => {}
                Some(t) => {
                    return Err(zip_err(
                        zip,
                        format!("more than one top folder ({t}, {first})"),
                    ));
                }
            }
            if rest.as_os_str().is_empty() {
                // The top folder itself.
                continue;
            }
            rest
        } else {
            rel
        };
        if skip(&rel) {
            continue;
        }
        let out = dir.join(&rel);
        if e.is_dir() {
            fs::create_dir_all(&out).map_err(|e| Error::io(&out, e))?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut f = File::create(&out).map_err(|e| Error::io(&out, e))?;
        io::copy(&mut e, &mut f).map_err(|e| Error::io(&out, e))?;
    }
    Ok(())
}

/// `.tar.gz` or `.tgz` (python-build-standalone, phase 14).
pub fn is_tar_gz(path: &Path) -> bool {
    let n = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    n.ends_with(".tar.gz") || n.ends_with(".tgz")
}

/// A relative path made only of plain names: no root, no drive, no `..`,
/// no `:` (alternate data streams).
fn safe_relative(p: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s.contains(':') {
                    return None;
                }
                out.push(s.as_ref());
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Counts the compressed bytes read, for the progress of a `.tar.gz` (its
/// number of entries is only known at the end).
struct Counting<R> {
    inner: R,
    read: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl<R: io::Read> io::Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read
            .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        Ok(n)
    }
}

/// [`extract_filtered`] for a `.tar.gz`: only files and folders (a link is
/// refused), every path relative and inside `dir`. The progress is in
/// compressed bytes (`done` of `total`).
fn extract_tar_gz(
    archive: &Path,
    dir: &Path,
    tools: &Tools<'_>,
    strip_top: bool,
    skip: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    let f = File::open(archive).map_err(|e| Error::io(archive, e))?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let read = Arc::new(AtomicU64::new(0));
    let counting = Counting {
        inner: io::BufReader::new(f),
        read: read.clone(),
    };
    let mut a = ::tar::Archive::new(flate2::read::GzDecoder::new(counting));
    let mut top: Option<String> = None;
    let entries = a.entries().map_err(|e| zip_err(archive, e))?;
    for (i, e) in entries.enumerate() {
        if tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        if i % 32 == 0 {
            tools.progress.report(Stage::Extracting {
                done: read.load(Ordering::Relaxed).min(total),
                total,
            });
        }
        let mut e = e.map_err(|e| zip_err(archive, e))?;
        let raw = e.path().map_err(|e| zip_err(archive, e))?.into_owned();
        let Some(rel) = safe_relative(&raw) else {
            return Err(zip_err(
                archive,
                format!("unsafe path in the archive: {}", raw.display()),
            ));
        };
        let kind = e.header().entry_type();
        let rel = if strip_top {
            let Some((first, rest)) = split_top(&rel) else {
                return Err(zip_err(
                    archive,
                    format!("unexpected entry {}", rel.display()),
                ));
            };
            match &top {
                None => top = Some(first),
                Some(t) if t.eq_ignore_ascii_case(&first) => {}
                Some(t) => {
                    return Err(zip_err(
                        archive,
                        format!("more than one top folder ({t}, {first})"),
                    ));
                }
            }
            if rest.as_os_str().is_empty() {
                continue;
            }
            rest
        } else {
            rel
        };
        if skip(&rel) {
            continue;
        }
        let out = dir.join(&rel);
        if kind.is_dir() {
            fs::create_dir_all(&out).map_err(|e| Error::io(&out, e))?;
            continue;
        }
        if kind.is_pax_global_extensions() || kind.is_pax_local_extensions() {
            continue;
        }
        if !kind.is_file() {
            return Err(zip_err(
                archive,
                format!("not a file or folder: {}", rel.display()),
            ));
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let mut f = File::create(&out).map_err(|e| Error::io(&out, e))?;
        io::copy(&mut e, &mut f).map_err(|e| Error::io(&out, e))?;
    }
    tools
        .progress
        .report(Stage::Extracting { done: total, total });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
    use crate::testing::{TestDir, write_zip};

    fn tools<'a>(f: &'a DirFetcher, t: &'a FolderTrash) -> Tools<'a> {
        Tools {
            fetcher: f,
            trash: t,
            progress: &NoProgress,
        }
    }

    #[test]
    fn strips_the_single_top_folder() {
        let t = TestDir::new("archive-strip");
        let zip = t.path.join("a.zip");
        write_zip(
            &zip,
            &[
                ("node-v1.2.3-win-x64/node.exe".into(), b"x".to_vec()),
                (
                    "node-v1.2.3-win-x64/node_modules/npm/package.json".into(),
                    b"{}".to_vec(),
                ),
            ],
        );
        let (f, tr) = (
            DirFetcher {
                dir: t.path.clone(),
            },
            FolderTrash {
                dir: t.path.join("trash"),
            },
        );
        let out = t.path.join("out");
        extract_all(&zip, &out, &tools(&f, &tr), true).unwrap();
        assert!(out.join("node.exe").is_file());
        assert!(out.join(r"node_modules\npm\package.json").is_file());
    }

    #[test]
    fn refuses_two_top_folders() {
        let t = TestDir::new("archive-two");
        let zip = t.path.join("a.zip");
        write_zip(
            &zip,
            &[("a/x".into(), b"1".to_vec()), ("b/y".into(), b"2".to_vec())],
        );
        let (f, tr) = (
            DirFetcher {
                dir: t.path.clone(),
            },
            FolderTrash {
                dir: t.path.join("trash"),
            },
        );
        let err = extract_all(&zip, &t.path.join("out"), &tools(&f, &tr), true).unwrap_err();
        assert!(matches!(err, Error::Zip { .. }), "{err}");
    }

    #[test]
    fn extracts_a_tar_gz_and_refuses_an_escaping_path() {
        let t = TestDir::new("archive-tgz");
        let (f, tr) = (
            DirFetcher {
                dir: t.path.clone(),
            },
            FolderTrash {
                dir: t.path.join("trash"),
            },
        );
        let good = t.path.join("p.tar.gz");
        crate::testing::write_tar_gz(
            &good,
            &[
                ("python/python.exe".into(), b"x".to_vec()),
                ("python/Lib/os.py".into(), b"#".to_vec()),
            ],
        );
        let out = t.path.join("out");
        extract_all(&good, &out, &tools(&f, &tr), true).unwrap();
        assert!(out.join("python.exe").is_file());
        assert!(out.join(r"Lib\os.py").is_file());

        // A header whose name climbs out of the folder (written raw: the
        // tar builder itself refuses it).
        let bad = t.path.join("bad.tar.gz");
        {
            let gz = flate2::write::GzEncoder::new(
                File::create(&bad).unwrap(),
                flate2::Compression::fast(),
            );
            let mut b = ::tar::Builder::new(gz);
            let mut h = ::tar::Header::new_old();
            let name = b"../evil.txt";
            h.as_old_mut().name[..name.len()].copy_from_slice(name);
            h.set_size(1);
            h.set_mode(0o644);
            h.set_cksum();
            b.append(&h, &b"e"[..]).unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        let out2 = t.path.join("out2");
        let err = extract_all(&bad, &out2, &tools(&f, &tr), false).unwrap_err();
        assert!(matches!(err, Error::Zip { .. }), "{err}");
        assert!(!t.path.join("evil.txt").exists());
    }

    #[test]
    fn the_extraction_reports_its_files() {
        use std::sync::Mutex;
        struct Record(Mutex<Vec<(u64, u64)>>);
        impl crate::install::download::Progress for Record {
            fn report(&self, s: Stage) {
                if let Stage::Extracting { done, total } = s {
                    self.0.lock().unwrap().push((done, total));
                }
            }
        }
        let t = TestDir::new("archive-progress");
        let zip = t.path.join("many.zip");
        let files: Vec<(String, Vec<u8>)> = (0..70)
            .map(|i| (format!("f{i}.txt"), b"x".to_vec()))
            .collect();
        write_zip(&zip, &files);
        let f = DirFetcher {
            dir: t.path.clone(),
        };
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        let rec = Record(Mutex::new(Vec::new()));
        let tools = Tools {
            fetcher: &f,
            trash: &trash,
            progress: &rec,
        };
        extract_all(&zip, &t.path.join("out"), &tools, false).unwrap();
        let seen = rec.0.into_inner().unwrap();
        assert_eq!(seen, [(0, 70), (32, 70), (64, 70)]);
    }
}

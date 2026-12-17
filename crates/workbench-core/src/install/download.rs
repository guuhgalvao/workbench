//! Verified, resumable downloads into `data\downloads`.
//!
//! - Only `https` on [`ORIGINS`], by host and, for GitHub and MySQL, by
//!   path; redirects only to the allowed hosts.
//! - A download goes to `<file>.part` with `<file>.part.json` next to it
//!   (url, expected SHA-256, `ETag`). An interrupted download is resumed
//!   with `Range` + `If-Range`; if the server sends the whole file instead,
//!   the old `.part` goes to the Recycle Bin and it starts over.
//! - At the end the SHA-256 is checked. A mismatch keeps the file as
//!   `<file>.bad-<timestamp>` and stops; a match renames it to `<file>` and
//!   records it in `data\downloads\manifest.json` (the format of phase 1).
//! - Without a published checksum (PECL), the hash of the first download
//!   is recorded and later downloads are checked against it.
//! - With only a published MD5 (MySQL), the MD5 is checked and the SHA-256
//!   of the first download is recorded; later downloads are checked against
//!   both.
//!
//! The app never deletes what an earlier operation left: leftovers go to
//! the Recycle Bin ([`Trash`]). It only removes the transient files it
//! created itself in the same operation (lock files, `.part.json` after a
//! successful download).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::winapi;
use crate::util::hex;

mod fetcher;
mod hash;
mod lock;
mod manifest;
mod origins;
mod recycle;

pub use fetcher::*;
pub use hash::*;
pub use lock::*;
pub use manifest::*;
pub use origins::*;
pub use recycle::*;

const CHUNK: usize = 64 * 1024;

// ------------------------------------------------------------------ progress

/// Steps of a download or an installation, for the progress bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "stage", rename_all = "kebab-case")]
pub enum Stage {
    /// Getting the checksum (SPDX) or the catalog.
    Resolving,
    Downloading {
        file: String,
        done: u64,
        total: Option<u64>,
    },
    Verifying {
        file: String,
    },
    /// `done` of `total` entries of the zip.
    Extracting {
        done: u64,
        total: u64,
    },
    /// `php -n -v`, version resource.
    Checking,
    /// PECL DLLs and php.ini.
    Configuring,
    /// `php -m` against the profile, in staging.
    Validating,
    /// Rename into `bin\php`.
    Moving,
    /// The Cleanup measuring (`what`: a project, a cache).
    Scanning {
        what: String,
        done: u64,
        total: u64,
    },
    /// The Cleanup removing an item.
    Cleaning {
        what: String,
        done: u64,
        total: u64,
    },
    /// An import, an export or a backup of a database (phase 12): bytes.
    Transferring {
        what: String,
        done: u64,
        total: Option<u64>,
    },
    /// A step of a new project (phase 13): `what` is the step, `done` of
    /// `total` steps; `line` is the last line of the command running.
    Step {
        what: String,
        /// The step (`create`, `migrate`), for the screens.
        key: String,
        done: u64,
        total: u64,
        line: Option<String>,
        /// The band of this step in the whole job, in percent (by the
        /// weight of each step): the bar moves inside it.
        from: u8,
        to: u8,
        /// Lines the command of this step wrote so far.
        lines: u64,
    },
    Done,
}

/// Receives the progress and says when to stop.
pub trait Progress: Sync {
    fn report(&self, stage: Stage);
    fn cancelled(&self) -> bool {
        false
    }
}

/// Ignores the progress.
pub struct NoProgress;
impl Progress for NoProgress {
    fn report(&self, _: Stage) {}
}

/// Writes `path` through `<path>.tmp` and a rename (no half-written file).
pub fn write_replace(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, data).map_err(|e| Error::io(&tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

// ------------------------------------------------------------------ download

/// The checksum a download must match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// Published SHA-256 (`source`: `releases.json` or `spdx`).
    Sha256 { sha256: String, source: String },
    /// No published checksum: the manifest's, or record it now.
    Tofu,
    /// No published checksum and a file that changes (the VC++ installer of
    /// Microsoft): the caller checks the Authenticode signature.
    Signature,
    /// Only a published MD5 (MySQL): it is checked, and the SHA-256 is the
    /// manifest's, or recorded now.
    Md5 { md5: String, source: String },
    /// The `integrity` of the npm registry (phase 19, Yarn): the SHA-512
    /// in standard base64, checked like the MD5 (the SHA-256 is the
    /// manifest's, or recorded now).
    Sha512 { sha512: String, source: String },
    /// The SHA3-256 and the size published on the SQLite download page
    /// (phase 21), checked like the MD5 (the SHA-256 is the manifest's, or
    /// recorded now).
    Sha3_256 {
        sha3: String,
        size: Option<u64>,
        source: String,
    },
}

/// The tools a download or an install uses.
pub struct Tools<'a> {
    pub fetcher: &'a dyn Fetcher,
    pub trash: &'a dyn Trash,
    pub progress: &'a dyn Progress,
}

/// A verified file in `data\downloads`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fetched {
    pub path: PathBuf,
    pub sha256: String,
    /// False when the file was already there (and verified).
    pub downloaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PartInfo {
    url: String,
    sha256: Option<String>,
    etag: Option<String>,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Renames a file with a bad checksum to `<file>.bad-<timestamp>` (kept).
fn keep_bad(path: &Path, dest: &Path) -> Result<PathBuf> {
    let mut bad = with_suffix(dest, &format!(".bad-{}", winapi::local_timestamp()));
    let mut n = 2;
    while bad.exists() {
        bad = with_suffix(dest, &format!(".bad-{}-{n}", winapi::local_timestamp()));
        n += 1;
    }
    fs::rename(path, &bad).map_err(|e| Error::io(path, e))?;
    Ok(bad)
}

/// Checks `path` against the published size and SHA3-256; a mismatch keeps it
/// as `<dest>.bad-<timestamp>`.
fn check_sha3(path: &Path, dest: &Path, sha3: &str, size: Option<u64>) -> Result<()> {
    if let Some(want) = size {
        let found = fs::metadata(path).map_err(|e| Error::io(path, e))?.len();
        if found != want {
            let kept = keep_bad(path, dest)?;
            return Err(Error::SizeMismatch {
                path: dest.to_path_buf(),
                expected: want,
                found,
                kept,
            });
        }
    }
    let found = sha3_256_file(path)?;
    if found != sha3 {
        let kept = keep_bad(path, dest)?;
        return Err(Error::Sha3Mismatch {
            path: dest.to_path_buf(),
            expected: sha3.to_string(),
            found,
            kept,
        });
    }
    Ok(())
}

fn record(layout: &Layout, dest: &Path, url: &str, sha: &str, source: &str) -> Result<()> {
    let size = fs::metadata(dest).map_err(|e| Error::io(dest, e))?.len();
    let key = Manifest::key(layout, dest);
    update_manifest(layout, |m| {
        m.files.insert(
            key,
            ManifestEntry {
                url: url.to_string(),
                sha256: sha.to_string(),
                size,
                source: source.to_string(),
                recorded_at: winapi::local_iso(),
            },
        );
    })
}

/// The waits before the next tries of a download the network broke (the
/// `.part` resumes): three tries in all.
const RETRY_WAITS: [Duration; 2] = if cfg!(test) {
    [Duration::ZERO, Duration::ZERO]
} else {
    [Duration::from_secs(2), Duration::from_secs(5)]
};

/// Downloads `url` to `dest` (in `data\downloads`), or reuses `dest` when it
/// is already there with the right checksum. See the module docs. A network
/// error (a refused connection, a body cut short) is tried again; a wrong
/// checksum or an HTTP answer is not.
pub fn fetch_verified(
    layout: &Layout,
    tools: &Tools<'_>,
    url: &str,
    dest: &Path,
    expect: &Expect,
) -> Result<Fetched> {
    let mut waits = RETRY_WAITS.iter();
    loop {
        let result = fetch_once(layout, tools, url, dest, expect);
        match (&result, waits.next()) {
            (Err(Error::Network { .. }), Some(wait)) if !tools.progress.cancelled() => {
                std::thread::sleep(*wait);
            }
            _ => return result,
        }
    }
}

fn fetch_once(
    layout: &Layout,
    tools: &Tools<'_>,
    url: &str,
    dest: &Path,
    expect: &Expect,
) -> Result<Fetched> {
    check_url(url)?;
    let manifest = Manifest::load(layout)?;
    let known = manifest.get(layout, dest).cloned();
    let (expected, source) = match expect {
        Expect::Signature => (None, "Authenticode signature".to_string()),
        Expect::Sha256 { sha256, source } => (Some(sha256.to_ascii_lowercase()), source.clone()),
        Expect::Tofu => (
            known.as_ref().map(|k| k.sha256.clone()),
            TOFU_SOURCE.to_string(),
        ),
        Expect::Md5 { source, .. }
        | Expect::Sha512 { source, .. }
        | Expect::Sha3_256 { source, .. } => (
            known.as_ref().map(|k| k.sha256.clone()),
            format!("{source}; SHA-256 computed on first download"),
        ),
    };
    let expected_sha512 = match expect {
        Expect::Sha512 { sha512, .. } => Some(sha512.clone()),
        _ => None,
    };
    let expected_md5 = match expect {
        Expect::Md5 { md5, .. } => Some(md5.to_ascii_lowercase()),
        _ => None,
    };
    let expected_sha3 = match expect {
        Expect::Sha3_256 { sha3, size, .. } => Some((sha3.to_ascii_lowercase(), *size)),
        _ => None,
    };
    // What a `.part` was started for (resumed only for the same checksum).
    let part_key = match (&expected_md5, &expected_sha512, &expected_sha3, &expected) {
        (Some(m), ..) => Some(format!("md5:{m}")),
        (None, Some(s), ..) => Some(format!("sha512:{s}")),
        (None, None, Some((s, _)), _) => Some(format!("sha3:{s}")),
        (None, None, None, e) => e.clone(),
    };
    let label = file_label(dest);

    // Already downloaded?
    if dest.is_file() {
        tools.progress.report(Stage::Verifying {
            file: label.clone(),
        });
        let (found, found_md5) = hash_file(dest, expected_md5.is_some())?;
        if let (Some(e), Some(f)) = (&expected_md5, &found_md5)
            && e != f
        {
            let kept = keep_bad(dest, dest)?;
            return Err(Error::Md5Mismatch {
                path: dest.to_path_buf(),
                expected: e.clone(),
                found: f.clone(),
                kept,
            });
        }
        if let Some(e) = &expected_sha512 {
            let f = sha512_base64_file(dest)?;
            if *e != f {
                let kept = keep_bad(dest, dest)?;
                return Err(Error::IntegrityMismatch {
                    path: dest.to_path_buf(),
                    expected: e.clone(),
                    found: f,
                    kept,
                });
            }
        }
        if let Some((e, size)) = &expected_sha3 {
            check_sha3(dest, dest, e, *size)?;
        }
        match &expected {
            Some(e) if *e != found => {
                let kept = keep_bad(dest, dest)?;
                return Err(Error::ChecksumMismatch {
                    path: dest.to_path_buf(),
                    expected: e.clone(),
                    found,
                    kept,
                });
            }
            _ => {
                if known.as_ref().is_none_or(|k| k.sha256 != found) {
                    record(layout, dest, url, &found, &source)?;
                }
                return Ok(Fetched {
                    path: dest.to_path_buf(),
                    sha256: found,
                    downloaded: false,
                });
            }
        }
    }

    let part = with_suffix(dest, ".part");
    let info_path = with_suffix(dest, ".part.json");
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let info: Option<PartInfo> = fs::read_to_string(&info_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    let part_len = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let resume = part.is_file()
        && part_len > 0
        && info
            .as_ref()
            .is_some_and(|i| i.url == url && i.sha256 == part_key && i.etag.is_some());
    if part.exists() && !resume {
        tools.trash.trash(&part)?;
    }
    let mut from = if resume { part_len } else { 0 };
    let etag = info.as_ref().and_then(|i| i.etag.clone());
    let resp = match tools
        .fetcher
        .get(url, from, if resume { etag.as_deref() } else { None })
    {
        // 416: nothing after the end of the .part. The download had reached
        // the end before it was interrupted: check it as it is.
        Err(Error::Http { status: 416, .. })
            if resume
                && expected_md5.is_none()
                && expected_sha512.is_none()
                && expected_sha3.is_none() =>
        {
            if let Some(e) = &expected
                && sha256_file(&part)? == *e
            {
                fs::rename(&part, dest).map_err(|err| Error::io(dest, err))?;
                let _ = fs::remove_file(&info_path);
                record(layout, dest, url, e, &source)?;
                return Ok(Fetched {
                    path: dest.to_path_buf(),
                    sha256: e.clone(),
                    downloaded: true,
                });
            }
            tools.trash.trash(&part)?;
            from = 0;
            tools.fetcher.get(url, 0, None)?
        }
        other => other?,
    };
    let resume = resume && from > 0;
    let append = resume && resp.partial;
    if resume && !resp.partial {
        // The server sent the whole file: start over.
        tools.trash.trash(&part)?;
    }
    let info = PartInfo {
        url: url.to_string(),
        sha256: part_key.clone(),
        etag: resp.etag.clone(),
    };
    fs::write(
        &info_path,
        serde_json::to_string(&info).expect("serializable"),
    )
    .map_err(|e| Error::io(&info_path, e))?;

    let mut out = OpenOptions::new()
        .create(true)
        .append(append)
        .write(true)
        .truncate(!append)
        .open(&part)
        .map_err(|e| Error::io(&part, e))?;
    let mut done = if append { from } else { 0 };
    let total = resp.total;
    let mut body = resp.body;
    let mut buf = vec![0u8; CHUNK];
    let mut last_report = Instant::now() - Duration::from_secs(1);
    loop {
        if tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        let n = body.read(&mut buf).map_err(|e| Error::Network {
            url: url.to_string(),
            message: e.to_string(),
        })?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| Error::io(&part, e))?;
        done += n as u64;
        if last_report.elapsed() >= Duration::from_millis(100) {
            last_report = Instant::now();
            tools.progress.report(Stage::Downloading {
                file: label.clone(),
                done,
                total,
            });
        }
    }
    out.flush().map_err(|e| Error::io(&part, e))?;
    out.sync_all().map_err(|e| Error::io(&part, e))?;
    drop(out);
    tools.progress.report(Stage::Downloading {
        file: label.clone(),
        done,
        total,
    });
    if let Some(t) = total
        && done != t
    {
        return Err(Error::Network {
            url: url.to_string(),
            message: format!("incomplete download: {done} of {t} bytes"),
        });
    }

    tools.progress.report(Stage::Verifying {
        file: label.clone(),
    });
    let (found, found_md5) = hash_file(&part, expected_md5.is_some())?;
    if let (Some(e), Some(f)) = (&expected_md5, &found_md5)
        && e != f
    {
        let kept = keep_bad(&part, dest)?;
        let _ = fs::remove_file(&info_path);
        return Err(Error::Md5Mismatch {
            path: dest.to_path_buf(),
            expected: e.clone(),
            found: f.clone(),
            kept,
        });
    }
    if let Some(e) = &expected_sha512 {
        let f = sha512_base64_file(&part)?;
        if *e != f {
            let kept = keep_bad(&part, dest)?;
            let _ = fs::remove_file(&info_path);
            return Err(Error::IntegrityMismatch {
                path: dest.to_path_buf(),
                expected: e.clone(),
                found: f,
                kept,
            });
        }
    }
    if let Some((e, size)) = &expected_sha3
        && let Err(err) = check_sha3(&part, dest, e, *size)
    {
        let _ = fs::remove_file(&info_path);
        return Err(err);
    }
    if let Some(e) = &expected
        && *e != found
    {
        let kept = keep_bad(&part, dest)?;
        let _ = fs::remove_file(&info_path);
        return Err(Error::ChecksumMismatch {
            path: dest.to_path_buf(),
            expected: e.clone(),
            found,
            kept,
        });
    }
    fs::rename(&part, dest).map_err(|e| Error::io(dest, e))?;
    let _ = fs::remove_file(&info_path);
    record(layout, dest, url, &found, &source)?;
    Ok(Fetched {
        path: dest.to_path_buf(),
        sha256: found,
        downloaded: true,
    })
}

#[cfg(test)]
mod tests;

//! The `bin\php\current` junction.
//!
//! - [`switch`] rewrites the target of the existing junction in place
//!   (one `FSCTL_SET_REPARSE_POINT`): atomic, the link never disappears and
//!   nothing is moved or deleted.
//! - [`ensure`] creates a missing junction as `<link>.new` and renames it into
//!   place, so a half-made link never has the final name.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::platform::pathvar;
use crate::platform::winapi;

/// What is at the link path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "target", rename_all = "kebab-case")]
pub enum LinkState {
    Missing,
    Junction(PathBuf),
    /// A junction whose target does not exist.
    Dangling(PathBuf),
    /// A regular folder or file, or another kind of link.
    NotAJunction,
}

/// Before and after of a switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Switch {
    pub before: Option<PathBuf>,
    pub after: PathBuf,
    /// True when the junction was missing and had to be created.
    pub created: bool,
}

/// `<link>.new`.
pub fn new_link_path(link: &Path) -> PathBuf {
    let mut s = link.as_os_str().to_os_string();
    s.push(".new");
    PathBuf::from(s)
}

fn clean_target(t: PathBuf) -> PathBuf {
    let s = t.to_string_lossy();
    for prefix in [r"\??\", r"\\?\"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return PathBuf::from(rest);
        }
    }
    t
}

fn same_path(a: &Path, b: &Path) -> bool {
    pathvar::normalize(&a.to_string_lossy()) == pathvar::normalize(&b.to_string_lossy())
}

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// True when `path` itself (not its target) is a reparse point: a junction or
/// a symbolic link, dangling or not.
pub fn is_reparse_point(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    fs::symlink_metadata(path)
        .map(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
        .unwrap_or(false)
}

const ERROR_SHARING_VIOLATION: i32 = 32;

/// The `junction` crate opens the link with no sharing: a second reader at
/// the same moment gets a sharing violation, so it is tried again.
fn read_target(link: &Path) -> std::io::Result<PathBuf> {
    let mut tries = 0;
    loop {
        match junction::get_target(link) {
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            other => return other,
        }
    }
}

/// Reads the state of a link path.
pub fn read(link: &Path) -> Result<LinkState> {
    match fs::symlink_metadata(link) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(LinkState::Missing),
        Err(e) => return Err(Error::io(link, e)),
        Ok(_) => {}
    }
    if !is_reparse_point(link) {
        return Ok(LinkState::NotAJunction);
    }
    // get_target only accepts mount points (junctions); symlinks land here too.
    let target = match read_target(link) {
        Ok(t) => clean_target(t),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
            return Err(Error::io(link, e));
        }
        Err(_) => return Ok(LinkState::NotAJunction),
    };
    if target.is_dir() {
        Ok(LinkState::Junction(target))
    } else {
        Ok(LinkState::Dangling(target))
    }
}

fn absolute_target(target: &Path) -> Result<PathBuf> {
    let t = std::path::absolute(target).map_err(|e| Error::io(target, e))?;
    if !t.is_dir() {
        return Err(Error::TargetMissing { path: t });
    }
    Ok(clean_target(t))
}

fn verify(link: &Path, target: &Path) -> Result<()> {
    match read(link)? {
        LinkState::Junction(t) if same_path(&t, target) => Ok(()),
        LinkState::Junction(t) | LinkState::Dangling(t) => Err(Error::JunctionCheck {
            link: link.to_path_buf(),
            expected: target.to_path_buf(),
            found: t,
        }),
        _ => Err(Error::NotAJunction {
            path: link.to_path_buf(),
        }),
    }
}

/// Points `link` at `target`. Rewrites an existing junction in place; creates
/// it (see [`ensure`]) when missing. Refuses a regular folder at `link` and a
/// leftover `<link>.new`.
pub fn switch(link: &Path, target: &Path) -> Result<Switch> {
    let target = absolute_target(target)?;
    let leftover = new_link_path(link);
    if fs::symlink_metadata(&leftover).is_ok() {
        return Err(Error::LeftoverLink { path: leftover });
    }
    let before = match read(link)? {
        LinkState::Missing => {
            ensure(link, &target)?;
            return Ok(Switch {
                before: None,
                after: target,
                created: true,
            });
        }
        LinkState::NotAJunction => {
            return Err(Error::NotAJunction {
                path: link.to_path_buf(),
            });
        }
        LinkState::Junction(t) | LinkState::Dangling(t) => t,
    };
    if !same_path(&before, &target) {
        winapi::set_mount_point(link, &target)?;
    }
    verify(link, &target)?;
    Ok(Switch {
        before: Some(before),
        after: target,
        created: false,
    })
}

/// Creates `link` -> `target` when `link` is missing (via `<link>.new` and a
/// rename). Returns `false` when a junction to `target` is already there.
pub fn ensure(link: &Path, target: &Path) -> Result<bool> {
    let target = absolute_target(target)?;
    match read(link)? {
        LinkState::Missing => {}
        LinkState::Junction(t) if same_path(&t, &target) => return Ok(false),
        LinkState::Junction(t) | LinkState::Dangling(t) => {
            return Err(Error::JunctionCheck {
                link: link.to_path_buf(),
                expected: target,
                found: t,
            });
        }
        LinkState::NotAJunction => {
            return Err(Error::NotAJunction {
                path: link.to_path_buf(),
            });
        }
    }
    let new = new_link_path(link);
    if fs::symlink_metadata(&new).is_ok() {
        return Err(Error::LeftoverLink { path: new });
    }
    junction::create(&target, &new).map_err(|e| Error::io(&new, e))?;
    fs::rename(&new, link).map_err(|e| Error::io(link, e))?;
    verify(link, &target)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDir;

    fn dirs(t: &TestDir) -> (PathBuf, PathBuf, PathBuf) {
        let a = t.path.join("php-a");
        let b = t.path.join("php-b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("marker-a"), b"").unwrap();
        fs::write(b.join("marker-b"), b"").unwrap();
        (a, b, t.path.join("current"))
    }

    #[test]
    fn creates_when_missing() {
        let t = TestDir::new("jn-create");
        let (a, _, link) = dirs(&t);
        assert_eq!(read(&link).unwrap(), LinkState::Missing);
        let s = switch(&link, &a).unwrap();
        assert!(s.created && s.before.is_none());
        assert_eq!(read(&link).unwrap(), LinkState::Junction(a.clone()));
        assert!(link.join("marker-a").exists());
        assert!(!new_link_path(&link).exists());
        // ensure is idempotent
        assert!(!ensure(&link, &a).unwrap());
    }

    /// Another reader holds the link with no sharing, as the `junction`
    /// crate does while it reads the target.
    fn hold(link: &Path) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(link)
            .unwrap()
    }

    #[test]
    fn a_link_in_use_is_not_taken_for_a_folder() {
        let t = TestDir::new("jn-in-use");
        let (a, _, link) = dirs(&t);
        switch(&link, &a).unwrap();
        let held = hold(&link);
        assert!(
            matches!(read(&link), Err(Error::Io { .. })),
            "{:?}",
            read(&link)
        );
        drop(held);

        let held = hold(&link);
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(held);
        });
        assert_eq!(read(&link).unwrap(), LinkState::Junction(a.clone()));
        release.join().unwrap();
    }

    #[test]
    fn switches_in_place() {
        let t = TestDir::new("jn-switch");
        let (a, b, link) = dirs(&t);
        junction::create(&a, &link).unwrap();
        let s = switch(&link, &b).unwrap();
        assert_eq!(s.before.as_deref(), Some(a.as_path()));
        assert!(!s.created);
        assert_eq!(read(&link).unwrap(), LinkState::Junction(b.clone()));
        assert!(link.join("marker-b").exists() && !link.join("marker-a").exists());
        // Both targets are untouched.
        assert!(a.join("marker-a").exists() && b.join("marker-b").exists());
        // Switching back and to the same target.
        switch(&link, &a).unwrap();
        let s = switch(&link, &a).unwrap();
        assert_eq!(s.before.as_deref(), Some(a.as_path()));
        assert_eq!(read(&link).unwrap(), LinkState::Junction(a));
        // Nothing else appeared next to the link.
        let names: Vec<_> = fs::read_dir(&t.path)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
    }

    #[test]
    fn refuses_a_regular_folder() {
        let t = TestDir::new("jn-folder");
        let (a, _, link) = dirs(&t);
        fs::create_dir_all(&link).unwrap();
        assert_eq!(read(&link).unwrap(), LinkState::NotAJunction);
        assert!(matches!(switch(&link, &a), Err(Error::NotAJunction { .. })));
        assert!(matches!(ensure(&link, &a), Err(Error::NotAJunction { .. })));
    }

    #[test]
    fn refuses_a_leftover_new_link() {
        let t = TestDir::new("jn-leftover");
        let (a, b, link) = dirs(&t);
        junction::create(&a, &link).unwrap();
        junction::create(&b, new_link_path(&link)).unwrap();
        assert!(matches!(switch(&link, &b), Err(Error::LeftoverLink { .. })));
        assert_eq!(read(&link).unwrap(), LinkState::Junction(a));
    }

    #[test]
    fn dangling_is_detected_and_repaired_by_switch() {
        let t = TestDir::new("jn-dangling");
        let (a, b, link) = dirs(&t);
        let gone = t.path.join("php-gone");
        fs::create_dir_all(&gone).unwrap();
        junction::create(&gone, &link).unwrap();
        fs::remove_dir(&gone).unwrap();
        assert_eq!(read(&link).unwrap(), LinkState::Dangling(gone));
        switch(&link, &b).unwrap();
        assert_eq!(read(&link).unwrap(), LinkState::Junction(b));
        let _ = a;
    }

    #[test]
    fn missing_target_is_refused() {
        let t = TestDir::new("jn-notarget");
        let (_, _, link) = dirs(&t);
        assert!(matches!(
            switch(&link, &t.path.join("nope")),
            Err(Error::TargetMissing { .. })
        ));
        assert_eq!(read(&link).unwrap(), LinkState::Missing);
    }
}

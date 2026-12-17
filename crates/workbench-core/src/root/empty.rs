//! An empty root (phase 23): the folders, the PHP profile and the `cacert.pem`
//! that, until now, only the repository had.
//!
//! Nothing here installs a tool or writes outside the root. Certificates are
//! never copied from another PC: they are generated on this one (`wb ssl`).

use std::fs;
use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::install::download::{
    Expect, Fetched, Tools, fetch_verified, is_sha256, sha256_file, write_replace,
};
use crate::layout::Layout;

/// The default PHP profile (`docs/spec/profile.json`), written to an empty root
/// as is. LF in the repository (`.gitattributes`), so the app saves it unchanged.
pub const DEFAULT_PROFILE: &str = include_str!("../../../../docs/spec/profile.json");

/// Where `cacert.pem` comes from: the CA bundle of curl, with its SHA-256.
pub const CACERT_URL: &str = "https://curl.se/ca/cacert.pem";
pub const CACERT_SHA256_URL: &str = "https://curl.se/ca/cacert.pem.sha256";

/// What an empty root is missing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Missing {
    /// The folders that do not exist yet.
    pub folders: Vec<PathBuf>,
    /// `etc\php\profile.json`.
    pub profile: bool,
    /// `etc\ssl\cacert.pem`.
    pub cacert: bool,
}

impl Missing {
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && !self.profile && !self.cacert
    }
}

/// The folders of a root that always exist (the tools make their own below
/// `bin`, `data` and `etc`).
fn folders(layout: &Layout) -> Vec<PathBuf> {
    vec![
        layout.root.join("bin"),
        layout.root.join("etc"),
        layout.root.join(r"etc\php"),
        layout.root.join(r"etc\ssl"),
        layout.data_dir(),
        layout.tmp_dir(),
        layout.www_dir(),
        layout.apps_dir(),
    ]
}

/// What is missing. Read-only.
pub fn missing(layout: &Layout) -> Missing {
    Missing {
        folders: folders(layout)
            .into_iter()
            .filter(|f| !f.is_dir())
            .collect(),
        profile: !layout.profile_path().is_file(),
        cacert: !layout.cacert_path().is_file(),
    }
}

/// Makes the folders and writes the profile, when they are missing. Never
/// replaces a profile that exists. Returns what it made.
pub fn ensure_structure(layout: &Layout) -> Result<Missing> {
    let todo = missing(layout);
    for f in &todo.folders {
        fs::create_dir_all(f).map_err(|e| Error::io(f, e))?;
    }
    if todo.profile {
        write_replace(&layout.profile_path(), DEFAULT_PROFILE.as_bytes())?;
    }
    Ok(Missing {
        cacert: false,
        ..todo
    })
}

/// The SHA-256 a `.sha256` file of curl publishes (`<hash>  <name>`).
pub fn parse_sha256_line(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?.to_ascii_lowercase();
    is_sha256(&first).then_some(first)
}

/// Downloads `cacert.pem` from curl.se, checks it against the published
/// SHA-256 and puts it in `etc\ssl`. A bundle that is there stays.
pub fn fetch_cacert(layout: &Layout, tools: &Tools<'_>) -> Result<Option<Fetched>> {
    if layout.cacert_path().is_file() {
        return Ok(None);
    }
    let sha = parse_sha256_line(&tools.fetcher.text(CACERT_SHA256_URL)?).ok_or_else(|| {
        Error::Network {
            url: CACERT_SHA256_URL.to_string(),
            message: "no SHA-256 in the answer".to_string(),
        }
    })?;
    let dest = layout.downloads_dir().join("cacert").join("cacert.pem");
    let got = fetch_verified(
        layout,
        tools,
        CACERT_URL,
        &dest,
        &Expect::Sha256 {
            sha256: sha,
            source: CACERT_SHA256_URL.to_string(),
        },
    )?;
    let bytes = fs::read(&got.path).map_err(|e| Error::io(&got.path, e))?;
    write_replace(&layout.cacert_path(), &bytes)?;
    // The copy must be the file that was checked.
    debug_assert_eq!(sha256_file(&layout.cacert_path())?, got.sha256);
    Ok(Some(got))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
    use crate::testing::TestDir;

    fn tools<'a>(f: &'a DirFetcher, t: &'a FolderTrash) -> Tools<'a> {
        Tools {
            fetcher: f,
            trash: t,
            progress: &NoProgress,
        }
    }

    #[test]
    fn an_empty_root_gets_its_folders_and_the_profile() {
        let t = TestDir::new("empty-root");
        let l = Layout::new(t.path.join("wb"));
        let m = missing(&l);
        assert_eq!(m.folders.len(), 8);
        assert!(m.profile && m.cacert);
        let done = ensure_structure(&l).unwrap();
        assert_eq!(done.folders.len(), 8);
        assert!(l.www_dir().is_dir() && l.apps_dir().is_dir() && l.tmp_dir().is_dir());
        assert_eq!(
            fs::read_to_string(l.profile_path()).unwrap(),
            DEFAULT_PROFILE
        );
        // It is a root now, and only the cacert is left.
        assert!(crate::root::is_root(&l.root));
        let m = missing(&l);
        assert!(m.folders.is_empty() && !m.profile && m.cacert);
    }

    #[test]
    fn a_profile_that_exists_is_never_replaced() {
        let t = TestDir::new("empty-root-keep");
        let l = Layout::new(t.path.join("wb"));
        fs::create_dir_all(l.root.join(r"etc\php")).unwrap();
        fs::write(l.profile_path(), "{\"mine\":true}").unwrap();
        ensure_structure(&l).unwrap();
        assert_eq!(
            fs::read_to_string(l.profile_path()).unwrap(),
            "{\"mine\":true}"
        );
    }

    #[test]
    fn the_embedded_profile_is_the_one_of_the_repository_and_reads() {
        assert_eq!(DEFAULT_PROFILE, crate::testing::REPO_PROFILE);
        assert!(!DEFAULT_PROFILE.contains('\r'));
        let t = TestDir::new("empty-root-load");
        let l = Layout::new(t.path.join("wb"));
        ensure_structure(&l).unwrap();
        assert!(crate::php::profile::load(&l.profile_path()).is_ok());
    }

    #[test]
    fn the_cacert_is_downloaded_checked_and_kept() {
        let t = TestDir::new("empty-root-cacert");
        let l = Layout::new(t.path.join("wb"));
        ensure_structure(&l).unwrap();
        let net = t.path.join("net");
        fs::create_dir_all(net.join("ca")).unwrap();
        let pem = b"-----BEGIN CERTIFICATE-----\nfake\n-----END CERTIFICATE-----\n";
        fs::write(net.join(r"ca\cacert.pem"), pem).unwrap();
        let sum = sha256_file(&net.join(r"ca\cacert.pem")).unwrap();
        fs::write(
            net.join(r"ca\cacert.pem.sha256"),
            format!("{sum}  cacert.pem\n"),
        )
        .unwrap();
        let f = DirFetcher { dir: net.clone() };
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        let got = fetch_cacert(&l, &tools(&f, &trash)).unwrap().unwrap();
        assert_eq!(got.sha256, sum);
        assert_eq!(fs::read(l.cacert_path()).unwrap(), pem);
        // A second call does nothing.
        assert!(fetch_cacert(&l, &tools(&f, &trash)).unwrap().is_none());
    }

    #[test]
    fn a_wrong_checksum_leaves_no_cacert() {
        let t = TestDir::new("empty-root-cacert-bad");
        let l = Layout::new(t.path.join("wb"));
        ensure_structure(&l).unwrap();
        let net = t.path.join("net");
        fs::create_dir_all(net.join("ca")).unwrap();
        fs::write(net.join(r"ca\cacert.pem"), b"tampered").unwrap();
        fs::write(
            net.join(r"ca\cacert.pem.sha256"),
            format!("{}  cacert.pem\n", "0".repeat(64)),
        )
        .unwrap();
        let f = DirFetcher { dir: net };
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        assert!(fetch_cacert(&l, &tools(&f, &trash)).is_err());
        assert!(!l.cacert_path().exists());
    }

    #[test]
    fn the_checksum_line_is_read_strictly() {
        let h = "a".repeat(64);
        assert_eq!(
            parse_sha256_line(&format!("{h}  cacert.pem\n")),
            Some(h.clone())
        );
        assert_eq!(parse_sha256_line(&h.to_uppercase()), Some(h));
        assert_eq!(parse_sha256_line("not a hash"), None);
        assert_eq!(parse_sha256_line(""), None);
    }
}

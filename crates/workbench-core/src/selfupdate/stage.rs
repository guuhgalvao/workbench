//! The download of a release and its checks, in `tmp\staging\self-update-<v>`.
//!
//! 1. the zip by the `SHA256SUMS` of the release (`SHA256SUMS` itself by the
//!    digest GitHub records, when there is one);
//! 2. each executable of the zip equal to the loose one of the same list;
//! 3. `Workbench.exe`, without running it: its `ProductName` and the numbers
//!    of its version;
//! 4. the Authenticode signature: a signed build only takes one of the same
//!    publisher; an unsigned one takes an unsigned one or the publisher.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{APP, AppVersion, CLI, FILES, PUBLISHER, Release, SUMS, refused};
use crate::error::{Error, Result};
use crate::install::archive;
use crate::install::download::{
    Expect, Stage, Tools, fetch_verified, is_sha256, sha256_file, write_replace,
};
use crate::layout::Layout;
use crate::platform::exec::Runner;

/// `SHA256SUMS` is a few lines.
const SUMS_MAX: usize = 64 * 1024;

/// A release on disk, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub version: AppVersion,
    /// The folder with the new files, laid out as in a root.
    pub dir: PathBuf,
    /// The path in the root and the SHA-256 of each.
    pub files: Vec<(String, String)>,
}

/// `tmp\staging\self-update-<v>`.
pub fn staged_dir(layout: &Layout, v: &AppVersion) -> PathBuf {
    layout.staging_dir().join(format!("self-update-{v}"))
}

/// `data\downloads\workbench\workbench-<v>.zip`: where the download resumes.
pub fn package_path(layout: &Layout, v: &AppVersion) -> PathBuf {
    layout
        .downloads_dir()
        .join("workbench")
        .join(format!("workbench-{v}.zip"))
}

/// The lines `<sha256>  <name>` of `SHA256SUMS`.
pub(super) fn parse_sums(text: &str) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let Some((sha, name)) = line.split_once("  ").filter(|(s, _)| is_sha256(s)) else {
            return refused(format!("{SUMS}: a line that is not a checksum"));
        };
        let name = name.trim().trim_start_matches('*').to_string();
        if out.insert(name.clone(), sha.to_ascii_lowercase()).is_some() {
            return refused(format!("{SUMS}: {name} is there twice"));
        }
    }
    Ok(out)
}

fn sum<'a>(sums: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    match sums.get(name) {
        Some(s) => Ok(s),
        None => refused(format!("{SUMS} has no checksum of {name}")),
    }
}

/// The signature of the new build against the one in use.
pub fn check_publisher(current: Option<&str>, new: Option<&str>, what: &str) -> Result<()> {
    match new {
        Some(PUBLISHER) => Ok(()),
        None if current != Some(PUBLISHER) => Ok(()),
        None => refused(format!(
            "{what} is not signed, and this Workbench is (by {PUBLISHER})"
        )),
        Some(other) => refused(format!(
            "{what} is signed by {other}, and not by {PUBLISHER}"
        )),
    }
}

/// Downloads and checks `release`. Nothing of the root changes.
pub fn prepare(
    layout: &Layout,
    tools: &Tools<'_>,
    runner: &dyn Runner,
    release: &Release,
    signer: Option<&str>,
) -> Result<Staged> {
    let v = &release.version;
    tools.progress.report(Stage::Resolving);
    let text = tools.fetcher.text(&release.url(SUMS))?;
    if text.len() > SUMS_MAX {
        return refused(format!("{SUMS} is too big"));
    }
    if let Some(want) = &release.sums_sha256
        && crate::util::hex(&Sha256::digest(text.as_bytes())) != *want
    {
        return refused(format!("{SUMS} is not the one GitHub recorded"));
    }
    let sums = parse_sums(&text)?;
    let name = release.zip_name();
    let zip = package_path(layout, v);
    fetch_verified(
        layout,
        tools,
        &release.url(&name),
        &zip,
        &Expect::Sha256 {
            sha256: sum(&sums, &name)?.to_string(),
            source: SUMS.into(),
        },
    )?;

    let dir = staged_dir(layout, v);
    if dir.exists() {
        tools.trash.trash(&dir)?;
    }
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    archive::extract_filtered(&zip, &dir, tools, false, &|rel| !known(rel))?;
    write_replace(&dir.join(SUMS), text.as_bytes())?;
    tools.progress.report(Stage::Checking);
    check_staged(layout, runner, v, signer)
}

fn known(rel: &Path) -> bool {
    FILES.iter().any(|f| {
        Path::new(f)
            .as_os_str()
            .eq_ignore_ascii_case(rel.as_os_str())
    })
}

/// Checks what is staged again, from its files: what [`prepare`] left may
/// have been there for a while.
pub fn check_staged(
    layout: &Layout,
    runner: &dyn Runner,
    v: &AppVersion,
    signer: Option<&str>,
) -> Result<Staged> {
    let dir = staged_dir(layout, v);
    let sums_path = dir.join(SUMS);
    let sums = parse_sums(&fs::read_to_string(&sums_path).map_err(|e| Error::io(&sums_path, e))?)?;
    let mut files = Vec::new();
    for rel in FILES {
        let path = dir.join(rel);
        let name = rel.rsplit('\\').next().unwrap_or(rel);
        let exe = rel == APP || rel == CLI;
        if !path.is_file() {
            if exe {
                return refused(format!("{rel} is not in the zip of the release"));
            }
            continue;
        }
        let sha = sha256_file(&path)?;
        // LICENSE.txt is not a file of the release: the zip answers for it.
        if (exe || sums.contains_key(name)) && sum(&sums, name)? != sha {
            return refused(format!("{rel} of the zip is not the {name} of the release"));
        }
        files.push((rel.to_string(), sha));
    }
    let app = dir.join(APP);
    match runner.product_name(&app)?.as_deref() {
        Some("Workbench") => {}
        other => {
            return refused(format!(
                "{APP} is not a Workbench (its product is {})",
                other.unwrap_or("not set")
            ));
        }
    }
    let found = runner.file_version(&app)?.map(|(a, b, c, _)| (a, b, c));
    if found != Some((v.major, v.minor, v.patch)) {
        return refused(format!(
            "{APP} says it is {}, and the release is {v}",
            found.map_or("no version".into(), |(a, b, c)| format!("{a}.{b}.{c}"))
        ));
    }
    for rel in [APP, CLI] {
        check_publisher(signer, runner.signer(&dir.join(rel))?.as_deref(), rel)?;
    }
    Ok(Staged {
        version: v.clone(),
        dir,
        files,
    })
}

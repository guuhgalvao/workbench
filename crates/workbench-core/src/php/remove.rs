//! Removing a PHP build, always to the Recycle Bin. The active one stays
//! while there is another to switch to; the only one goes, with `current`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::install::download::Trash;
use crate::layout::Layout;
use crate::php::discovery::{self, Discovery, PhpInstall};
use crate::php::{self, Active};
use crate::platform::junction::{self, LinkState};

/// One installed build for a query that must not be ambiguous: an exact
/// folder name, or a version that matches a single build.
pub fn resolve_one<'a>(found: &'a Discovery, query: &str) -> Result<&'a PhpInstall> {
    let q = query.trim();
    if let Some(i) = found
        .installs
        .iter()
        .find(|i| i.name.eq_ignore_ascii_case(q))
    {
        return Ok(i);
    }
    let m: Vec<&PhpInstall> = found
        .installs
        .iter()
        .filter(|i| i.build.version.matches(q))
        .collect();
    match m[..] {
        [one] => Ok(one),
        [] => found.resolve(q),
        _ => Err(Error::AmbiguousVersion {
            query: q.to_string(),
            candidates: m.iter().map(|i| i.name.clone()).collect(),
        }),
    }
}

/// What [`apply_remove`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovePlan {
    pub name: String,
    pub dir: PathBuf,
    pub version: String,
    /// Total size of the files.
    pub bytes: u64,
    pub files: u64,
    /// It is the only build left.
    pub only_build: bool,
    /// The downloaded package of the version, in `data\downloads` (0: none).
    pub package_bytes: u64,
    /// The last PHP, with a Composer installed: it stops working.
    pub needed_by_composer: bool,
}

/// Size and file count of a folder (links are counted, not followed).
pub fn dir_size(dir: &Path) -> (u64, u64) {
    let (mut bytes, mut files) = (0, 0);
    let Ok(rd) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for e in rd.flatten() {
        let Ok(m) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        if m.is_dir() && !crate::platform::junction::is_reparse_point(&e.path()) {
            let (b, f) = dir_size(&e.path());
            bytes += b;
            files += f;
        } else {
            bytes += m.len();
            files += 1;
        }
    }
    (bytes, files)
}

fn refuse_active(layout: &Layout, found: &Discovery, i: &PhpInstall) -> Result<()> {
    if found.installs.len() == 1 {
        return Ok(());
    }
    if let Active::Build { install } = php::active(layout, found)?
        && install.name.eq_ignore_ascii_case(&i.name)
    {
        return Err(Error::ActiveBuild {
            name: i.name.clone(),
        });
    }
    Ok(())
}

/// A build with a `php-cgi.exe` running stays.
fn refuse_running(i: &PhpInstall) -> Result<()> {
    let pids = crate::platform::winproc::running_under(&i.dir, &["php-cgi.exe"]);
    if pids.is_empty() {
        return Ok(());
    }
    Err(Error::InUse {
        name: i.name.clone(),
        pids: pids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        hint: "it serves sites: stop Nginx first (wb service stop nginx)",
    })
}

/// Plans the removal of an installed build. Refuses the active one while
/// there is another.
pub fn plan_remove(layout: &Layout, query: &str) -> Result<RemovePlan> {
    let found = discovery::discover(layout)?;
    let i = resolve_one(&found, query)?;
    refuse_active(layout, &found, i)?;
    let (bytes, files) = dir_size(&i.dir);
    Ok(RemovePlan {
        name: i.name.clone(),
        dir: i.dir.clone(),
        version: i.build.version.to_string(),
        bytes,
        files,
        only_build: found.installs.len() == 1,
        needed_by_composer: found.installs.len() == 1
            && crate::tools::composer::phar(layout).is_some(),
        package_bytes: crate::tools::packages::size(layout, "php", &i.name),
    })
}

/// Sends the build of `plan` to the Recycle Bin, after checking again that
/// it may go.
pub fn apply_remove(layout: &Layout, plan: &RemovePlan, trash: &dyn Trash) -> Result<()> {
    let found = discovery::discover(layout)?;
    let i = found
        .installs
        .iter()
        .find(|i| i.name.eq_ignore_ascii_case(&plan.name))
        .ok_or_else(|| Error::TargetMissing {
            path: plan.dir.clone(),
        })?;
    refuse_active(layout, &found, i)?;
    refuse_running(i)?;
    // Without a build left, `current` goes first: the junction only (a link,
    // never the folder it points to).
    let link = layout.current_link();
    let mut unlinked = None;
    if found.installs.len() == 1 && junction::is_reparse_point(&link) {
        if let LinkState::Junction(t) | LinkState::Dangling(t) = junction::read(&link)? {
            unlinked = Some(t);
        }
        fs::remove_dir(&link).map_err(|e| Error::io(&link, e))?;
    }
    let trashed = trash.trash(&i.dir).and_then(|()| {
        if !i.dir.exists() {
            return Ok(());
        }
        Err(Error::Trash {
            path: i.dir.clone(),
            message: "the folder is still there (in use?)".into(),
        })
    });
    if let Err(e) = trashed {
        if let Some(target) = unlinked {
            // The build stayed: so does `current`.
            let _ = junction::ensure(&link, &target);
        }
        return Err(e);
    }
    // The override of the build goes with it. If that fails, the build is
    // still removed; the Diagnostics lists the file as an orphan.
    let _ = crate::php::overrides::trash_for(layout, &i.name, trash);
    Ok(())
}

#[cfg(test)]
mod tests;

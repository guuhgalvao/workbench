//! Moving the loose `bin\composer\composer.phar` of phase 1 into a version
//! folder (`composer-<v>`), with the `current` junction and the fixed
//! launchers. Nothing is downloaded (the checksum is read, a few bytes) and
//! nothing is deleted: the old launchers go to `data\backup\<ts>-composer`
//! with a `moves.json` that [`apply_undo`] reads.

use std::fs;

use serde::{Deserialize, Serialize};

use super::*;
use crate::install::current;
use crate::install::download::{ManifestEntry, sha256_file, update_manifest, write_replace};
use crate::platform::winapi;

/// What [`apply_migrate`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigratePlan {
    /// The loose `bin\composer\composer.phar`.
    pub phar: PathBuf,
    /// What it says it is (`composer.phar --version`).
    pub version: String,
    /// Its SHA-256, equal to the one the site publishes for that version.
    pub sha256: String,
    /// `bin\composer\composer-<v>`.
    pub dest: PathBuf,
    /// The launchers that exist and will be replaced (saved first).
    pub launchers: Vec<PathBuf>,
    /// `data\backup\<ts>-composer` (made when applied).
    pub backup: PathBuf,
}

/// What [`apply_migrate`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrateOutcome {
    pub version: String,
    pub dir: PathBuf,
    pub backup: PathBuf,
    pub launchers_written: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Moves {
    /// `composer-<v>\composer.phar`, moved from `bin\composer\composer.phar`.
    phar_from: PathBuf,
    phar_to: PathBuf,
    /// The folder created for it.
    dir: PathBuf,
    /// The launchers copied to the backup folder (name only).
    launchers: Vec<String>,
}

/// Plans the migration. `Ok(None)` when there is no loose phar, or a
/// version is already installed (nothing to move).
pub fn plan_migrate(
    layout: &Layout,
    runner: &dyn Runner,
    fetcher: &dyn Fetcher,
) -> Result<Option<MigratePlan>> {
    let phar = legacy_phar(layout);
    if !phar.is_file() {
        return Ok(None);
    }
    let Some((Some(v), _)) = run_version(runner, layout, &phar)? else {
        return Err(Error::BadData {
            what: phar.display().to_string(),
            message: "could not read its version: it needs an active PHP (wb php use <v>)".into(),
        });
    };
    let sha256 = sha256_file(&phar)?;
    let published = published_sha256(fetcher, &v)?;
    if sha256 != published {
        return Err(Error::BadData {
            what: phar.display().to_string(),
            message: format!(
                "its SHA-256 is not the one getcomposer.org publishes for {v} (it was changed); install a verified version with: wb composer install {v}"
            ),
        });
    }
    let dest = Tool::Composer
        .dir(layout)
        .join(Tool::Composer.folder_name(&v));
    if dest.exists() {
        return Err(Error::AlreadyInstalled {
            name: Tool::Composer.folder_name(&v),
        });
    }
    let launchers = launcher_files(layout)
        .into_iter()
        .map(|(p, _)| p)
        .filter(|p| p.is_file())
        .collect();
    Ok(Some(MigratePlan {
        phar,
        version: v.to_string(),
        sha256,
        dest,
        launchers,
        backup: layout.new_backup_dir("composer"),
    }))
}

/// Does what [`plan_migrate`] said. A phar in use (a running `composer`)
/// cannot be moved and is reported.
pub fn apply_migrate(layout: &Layout, plan: &MigratePlan) -> Result<MigrateOutcome> {
    if !plan.phar.is_file() {
        return Err(Error::TargetMissing {
            path: plan.phar.clone(),
        });
    }
    if plan.dest.exists() {
        return Err(Error::AlreadyInstalled {
            name: plan.dest.display().to_string(),
        });
    }
    if sha256_file(&plan.phar)? != plan.sha256 {
        return Err(Error::FileChanged {
            path: plan.phar.clone(),
        });
    }
    // The launchers first: the backup holds what existed before anything moves.
    fs::create_dir_all(&plan.backup).map_err(|e| Error::io(&plan.backup, e))?;
    let mut saved = Vec::new();
    for l in &plan.launchers {
        let name = l.file_name().expect("launcher name");
        let to = plan.backup.join(name);
        fs::copy(l, &to).map_err(|e| Error::io(&to, e))?;
        saved.push(name.to_string_lossy().into_owned());
    }
    let to = plan.dest.join(SPEC.exe);
    fs::create_dir_all(&plan.dest).map_err(|e| Error::io(&plan.dest, e))?;
    let moves = Moves {
        phar_from: plan.phar.clone(),
        phar_to: to.clone(),
        dir: plan.dest.clone(),
        launchers: saved,
    };
    let json = serde_json::to_string_pretty(&moves).expect("serializable");
    write_replace(&plan.backup.join("moves.json"), json.as_bytes())?;
    if let Err(e) = fs::rename(&plan.phar, &to) {
        let _ = fs::remove_dir(&plan.dest);
        return Err(Error::io(&plan.phar, e));
    }
    let key = format!("composer/{}/composer.phar", plan.version);
    let entry = ManifestEntry {
        url: format!(
            "https://getcomposer.org/download/{}/composer.phar",
            plan.version
        ),
        sha256: plan.sha256.clone(),
        size: fs::metadata(&to).map_err(|e| Error::io(&to, e))?.len(),
        source: format!("{SOURCE} (migrated from bin\\composer\\composer.phar)"),
        recorded_at: winapi::local_iso(),
    };
    update_manifest(layout, |m| {
        m.files.insert(key, entry);
    })?;
    current::switch(&Tool::Composer.current_link(layout), &plan.dest)?;
    let launchers_written = ensure_launchers(layout)?;
    Ok(MigrateOutcome {
        version: plan.version.clone(),
        dir: plan.dest.clone(),
        backup: plan.backup.clone(),
        launchers_written,
    })
}

/// What [`apply_undo`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoPlan {
    pub backup: PathBuf,
    pub phar_from: PathBuf,
    pub phar_to: PathBuf,
    pub launchers: Vec<String>,
}

fn read_moves(backup: &Path) -> Result<Moves> {
    let path = backup.join("moves.json");
    let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| Error::Json { path, source: e })
}

/// Plans the return to the state before the migration.
pub fn plan_undo(backup: &Path) -> Result<UndoPlan> {
    let m = read_moves(backup)?;
    Ok(UndoPlan {
        backup: backup.to_path_buf(),
        phar_from: m.phar_to,
        phar_to: m.phar_from,
        launchers: m.launchers,
    })
}

/// Puts the phar back where it was, restores the launchers and unlinks
/// `current` (only when it points at the folder the migration made). The
/// folder is removed only when it is empty again. The manifest entry stays.
pub fn apply_undo(layout: &Layout, plan: &UndoPlan) -> Result<()> {
    let m = read_moves(&plan.backup)?;
    if m.phar_from.exists() {
        return Err(Error::AlreadyInstalled {
            name: m.phar_from.display().to_string(),
        });
    }
    if !m.phar_to.is_file() {
        return Err(Error::TargetMissing { path: m.phar_to });
    }
    let link = Tool::Composer.current_link(layout);
    let points_here = matches!(
        crate::platform::junction::read(&link)?,
        crate::platform::junction::LinkState::Junction(t)
            if crate::platform::pathvar::normalize(&t.to_string_lossy())
                == crate::platform::pathvar::normalize(&m.dir.to_string_lossy())
    );
    if points_here {
        fs::remove_dir(&link).map_err(|e| Error::io(&link, e))?;
    }
    fs::rename(&m.phar_to, &m.phar_from).map_err(|e| Error::io(&m.phar_to, e))?;
    let _ = fs::remove_dir(&m.dir);
    for (path, _) in launcher_files(layout) {
        let name = path
            .file_name()
            .expect("launcher name")
            .to_string_lossy()
            .into_owned();
        if m.launchers.contains(&name) {
            // What was there before the migration.
            let from = plan.backup.join(&name);
            let bytes = fs::read(&from).map_err(|e| Error::io(&from, e))?;
            write_replace(&path, &bytes)?;
        } else if path.is_file() && fs::read_to_string(&path).is_ok_and(|t| t.contains(MARKER)) {
            // Ours, and there was none before: set aside, not deleted.
            let to = plan.backup.join(format!("undone-{name}"));
            fs::rename(&path, &to).map_err(|e| Error::io(&path, e))?;
        }
    }
    Ok(())
}

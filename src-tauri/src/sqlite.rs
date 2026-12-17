//! The SQLite files of the projects, in the screen "Bancos" (phase 21): the
//! list (only the headers are read), and the backup, export, import, empty
//! and delete, in the queue.
//!
//! The window only names a file of the list: each command and each job looks
//! for it there again.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::Layout;
use workbench_core::db::sqlite::{self, RealShell, SqliteFile};
use workbench_core::install::download::{Progress, RecycleBin, Stage};
use workbench_core::tools;

use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, JobOutcome, Work};
use crate::picker::{self, Pick};
use crate::services::{blocking, err};
use crate::state::AppState;
use crate::tr;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SqliteView {
    /// The `sqlite3` of Workbench: without it, only the list and the delete
    /// without a backup work.
    installed: bool,
    files: Vec<SqliteFile>,
    backup_dir: String,
    backups: usize,
    last_backup: Option<String>,
}

#[tauri::command]
pub async fn get_sqlite_files(state: State<'_, AppState>) -> Result<SqliteView, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let dir = layout.backup_dir().join("sqlite");
        // The names start with the time: the last one is the newest.
        let mut backups: Vec<String> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        backups.sort();
        Ok(SqliteView {
            installed: tools::sqlite::exe(&layout).map_err(err)?.is_some(),
            files: sqlite::list(&layout).map_err(err)?,
            backup_dir: dir.display().to_string(),
            backups: backups.len(),
            last_backup: backups.pop(),
        })
    })
    .await
}

/// Opens `data\backup\sqlite`.
#[tauri::command]
pub fn open_sqlite_backups(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.layout.backup_dir().join("sqlite");
    if !dir.is_dir() {
        return Err(i18n::t().errors.folder_not_found.clone());
    }
    crate::actions::open_folder(&dir)
}

/// A `.sql` to import.
#[tauri::command]
pub async fn pick_sqlite_sql_file(app: AppHandle) -> Result<Option<String>, String> {
    let owner = picker::owner(&app);
    blocking(move || {
        Ok(picker::pick(
            owner,
            i18n::t().pickers.import_title.clone(),
            Pick::Open(vec![
                ("SQL".into(), "*.sql".into()),
                (i18n::t().pickers.all_files.clone(), "*.*".into()),
            ]),
        )
        .map(|p| p.display().to_string()))
    })
    .await
}

fn find(layout: &Layout, path: &Path) -> workbench_core::Result<SqliteFile> {
    sqlite::find(layout, &path.display().to_string(), &layout.root)
}

/// Looks for the file of the list and queues what `work` makes of it
/// (its path and how the queue names it).
async fn push(
    app: AppHandle,
    path: String,
    work: impl FnOnce(PathBuf, String) -> Work,
) -> Result<Job, String> {
    let state = app.state::<AppState>();
    let layout = state.layout.clone();
    let file = blocking(move || find(&layout, Path::new(&path)).map_err(err)).await?;
    let label = format!("{}\\{}", file.project, file.relative);
    let job = state.jobs.push(work(file.path, label))?;
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
    Ok(job)
}

#[tauri::command]
pub async fn start_sqlite_backup(app: AppHandle, path: String) -> Result<Job, String> {
    push(app, path, |path, label| Work::SqliteBackup { path, label }).await
}

#[tauri::command]
pub async fn start_sqlite_export(
    app: AppHandle,
    path: String,
    file: String,
) -> Result<Job, String> {
    let file = PathBuf::from(file);
    push(app, path, |path, label| Work::SqliteExport {
        path,
        label,
        file,
    })
    .await
}

#[tauri::command]
pub async fn start_sqlite_import(
    app: AppHandle,
    path: String,
    file: String,
    backup: bool,
) -> Result<Job, String> {
    let file = PathBuf::from(file);
    if !file.is_file() {
        return Err(tr!(i18n::t().errors.not_a_file, path = file.display()));
    }
    push(app, path, |path, label| Work::SqliteImport {
        path,
        label,
        file,
        backup,
    })
    .await
}

/// The file to the Recycle Bin (`drop`), or an empty database in its place,
/// after a backup of it unless `backup` is off.
#[tauri::command]
pub async fn start_sqlite_wipe(
    app: AppHandle,
    path: String,
    drop: bool,
    backup: bool,
) -> Result<Job, String> {
    push(app, path, |path, label| Work::SqliteWipe {
        path,
        label,
        drop,
        backup,
    })
    .await
}

/// Runs a job of the SQLite files (on the second thread of the queue).
pub fn run_job(
    app: &AppHandle,
    work: &Work,
    progress: &dyn Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let layout = &state.layout;
    let report = |what: &str| {
        progress.report(Stage::Transferring {
            what: what.to_string(),
            done: 0,
            total: None,
        })
    };
    let changed = |c: sqlite::Changed| JobOutcome {
        db_file: c.backup.map(|b| b.display().to_string()),
        db_messages: c
            .left
            .map(|d| vec![tr!(i18n::t().jobs.sqlite_left, folder = d.display())])
            .unwrap_or_default(),
        ..JobOutcome::default()
    };
    match work {
        Work::SqliteBackup { path, label } => {
            report(label);
            let b = sqlite::backup(layout, &RealShell::new(layout)?, &find(layout, path)?)?;
            Ok(JobOutcome {
                db_bytes: Some(b.size),
                db_file: Some(b.file.display().to_string()),
                ..JobOutcome::default()
            })
        }
        Work::SqliteExport { path, label, file } => {
            report(label);
            let bytes = sqlite::export(&RealShell::new(layout)?, &find(layout, path)?, file)?;
            Ok(JobOutcome {
                db_bytes: Some(bytes),
                db_file: Some(file.display().to_string()),
                ..JobOutcome::default()
            })
        }
        Work::SqliteImport {
            path,
            label,
            file,
            backup,
        } => {
            report(label);
            let shell = RealShell::new(layout)?;
            let f = find(layout, path)?;
            sqlite::import(layout, &shell, &f, file, *backup, &RecycleBin).map(changed)
        }
        Work::SqliteWipe {
            path,
            label,
            drop,
            backup,
        } => {
            report(label);
            let f = find(layout, path)?;
            if *drop {
                // Deleting needs sqlite3 only for the backup.
                let shell = if *backup {
                    Some(RealShell::new(layout)?)
                } else {
                    None
                };
                let shell = shell.as_ref().map(|s| s as &dyn sqlite::Shell);
                sqlite::delete(layout, shell, &f, &RecycleBin).map(changed)
            } else {
                let shell = RealShell::new(layout)?;
                sqlite::empty(layout, &shell, &f, *backup, &RecycleBin).map(changed)
            }
        }
        _ => Err(workbench_core::Error::Service {
            name: i18n::t().errors.databases.clone(),
            message: "not a job of the screen Bancos".into(),
        }),
    }
}

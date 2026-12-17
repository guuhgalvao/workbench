//! The screen PostgreSQL (phase 12): the cluster, the port, the password
//! of `postgres`, the backups and the migrations of another server.
//!
//! The migration itself is run by the user in their console
//! (`wb postgres migrate dump|restore`), as decided in the plan; the
//! screen shows the folders of `data\backup\postgresql\<ts>-migrate` and
//! their comparison, and opens that terminal.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, State};
use workbench_core::db::postgres_client::{self as pgc, Client};
use workbench_core::db::postgres_data::{self, SUPERUSER};
use workbench_core::install::download::{DirFetcher, NoProgress, RecycleBin, Tools};
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::{self, Password, Secret};
use workbench_core::services::{self, ExternalService, WorkbenchServices};
use workbench_core::tools::postgres;

use crate::actions;
use crate::i18n;
use crate::services::{BackupView, blocking, err};
use crate::state::AppState;
use crate::tray;

/// Refuses while the PostgreSQL of Workbench runs.
pub fn refuse_while_running(state: &AppState) -> Result<(), String> {
    if state
        .supervisor
        .get()
        .is_some_and(|s| s.status_of("postgresql").state.is_active())
    {
        return Err(i18n::t().errors.pg_running.clone());
    }
    Ok(())
}

fn running(state: &AppState) -> bool {
    state
        .supervisor
        .get()
        .is_some_and(|s| s.status_of("postgresql").state.is_active())
}

/// A migration folder (`<ts>-migrate`): its source and whether it was
/// restored and compared.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationView {
    pub name: String,
    pub dir: String,
    pub source: Option<String>,
    pub databases: Vec<String>,
    pub restored: bool,
    /// `None` until restored; then the differences of the comparison.
    pub differences: Option<Vec<String>>,
    pub notes: Vec<String>,
    pub tables: usize,
    pub rows: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostgresInfo {
    pub version: Option<String>,
    pub major: Option<u32>,
    /// The PostGIS of the active version (`3.7.0`), if any.
    pub postgis: Option<String>,
    pub cluster: Option<String>,
    pub cluster_exists: bool,
    pub port: u16,
    pub log: String,
    pub password_remembered: bool,
    pub running: bool,
    /// The PostgreSQL services of Windows (the PG 17 of before).
    pub windows: Vec<ExternalService>,
    pub backups: Vec<BackupView>,
    pub migrations: Vec<MigrationView>,
    pub default_locale: String,
}

fn backup_view(dir: &Path) -> BackupView {
    let files: Vec<_> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().collect())
        .unwrap_or_default();
    BackupView {
        name: dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        files: files.len(),
        bytes: files
            .iter()
            .filter_map(|f| f.metadata().ok())
            .map(|m| m.len())
            .sum(),
        has_inventory: dir.join("inventory.json").is_file()
            || dir.join(r"before\inventory.json").is_file(),
        dir: dir.display().to_string(),
    }
}

fn migration_view(dir: &Path) -> MigrationView {
    let set = pgc::load_set(dir).ok();
    let before = pgc::load_inventory(&dir.join("before")).ok();
    let after = pgc::load_inventory(&dir.join("after")).ok();
    let (mut differences, mut notes, mut tables, mut rows) = (None, Vec::new(), 0, 0);
    if let Some(b) = &before {
        tables = b.table_count();
        rows = b.row_count();
        if let Some(a) = &after {
            let mut a = a.clone();
            a.databases
                .retain(|x| b.databases.iter().any(|y| y.name == x.name));
            let c = pgc::expected_on_restore(pgc::compare(b, &a), SUPERUSER);
            differences = Some(c.differences);
            notes = c.notes;
        }
    }
    MigrationView {
        name: dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        dir: dir.display().to_string(),
        source: set.as_ref().map(|s| s.source.clone()),
        databases: set
            .map(|s| s.dumps.into_iter().map(|d| d.database).collect())
            .unwrap_or_default(),
        restored: after.is_some(),
        differences,
        notes,
        tables,
        rows,
    }
}

#[tauri::command]
pub async fn get_postgres_info(state: State<'_, AppState>) -> Result<PostgresInfo, String> {
    let layout = state.layout.clone();
    let is_running = running(&state);
    blocking(move || {
        let active = postgres_data::active_install(&layout).ok();
        let major = active.as_ref().map(|i| i.version.major);
        let cluster = major.map(|m| layout.postgres_data_dir(m));
        let (mut backups, mut migrations) = (Vec::new(), Vec::new());
        for dir in pgc::list_backups(&layout) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.contains("-migrate") {
                migrations.push(migration_view(&dir));
            } else {
                backups.push(backup_view(&dir));
            }
        }
        Ok(PostgresInfo {
            postgis: active
                .as_ref()
                .and_then(|i| workbench_core::tools::postgis::installed(&i.dir)),
            version: active.as_ref().map(|i| i.version.to_string()),
            major,
            cluster_exists: cluster
                .as_ref()
                .is_some_and(|c| postgres::data_major(c).is_some()),
            cluster: cluster.map(|c| c.display().to_string()),
            port: WorkbenchServices::new(layout.clone()).postgres_port(),
            log: layout
                .logs_dir()
                .join("postgresql.log")
                .display()
                .to_string(),
            password_remembered: secret::is_remembered_for(&layout, Secret::Postgres),
            running: is_running,
            windows: services::windows_postgres(),
            backups,
            migrations,
            default_locale: postgres_data::DEFAULT_LOCALE.into(),
        })
    })
    .await
}

/// Creates the cluster with the password typed on the screen.
#[tauri::command]
pub async fn apply_postgres_init(
    app: AppHandle,
    state: State<'_, AppState>,
    password: String,
    remember: bool,
    locale: Option<String>,
) -> Result<String, String> {
    refuse_while_running(&state)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = Password::new(password);
        workbench_core::db::scram::check_password(pw.as_str()).map_err(err)?;
        let plan = postgres_data::plan_init(&layout, locale.as_deref()).map_err(err)?;
        let fetcher = DirFetcher {
            dir: layout.tmp_dir(),
        };
        let tools = Tools {
            fetcher: &fetcher,
            trash: &RecycleBin,
            progress: &NoProgress,
        };
        let dir =
            postgres_data::apply_init(&layout, &plan, &pw, &tools, &RealRunner).map_err(err)?;
        if remember {
            secret::remember_for(&layout, Secret::Postgres, &pw).map_err(err)?;
        }
        tray::refresh(&app);
        Ok(dir.display().to_string())
    })
    .await
}

/// Downloads (checked by the published MD5) and installs the newest
/// PostGIS bundle into the active version; only with the server stopped.
#[tauri::command]
pub async fn install_postgis(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    refuse_while_running(&state)?;
    let layout = state.layout.clone();
    blocking(move || {
        let i = postgres_data::active_install(&layout).map_err(err)?;
        let fetcher = workbench_core::install::download::HttpFetcher::new().map_err(err)?;
        let list =
            workbench_core::tools::postgis::available(&fetcher, i.version.major).map_err(err)?;
        let b = list
            .first()
            .cloned()
            .ok_or_else(|| i18n::t().errors.no_postgis.clone())?;
        let tools = Tools {
            fetcher: &fetcher,
            trash: &RecycleBin,
            progress: &NoProgress,
        };
        let r =
            workbench_core::tools::postgis::install(&layout, &tools, &b, &i.dir).map_err(err)?;
        tray::refresh(&app);
        Ok(r.version)
    })
    .await
}

/// The port (`data\settings.json`); the next start uses it.
#[tauri::command]
pub fn set_postgres_port(state: State<'_, AppState>, port: u16) -> Result<(), String> {
    let plan = postgres_data::plan_port(&state.layout, Some(port)).map_err(err)?;
    postgres_data::apply_port(&state.layout, &plan).map_err(err)
}

fn password_or_remembered(
    layout: &workbench_core::Layout,
    password: Option<String>,
) -> Result<Option<Password>, String> {
    match password {
        Some(p) if !p.is_empty() => Ok(Some(Password::new(p))),
        Some(_) => Ok(None),
        None => secret::recall_for(layout, Secret::Postgres).map_err(err),
    }
}

pub(crate) fn client<'a>(layout: &workbench_core::Layout, pw: Option<&'a Password>) -> Client<'a> {
    Client {
        bin: layout.postgres_client_bin(),
        host: "127.0.0.1".into(),
        port: WorkbenchServices::new(layout.clone()).postgres_port(),
        user: SUPERUSER.into(),
        password: pw,
        runner: &RealRunner,
    }
}

/// Checks the password against the running server, then remembers it.
#[tauri::command]
pub async fn postgres_remember_password(
    state: State<'_, AppState>,
    password: String,
) -> Result<(), String> {
    let layout = state.layout.clone();
    blocking(move || {
        let pw = Password::new(password);
        let c = client(&layout, Some(&pw));
        if !pgc::can_connect(&c).map_err(err)? {
            return Err(i18n::t().errors.pg_refused.clone());
        }
        secret::remember_for(&layout, Secret::Postgres, &pw).map_err(err)
    })
    .await
}

#[tauri::command]
pub fn postgres_forget_password(state: State<'_, AppState>) -> Result<bool, String> {
    secret::forget_for(&state.layout, Secret::Postgres).map_err(err)
}

/// `ALTER ROLE postgres` with the SCRAM verifier of the new password.
#[tauri::command]
pub async fn set_postgres_password(
    state: State<'_, AppState>,
    current: Option<String>,
    new: String,
    remember: bool,
) -> Result<(), String> {
    let layout = state.layout.clone();
    blocking(move || {
        let cur = password_or_remembered(&layout, current)?;
        let new = Password::new(new);
        workbench_core::db::scram::check_password(new.as_str()).map_err(err)?;
        let c = client(&layout, cur.as_ref());
        pgc::set_password(&c, SUPERUSER, &new).map_err(err)?;
        if remember {
            secret::remember_for(&layout, Secret::Postgres, &new).map_err(err)?;
        } else {
            secret::forget_for(&layout, Secret::Postgres).map_err(err)?;
        }
        Ok(())
    })
    .await
}

/// The backup of every database (with the roles). `password`: `None` uses
/// the remembered one.
#[tauri::command]
pub async fn postgres_backup(
    state: State<'_, AppState>,
    password: Option<String>,
    remember: bool,
) -> Result<String, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let pw = password_or_remembered(&layout, password)?;
        let c = client(&layout, pw.as_ref());
        let out = pgc::backup(&c, &layout, &[], &|_| {}).map_err(err)?;
        if remember && let Some(p) = &pw {
            secret::remember_for(&layout, Secret::Postgres, p).map_err(err)?;
        }
        Ok(out.dir.display().to_string())
    })
    .await
}

/// A terminal with the clients of PostgreSQL first in the PATH: `psql`
/// connected as postgres (it asks the password itself), or the migration
/// commands to run (`migrate`).
#[tauri::command]
pub fn open_postgres_terminal(state: State<'_, AppState>, migrate: bool) -> Result<(), String> {
    let l = &state.layout;
    let port = WorkbenchServices::new(l.clone()).postgres_port();
    let bin = l.postgres_client_bin();
    let wb = l.wb_dir();
    if migrate {
        return actions::open_terminal_with(
            &[&wb, &bin],
            &i18n::t().terminal.pg_migrate,
            &[
                i18n::t().terminal.pg_step1.clone(),
                "   wb postgres migrate dump --from-port 5432 --apply".to_string(),
                i18n::t().terminal.pg_step2.clone(),
                format!(
                    "   wb postgres migrate restore {} --apply",
                    i18n::t().terminal.pg_step1_folder
                ),
            ],
            "wb postgres status",
            &l.root,
        );
    }
    actions::open_terminal_with(
        &[&bin],
        "PostgreSQL",
        &[i18n::t().terminal.pg_password.clone()],
        &format!("psql -h 127.0.0.1 -p {port} -U {SUPERUSER} -d postgres"),
        &l.root,
    )
}

/// Opens a folder of `data\backup\postgresql` (or the folder itself).
#[tauri::command]
pub fn open_postgres_backups(
    state: State<'_, AppState>,
    dir: Option<String>,
) -> Result<(), String> {
    let base = pgc::backups_dir(&state.layout);
    let target = match dir {
        Some(d) => {
            let p = PathBuf::from(d);
            if !p.starts_with(&base) {
                return Err(i18n::t().errors.outside_pg_backups.clone());
            }
            p
        }
        None => {
            std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
            base
        }
    };
    actions::open_folder(&target)
}

//! The screen "Bancos" (phase 12): the databases of the MySQL and the
//! PostgreSQL of Workbench, a database and a user for a project, import,
//! export and backups (in the queue), the check of the `.env` of the sites.
//!
//! The superuser passwords are the remembered ones (DPAPI) or come from the
//! screen with each call (kept only in the memory of the window). A
//! generated password is returned once, to be shown and copied.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::db::mysql_client;
use workbench_core::db::postgres_client;
use workbench_core::db::{
    self, Admin, CreatePlan, DbInfo, Engine, OtherUser, ProjectCheck, SharedUser,
};
use workbench_core::install::download::{Progress, Stage};
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::{self, Password, Secret};
use workbench_core::services::WorkbenchServices;
use workbench_core::tools::{self, Tool};
use workbench_core::util::textdiff::Hunk;
use workbench_core::{Layout, appsettings, web::sites};

use crate::i18n;
use crate::jobs::{JOBS_CHANGED, Job, JobOutcome, Work};
use crate::picker::{self, Pick};
use crate::services::{BackupView, blocking, err};
use crate::state::AppState;
use crate::tr;

fn secret_of(engine: Engine) -> Secret {
    match engine {
        Engine::Mysql => Secret::MysqlRoot,
        Engine::Postgres => Secret::Postgres,
    }
}

fn service_key(engine: Engine) -> &'static str {
    match engine {
        Engine::Mysql => "mysql",
        Engine::Postgres => "postgresql",
    }
}

fn parse(engine: &str) -> Result<Engine, String> {
    Engine::parse(engine)
        .ok_or_else(|| tr!(i18n::t().errors.bad_engine, engine = format!("{engine:?}")))
}

/// The password given by the screen, else the remembered one.
pub(crate) fn password(
    layout: &Layout,
    engine: Engine,
    given: Option<String>,
) -> Result<Option<Password>, String> {
    match given {
        Some(p) if !p.is_empty() => Ok(Some(Password::new(p))),
        Some(_) => Ok(None),
        None => secret::recall_for(layout, secret_of(engine)).map_err(err),
    }
}

/// Runs `f` connected as the superuser of `engine`.
pub(crate) fn with_admin<T>(
    layout: &Layout,
    engine: Engine,
    pw: Option<&Password>,
    f: impl FnOnce(&Admin<'_>) -> workbench_core::Result<T>,
) -> Result<T, String> {
    let svc = WorkbenchServices::new(layout.clone());
    match engine {
        Engine::Mysql => {
            let c = mysql_client::Client {
                bin: layout.mysql_client_bin(),
                port: svc.mysql_port(),
                user: "root".into(),
                password: pw,
                runner: &RealRunner,
            };
            f(&Admin::Mysql(&c)).map_err(err)
        }
        Engine::Postgres => {
            let c = postgres_client::Client {
                bin: layout.postgres_client_bin(),
                host: "127.0.0.1".into(),
                port: svc.postgres_port(),
                user: "postgres".into(),
                password: pw,
                runner: &RealRunner,
            };
            f(&Admin::Postgres(&c)).map_err(err)
        }
    }
}

// ------------------------------------------------------------------ list

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineView {
    pub engine: Engine,
    pub installed: bool,
    pub running: bool,
    pub port: u16,
    pub password_remembered: bool,
    /// The list needs the password (none remembered, none given).
    pub needs_password: bool,
    pub error: Option<String>,
    pub databases: Vec<DbInfo>,
    /// The user of Workbench on this server (read with the list).
    pub shared_user: Option<SharedUser>,
    /// The other users (of a database, or from before).
    pub other_users: Vec<OtherUser>,
    pub backups: Vec<BackupView>,
    pub backups_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRef {
    pub name: String,
    pub folder: String,
    pub has_env: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabasesView {
    pub mysql: EngineView,
    pub postgresql: EngineView,
    pub projects: Vec<ProjectRef>,
    /// The retention of the Cleanup for the backups.
    pub backup_days: u32,
    /// A user for each new database, instead of the user of Workbench.
    pub user_per_database: bool,
}

fn backups_of(layout: &Layout, engine: Engine) -> (PathBuf, Vec<BackupView>) {
    let (dir, list) = match engine {
        Engine::Mysql => (
            layout.backup_dir().join("mysql"),
            mysql_client::list_backups(layout),
        ),
        Engine::Postgres => (
            postgres_client::backups_dir(layout),
            postgres_client::list_backups(layout),
        ),
    };
    let views = list
        .into_iter()
        .take(10)
        .map(|d| {
            let files: Vec<_> = std::fs::read_dir(&d)
                .map(|rd| rd.flatten().collect())
                .unwrap_or_default();
            BackupView {
                name: d
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                files: files.len(),
                bytes: files
                    .iter()
                    .filter_map(|f| f.metadata().ok())
                    .map(|m| m.len())
                    .sum(),
                has_inventory: d.join("inventory.json").is_file(),
                dir: d.display().to_string(),
            }
        })
        .collect();
    (dir, views)
}

fn engine_view(state: &AppState, engine: Engine, given: Option<String>) -> EngineView {
    let layout = &state.layout;
    let svc = WorkbenchServices::new(layout.clone());
    let tool = match engine {
        Engine::Mysql => Tool::Mysql,
        Engine::Postgres => Tool::Postgres,
    };
    let installed = tools::discover(layout, tool).is_ok_and(|f| !f.installs.is_empty());
    let running = state
        .supervisor
        .get()
        .is_some_and(|s| s.status_of(service_key(engine)).state.is_active());
    let remembered = secret::is_remembered_for(layout, secret_of(engine));
    let (backups_dir, backups) = backups_of(layout, engine);
    let mut v = EngineView {
        engine,
        installed,
        running,
        port: match engine {
            Engine::Mysql => svc.mysql_port(),
            Engine::Postgres => svc.postgres_port(),
        },
        password_remembered: remembered,
        needs_password: false,
        error: None,
        databases: Vec::new(),
        shared_user: None,
        other_users: Vec::new(),
        backups,
        backups_dir: backups_dir.display().to_string(),
    };
    if !installed || !running {
        return v;
    }
    if given.is_none() && !remembered {
        v.needs_password = true;
        return v;
    }
    match password(layout, engine, given).and_then(|pw| {
        with_admin(layout, engine, pw.as_ref(), |a| {
            Ok((
                db::list(a)?,
                db::shared_user(a, layout)?,
                db::other_users(a)?,
            ))
        })
    }) {
        Ok((d, u, o)) => {
            v.databases = d;
            v.shared_user = Some(u);
            v.other_users = o;
        }
        Err(e) => {
            let l = e.to_ascii_lowercase();
            v.needs_password = l.contains("access denied") || l.contains("password");
            v.error = Some(e);
        }
    }
    v
}

#[tauri::command]
pub async fn get_databases(
    app: AppHandle,
    mysql_password: Option<String>,
    postgres_password: Option<String>,
) -> Result<DatabasesView, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let layout = &state.layout;
        let projects = sites::list(layout)
            .map_err(err)?
            .into_iter()
            .map(|s| ProjectRef {
                has_env: s.folder.join(".env").is_file(),
                name: s.name,
                folder: s.folder.display().to_string(),
            })
            .collect();
        let settings = appsettings::load(layout).unwrap_or_default();
        Ok(DatabasesView {
            mysql: engine_view(&state, Engine::Mysql, mysql_password),
            postgresql: engine_view(&state, Engine::Postgres, postgres_password),
            projects,
            backup_days: settings.cleanup.backup_days,
            user_per_database: settings.databases.user_per_database,
        })
    })
    .await
}

/// Checks a password against the running server and, with `remember`,
/// keeps it (DPAPI).
#[tauri::command]
pub async fn unlock_databases(
    state: State<'_, AppState>,
    engine: String,
    password: String,
    remember: bool,
) -> Result<(), String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = Password::new(password);
        with_admin(&layout, engine, Some(&pw), db::list)?;
        if remember {
            secret::remember_for(&layout, secret_of(engine), &pw).map_err(err)?;
        }
        Ok(())
    })
    .await
}

// ------------------------------------------------------------------ create

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateView {
    pub plan: CreatePlan,
    pub env_path: String,
    pub env_exists: bool,
    /// The diff of the `.env` with every secret masked.
    pub env_hunks: Vec<Hunk>,
}

fn per_database(layout: &Layout) -> bool {
    appsettings::load(layout)
        .map(|s| s.databases.user_per_database)
        .unwrap_or(false)
}

/// The project folder given by the screen (none: only the database).
fn project_dir(project: Option<String>) -> Option<PathBuf> {
    project.filter(|p| !p.is_empty()).map(PathBuf::from)
}

#[tauri::command]
pub async fn plan_create_db(
    state: State<'_, AppState>,
    engine: String,
    project: Option<String>,
    name: Option<String>,
    user: Option<String>,
    password: Option<String>,
) -> Result<CreateView, String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = self::password(&layout, engine, password)?;
        let dir = project_dir(project);
        let req = db::CreateRequest {
            project: dir.as_deref(),
            database: name.as_deref(),
            user: user.as_deref(),
            per_database: per_database(&layout),
        };
        let plan = with_admin(&layout, engine, pw.as_ref(), |a| {
            db::plan_create(a, &layout, &req)
        })?;
        let mut view = CreateView {
            env_path: String::new(),
            env_exists: false,
            env_hunks: Vec::new(),
            plan,
        };
        if let Some(dir) = &dir {
            let masked = Password::new("********".into());
            let env = db::plan_env(dir, &db::env_keys(&view.plan, &masked)).map_err(err)?;
            view.env_path = env.path.display().to_string();
            view.env_exists = env.exists;
            view.env_hunks = env.hunks;
        }
        Ok(view)
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOutcome {
    /// The keys of the `.env`, with the generated password (shown once).
    pub keys: Vec<(String, String)>,
    pub env_written: bool,
    pub env_backup: Option<String>,
}

#[tauri::command]
pub async fn apply_create_db(
    state: State<'_, AppState>,
    engine: String,
    project: Option<String>,
    name: Option<String>,
    user: Option<String>,
    write_env: bool,
    password: Option<String>,
) -> Result<CreateOutcome, String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = self::password(&layout, engine, password)?;
        let dir = project_dir(project);
        let req = db::CreateRequest {
            project: dir.as_deref(),
            database: name.as_deref(),
            user: user.as_deref(),
            per_database: per_database(&layout),
        };
        let (plan, made) = with_admin(&layout, engine, pw.as_ref(), |a| {
            let plan = db::plan_create(a, &layout, &req)?;
            let made = db::apply_create(a, &layout, &plan)?;
            Ok((plan, made))
        })?;
        let keys = db::env_keys(&plan, &made);
        let (mut env_written, mut env_backup) = (false, None);
        if write_env && let Some(dir) = &dir {
            let env = db::plan_env(dir, &keys).map_err(err)?;
            env_backup = db::apply_env(&layout, &env)
                .map_err(err)?
                .map(|b| b.display().to_string());
            env_written = true;
        }
        Ok(CreateOutcome {
            keys,
            env_written,
            env_backup,
        })
    })
    .await
}

// ------------------------------------------------------------------ queue

/// The progress of an import or export, to the queue.
struct DbProgress<'a> {
    inner: &'a dyn Progress,
    what: String,
}

impl db::Progress for DbProgress<'_> {
    fn bytes(&self, done: u64, total: Option<u64>) {
        self.inner.report(Stage::Transferring {
            what: self.what.clone(),
            done,
            total,
        });
    }
    fn cancelled(&self) -> bool {
        self.inner.cancelled()
    }
}

/// Runs a job of the screen "Bancos" (on the second thread of the queue).
pub fn run_job(
    app: &AppHandle,
    work: &Work,
    progress: &dyn Progress,
) -> workbench_core::Result<JobOutcome> {
    let state = app.state::<AppState>();
    let layout = &state.layout;
    let to_core = |e: String| workbench_core::Error::Service {
        name: i18n::t().errors.databases.clone(),
        message: e,
    };
    let pw_of = |engine: Engine, given: &Option<String>| {
        password(layout, engine, given.clone()).map_err(to_core)
    };
    match work {
        Work::DbImport {
            engine,
            db,
            file,
            password,
        } => {
            let pw = pw_of(*engine, password)?;
            let p = DbProgress {
                inner: progress,
                what: db.clone(),
            };
            let t = with_admin(layout, *engine, pw.as_ref(), |a| {
                db::import(a, db, file, &p)
            })
            .map_err(to_core)?;
            Ok(JobOutcome {
                db_bytes: Some(t.bytes),
                db_file: Some(t.file.display().to_string()),
                db_messages: t.messages,
                ..JobOutcome::default()
            })
        }
        Work::DbExport {
            engine,
            db,
            file,
            password,
        } => {
            let pw = pw_of(*engine, password)?;
            let p = DbProgress {
                inner: progress,
                what: db.clone(),
            };
            let t = with_admin(layout, *engine, pw.as_ref(), |a| {
                db::export(a, db, file, &p)
            })
            .map_err(to_core)?;
            Ok(JobOutcome {
                db_bytes: Some(t.bytes),
                db_file: Some(t.file.display().to_string()),
                db_messages: t.messages,
                ..JobOutcome::default()
            })
        }
        Work::DbBackup { engine, password } => {
            let pw = pw_of(*engine, password)?;
            let report = |what: &str| {
                progress.report(Stage::Transferring {
                    what: what.to_string(),
                    done: 0,
                    total: None,
                })
            };
            let dir = match engine {
                Engine::Mysql => {
                    let c = mysql_client::Client {
                        bin: layout.mysql_client_bin(),
                        port: WorkbenchServices::new(layout.clone()).mysql_port(),
                        user: "root".into(),
                        password: pw.as_ref(),
                        runner: &RealRunner,
                    };
                    mysql_client::backup(&c, layout, &[], &report)?.dir
                }
                Engine::Postgres => {
                    let c = crate::postgres::client(layout, pw.as_ref());
                    postgres_client::backup(&c, layout, &[], &report)?.dir
                }
            };
            Ok(JobOutcome {
                db_file: Some(dir.display().to_string()),
                ..JobOutcome::default()
            })
        }
        Work::DbWipe {
            engine,
            db,
            drop,
            backup,
            password,
        } => {
            let pw = pw_of(*engine, password)?;
            let report = |what: &str| {
                progress.report(Stage::Transferring {
                    what: what.to_string(),
                    done: 0,
                    total: None,
                })
            };
            let dir = with_admin(layout, *engine, pw.as_ref(), |a| {
                let dir = if *backup {
                    Some(db::backup_one(a, layout, db, &report)?)
                } else {
                    None
                };
                if *drop {
                    db::drop_database(a, db)?;
                } else {
                    db::empty_database(a, db)?;
                }
                Ok(dir)
            })
            .map_err(to_core)?;
            Ok(JobOutcome {
                db_file: dir.map(|d| d.display().to_string()),
                ..JobOutcome::default()
            })
        }
        _ => Err(to_core("not a job of the screen Bancos".into())),
    }
}

fn push(app: &AppHandle, work: Work) -> Result<Job, String> {
    let state = app.state::<AppState>();
    let job = state.jobs.push(work)?;
    let _ = app.emit(JOBS_CHANGED, state.jobs.list());
    Ok(job)
}

#[tauri::command]
pub fn start_db_import(
    app: AppHandle,
    engine: String,
    db: String,
    file: String,
    password: Option<String>,
) -> Result<Job, String> {
    let engine = parse(&engine)?;
    let file = PathBuf::from(file);
    if !file.is_file() {
        return Err(tr!(i18n::t().errors.not_a_file, path = file.display()));
    }
    push(
        &app,
        Work::DbImport {
            engine,
            db,
            file,
            password,
        },
    )
}

#[tauri::command]
pub fn start_db_export(
    app: AppHandle,
    engine: String,
    db: String,
    file: String,
    password: Option<String>,
) -> Result<Job, String> {
    let engine = parse(&engine)?;
    push(
        &app,
        Work::DbExport {
            engine,
            db,
            file: PathBuf::from(file),
            password,
        },
    )
}

#[tauri::command]
pub fn start_db_backup(
    app: AppHandle,
    engine: String,
    password: Option<String>,
) -> Result<Job, String> {
    let engine = parse(&engine)?;
    push(&app, Work::DbBackup { engine, password })
}

/// A database dropped (`drop`) or emptied, in the queue, after a backup of
/// it unless `backup` is off.
#[tauri::command]
pub fn start_db_wipe(
    app: AppHandle,
    engine: String,
    db: String,
    drop: bool,
    backup: bool,
    password: Option<String>,
) -> Result<Job, String> {
    let engine = parse(&engine)?;
    if db::is_system_database(engine, &db) {
        return Err(tr!(i18n::t().errors.system_database, name = db));
    }
    push(
        &app,
        Work::DbWipe {
            engine,
            db,
            drop,
            backup,
            password,
        },
    )
}

// ------------------------------------------------------------------ user

/// One user of Workbench for all the databases (`false`), or a user for
/// each new database.
#[tauri::command]
pub async fn set_db_user_per_database(state: State<'_, AppState>, on: bool) -> Result<(), String> {
    let layout = state.layout.clone();
    blocking(move || {
        let mut s = appsettings::load(&layout).map_err(err)?;
        s.databases.user_per_database = on;
        appsettings::save(&layout, &s).map_err(err)
    })
    .await
}

/// The remembered password of the user of Workbench, to show or copy.
#[tauri::command]
pub async fn get_db_user_password(
    state: State<'_, AppState>,
    engine: String,
) -> Result<Option<String>, String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        Ok(secret::recall_for(&layout, db::shared_secret(engine))
            .map_err(err)?
            .map(|p| p.as_str().to_string()))
    })
    .await
}

/// Every database for the user of Workbench (MySQL: ALL PRIVILEGES on *.*;
/// PostgreSQL: SUPERUSER).
#[tauri::command]
pub async fn grant_db_user_all(
    state: State<'_, AppState>,
    engine: String,
    password: Option<String>,
) -> Result<(), String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = self::password(&layout, engine, password)?;
        with_admin(&layout, engine, pw.as_ref(), db::grant_all_databases)
    })
    .await
}

/// Drops another user; on PostgreSQL what it owns goes to the user of
/// Workbench first.
#[tauri::command]
pub async fn drop_db_user(
    state: State<'_, AppState>,
    engine: String,
    name: String,
    password: Option<String>,
) -> Result<(), String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = self::password(&layout, engine, password)?;
        with_admin(&layout, engine, pw.as_ref(), |a| db::drop_user(a, &name))
    })
    .await
}

/// A new generated password for the user of Workbench (on the server, and
/// remembered).
#[tauri::command]
pub async fn reset_db_user_password(
    state: State<'_, AppState>,
    engine: String,
    password: Option<String>,
) -> Result<(), String> {
    let engine = parse(&engine)?;
    let layout = state.layout.clone();
    blocking(move || {
        let pw = self::password(&layout, engine, password)?;
        with_admin(&layout, engine, pw.as_ref(), |a| {
            db::reset_shared_password(a, &layout)
        })
    })
    .await
}

// ------------------------------------------------------------------ pickers

/// A `.sql` (or a `pg_dump` custom file) to import.
#[tauri::command]
pub async fn pick_sql_file(app: AppHandle) -> Result<Option<String>, String> {
    let owner = picker::owner(&app);
    blocking(move || {
        Ok(picker::pick(
            owner,
            i18n::t().pickers.import_title.clone(),
            Pick::Open(vec![
                (
                    i18n::t().pickers.sql_backups.clone(),
                    "*.sql;*.dump;*.backup".into(),
                ),
                (i18n::t().pickers.all_files.clone(), "*.*".into()),
            ]),
        )
        .map(|p| p.display().to_string()))
    })
    .await
}

/// Where to save the export of `db` (the folder of exports proposed).
#[tauri::command]
pub async fn pick_export_file(app: AppHandle, db: String) -> Result<Option<String>, String> {
    let owner = picker::owner(&app);
    blocking(move || {
        let name = db::export_name(Path::new(""), &db).display().to_string();
        Ok(picker::pick(
            owner,
            tr!(i18n::t().pickers.export, name = db),
            Pick::Save(name, vec![("SQL".into(), "*.sql".into())]),
        )
        .map(|p| p.display().to_string()))
    })
    .await
}

// ------------------------------------------------------------------ check

#[tauri::command]
pub async fn check_project_connections(
    state: State<'_, AppState>,
) -> Result<Vec<ProjectCheck>, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let projects: Vec<(String, PathBuf)> = sites::list(&layout)
            .map_err(err)?
            .into_iter()
            .map(|s| (s.name, s.folder))
            .collect();
        let svc = WorkbenchServices::new(layout.clone());
        let servers = db::Servers {
            mysql: layout
                .mysql_client_bin()
                .join("mysql.exe")
                .is_file()
                .then(|| (layout.mysql_client_bin(), svc.mysql_port())),
            postgres: layout
                .postgres_client_bin()
                .join("psql.exe")
                .is_file()
                .then(|| (layout.postgres_client_bin(), svc.postgres_port())),
        };
        Ok(db::check_projects(&projects, &servers, &RealRunner))
    })
    .await
}

/// Opens the folder of the backups of `engine`, or one backup in it.
#[tauri::command]
pub fn open_db_backups(
    state: State<'_, AppState>,
    engine: String,
    dir: Option<String>,
) -> Result<(), String> {
    let engine = parse(&engine)?;
    let (base, _) = backups_of(&state.layout, engine);
    let target = match dir {
        Some(d) if PathBuf::from(&d).starts_with(&base) => PathBuf::from(d),
        Some(_) => return Err(i18n::t().errors.outside_backups.clone()),
        None => {
            std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
            base
        }
    };
    crate::actions::open_folder(&target)
}

/// Opens the folder of an exported file.
#[tauri::command]
pub fn open_file_folder(file: String) -> Result<(), String> {
    let p = PathBuf::from(file);
    match p.parent() {
        Some(d) if d.is_dir() => crate::actions::open_folder(d),
        _ => Err(i18n::t().errors.folder_not_found.clone()),
    }
}

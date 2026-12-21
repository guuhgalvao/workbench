//! Phase 8 in the app: the process supervisor (one per tray process, the
//! only owner of the services), the pipe `wb service …` talks to, "Iniciar
//! com o Workbench", and the commands of the Serviços, MySQL and E-mail
//! screens. Long operations run on blocking threads.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use workbench_core::appsettings::features;
use workbench_core::db::mysql_client::{self, BackupOutcome, Client, Comparison};
use workbench_core::db::mysql_data::{self, MigrateOutcome, MigratePlan};
use workbench_core::doctor;
use workbench_core::install::download::{DirFetcher, NoProgress, RecycleBin, Tools};
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::secret::{self, Password};
use workbench_core::selfupdate::AppVersion;
use workbench_core::services::ipc::{self, Request, Response};
use workbench_core::services::supervisor::{Policy, ServiceStatus, StopOutcome, Supervisor};
use workbench_core::services::{self, ExternalService, WorkbenchServices};
use workbench_core::tools;
use workbench_core::tools::mailpit::{self, Counter};
use workbench_core::tools::mysql::{self, DataState};
use workbench_core::{appsettings, php::profile, web, web::share};

use crate::actions;
use crate::i18n;
use crate::state::AppState;
use crate::tr;
use crate::tray;

/// Emitted after a state change of a service.
pub const SERVICES_CHANGED: &str = "services-changed";
/// Progress of the copy of the MySQL data: `{ done, total }`.
pub const MIGRATE_PROGRESS: &str = "mysql-migrate-progress";

pub(crate) fn err(e: workbench_core::Error) -> String {
    e.to_string()
}

/// Creates the supervisor, serves the pipe of `wb` and starts the services
/// with "Iniciar com o Workbench". Called once, from `setup`.
pub fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let layout = state.layout.clone();
    let handle = app.clone();
    let sup = Supervisor::new(
        Box::new(WorkbenchServices::new(layout.clone())),
        layout.logs_dir(),
        Arc::new(RecycleBin),
        Policy::default(),
        Box::new(move |_key| {
            tray::refresh(&handle);
            let _ = handle.emit(SERVICES_CHANGED, ());
        }),
    );
    let sup = match sup {
        Ok(s) => s,
        Err(e) => {
            crate::dialog::error_async(
                &i18n::t().window.title,
                &i18n::t().main.services_failed,
                &e.to_string(),
            );
            return;
        }
    };
    // No tunnel survives the tray: a new run starts with no shared site.
    let _ = share::clear(&layout);
    let _ = state.supervisor.set(sup.clone());
    let pipe_sup = sup.clone();
    let pipe_app = app.clone();
    if let Err(e) = ipc::serve(
        &ipc::pipe_name(&layout),
        Arc::new({
            let layout = layout.clone();
            move |req| match req {
                Request::DnsReload => match crate::dns::reload(&pipe_app) {
                    crate::dns::DnsState::Failed { message } => Response::error(message),
                    _ => Response {
                        ok: true,
                        ..Response::default()
                    },
                },
                Request::SelfUpdate { version } => {
                    done(crate::selfupdate::update_from_wb(&pipe_app, &version))
                }
                Request::SelfRollback => done(crate::selfupdate::rollback_from_wb(&pipe_app)),
                req => answer(&pipe_sup, &layout, req),
            }
        }),
    ) {
        *crate::state::lock(&state.pipe_error) = Some(e.to_string());
    }
    let settings = appsettings::load(&layout).unwrap_or_default().services;
    // After an update, also the ones it stopped; and only once the guardian
    // is sure of this Workbench, for until then it may end it.
    let how = crate::state::lock(&state.startup)
        .take()
        .unwrap_or(workbench_core::selfupdate::Startup::Normal);
    let app = app.clone();
    std::thread::spawn(move || {
        let again = crate::selfupdate::conclude(&app, how);
        for k in services::KEYS {
            // Phase 25: Start with Workbench only in the areas in use.
            let wanted =
                (settings.autostart(k) && area_on(&layout, k)) || again.iter().any(|a| a == k);
            if wanted && installed(&layout, k) {
                // A failure is in the log and in the state of the service.
                let _ = web::start_service(&sup, &layout, k);
            }
        }
    });
}

/// The area of a service is in use (phase 25; a key of no area is).
fn area_on(layout: &workbench_core::Layout, key: &str) -> bool {
    features::Area::of_service(key).is_none_or(|a| {
        features::Areas::from_settings(&appsettings::load(layout).unwrap_or_default()).is_on(a)
    })
}

/// The window starts no service of an area that is off (the CLI still can).
pub(crate) fn refuse_off(layout: &workbench_core::Layout, key: &str) -> Result<(), String> {
    match features::Area::of_service(key) {
        Some(a) if !area_on(layout, key) => Err(tr!(i18n::t().errors.feature_off, area = a.key())),
        _ => Ok(()),
    }
}

fn installed(layout: &workbench_core::Layout, key: &str) -> bool {
    let t = match services::tool_of(key) {
        Some(t) => t,
        // The PHP groups exist only for the PHP builds that are installed.
        None if services::group_line(key).is_some() => return true,
        None => return false,
    };
    tools::discover(layout, t).is_ok_and(|f| !f.installs.is_empty())
}

fn done(r: Result<(), String>) -> Response {
    match r {
        Ok(()) => Response {
            ok: true,
            ..Response::default()
        },
        Err(e) => Response::error(e),
    }
}

/// Answers a request of `wb`.
fn answer(sup: &Supervisor, layout: &workbench_core::Layout, req: Request) -> Response {
    let ok = |services: Vec<ServiceStatus>| Response {
        ok: true,
        services,
        ..Response::default()
    };
    match req {
        // The guardian of an update waits for the version it opened (phase 24).
        Request::Ping => Response {
            ok: true,
            version: Some(AppVersion::current().to_string()),
            ..Response::default()
        },
        Request::List => ok(sup.status()),
        Request::Start { service } => match web::start_service(sup, layout, &service) {
            Ok(()) => ok(vec![sup.status_of(&service)]),
            Err(e) => Response::error(e),
        },
        Request::Restart { service } => {
            match web::stop_service(sup, &service)
                .and_then(|_| web::start_service(sup, layout, &service))
            {
                Ok(()) => ok(vec![sup.status_of(&service)]),
                Err(e) => Response::error(e),
            }
        }
        // Answered before it gets here (it needs the app, not the supervisor).
        Request::DnsReload => Response::error("dns-reload is handled by the tray"),
        Request::SelfUpdate { .. } | Request::SelfRollback => {
            Response::error("self-update is handled by the tray")
        }
        Request::WebApply => match web::apply_and_reload(layout, &RealRunner, Some(sup)) {
            Ok((a, rec)) => Response {
                ok: true,
                lines: web::summary(layout, &a, rec.as_ref()),
                services: sup.status(),
                ..Response::default()
            },
            Err(e) => Response::error(e),
        },
        Request::Stop { service } => match web::stop_service(sup, &service) {
            Ok(o) => Response {
                ok: true,
                stop: Some(o),
                services: vec![sup.status_of(&service)],
                ..Response::default()
            },
            Err(e) => Response::error(e),
        },
        Request::Share { site, allowed_mail } => {
            match share::start(layout, &RealRunner, sup, &site, &allowed_mail) {
                Ok(s) => Response {
                    ok: true,
                    shares: vec![s],
                    ..Response::default()
                },
                Err(e) => Response::error(e),
            }
        }
        Request::Unshare { site } => match share::stop(layout, &RealRunner, sup, &site) {
            Ok(was) => Response {
                ok: true,
                lines: vec![if was {
                    format!("{site} is no longer shared")
                } else {
                    format!("{site} was not shared")
                }],
                ..Response::default()
            },
            Err(e) => Response::error(e),
        },
        Request::Shares => Response {
            ok: true,
            shares: share::list(layout, sup),
            ..Response::default()
        },
        Request::Logs { service, lines } => match sup.log_tail(&service, lines) {
            Ok(lines) => Response {
                ok: true,
                lines,
                ..Response::default()
            },
            Err(e) => Response::error(e),
        },
    }
}

fn sup(state: &AppState) -> Result<Supervisor, String> {
    state
        .supervisor
        .get()
        .cloned()
        .ok_or_else(|| i18n::t().share.no_services.clone())
}

/// After the PHP builds or the active version changed: with Nginx running,
/// the configuration of the sites is applied again (`nginx -t` first), the
/// PHP groups follow and Nginx reloads. In the background; a failure goes
/// to a dialog.
pub fn web_changed(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(s) = state.supervisor.get().cloned() else {
        return;
    };
    if !s.is_running("nginx") {
        return;
    }
    let layout = state.layout.clone();
    std::thread::spawn(move || {
        if let Err(e) = web::apply_and_reload(&layout, &RealRunner, Some(&s)) {
            crate::dialog::error_async(
                &i18n::t().window.title,
                &i18n::t().main.web_failed,
                &e.to_string(),
            );
        }
    });
}

/// After the php.ini of `builds` changed: their running PHP groups restart
/// (php-cgi.exe reads php.ini only when it starts). In the background.
pub fn php_ini_changed(app: &AppHandle, builds: Vec<String>) {
    let state = app.state::<AppState>();
    let Some(s) = state.supervisor.get().cloned() else {
        return;
    };
    let layout = state.layout.clone();
    std::thread::spawn(move || {
        web::restart_groups_of(&s, &layout, &builds);
    });
}

/// Stops the PHP group that runs `build`, before its folder changes. True
/// when it was running.
pub fn stop_group_of(state: &AppState, build: &str) -> bool {
    let Some(s) = state.supervisor.get() else {
        return false;
    };
    match web::group_of_build(&state.layout, build) {
        Some(k) if s.is_running(&k) => s.stop(&k).is_ok(),
        _ => false,
    }
}

/// Why a PHP build cannot be removed now (its group runs, or a site needs it).
pub fn php_remove_blocker(state: &AppState, build: &str) -> Option<String> {
    let sup = state.supervisor.get();
    web::php_remove_blocker(
        &state.layout,
        |k| sup.is_some_and(|s| s.is_running(k)),
        build,
    )
}

/// True while MySQL runs: its versions and data do not change then.
pub fn refuse_while_mysql_runs(state: &AppState) -> Result<(), String> {
    if state
        .supervisor
        .get()
        .is_some_and(|s| s.status_of("mysql").state.is_active())
    {
        return Err(i18n::t().errors.mysql_running.clone());
    }
    Ok(())
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

// ------------------------------------------------------------------ services screen

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServicesView {
    pub services: Vec<ServiceStatus>,
    /// "Iniciar com o Workbench" of each service.
    pub autostart: BTreeMap<String, bool>,
    /// Installed (a version in `bin\<tool>`).
    pub installed: BTreeMap<String, bool>,
    /// The Windows services of PostgreSQL and the competing ones (state only).
    pub windows: Vec<ExternalService>,
    /// Why `wb` cannot reach this tray, if it cannot.
    pub pipe_error: Option<String>,
}

#[tauri::command]
pub async fn get_services(state: State<'_, AppState>) -> Result<ServicesView, String> {
    let s = sup(&state)?;
    let layout = state.layout.clone();
    let run = state.run.clone();
    let pipe_error = crate::state::lock(&state.pipe_error).clone();
    blocking(move || {
        let settings = appsettings::load(&layout).map_err(err)?.services;
        Ok(ServicesView {
            services: s.status(),
            autostart: services::KEYS
                .iter()
                .map(|k| (k.to_string(), settings.autostart(k)))
                .collect(),
            installed: services::KEYS
                .iter()
                .map(|k| (k.to_string(), area_on(&layout, k) && installed(&layout, k)))
                .collect(),
            windows: doctor::external_services(doctor::host_for(&layout, run).as_ref()),
            pipe_error,
        })
    })
    .await
}

#[tauri::command]
pub async fn start_service(
    state: State<'_, AppState>,
    key: String,
) -> Result<ServiceStatus, String> {
    let s = sup(&state)?;
    let layout = state.layout.clone();
    refuse_off(&layout, &key)?;
    blocking(move || {
        web::start_service(&s, &layout, &key).map_err(err)?;
        Ok(s.status_of(&key))
    })
    .await
}

#[tauri::command]
pub async fn stop_service(state: State<'_, AppState>, key: String) -> Result<StopOutcome, String> {
    let s = sup(&state)?;
    blocking(move || web::stop_service(&s, &key).map_err(err)).await
}

#[tauri::command]
pub async fn restart_service(
    state: State<'_, AppState>,
    key: String,
) -> Result<ServiceStatus, String> {
    let s = sup(&state)?;
    let layout = state.layout.clone();
    refuse_off(&layout, &key)?;
    blocking(move || restart_one(&s, &layout, &key).map_err(err)).await
}

/// Restarts a service (`nginx`: the stack).
pub fn restart_one(
    s: &Supervisor,
    layout: &workbench_core::Layout,
    key: &str,
) -> workbench_core::Result<ServiceStatus> {
    web::stop_service(s, key)?;
    web::start_service(s, layout, key)?;
    Ok(s.status_of(key))
}

/// Stops every service, Nginx and its PHP groups first.
pub fn stop_all(s: &Supervisor) -> workbench_core::Result<()> {
    web::stop(s)?;
    for k in services::KEYS.iter().rev() {
        s.stop(k)?;
    }
    Ok(())
}

/// "Iniciar todos": every installed service. Returns the errors, if any.
#[tauri::command]
pub async fn start_all_services(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let s = sup(&state)?;
    let layout = state.layout.clone();
    blocking(move || Ok(start_all(&s, &layout))).await
}

pub fn start_all(s: &Supervisor, layout: &workbench_core::Layout) -> Vec<String> {
    services::KEYS
        .iter()
        .filter(|k| area_on(layout, k) && installed(layout, k))
        .filter_map(|k| {
            web::start_service(s, layout, k)
                .err()
                .map(|e| e.to_string())
        })
        .collect()
}

#[tauri::command]
pub async fn stop_all_services(state: State<'_, AppState>) -> Result<(), String> {
    let s = sup(&state)?;
    blocking(move || stop_all(&s).map_err(err)).await
}

#[tauri::command]
pub fn get_service_log(
    state: State<'_, AppState>,
    key: String,
    lines: usize,
) -> Result<Vec<String>, String> {
    sup(&state)?.log_tail(&key, lines).map_err(err)
}

#[tauri::command]
pub fn open_service_log(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let path = state.layout.logs_dir().join(format!("{key}.log"));
    actions::edit_file(&path)
}

#[tauri::command]
pub fn set_service_autostart(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    on: bool,
) -> Result<(), String> {
    if on {
        refuse_off(&state.layout, &key)?;
    }
    let mut s = appsettings::load(&state.layout).map_err(err)?;
    if !s.services.set_autostart(&key, on) {
        return Err(tr!(i18n::t().errors.unknown_service, name = key));
    }
    appsettings::save(&state.layout, &s).map_err(err)?;
    let _ = app.emit(SERVICES_CHANGED, ());
    Ok(())
}

// ------------------------------------------------------------------ mysql

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupView {
    pub name: String,
    pub dir: String,
    pub files: usize,
    pub bytes: u64,
    pub has_inventory: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MysqlInfo {
    pub data: DataState,
    pub port: u16,
    pub ini: String,
    pub ini_exists: bool,
    pub ini_outdated: bool,
    pub log: String,
    pub password_remembered: bool,
    /// Another `mysqld.exe` running now (Laragon's).
    pub foreign: Vec<String>,
    /// "Iniciar tudo" of Laragon still starts its MySQL.
    pub laragon_starts_mysql: bool,
    /// The data folder of Laragon exists (the copy can be offered).
    pub laragon_data: Option<String>,
    /// `data\backup\mysql\…`, newest first (backups, inventories, copies).
    pub backups: Vec<BackupView>,
}

#[tauri::command]
pub async fn get_mysql_info(state: State<'_, AppState>) -> Result<MysqlInfo, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let port = WorkbenchServices::new(layout.clone()).mysql_port();
        let plan = mysql_data::plan_config(&layout, Some(port)).map_err(err)?;
        let laragon = PathBuf::from(mysql_data::LARAGON_DATA);
        let laragon_data = (layout.is_real() && laragon.join("mysql.ibd").is_file())
            .then(|| laragon.display().to_string());
        let backups = mysql_client::list_backups(&layout)
            .into_iter()
            .map(|dir| {
                let files: Vec<_> = std::fs::read_dir(&dir)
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
                    has_inventory: dir.join("inventory.json").is_file(),
                    dir: dir.display().to_string(),
                }
            })
            .collect();
        Ok(MysqlInfo {
            data: mysql::data_state(&layout),
            port,
            ini: plan.path.display().to_string(),
            ini_exists: plan.exists,
            ini_outdated: plan.exists && !plan.is_noop(),
            log: layout.logs_dir().join("mysql.log").display().to_string(),
            password_remembered: secret::is_remembered(&layout),
            foreign: services::foreign_mysqld(&layout),
            laragon_starts_mysql: services::laragon_starts_mysql(
                &workbench_core::doctor::laragon_ini(&layout),
            ),
            laragon_data,
            backups,
        })
    })
    .await
}

#[tauri::command]
pub async fn plan_mysql_migrate(
    state: State<'_, AppState>,
    from: Option<String>,
) -> Result<MigratePlan, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let src = from
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(mysql_data::LARAGON_DATA));
        mysql_data::plan_migrate(&layout, &src).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn apply_mysql_migrate(
    app: AppHandle,
    state: State<'_, AppState>,
    from: Option<String>,
) -> Result<MigrateOutcome, String> {
    refuse_while_mysql_runs(&state)?;
    let layout = state.layout.clone();
    blocking(move || {
        let src = from
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(mysql_data::LARAGON_DATA));
        let plan = mysql_data::plan_migrate(&layout, &src).map_err(err)?;
        let fetcher = DirFetcher {
            dir: layout.tmp_dir(),
        };
        let tools = Tools {
            fetcher: &fetcher,
            trash: &RecycleBin,
            progress: &NoProgress,
        };
        let last = std::cell::Cell::new(0u64);
        let out = mysql_data::apply_migrate(&layout, &plan, &tools, &|done, total| {
            if done - last.get() >= 4 * 1024 * 1024 || done == total {
                last.set(done);
                let _ = app.emit(
                    MIGRATE_PROGRESS,
                    serde_json::json!({ "done": done, "total": total }),
                );
            }
        })
        .map_err(err)?;
        tray::refresh(&app);
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn apply_mysql_init(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    refuse_while_mysql_runs(&state)?;
    let layout = state.layout.clone();
    blocking(move || {
        let plan = mysql_data::plan_init(&layout).map_err(err)?;
        let fetcher = DirFetcher {
            dir: layout.tmp_dir(),
        };
        let tools = Tools {
            fetcher: &fetcher,
            trash: &RecycleBin,
            progress: &NoProgress,
        };
        let dir = mysql_data::apply_init(&layout, &plan, &tools, &RealRunner).map_err(err)?;
        tray::refresh(&app);
        Ok(dir.display().to_string())
    })
    .await
}

fn password_or_remembered(
    layout: &workbench_core::Layout,
    password: Option<String>,
) -> Result<Option<Password>, String> {
    match password {
        Some(p) if !p.is_empty() => Ok(Some(Password::new(p))),
        Some(_) => Ok(None),
        None => secret::recall(layout).map_err(err),
    }
}

fn client<'a>(layout: &workbench_core::Layout, pw: Option<&'a Password>) -> Client<'a> {
    Client {
        bin: layout.mysql_client_bin(),
        port: WorkbenchServices::new(layout.clone()).mysql_port(),
        user: "root".into(),
        password: pw,
        runner: &RealRunner,
    }
}

/// `mysqldump` of every database. `password`: `None` uses the remembered one.
#[tauri::command]
pub async fn mysql_backup(
    state: State<'_, AppState>,
    password: Option<String>,
    remember: bool,
) -> Result<BackupOutcome, String> {
    let layout = state.layout.clone();
    blocking(move || {
        let pw = password_or_remembered(&layout, password)?;
        let c = client(&layout, pw.as_ref());
        let out = mysql_client::backup(&c, &layout, &[], &|_| {}).map_err(err)?;
        if remember && let Some(p) = &pw {
            secret::remember(&layout, p).map_err(err)?;
        }
        Ok(out)
    })
    .await
}

/// Takes the inventory of the MySQL of Workbench and compares it with
/// `before` (an `inventory.json`).
#[tauri::command]
pub async fn mysql_compare(
    state: State<'_, AppState>,
    before: String,
    password: Option<String>,
) -> Result<(Comparison, String), String> {
    let layout = state.layout.clone();
    blocking(move || {
        let pw = password_or_remembered(&layout, password)?;
        let c = client(&layout, pw.as_ref());
        let before = mysql_client::load_inventory(std::path::Path::new(&before)).map_err(err)?;
        let after = mysql_client::inventory(&c, &|_| {}).map_err(err)?;
        let dir = mysql_client::new_dir(&layout, "inventory-after").map_err(err)?;
        let path = mysql_client::save_inventory(&after, &dir).map_err(err)?;
        Ok((
            mysql_client::compare(&before, &after),
            path.display().to_string(),
        ))
    })
    .await
}

/// Checks the password against the running MySQL, then remembers it (DPAPI).
#[tauri::command]
pub async fn mysql_remember_password(
    state: State<'_, AppState>,
    password: String,
) -> Result<(), String> {
    let layout = state.layout.clone();
    blocking(move || {
        let pw = Password::new(password);
        let c = client(&layout, Some(&pw));
        if !mysql_client::can_connect(&c).map_err(err)? {
            return Err(i18n::t().errors.mysql_refused.clone());
        }
        secret::remember(&layout, &pw).map_err(err)
    })
    .await
}

#[tauri::command]
pub fn mysql_forget_password(state: State<'_, AppState>) -> Result<bool, String> {
    secret::forget(&state.layout).map_err(err)
}

/// `ALTER USER` of root (on the standard input of `mysql.exe`).
#[tauri::command]
pub async fn mysql_set_root_password(
    state: State<'_, AppState>,
    current: Option<String>,
    new: String,
    remember: bool,
) -> Result<(), String> {
    let layout = state.layout.clone();
    blocking(move || {
        let cur = password_or_remembered(&layout, current)?;
        let new = Password::new(new);
        if new.is_empty() {
            return Err(i18n::t().errors.empty_password.clone());
        }
        let c = client(&layout, cur.as_ref());
        mysql_client::set_root_password(&c, &new).map_err(err)?;
        if remember {
            secret::remember(&layout, &new).map_err(err)?;
        } else {
            secret::forget(&layout).map_err(err)?;
        }
        Ok(())
    })
    .await
}

/// A terminal with the MySQL clients first in the PATH, running `mysql`
/// connected as root (it asks the password itself).
#[tauri::command]
pub fn open_mysql_terminal(state: State<'_, AppState>) -> Result<(), String> {
    let l = &state.layout;
    let port = WorkbenchServices::new(l.clone()).mysql_port();
    let bin = l.mysql_client_bin();
    actions::open_terminal_with(
        &[&bin],
        "MySQL",
        &[i18n::t().terminal.mysql_password.clone()],
        &format!("mysql --host=127.0.0.1 --port={port} --protocol=TCP --user=root --password"),
        &l.root,
    )
}

#[tauri::command]
pub fn open_mysql_config(state: State<'_, AppState>) -> Result<(), String> {
    actions::edit_file(&state.layout.mysql_ini())
}

// ------------------------------------------------------------------ mail

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailInfo {
    pub smtp_port: u16,
    pub http_port: u16,
    pub url: String,
    pub data: String,
    /// `SMTP` and `smtp_port` of the PHP profile.
    pub php_host: String,
    pub php_port: String,
    /// The profile sends `mail()` to this Mailpit.
    pub php_ok: bool,
}

#[tauri::command]
pub fn get_mail_info(state: State<'_, AppState>) -> Result<MailInfo, String> {
    let l = &state.layout;
    let s = appsettings::load(l).map_err(err)?.services.mailpit;
    let p = profile::load(&l.profile_path()).ok();
    let get = |k: &str, d: &str| {
        p.as_ref()
            .and_then(|p| p.settings.get(k))
            .unwrap_or(d)
            .to_string()
    };
    let php_host = get("SMTP", "localhost");
    let php_port = get("smtp_port", "25");
    Ok(MailInfo {
        php_ok: php_host == "127.0.0.1" && php_port == s.smtp_port.to_string(),
        smtp_port: s.smtp_port,
        http_port: s.http_port,
        url: mailpit::web_url(s.http_port),
        data: l.mailpit_data().display().to_string(),
        php_host,
        php_port,
    })
}

/// The messages in the box (only while Mailpit runs).
#[tauri::command]
pub async fn get_mail_counter(state: State<'_, AppState>) -> Result<Option<Counter>, String> {
    let s = sup(&state)?;
    let layout = state.layout.clone();
    blocking(move || {
        if s.status_of("mailpit").state != workbench_core::services::supervisor::State::Running {
            return Ok(None);
        }
        let port = appsettings::load(&layout)
            .map_err(err)?
            .services
            .mailpit
            .http_port;
        Ok(mailpit::counter(port).ok())
    })
    .await
}

/// Opens the mailbox in the default browser.
#[tauri::command]
pub fn open_mailbox(state: State<'_, AppState>) -> Result<(), String> {
    let port = appsettings::load(&state.layout)
        .map_err(err)?
        .services
        .mailpit
        .http_port;
    actions::open_url(&mailpit::web_url(port))
}

/// For the tray: the mailbox page.
pub fn mailbox_url(state: &AppState) -> String {
    let port = appsettings::load(&state.layout)
        .map(|s| s.services.mailpit.http_port)
        .unwrap_or(8025);
    mailpit::web_url(port)
}

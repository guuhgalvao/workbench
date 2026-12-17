//! "Excluir projeto" (02/12/2026): a project of www or apps leaves the PC,
//! with what belongs to it.
//!
//! - **The folder** goes to the Recycle Bin. Its `node_modules` and `vendor`
//!   are removed for good before (they are made again by the package
//!   managers, and they would not fit in the Recycle Bin).
//! - **The database** of the `.env` is dropped only when it is a database
//!   of Workbench: the project is a site, `DB_CONNECTION` is MySQL or
//!   PostgreSQL, `DB_HOST` is the loopback, `DB_PORT` is the port of the
//!   server of Workbench and no other project uses it (your rule,
//!   02/12/2026). A backup of it comes first by default. Anything else (an
//!   app, another host, another port, SQLite) is never touched.
//! - **The site:** its entry of `etc\sites.json`, its certificates and its
//!   rules (`etc\nginx\extra\<site>.conf`); Nginx is written again without
//!   it. Its tunnel stops first.
//! - **The logs** of its new project and of its tunnel go to the Recycle Bin.
//!
//! Nothing is done when the folder is in use, when it is the folder of
//! Workbench itself, or when it would not fit in the Recycle Bin.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Location, Project, list, same};
use crate::db::{self, Engine};
use crate::error::{Error, Result};
use crate::install::download::{Progress, Stage, Trash};
use crate::layout::Layout;
use crate::services::WorkbenchServices;
use crate::web::sites;

/// The database a deletion drops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteDb {
    pub engine: Engine,
    pub name: String,
    /// Its own user, dropped with it when asked (never the user of
    /// Workbench, `root` or `postgres`).
    pub user: Option<String>,
    /// The project that also uses its user (which then stays).
    pub user_shared_with: Option<String>,
    /// Whether the server has it, when the host could look
    /// (`None`: not looked at, the server is stopped or needs a password).
    pub exists: Option<bool>,
}

/// A database of the `.env` that stays: `label` (`MySQL loja`) and why
/// (`app`, `remote`, `other-port`, `system`, `shared`, `engine`), with the
/// detail (the host, the port, the other project).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptDb {
    pub label: String,
    pub reason: String,
    pub detail: String,
}

/// What deleting a project would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePlan {
    pub name: String,
    pub folder: PathBuf,
    pub location: Location,
    pub kind: String,
    /// What goes to the Recycle Bin (the folder without its dependencies).
    pub bytes: u64,
    /// `node_modules` and `vendor` at the root of the project: removed for
    /// good.
    pub deps: Vec<PathBuf>,
    pub deps_bytes: u64,
    /// The site of the project.
    pub site: Option<String>,
    /// The site has adjustments in `etc\sites.json` (or is hidden there).
    pub site_entry: bool,
    /// Its certificates and its rules that exist.
    pub site_files: Vec<PathBuf>,
    /// The logs of its new project and of its tunnel.
    pub logs: Vec<PathBuf>,
    /// Its tunnel is open now.
    pub shared: bool,
    pub database: Option<DeleteDb>,
    pub database_kept: Option<KeptDb>,
    /// Why nothing can be done (empty: ready).
    pub problems: Vec<String>,
}

impl DeletePlan {
    pub fn ready(&self) -> bool {
        self.problems.is_empty()
    }
}

/// What to take besides the folder (all on by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteOptions {
    /// Drop the database of [`DeletePlan::database`].
    pub database: bool,
    /// A backup of it before.
    pub backup: bool,
    /// Its own user too.
    pub db_user: bool,
    /// The entry of `etc\sites.json`, the certificates and the rules.
    pub site_config: bool,
    pub logs: bool,
}

impl Default for DeleteOptions {
    fn default() -> Self {
        DeleteOptions {
            database: true,
            backup: true,
            db_user: true,
            site_config: true,
            logs: true,
        }
    }
}

/// What the tray (or `wb`) does for a deletion.
pub trait DeleteHost {
    /// Stops the tunnel of the site.
    fn stop_share(&self, site: &str) -> Result<()>;
    /// A backup of the database (when `backup`), then it is dropped, and its
    /// user when `user`. Returns the folder of the backup.
    fn drop_database(
        &self,
        db: &DeleteDb,
        backup: bool,
        user: bool,
        line: &dyn Fn(&str),
    ) -> Result<Option<PathBuf>>;
    /// Nginx without the site (and its PHP group, when no site uses it).
    fn apply_sites(&self) -> Result<()>;
}

/// What a deletion did.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteOutcome {
    pub backup: Option<PathBuf>,
    pub database_dropped: bool,
    pub user_dropped: bool,
    /// What went to the Recycle Bin.
    pub trashed: Vec<PathBuf>,
    /// What was removed for good (the dependencies).
    pub removed: Vec<PathBuf>,
    /// What did not go, and why (the project itself is gone).
    pub notes: Vec<String>,
}

/// The dependencies removed for good before the folder goes. A venv
/// (phase 14) only with its `pyvenv.cfg`.
const DEPS: [&str; 4] = ["node_modules", "vendor", ".venv", "venv"];

fn refuse(name: &str, message: impl Into<String>) -> Error {
    Error::Site {
        name: name.into(),
        message: message.into(),
    }
}

/// The repository of Workbench, or the folder of the program running.
fn is_workbench(folder: &Path) -> bool {
    if folder.join("crates").join("workbench-core").is_dir() {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let f = crate::platform::pathvar::normalize(&folder.to_string_lossy());
    let e = crate::platform::pathvar::normalize(&exe.to_string_lossy());
    e.starts_with(&format!("{}\\", f.trim_end_matches('\\')))
}

/// Plans the deletion of the project in `folder` (one of [`list`]).
/// `bin_limit` is what the Recycle Bin of its drive holds
/// ([`crate::install::download::recycle_bin_limit`]).
pub fn plan(
    layout: &Layout,
    folder: &Path,
    bin_limit: &dyn Fn(&Path) -> std::result::Result<u64, String>,
) -> Result<DeletePlan> {
    let all = list(layout)?;
    let p = all
        .iter()
        .find(|p| same(&p.folder, folder))
        .cloned()
        .ok_or_else(|| {
            refuse(
                &folder.display().to_string(),
                "is not a project of www or apps",
            )
        })?;
    let mut problems = Vec::new();
    if is_workbench(&p.folder) {
        problems.push("this is the folder of Workbench itself".to_string());
    }

    let deps: Vec<PathBuf> = DEPS
        .iter()
        .map(|d| p.folder.join(d))
        .filter(|d| fs::symlink_metadata(d).is_ok())
        .filter(|d| {
            let venv = d
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(".venv") || n.eq_ignore_ascii_case("venv"));
            !venv || d.join("pyvenv.cfg").is_file()
        })
        .collect();
    let deps_bytes = crate::cleanup::walk::measure_all(&deps, false, &|| false).bytes;
    let rest: Vec<PathBuf> = fs::read_dir(&p.folder)
        .map_err(|e| Error::io(&p.folder, e))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|x| !deps.iter().any(|d| d == x))
        .collect();
    let bytes = crate::cleanup::walk::measure_all(&rest, false, &|| false).bytes;
    match bin_limit(&p.folder) {
        Err(m) => problems.push(m),
        Ok(max) if bytes >= max => problems.push(format!(
            "{} MB is more than the Recycle Bin of its drive holds ({} MB)",
            bytes / 1_048_576,
            max / 1_048_576
        )),
        Ok(_) => {}
    }

    let site = p.site.as_ref().map(|s| s.name.clone());
    let (site_entry, site_files, shared) = match &site {
        Some(s) => {
            let f = sites::load(layout)?;
            let ssl = layout.ssl_sites_dir();
            let files: Vec<PathBuf> = ["crt", "key", "json"]
                .iter()
                .map(|e| ssl.join(format!("{s}.{e}")))
                .chain([layout
                    .nginx_conf_dir()
                    .join("extra")
                    .join(format!("{s}.conf"))])
                .filter(|x| x.is_file())
                .collect();
            let shared = crate::web::share::load(layout).iter().any(|x| &x.site == s);
            (
                f.sites.contains_key(s) || f.hidden.iter().any(|h| h == s),
                files,
                shared,
            )
        }
        None => (false, Vec::new(), false),
    };
    let logs = logs_of(layout, &p.name, site.as_deref());
    let (database, database_kept) = database_of(layout, &p, &all);

    Ok(DeletePlan {
        name: p.name.clone(),
        folder: p.folder.clone(),
        location: p.location,
        kind: p.kind.clone(),
        bytes,
        deps,
        deps_bytes,
        site,
        site_entry,
        site_files,
        logs,
        shared,
        database,
        database_kept,
        problems,
    })
}

/// `data\logs\new-<name>.*` and `share-<site>.*` (the names have no dot).
fn logs_of(layout: &Layout, name: &str, site: Option<&str>) -> Vec<PathBuf> {
    let mut prefixes = vec![format!("new-{name}.")];
    if let Some(s) = site {
        prefixes.push(format!("share-{s}."));
    }
    let Ok(rd) = fs::read_dir(layout.logs_dir()) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            prefixes.iter().any(|p| n.starts_with(&p.to_lowercase()))
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// The database keys of the `.env` of a project, when it names a server.
fn env_db(folder: &Path) -> Option<(Engine, db::DbKeys)> {
    let text = fs::read_to_string(db::env_path(folder)).ok()?;
    let k = db::db_keys(&text);
    let engine = match k.connection.as_str() {
        "mysql" | "mariadb" => Engine::Mysql,
        "pgsql" => Engine::Postgres,
        _ => return None,
    };
    Some((engine, k))
}

fn local(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn default_port(engine: Engine) -> u16 {
    match engine {
        Engine::Mysql => 3306,
        Engine::Postgres => 5432,
    }
}

/// The database of the project that may be dropped (a local database of
/// Workbench, of a site, used by no other project), or the one that stays.
fn database_of(
    layout: &Layout,
    p: &Project,
    all: &[Project],
) -> (Option<DeleteDb>, Option<KeptDb>) {
    let text = fs::read_to_string(db::env_path(&p.folder)).unwrap_or_default();
    let conn = db::env_value(&text, "DB_CONNECTION").unwrap_or_default();
    let Some((engine, k)) = env_db(&p.folder) else {
        // SQLite, or no database: nothing of a server.
        return match conn.as_str() {
            "" => (None, None),
            other => {
                // A SQLite file inside the folder leaves with it.
                let file = (other == "sqlite")
                    .then(|| db::sqlite::env_file_inside(&p.folder))
                    .flatten();
                let (reason, detail) = match file {
                    Some(file) => ("sqlite-file", file),
                    None => ("engine", String::new()),
                };
                (
                    None,
                    Some(KeptDb {
                        label: other.to_string(),
                        reason: reason.into(),
                        detail,
                    }),
                )
            }
        };
    };
    if k.database.is_empty() {
        return (None, None);
    }
    let label = format!("{} {}", engine.label(), k.database);
    let kept = |reason: &str, detail: String| {
        (
            None,
            Some(KeptDb {
                label: label.clone(),
                reason: reason.into(),
                detail,
            }),
        )
    };
    if p.location != Location::Www || p.site.is_none() {
        return kept("app", String::new());
    }
    if !local(&k.host) {
        return kept("remote", k.host.clone());
    }
    let svc = WorkbenchServices::new(layout.clone());
    let port = match engine {
        Engine::Mysql => svc.mysql_port(),
        Engine::Postgres => svc.postgres_port(),
    };
    let used = k.port.unwrap_or(default_port(engine));
    if used != port {
        return kept("other-port", format!("{used}|{port}"));
    }
    if db::is_system_database(engine, &k.database) {
        return kept("system", String::new());
    }
    // The same server as this project, by another one.
    let others: Vec<(&Project, db::DbKeys)> = all
        .iter()
        .filter(|q| !same(&q.folder, &p.folder))
        .filter_map(|q| env_db(&q.folder).map(|(e, k)| (q, e, k)))
        .filter(|(_, e, x)| {
            *e == engine && local(&x.host) && x.port.unwrap_or(default_port(engine)) == port
        })
        .map(|(q, _, x)| (q, x))
        .collect();
    if let Some((q, _)) = others.iter().find(|(_, x)| x.database == k.database) {
        return kept("shared", q.name.clone());
    }
    let mut user = None;
    let mut user_shared_with = None;
    if !k.user.is_empty() && !db::protected_user(engine, &k.user) {
        match others.iter().find(|(_, x)| x.user == k.user) {
            Some((q, _)) => user_shared_with = Some(q.name.clone()),
            None => user = Some(k.user.clone()),
        }
    }
    (
        Some(DeleteDb {
            engine,
            name: k.database.clone(),
            user,
            user_shared_with,
            exists: None,
        }),
        None,
    )
}

/// The steps of a deletion, for the bar (key and weight).
fn steps(plan: &DeletePlan, opts: DeleteOptions) -> Vec<(&'static str, u32)> {
    let mut s = Vec::new();
    if plan.shared {
        s.push(("unshare", 5));
    }
    if opts.database
        && plan
            .database
            .as_ref()
            .is_some_and(|d| d.exists != Some(false))
    {
        s.push(("drop-database", 30));
    }
    if !plan.deps.is_empty() {
        s.push(("deps", 25));
    }
    s.push(("trash-folder", 25));
    if plan.site.is_some() {
        s.push(("unsite", 10));
    }
    if (opts.site_config && !plan.site_files.is_empty()) || (opts.logs && !plan.logs.is_empty()) {
        s.push(("trash-files", 5));
    }
    s
}

/// Deletes the project of `plan` (made just before): see the module.
pub fn apply(
    layout: &Layout,
    plan: &DeletePlan,
    opts: DeleteOptions,
    host: &dyn DeleteHost,
    trash: &dyn Trash,
    progress: &dyn Progress,
) -> Result<DeleteOutcome> {
    if !plan.ready() {
        return Err(refuse(&plan.name, plan.problems.join("; ")));
    }
    let name = &plan.name;
    // In use (a terminal, an editor, a dev server in it): nothing is done.
    let probe = plan.folder.with_file_name(format!(".{name}.wb-deleting"));
    fs::rename(&plan.folder, &probe).map_err(|e| {
        refuse(
            name,
            format!(
                "the folder is in use (close the terminals, the editor and the dev server that use it): {e}"
            ),
        )
    })?;
    fs::rename(&probe, &plan.folder).map_err(|e| Error::io(&probe, e))?;

    let steps = steps(plan, opts);
    let total_weight: u32 = steps.iter().map(|s| s.1).sum::<u32>().max(1);
    let mut out = DeleteOutcome::default();
    let step = |key: &str, line: Option<String>| {
        let i = steps.iter().position(|s| s.0 == key).unwrap_or(0);
        let before: u32 = steps[..i].iter().map(|s| s.1).sum();
        let from = (before * 100 / total_weight) as u8;
        let to = ((before + steps[i].1) * 100 / total_weight) as u8;
        progress.report(Stage::Step {
            what: key.into(),
            key: key.into(),
            done: i as u64,
            total: steps.len() as u64,
            line,
            from,
            to,
            lines: 0,
        });
    };

    if plan.shared
        && let Some(s) = &plan.site
    {
        step("unshare", None);
        host.stop_share(s)?;
    }
    if let Some(db) = plan
        .database
        .as_ref()
        .filter(|d| opts.database && d.exists != Some(false))
    {
        step(
            "drop-database",
            Some(format!("{} {}", db.engine.label(), db.name)),
        );
        let user = opts.db_user && db.user.is_some();
        out.backup = host.drop_database(db, opts.backup, user, &|_| {})?;
        out.database_dropped = true;
        out.user_dropped = user;
    }
    for d in &plan.deps {
        step("deps", Some(d.display().to_string()));
        crate::cleanup::remove::remove(d).map_err(|f| refuse(name, f.text()))?;
        out.removed.push(d.clone());
    }
    step("trash-folder", Some(plan.folder.display().to_string()));
    trash.trash(&plan.folder)?;
    out.trashed.push(plan.folder.clone());

    if let Some(s) = &plan.site {
        step("unsite", None);
        if opts.site_config && plan.site_entry {
            let mut f = sites::load(layout)?;
            f.sites.remove(s);
            f.hidden.retain(|h| h != s);
            sites::save(layout, &f)?;
        }
        if let Err(e) = host.apply_sites() {
            out.notes.push(format!("Nginx: {e}"));
        }
    }
    let mut files: Vec<&PathBuf> = Vec::new();
    if opts.site_config {
        files.extend(&plan.site_files);
    }
    if opts.logs {
        files.extend(&plan.logs);
    }
    if !files.is_empty() {
        step("trash-files", None);
        for f in files {
            match trash.trash(f) {
                Ok(()) => out.trashed.push(f.clone()),
                Err(e) => out.notes.push(e.to_string()),
            }
        }
    }
    progress.report(Stage::Done);
    Ok(out)
}

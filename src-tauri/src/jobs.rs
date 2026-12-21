//! The download/install queue. It lives in the tray process: closing the
//! window does not stop a download, and the window shows the queue again
//! when it is reopened.
//!
//! One worker thread runs one job at a time, in order; the Cleanup (phase
//! 11) has a second one, so an analysis does not wait behind a download.
//! The window gets
//! `jobs-changed` (at most 5 times a second) and `state-changed` when a job
//! ends; the tray tooltip shows the progress.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use workbench_core::db::Engine;
use workbench_core::install::download::{HttpFetcher, Progress, RecycleBin, Stage, Tools};
use workbench_core::php::inigen::NotApplied;
use workbench_core::php::install::{
    self, InstallPlan, Installer, RealPhp, UpdateOptions, UpdatePlan,
};
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::{self, ToolInstallPlan, ToolInstaller, ToolUpdatePlan};

use crate::i18n;
use crate::state::{AppState, lock};
use crate::tr;
use crate::tray;

/// Event with the whole queue (`Vec<Job>`).
pub const JOBS_CHANGED: &str = "jobs-changed";

const EMIT_INTERVAL: Duration = Duration::from_millis(200);
const TOOLTIP_INTERVAL: Duration = Duration::from_secs(1);

/// What a job does.
#[derive(Clone)]
pub enum Work {
    Install(InstallPlan),
    Update {
        plan: UpdatePlan,
        opts: UpdateOptions,
    },
    /// A Node or pnpm version.
    ToolInstall(ToolInstallPlan),
    ToolUpdate {
        plan: ToolUpdatePlan,
        opts: UpdateOptions,
    },
    /// A managed CLI (phase 25): an install, or an update when the plan
    /// replaces a version.
    Cli {
        cli: &'static workbench_core::clis::Cli,
        plan: workbench_core::clis::InstallPlan,
    },
    /// "Começar do zero" (phase 23); the password only in memory.
    Setup {
        request: workbench_core::setup::Request,
        password: Option<String>,
    },
    /// The settings of a file (phase 23), as planned.
    Import {
        plan: Box<workbench_core::transfer::ImportPlan>,
        /// Of the databases it makes (only in memory, as in the setup).
        password: Option<String>,
    },
    /// The analysis of the Cleanup.
    CleanScan,
    /// The removal of these items of the last analysis.
    CleanRun {
        ids: Vec<String>,
    },
    /// The screen "Bancos" (phase 12): a file into a database. The
    /// superuser password given by the window (`None`: the remembered one)
    /// lives only in memory.
    DbImport {
        engine: Engine,
        db: String,
        file: PathBuf,
        password: Option<String>,
    },
    /// A database into a `.sql`.
    DbExport {
        engine: Engine,
        db: String,
        file: PathBuf,
        password: Option<String>,
    },
    /// A backup of every database of a server.
    DbBackup {
        engine: Engine,
        password: Option<String>,
    },
    /// A database dropped (`drop`) or emptied, after a backup of it
    /// (`backup`, the default of the screen).
    DbWipe {
        engine: Engine,
        db: String,
        drop: bool,
        backup: bool,
        password: Option<String>,
    },
    /// The SQLite files of the projects (phase 21); `label` names the file
    /// in the queue (`project\path`).
    SqliteBackup {
        path: PathBuf,
        label: String,
    },
    SqliteExport {
        path: PathBuf,
        label: String,
        file: PathBuf,
    },
    SqliteImport {
        path: PathBuf,
        label: String,
        file: PathBuf,
        backup: bool,
    },
    /// Deleted (`drop`) or emptied.
    SqliteWipe {
        path: PathBuf,
        label: String,
        drop: bool,
        backup: bool,
    },
    /// "Novo projeto" (phase 13), with the superuser password of the
    /// server of its database (`None`: the remembered one).
    NewProject {
        plan: Box<workbench_core::projects::newproject::Plan>,
        password: Option<String>,
    },
    /// "Excluir projeto" (02/12/2026): planned again when it runs.
    DeleteProject {
        folder: PathBuf,
        name: String,
        options: workbench_core::projects::delete::DeleteOptions,
        password: Option<String>,
    },
}

impl Work {
    /// The local jobs (the Cleanup, the databases) run on their own thread,
    /// so they do not wait behind a download.
    fn local(&self) -> bool {
        matches!(
            self,
            Work::CleanScan
                | Work::CleanRun { .. }
                | Work::DbImport { .. }
                | Work::DbExport { .. }
                | Work::DbBackup { .. }
                | Work::DbWipe { .. }
                | Work::SqliteBackup { .. }
                | Work::SqliteExport { .. }
                | Work::SqliteImport { .. }
                | Work::SqliteWipe { .. }
                | Work::NewProject { .. }
                | Work::Setup { .. }
                | Work::Import { .. }
                | Work::DeleteProject { .. }
        )
    }

    fn cleanup(&self) -> bool {
        matches!(self, Work::CleanScan | Work::CleanRun { .. })
    }
}

fn engine_key(e: Engine) -> &'static str {
    match e {
        Engine::Mysql => "mysql",
        Engine::Postgres => "postgresql",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum JobStatus {
    Queued,
    Running,
    Done,
    Failed { message: String },
    Cancelled,
}

/// What a finished job reports.
#[derive(Debug, Clone, Default, Serialize)]
pub struct JobOutcome {
    pub downloaded: bool,
    pub not_applied: Vec<NotApplied>,
    pub final_problem: Option<String>,
    /// Update: the junction now points to the new build.
    pub switched: bool,
    /// Update: DLLs of the old `ext\` that the new build does not have.
    pub missing_dlls: Vec<String>,
    /// Update: the old build went to the Recycle Bin.
    pub old_removed: bool,
    /// Update: why the old build stays (the update itself worked).
    pub remove_problem: Option<String>,
    /// Node or pnpm: what `node -v` / `pnpm -v` printed.
    pub version_output: Option<String>,
    /// Node: `npm -v`.
    pub npm: Option<String>,
    /// Cleanup: the items of the analysis.
    pub clean_items: Option<usize>,
    /// Cleanup: what was estimated, what went, what stayed, what the drive
    /// gained.
    pub clean_estimated: Option<u64>,
    pub clean_removed: Option<usize>,
    pub clean_kept: Option<usize>,
    pub clean_freed: Option<i64>,
    /// Databases: the bytes moved, the file (or the backup folder) and the
    /// last messages of the client.
    pub db_bytes: Option<u64>,
    pub db_file: Option<String>,
    pub db_messages: Vec<String>,
    /// New project: its address, its folder and how the site answered.
    pub new_url: Option<String>,
    pub new_folder: Option<String>,
    pub new_check: Option<String>,
}

/// A job, as the window shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub id: u64,
    /// `install` or `update`.
    pub kind: &'static str,
    /// `php`, `node`, `pnpm`, `mysql` or `mailpit`.
    pub tool: &'static str,
    /// Folder name of the build being installed.
    pub name: String,
    pub version: String,
    /// Update: the build it replaces.
    pub from: Option<String>,
    #[serde(flatten)]
    pub status: JobStatus,
    pub stage: Option<Stage>,
    /// The last [`Stage::Step`] of a job made of steps (the setup, an
    /// import): the downloads of a step replace `stage`, and this keeps
    /// where the whole job is.
    pub step: Option<Stage>,
    pub outcome: Option<JobOutcome>,
}

impl Job {
    pub fn active(&self) -> bool {
        matches!(self.status, JobStatus::Queued | JobStatus::Running)
    }
}

struct Entry {
    job: Job,
    work: Work,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    list: Vec<Entry>,
    next: u64,
    last_emit: Option<Instant>,
    last_tooltip: Option<Instant>,
    /// A stage was kept back by [`EMIT_INTERVAL`]: it is emitted at the
    /// end of the interval, so the last one before a pause always shows.
    pending: bool,
}

/// The queue (in [`AppState`]).
#[derive(Default)]
pub struct Jobs {
    inner: Mutex<Inner>,
    wake: Condvar,
}

impl Jobs {
    pub fn list(&self) -> Vec<Job> {
        lock(&self.inner)
            .list
            .iter()
            .map(|e| e.job.clone())
            .collect()
    }

    /// Adds a job. Refuses a build that is already queued or running.
    pub fn push(&self, work: Work) -> Result<Job, String> {
        let (kind, tool, name, version, from) = match &work {
            Work::Install(p) => (
                "install",
                "php",
                p.release.name.clone(),
                p.release.version.to_string(),
                None,
            ),
            Work::Update { plan, .. } => (
                "update",
                "php",
                plan.install.release.name.clone(),
                plan.install.release.version.to_string(),
                Some(plan.from.clone()),
            ),
            Work::ToolInstall(p) => (
                "install",
                p.release.tool.key(),
                p.release.name.clone(),
                p.release.version.to_string(),
                None,
            ),
            Work::ToolUpdate { plan, .. } => (
                "update",
                plan.tool.key(),
                plan.install.release.name.clone(),
                plan.install.release.version.to_string(),
                Some(plan.from.clone()),
            ),
            Work::Cli { cli, plan } => (
                if plan.replaces.is_some() {
                    "update"
                } else {
                    "install"
                },
                cli.id.as_str(),
                plan.name.clone(),
                plan.release.version.to_string(),
                plan.replaces.as_ref().map(|i| i.name.clone()),
            ),
            Work::Setup { .. } => ("setup", "project", "setup".to_string(), String::new(), None),
            Work::Import { .. } => (
                "import",
                "project",
                "import".to_string(),
                String::new(),
                None,
            ),
            Work::CleanScan => (
                "clean-scan",
                "cleanup",
                "cleanup-scan".to_string(),
                String::new(),
                None,
            ),
            Work::CleanRun { ids } => (
                "clean-run",
                "cleanup",
                "cleanup-run".to_string(),
                ids.len().to_string(),
                None,
            ),
            Work::DbImport {
                engine, db, file, ..
            } => (
                "db-import",
                engine_key(*engine),
                format!("db-import-{}-{db}", engine_key(*engine)),
                db.clone(),
                Some(file.display().to_string()),
            ),
            Work::DbExport {
                engine, db, file, ..
            } => (
                "db-export",
                engine_key(*engine),
                format!("db-export-{}-{db}", engine_key(*engine)),
                db.clone(),
                Some(file.display().to_string()),
            ),
            Work::DbBackup { engine, .. } => (
                "db-backup",
                engine_key(*engine),
                format!("db-backup-{}", engine_key(*engine)),
                String::new(),
                None,
            ),
            Work::DbWipe {
                engine, db, drop, ..
            } => (
                if *drop { "db-drop" } else { "db-empty" },
                engine_key(*engine),
                format!("db-wipe-{}-{db}", engine_key(*engine)),
                db.clone(),
                None,
            ),
            // The kinds of the databases of the servers: the same texts, and
            // the screen "Bancos" lists them together.
            Work::SqliteBackup { path, label } => (
                "db-backup",
                "sqlite",
                format!("db-backup-sqlite-{}", path.display()),
                label.clone(),
                None,
            ),
            Work::SqliteExport { path, label, file } => (
                "db-export",
                "sqlite",
                format!("db-export-sqlite-{}", path.display()),
                label.clone(),
                Some(file.display().to_string()),
            ),
            Work::SqliteImport {
                path, label, file, ..
            } => (
                "db-import",
                "sqlite",
                format!("db-import-sqlite-{}", path.display()),
                label.clone(),
                Some(file.display().to_string()),
            ),
            Work::SqliteWipe {
                path, label, drop, ..
            } => (
                if *drop { "db-drop" } else { "db-empty" },
                "sqlite",
                format!("db-wipe-sqlite-{}", path.display()),
                label.clone(),
                None,
            ),
            Work::NewProject { plan, .. } => (
                "new-project",
                "project",
                format!("new-project-{}", plan.request.name),
                plan.request.name.clone(),
                None,
            ),
            Work::DeleteProject { name, .. } => (
                "project-delete",
                "project",
                format!("project-delete-{name}"),
                name.clone(),
                None,
            ),
        };
        let mut inner = lock(&self.inner);
        if inner
            .list
            .iter()
            .any(|e| e.job.active() && e.job.name.eq_ignore_ascii_case(&name))
        {
            return Err(if tool == "cleanup" {
                i18n::t().jobs.busy_cleanup.clone()
            } else if kind.starts_with("db-") {
                i18n::t().jobs.busy_queued.clone()
            } else {
                tr!(
                    i18n::t().jobs.busy_version,
                    tool = label(tool),
                    version = version
                )
            });
        }
        inner.next += 1;
        let job = Job {
            id: inner.next,
            kind,
            tool,
            name,
            version,
            from,
            status: JobStatus::Queued,
            stage: None,
            step: None,
            outcome: None,
        };
        inner.list.push(Entry {
            job: job.clone(),
            work,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        drop(inner);
        self.wake.notify_all();
        Ok(job)
    }

    /// Cancels a queued job at once, or asks a running one to stop.
    pub fn cancel(&self, id: u64) {
        let mut inner = lock(&self.inner);
        if let Some(e) = inner.list.iter_mut().find(|e| e.job.id == id) {
            match e.job.status {
                JobStatus::Queued => e.job.status = JobStatus::Cancelled,
                JobStatus::Running => e.cancel.store(true, Ordering::SeqCst),
                _ => {}
            }
        }
    }

    pub fn cancel_all(&self) {
        let ids: Vec<u64> = self
            .list()
            .iter()
            .filter(|j| j.active())
            .map(|j| j.id)
            .collect();
        for id in ids {
            self.cancel(id);
        }
    }

    /// Puts a failed or cancelled job back in the queue (a partial download
    /// is resumed).
    pub fn retry(&self, id: u64) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        let name = match inner.list.iter().find(|e| e.job.id == id) {
            Some(e)
                if matches!(
                    e.job.status,
                    JobStatus::Failed { .. } | JobStatus::Cancelled
                ) =>
            {
                e.job.name.clone()
            }
            _ => return Err(i18n::t().jobs.no_retry.clone()),
        };
        if inner
            .list
            .iter()
            .any(|e| e.job.id != id && e.job.active() && e.job.name == name)
        {
            return Err(i18n::t().jobs.version_queued.clone());
        }
        let e = inner
            .list
            .iter_mut()
            .find(|e| e.job.id == id)
            .expect("found");
        e.job.status = JobStatus::Queued;
        e.job.stage = None;
        e.job.step = None;
        e.job.outcome = None;
        e.cancel.store(false, Ordering::SeqCst);
        drop(inner);
        self.wake.notify_all();
        Ok(())
    }

    /// Removes a finished job from the list.
    pub fn dismiss(&self, id: u64) {
        lock(&self.inner)
            .list
            .retain(|e| e.job.id != id || e.job.active());
    }

    /// "Baixando PHP 8.3.35: 42%" for the tray tooltip, while a job runs.
    pub fn running_text(&self) -> Option<String> {
        let inner = lock(&self.inner);
        let e = inner
            .list
            .iter()
            .find(|e| e.job.status == JobStatus::Running && !e.work.local())
            .or_else(|| {
                inner
                    .list
                    .iter()
                    .find(|e| e.job.status == JobStatus::Running)
            })?;
        let v = &e.job.version;
        let what = label(e.job.tool);
        if e.job.kind == "project-delete" {
            return Some(tr!(i18n::t().jobs.deleting, name = v));
        }
        if e.job.kind == "new-project" {
            return Some(match &e.job.stage {
                Some(Stage::Step { done, total, .. }) => tr!(
                    i18n::t().jobs.creating_step,
                    name = v,
                    step = done + 1,
                    total = total
                ),
                _ => tr!(i18n::t().jobs.creating, name = v),
            });
        }
        if e.work.local() && !e.work.cleanup() {
            let texts = &i18n::t().jobs;
            let template = match e.job.kind {
                "db-import" => &texts.db_import,
                "db-export" => &texts.db_export,
                "db-drop" => &texts.db_drop,
                "db-empty" => &texts.db_empty,
                _ => &texts.db_backup,
            };
            let name = if v.is_empty() { texts.all.as_str() } else { v };
            let text = tr!(template, name = name, engine = what);
            return Some(match &e.job.stage {
                Some(Stage::Transferring {
                    done,
                    total: Some(n),
                    ..
                }) if *n > 0 => tr!(texts.percent, text = text, percent = done * 100 / n),
                _ => text,
            });
        }
        if e.work.cleanup() {
            return Some(match &e.job.stage {
                Some(Stage::Cleaning { done, total, .. }) => {
                    tr!(i18n::t().jobs.cleaning, step = done + 1, total = total)
                }
                Some(Stage::Scanning { done, total, .. }) if *total > 0 => {
                    tr!(i18n::t().jobs.scanning_count, done = done, total = total)
                }
                _ => i18n::t().jobs.scanning.clone(),
            });
        }
        let texts = &i18n::t().jobs;
        Some(match &e.job.stage {
            Some(Stage::Downloading {
                done,
                total: Some(n),
                ..
            }) if *n > 0 => tr!(
                texts.percent,
                text = tr!(texts.downloading, tool = what, version = v),
                percent = done * 100 / n
            ),
            Some(Stage::Downloading { .. }) | Some(Stage::Resolving) | None => {
                tr!(texts.downloading, tool = what, version = v)
            }
            Some(_) => tr!(texts.installing, tool = what, version = v),
        })
    }

    pub fn busy(&self) -> bool {
        lock(&self.inner).list.iter().any(|e| e.job.active())
    }

    /// A download or an install is queued or running (not the Cleanup).
    pub fn versions_busy(&self) -> bool {
        lock(&self.inner)
            .list
            .iter()
            .any(|e| e.job.active() && !e.work.local())
    }

    /// Waits until no job runs (after [`Jobs::cancel_all`]).
    pub fn wait_idle(&self, timeout: Duration) {
        let start = Instant::now();
        while start.elapsed() < timeout
            && lock(&self.inner)
                .list
                .iter()
                .any(|e| e.job.status == JobStatus::Running)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The next job of a thread: the local ones (the Cleanup, the
    /// databases), or the others.
    fn take_next(&self, local: bool) -> (u64, Work, Arc<AtomicBool>) {
        let mut inner = lock(&self.inner);
        loop {
            if let Some(e) = inner
                .list
                .iter_mut()
                .find(|e| e.job.status == JobStatus::Queued && e.work.local() == local)
            {
                e.job.status = JobStatus::Running;
                return (e.job.id, e.work.clone(), e.cancel.clone());
            }
            inner = self.wake.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Records the stage of a job: `(emit now, refresh the tooltip, emit
    /// later)`. A new kind of stage, or a new step of a new project, is
    /// emitted at once; the rest at most every [`EMIT_INTERVAL`], and what
    /// was kept back at the end of it.
    fn set_stage(&self, id: u64, stage: Stage) -> (bool, bool, bool) {
        let mut inner = lock(&self.inner);
        let mut changed_kind = false;
        if let Some(e) = inner.list.iter_mut().find(|e| e.job.id == id) {
            changed_kind = match (&stage, e.job.stage.as_ref()) {
                (Stage::Step { done: a, .. }, Some(Stage::Step { done: b, .. })) => a != b,
                (s, old) => {
                    std::mem::discriminant(s)
                        != old.map_or(std::mem::discriminant(&Stage::Done), std::mem::discriminant)
                }
            };
            if matches!(stage, Stage::Step { .. }) {
                e.job.step = Some(stage.clone());
            }
            e.job.stage = Some(stage);
        }
        let now = Instant::now();
        let emit = changed_kind || inner.last_emit.is_none_or(|t| now - t >= EMIT_INTERVAL);
        let later = !emit && !inner.pending;
        if emit {
            inner.last_emit = Some(now);
            inner.pending = false;
        } else {
            inner.pending = true;
        }
        let tooltip = changed_kind
            || inner
                .last_tooltip
                .is_none_or(|t| now - t >= TOOLTIP_INTERVAL);
        if tooltip {
            inner.last_tooltip = Some(now);
        }
        (emit, tooltip, later)
    }

    /// The stage kept back is emitted now (`true` when there was one).
    fn take_pending(&self) -> bool {
        let mut inner = lock(&self.inner);
        let was = inner.pending;
        if was {
            inner.pending = false;
            inner.last_emit = Some(Instant::now());
        }
        was
    }

    fn finish(&self, id: u64, status: JobStatus, outcome: Option<JobOutcome>) {
        let mut inner = lock(&self.inner);
        if let Some(e) = inner.list.iter_mut().find(|e| e.job.id == id) {
            e.job.status = status;
            e.job.outcome = outcome;
        }
    }
}

/// `PHP`, `Node`, `pnpm`.
fn label(tool: &str) -> &'static str {
    match tool {
        "node" => "Node",
        "pnpm" => "pnpm",
        "yarn" => "Yarn",
        "bun" => "Bun",
        "deno" => "Deno",
        "java" => "Java",
        "python" => "Python",
        "uv" => "uv",
        "mysql" => "MySQL",
        "mailpit" => "Mailpit",
        "nginx" => "Nginx",
        "postgresql" => "PostgreSQL",
        "cloudflared" => "cloudflared",
        "composer" => "Composer",
        "git" => "Git",
        "sqlite" => "SQLite",
        "cleanup" => &i18n::t().jobs.cleanup,
        "project" => &i18n::t().jobs.project,
        // A managed CLI (phase 25): its ids are not the keys of the tools.
        id => match workbench_core::clis::find(id) {
            Some(c) => c.label.as_str(),
            None => "PHP",
        },
    }
}

/// Reports the progress of one job to the queue, the window and the tray.
struct JobProgress<'a> {
    app: &'a AppHandle,
    jobs: &'a Jobs,
    id: u64,
    cancel: Arc<AtomicBool>,
}

impl Progress for JobProgress<'_> {
    fn report(&self, stage: Stage) {
        let (emit, tooltip, later) = self.jobs.set_stage(self.id, stage);
        if emit {
            let _ = self.app.emit(JOBS_CHANGED, self.jobs.list());
        }
        if later {
            let app = self.app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(EMIT_INTERVAL);
                let jobs = &app.state::<AppState>().jobs;
                if jobs.take_pending() {
                    let _ = app.emit(JOBS_CHANGED, jobs.list());
                }
            });
        }
        if tooltip {
            tray::refresh_tooltip(self.app);
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

fn message(e: workbench_core::Error) -> String {
    use workbench_core::Error as E;
    match e {
        E::Network { .. } => tr!(i18n::t().jobs.partial, error = e),
        other => other.to_string(),
    }
}

fn run(
    app: &AppHandle,
    id: u64,
    work: &Work,
    cancel: Arc<AtomicBool>,
) -> (JobStatus, Option<JobOutcome>) {
    let state = app.state::<AppState>();
    let progress = JobProgress {
        app,
        jobs: &state.jobs,
        id,
        cancel,
    };
    let fetcher = match HttpFetcher::new() {
        Ok(f) => f,
        Err(e) => {
            return (
                JobStatus::Failed {
                    message: e.to_string(),
                },
                None,
            );
        }
    };
    let ins = Installer {
        layout: &state.layout,
        tools: Tools {
            fetcher: &fetcher,
            trash: &RecycleBin,
            progress: &progress,
        },
        php: &RealPhp,
    };
    let tool_ins = ToolInstaller {
        layout: &state.layout,
        tools: Tools {
            fetcher: &fetcher,
            trash: &RecycleBin,
            progress: &progress,
        },
        runner: &RealRunner,
    };
    let result = match work {
        Work::CleanScan => crate::cleanup::run_scan(app, &progress),
        Work::Setup { request, password } => {
            crate::setup::run_job(app, request, password.clone(), &progress)
        }
        Work::Import { plan, password } => {
            crate::transfer::run_job(app, plan, password.clone(), &progress)
        }
        Work::CleanRun { ids } => crate::cleanup::run_clean(app, ids, &progress),
        Work::DbImport { .. }
        | Work::DbExport { .. }
        | Work::DbBackup { .. }
        | Work::DbWipe { .. } => crate::databases::run_job(app, work, &progress),
        Work::SqliteBackup { .. }
        | Work::SqliteExport { .. }
        | Work::SqliteImport { .. }
        | Work::SqliteWipe { .. } => crate::sqlite::run_job(app, work, &progress),
        Work::NewProject { plan, password } => {
            crate::newproject::run_job(app, plan, password.clone(), &progress)
        }
        Work::DeleteProject {
            folder,
            options,
            password,
            ..
        } => crate::projects::run_delete(app, folder, *options, password.clone(), &progress),
        Work::ToolInstall(plan) => tools::install(&tool_ins, plan).map(|o| {
            // The settings of Workbench for a first Git (`etc\git\gitconfig`)
            // are not written here: the Git page shows their diff and asks.
            JobOutcome {
                downloaded: o.downloaded,
                final_problem: o.final_problem,
                version_output: Some(o.version_output),
                npm: o.npm,
                ..JobOutcome::default()
            }
        }),
        Work::Cli { cli, plan } => workbench_core::clis::install(&tool_ins, cli, plan).map(|o| {
            let update = plan.replaces.is_some();
            JobOutcome {
                downloaded: !plan.downloaded,
                switched: update,
                old_removed: update && o.notes.is_empty(),
                remove_problem: (!o.notes.is_empty()).then(|| o.notes.join("; ")),
                version_output: Some(o.version),
                ..JobOutcome::default()
            }
        }),
        Work::ToolUpdate { plan, opts } => {
            tools::apply_update(&tool_ins, plan, *opts).map(|o| JobOutcome {
                downloaded: o.install.downloaded,
                final_problem: o.install.final_problem,
                switched: o.switched,
                old_removed: o.old_removed,
                remove_problem: o.remove_problem,
                version_output: Some(o.install.version_output),
                npm: o.install.npm,
                ..JobOutcome::default()
            })
        }
        Work::Install(plan) => install::install(&ins, plan).map(|o| {
            // A newer patch of a line moves its sites to it.
            crate::services::web_changed(app);
            JobOutcome {
                downloaded: o.downloaded,
                not_applied: o.not_applied,
                final_problem: o.final_problem,
                ..JobOutcome::default()
            }
        }),
        Work::Update { plan, opts } => {
            // php-cgi.exe keeps the old folder open: its group stops, and
            // the sites follow the new build at the end.
            crate::services::stop_group_of(&state, &plan.from);
            let r = install::apply_update(&ins, plan, *opts);
            crate::services::web_changed(app);
            r.map(|o| JobOutcome {
                downloaded: o.install.downloaded,
                not_applied: o.install.not_applied,
                final_problem: o.install.final_problem,
                switched: o.switched,
                missing_dlls: o.missing_dlls,
                old_removed: o.old_removed,
                remove_problem: o.remove_problem,
                ..JobOutcome::default()
            })
        }
    };
    match result {
        Ok(o) => (JobStatus::Done, Some(o)),
        Err(workbench_core::Error::Cancelled) => (JobStatus::Cancelled, None),
        Err(e) => (
            JobStatus::Failed {
                message: message(e),
            },
            None,
        ),
    }
}

/// Starts the worker threads (the versions and the Cleanup). Called once,
/// from `setup`.
pub fn start(app: &AppHandle) {
    for cleanup in [false, true] {
        worker(app, cleanup);
    }
}

fn worker(app: &AppHandle, cleanup: bool) {
    let app = app.clone();
    let name = if cleanup {
        "workbench-cleanup"
    } else {
        "workbench-jobs"
    };
    let _ = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            loop {
                let jobs = &app.state::<AppState>().jobs;
                let (id, work, cancel) = jobs.take_next(cleanup);
                let _ = app.emit(JOBS_CHANGED, jobs.list());
                tray::refresh_tooltip(&app);
                let (status, outcome) = run(&app, id, &work, cancel);
                jobs.finish(id, status, outcome);
                let _ = app.emit(JOBS_CHANGED, jobs.list());
                tray::refresh(&app);
            }
        });
}

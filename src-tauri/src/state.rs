//! Shared app state and the snapshot of the environment read from the core.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use serde::Serialize;
use tauri::tray::TrayIcon;
use workbench_core::appsettings::{
    self,
    features::{self, Areas},
};
use workbench_core::integration::{self, IntegratePlan, Status};
use workbench_core::php::discovery;
use workbench_core::php::extensions::IniEdit;
use workbench_core::php::install::UpdatePlan;
use workbench_core::php::overrides::MigrationBuild;
use workbench_core::php::profile_edit::{ApplyAllPlan, ProfileSave};
use workbench_core::php::remove::RemovePlan;
use workbench_core::php::{self, Active};
use workbench_core::platform::env::EnvKey;
use workbench_core::platform::junction::LinkState;
use workbench_core::platform::userpath::PathEdit;
use workbench_core::root::{self, TestEnv};
use workbench_core::services::ExternalService;
use workbench_core::services::supervisor::{ServiceStatus, Supervisor};
use workbench_core::tools::{self, Tool, ToolUpdatePlan};
use workbench_core::{Layout, Result, platform::autostart};

use crate::i18n;
use crate::jobs::Jobs;
use crate::tr;

/// A fix planned by the window and waiting for "Aplicar". Applying uses this
/// plan, so a value that changed in between is refused by the core.
pub enum PendingFix {
    Path(PathEdit),
    Integrate(Box<IntegratePlan>),
    MigrateNvm(workbench_core::tools::nvm::MigratePlan),
    MigrateLayout(Box<workbench_core::integration::layout_migrate::LayoutPlan>),
    RepairRoot(Box<workbench_core::integration::root_repair::RepairPlan>),
    MigrateComposer(workbench_core::tools::composer::MigratePlan),
    RepairGit(workbench_core::tools::git::RepairPlan),
}

/// A change to a file of the user's Git planned on the Git page and waiting
/// for the confirmation. Only the masked diff goes to the page; applying uses
/// this plan, and the core refuses when the file is no longer the one planned.
pub enum PendingGit {
    File(workbench_core::git::FilePlan),
    Repair(workbench_core::tools::git::RepairPlan),
}

/// `--root=X` as `--root X`, for the flags of the root: an app that ignored the
/// first form would work on the real root.
pub fn split_flags(args: impl IntoIterator<Item = String>) -> Vec<String> {
    const FLAGS: [&str; 6] = [
        "--root",
        "--user-env-key",
        "--system-env-key",
        "--run-key",
        "--home",
        "--update-dir",
    ];
    args.into_iter()
        .flat_map(|a| match a.split_once('=') {
            Some((flag, value)) if FLAGS.contains(&flag) => {
                vec![flag.to_string(), value.to_string()]
            }
            _ => vec![a],
        })
        .collect()
}

/// Managed by Tauri (`app.state::<AppState>()`).
pub struct AppState {
    pub layout: Layout,
    pub user: EnvKey,
    pub system: EnvKey,
    /// Key of "Iniciar com o Windows" (`HKCU\...\Run`).
    pub run: EnvKey,
    /// Started with `--tray` (Windows logon, or `wb`): no window at start.
    pub start_in_tray: bool,
    /// Keeps the tray icon alive (it disappears when the last handle drops).
    pub tray: Mutex<Option<TrayIcon>>,
    /// Last menu refresh triggered by hovering the icon.
    pub last_hover_refresh: Mutex<Option<Instant>>,
    /// True while a confirmation dialog is open.
    pub dialog_open: AtomicBool,
    /// True while the window is being created.
    pub window_opening: AtomicBool,
    /// When the window started opening (taken by `window_ready`).
    pub window_started: Mutex<Option<Instant>>,
    /// Time from "open" to the first render of the last window, in ms.
    pub last_open_ms: Mutex<Option<u64>>,
    pub pending_fix: Mutex<Option<PendingFix>>,
    /// The plan of the Git page (phase 18).
    pub pending_git: Mutex<Option<PendingGit>>,
    /// The last import planned (phase 23): the page only chooses.
    pub pending_import: Mutex<Option<(u64, workbench_core::transfer::ImportPlan)>>,
    /// `--home <folder>`: the profile of a test run (next to `--root`).
    pub home: Option<PathBuf>,
    /// Plans shown in the window and waiting for confirmation.
    pub pending_update: Mutex<Option<UpdatePlan>>,
    pub pending_remove: Mutex<Option<RemovePlan>>,
    pub pending_edit: Mutex<Option<IniEdit>>,
    /// Plans of the profile screen.
    pub pending_save: Mutex<Option<ProfileSave>>,
    pub pending_apply_all: Mutex<Option<ApplyAllPlan>>,
    pub pending_migration: Mutex<Option<Vec<MigrationBuild>>>,
    /// Plans of the Node and pnpm screens.
    pub pending_tool_update: Mutex<Option<ToolUpdatePlan>>,
    pub pending_tool_remove: Mutex<Option<(Tool, RemovePlan)>>,
    /// The sites file planned on the Sites screen (phase 9).
    pub pending_sites: Mutex<Option<workbench_core::web::sites::SitesFile>>,
    /// Page the next window opens on ("Perfil do PHP…" in the tray).
    pub start_page: Mutex<Option<String>>,
    /// Another root that was opened while this one runs (phase 23).
    pub relaunch: Mutex<Option<crate::instance::Relaunch>>,
    /// The update of Workbench itself (phase 24).
    pub self_update: crate::selfupdate::UpdateHost,
    /// `--update-dir <folder>`: the releases of a test root.
    pub update_dir: Option<PathBuf>,
    /// The swap that brought this process, taken when the services start.
    pub startup: Mutex<Option<workbench_core::selfupdate::Startup>>,
    /// Downloads and installs.
    pub jobs: Jobs,
    /// The services (phase 8): set once, in `setup`.
    pub supervisor: OnceLock<Supervisor>,
    /// Why the pipe for `wb` could not be served, if it could not.
    pub pipe_error: Mutex<Option<String>>,
    /// The DNS of the local domains (phase 10).
    pub dns: crate::dns::DnsHost,
    /// The Cleanup (phase 11): the caches of WebView2 go when the window
    /// closes.
    pub clean_webview_on_close: AtomicBool,
}

impl AppState {
    /// The areas in use (phase 25). The first time a configured root is read
    /// (it has `data\settings.json`; the assistant counts on it to know a
    /// new root), the map is written from what is installed.
    pub fn areas(&self) -> Areas {
        let Ok(mut s) = appsettings::load(&self.layout) else {
            return Areas::all();
        };
        if self.layout.settings_path().is_file() && features::settle(&self.layout, &mut s) {
            let _ = appsettings::save(&self.layout, &s);
        }
        Areas::from_settings(&s)
    }

    /// Real keys and `C:\workbench`, unless the hidden test flags are given:
    /// `--root <folder>`, `--user-env-key`, `--system-env-key` and
    /// `--run-key`, the keys only under `HKCU\Software\WorkbenchTest\`.
    /// `--tray` starts without the window.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> std::result::Result<Self, String> {
        let mut flag_root: Option<PathBuf> = None;
        let mut flags = TestEnv::default();
        let mut start_in_tray = false;
        let mut update_dir: Option<PathBuf> = None;
        let mut it = args.into_iter().skip(1);
        while let Some(a) = it.next() {
            let flag = a.as_str();
            if flag == autostart::TRAY_ARG {
                start_in_tray = true;
                continue;
            }
            if !matches!(
                flag,
                "--root"
                    | "--user-env-key"
                    | "--system-env-key"
                    | "--run-key"
                    | "--home"
                    | "--update-dir"
            ) {
                continue;
            }
            let v = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
            match flag {
                "--root" => flag_root = Some(PathBuf::from(v)),
                "--user-env-key" => flags.user_env_key = Some(v),
                "--system-env-key" => flags.system_env_key = Some(v),
                "--home" => flags.home = Some(PathBuf::from(v)),
                "--update-dir" => update_dir = Some(PathBuf::from(v)),
                _ => flags.run_key = Some(v),
            }
        }
        // The root: `--root`, else the one that holds this executable, else
        // `C:\workbench` (phase 23). A test root without fake keys has no
        // user key and no Run key: it refuses to write the real ones.
        let exe = std::env::current_exe().ok();
        let layout = root::resolve(flag_root.as_deref(), exe.as_deref()).layout;
        let env = root::env_for(&layout, flags).map_err(|e| e.to_string())?;
        let (user, system, run, home) = (env.user, env.system, env.run, env.home);
        Ok(AppState {
            home,
            layout,
            user,
            system,
            run,
            start_in_tray,
            tray: Mutex::new(None),
            last_hover_refresh: Mutex::new(None),
            dialog_open: AtomicBool::new(false),
            window_opening: AtomicBool::new(false),
            window_started: Mutex::new(None),
            last_open_ms: Mutex::new(None),
            pending_fix: Mutex::new(None),
            pending_git: Mutex::new(None),
            pending_import: Mutex::new(None),
            pending_update: Mutex::new(None),
            pending_remove: Mutex::new(None),
            pending_sites: Mutex::new(None),
            pending_edit: Mutex::new(None),
            pending_save: Mutex::new(None),
            pending_apply_all: Mutex::new(None),
            pending_migration: Mutex::new(None),
            pending_tool_update: Mutex::new(None),
            pending_tool_remove: Mutex::new(None),
            start_page: Mutex::new(None),
            relaunch: Mutex::new(None),
            self_update: crate::selfupdate::UpdateHost::default(),
            update_dir,
            startup: Mutex::new(None),
            jobs: Jobs::default(),
            supervisor: OnceLock::new(),
            pipe_error: Mutex::new(None),
            dns: crate::dns::DnsHost::default(),
            clean_webview_on_close: AtomicBool::new(false),
        })
    }

    /// Where the Git config, the ignore file and the SSH keys are: the real
    /// profile for the real root, a folder of the test otherwise.
    pub fn git_env(&self) -> std::result::Result<workbench_core::git::GitEnv, String> {
        workbench_core::git::GitEnv::for_layout(&self.layout, self.home.as_deref())
            .map_err(|e| e.to_string())
    }

    /// True for a test root (a flag, the marker or `%TEMP%`) or when a fake
    /// key is given: nothing reaches the real environment.
    pub fn is_test(&self) -> bool {
        !self.layout.is_real() || self.user.is_test() || self.system.is_test() || self.run.is_test()
    }
}

/// Locks a mutex, ignoring poisoning (the data are plain values).
pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A PHP build, as the menu and the window show it.
#[derive(Debug, Clone, Serialize)]
pub struct Build {
    pub name: String,
    pub dir: String,
    pub version: String,
    pub compiler: String,
    pub active: bool,
}

/// Everything the tray menu shows. Cheap to read: no `php.exe` runs.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// Version of the active build (`8.4.27-1`).
    pub active: Option<String>,
    /// Why there is no active build (in Portuguese, for the UI).
    pub active_problem: Option<String>,
    pub builds: Vec<Build>,
    pub integration: Status,
    pub node: ToolSnapshot,
    pub pnpm: ToolSnapshot,
    /// Phase 19: Yarn, Bun and Deno.
    pub yarn: ToolSnapshot,
    pub bun: ToolSnapshot,
    pub deno: ToolSnapshot,
    /// Phase 14: Python and uv.
    pub python: ToolSnapshot,
    pub uv: ToolSnapshot,
    /// Phase 20: the JDKs.
    pub java: ToolSnapshot,
    /// Phase 21: the `sqlite3` of the projects.
    pub sqlite: ToolSnapshot,
    /// Phase 8: the versions of MySQL and Mailpit, and the services.
    pub mysql: ToolSnapshot,
    pub mailpit: ToolSnapshot,
    /// Phase 9: the Nginx versions and the sites (name, address).
    pub nginx: ToolSnapshot,
    /// Phase 12: the versions of the PostgreSQL of Workbench.
    pub postgresql: ToolSnapshot,
    /// Phase 13: the client of the Quick Tunnel.
    pub cloudflared: ToolSnapshot,
    /// Phase 18: the Composer versions.
    pub composer: ToolSnapshot,
    /// Phase 18: the Git of Workbench (one version).
    pub git: ToolSnapshot,
    pub sites: Vec<(String, String)>,
    pub services: Vec<ServiceStatus>,
    /// The PostgreSQL services of Windows (the PG 17 of before), as a state.
    pub windows: Vec<ExternalService>,
    /// Phase 25: the areas in use (Settings > Tools in use), on or off.
    pub features: std::collections::BTreeMap<&'static str, bool>,
}

/// An installed Node or pnpm version.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolVersion {
    pub name: String,
    pub dir: String,
    pub version: String,
    pub active: bool,
    /// Node: the npm of the version (`node_modules\npm\package.json`).
    pub npm: Option<String>,
    /// Node: global npm packages of the version; Python: the packages
    /// installed with pip (besides pip, setuptools and wheel).
    pub globals: Vec<String>,
    /// Python: the pip of the version (`pip-<v>.dist-info`).
    pub pip: Option<String>,
    /// Java: the build of its `release` file.
    pub build: Option<String>,
    /// The version resource of `node.exe` does not match the folder.
    pub problem: Option<String>,
}

/// Node or pnpm, as the menu and the window show it. Cheap: no program runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSnapshot {
    pub active: Option<String>,
    pub active_problem: Option<String>,
    pub versions: Vec<ToolVersion>,
    /// `bin\node\current` / `bin\pnpm\current`.
    pub link: String,
    /// `bin\node` / `bin\pnpm`.
    pub dir: String,
}

fn pip_version(dir: &std::path::Path) -> Option<String> {
    std::fs::read_dir(dir.join(r"Lib\site-packages"))
        .ok()?
        .flatten()
        .find_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix("pip-")?
                .strip_suffix(".dist-info")
                .map(str::to_string)
        })
}

fn npm_version(dir: &std::path::Path) -> Option<String> {
    let t = std::fs::read_to_string(dir.join(r"node_modules\npm\package.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    v.get("version")?.as_str().map(str::to_string)
}

/// `17.0.21.1+1-LTS`, from the `release` file (Java 8 has none).
fn java_build(dir: &std::path::Path) -> Option<String> {
    workbench_core::tools::java::read_release(dir)?.remove("JAVA_RUNTIME_VERSION")
}

pub fn tool_snapshot(layout: &Layout, t: Tool) -> Result<ToolSnapshot> {
    let found = tools::discover(layout, t)?;
    let active = tools::active(layout, &found)?;
    let active_name = active.install().map(|i| i.name.clone());
    let problem = match &active {
        workbench_core::install::current::Active::Build { .. } => None,
        workbench_core::install::current::Active::Unknown { link } => match link {
            LinkState::Missing if found.installs.is_empty() => None,
            LinkState::Missing => Some(tr!(
                i18n::t().state.no_active_missing,
                link = t.current_link(layout).display()
            )),
            _ => Some(tr!(
                i18n::t().state.not_a_version,
                link = t.current_link(layout).display(),
                tool = t.key()
            )),
        },
    };
    let versions = found
        .installs
        .iter()
        .map(|i| ToolVersion {
            name: i.name.clone(),
            dir: i.dir.display().to_string(),
            version: i.version.to_string(),
            active: active_name.as_deref() == Some(i.name.as_str()),
            npm: (t == Tool::Node).then(|| npm_version(&i.dir)).flatten(),
            globals: match t {
                Tool::Node => workbench_core::tools::node::globals(&i.dir),
                Tool::Python => workbench_core::tools::python::globals(&i.dir),
                _ => Vec::new(),
            },
            pip: (t == Tool::Python).then(|| pip_version(&i.dir)).flatten(),
            build: (t == Tool::Java).then(|| java_build(&i.dir)).flatten(),
            problem: match &i.check {
                workbench_core::php::discovery::BuildCheck::VersionMismatch { found } => {
                    Some(format!(
                        "{} diz {found}",
                        std::path::Path::new(t.exe())
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ))
                }
                _ => None,
            },
        })
        .collect();
    Ok(ToolSnapshot {
        active: active.install().map(|i| i.version.to_string()),
        active_problem: problem,
        versions,
        link: t.current_link(layout).display().to_string(),
        dir: t.dir(layout).display().to_string(),
    })
}

/// A tool of an area that is off (phase 25): not scanned, shown as not
/// installed.
fn tool_off(layout: &Layout, t: Tool) -> ToolSnapshot {
    ToolSnapshot {
        active: None,
        active_problem: None,
        versions: Vec::new(),
        link: t.current_link(layout).display().to_string(),
        dir: t.dir(layout).display().to_string(),
    }
}

pub fn snapshot(state: &AppState) -> Result<Snapshot> {
    let areas = state.areas();
    let layout = &state.layout;
    let tool = |t: Tool| -> Result<ToolSnapshot> {
        if areas.tool_on(t) {
            tool_snapshot(layout, t)
        } else {
            Ok(tool_off(layout, t))
        }
    };
    let php_on = areas.is_on(features::Area::Php);
    let found = if php_on {
        discovery::discover(&state.layout)?
    } else {
        discovery::Discovery::default()
    };
    let active = php::active(&state.layout, &found)?;
    let (active_name, active_version, problem) = match &active {
        Active::Build { install } => (
            Some(install.name.clone()),
            Some(install.build.version.to_string()),
            None,
        ),
        Active::Unknown { .. } if !php_on => (None, None, None),
        Active::Unknown { link } => (None, None, Some(describe(link))),
    };
    let builds = found
        .installs
        .iter()
        .map(|i| Build {
            name: i.name.clone(),
            dir: i.dir.display().to_string(),
            version: i.build.version.to_string(),
            compiler: i.build.compiler.to_string(),
            active: active_name.as_deref() == Some(i.name.as_str()),
        })
        .collect();
    Ok(Snapshot {
        active: active_version,
        active_problem: problem,
        builds,
        integration: integration::status(&state.layout, &state.user)?,
        node: tool(Tool::Node)?,
        pnpm: tool(Tool::Pnpm)?,
        yarn: tool(Tool::Yarn)?,
        bun: tool(Tool::Bun)?,
        deno: tool(Tool::Deno)?,
        python: tool(Tool::Python)?,
        uv: tool(Tool::Uv)?,
        java: tool(Tool::Java)?,
        sqlite: tool(Tool::Sqlite)?,
        mysql: tool(Tool::Mysql)?,
        mailpit: tool(Tool::Mailpit)?,
        nginx: tool(Tool::Nginx)?,
        postgresql: tool(Tool::Postgres)?,
        cloudflared: tool(Tool::Cloudflared)?,
        composer: tool(Tool::Composer)?,
        git: tool(Tool::Git)?,
        sites: if areas.is_on(features::Area::Web) {
            crate::web::tray_sites(state)
        } else {
            Vec::new()
        },
        services: state
            .supervisor
            .get()
            .map(|s| s.status())
            .unwrap_or_default(),
        windows: if areas.is_on(features::Area::Postgresql) {
            workbench_core::services::windows_postgres()
        } else {
            Vec::new()
        },
        features: areas.map(),
    })
}

fn describe(link: &LinkState) -> String {
    match link {
        LinkState::Missing => i18n::t().state.php_missing.clone(),
        LinkState::NotAJunction => i18n::t().state.php_not_junction.clone(),
        LinkState::Dangling(_) => i18n::t().state.php_dangling.clone(),
        LinkState::Junction(_) => i18n::t().state.php_outside.clone(),
    }
}

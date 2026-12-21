//! What every command uses: the root and the registry keys of this run, the
//! tray it talks to, the catalog and progress of the downloads, and the JSON
//! and simulation output.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use workbench_core::git::GitEnv;
use workbench_core::install::download::{
    DirFetcher, Fetcher, FolderTrash, HttpFetcher, Progress, RecycleBin, Stage, Tools, Trash,
};
use workbench_core::php::catalog;
use workbench_core::php::catalog::{Catalog, Refresh};
use workbench_core::platform::env::{EnvKey, Scope};
use workbench_core::platform::{autostart, winapi};
use workbench_core::root::{self, TestEnv};
use workbench_core::tools::Tool;
use workbench_core::{Error, Layout};

use crate::Global;
use crate::cmd::service;

pub struct Ctx {
    pub layout: Layout,
    pub user: EnvKey,
    pub system: EnvKey,
    pub run: EnvKey,
    pub catalog_dir: Option<PathBuf>,
    pub trash_dir: Option<PathBuf>,
    pub home: Option<PathBuf>,
}

impl Ctx {
    /// Where the Git config, the ignore file and the SSH keys are (see
    /// [GitEnv::for_layout]).
    pub fn git_env(&self) -> Result<GitEnv, Error> {
        GitEnv::for_layout(&self.layout, self.home.as_deref())
    }

    pub fn new(g: &Global) -> Result<Self, Error> {
        // The root: `--root`, else the one that holds this executable, else
        // `C:\workbench` (phase 23). A test root without fake keys has no
        // user key and no Run key: it refuses to write the real ones.
        let exe = std::env::current_exe().ok();
        let layout = root::resolve(g.root.as_deref(), exe.as_deref()).layout;
        let env = root::env_for(
            &layout,
            TestEnv {
                user_env_key: g.user_env_key.clone(),
                system_env_key: g.system_env_key.clone(),
                run_key: g.run_key.clone(),
                home: g.home.clone(),
            },
        )?;
        Ok(Ctx {
            layout,
            user: env.user,
            system: env.system,
            run: env.run,
            catalog_dir: g.catalog_dir.clone(),
            trash_dir: g.trash_dir.clone(),
            home: env.home,
        })
    }

    pub fn key(&self, scope: Scope) -> &EnvKey {
        match scope {
            Scope::User => &self.user,
            Scope::System => &self.system,
        }
    }
}

/// The hidden test flags, for the tray `wb` opens.
pub fn tray_args(g: &Global) -> Vec<String> {
    // Opened for a command: the tray only, no window.
    let mut a = vec![autostart::TRAY_ARG.to_string()];
    for (flag, v) in [
        ("--root", g.root.as_ref().map(|p| p.display().to_string())),
        ("--user-env-key", g.user_env_key.clone()),
        ("--system-env-key", g.system_env_key.clone()),
        ("--run-key", g.run_key.clone()),
        (
            "--update-dir",
            g.update_dir.as_ref().map(|p| p.display().to_string()),
        ),
    ] {
        if let Some(v) = v {
            a.push(flag.to_string());
            a.push(v);
        }
    }
    a
}

pub fn tray_ctx<'a>(ctx: &'a Ctx, g: &Global) -> service::TrayCtx<'a> {
    service::TrayCtx {
        layout: &ctx.layout,
        tray_args: tray_args(g),
    }
}

pub(crate) fn print_json<T: serde::Serialize>(v: &T) {
    println!(
        "{}",
        serde_json::to_string_pretty(v).unwrap_or_else(|e| format!("\"{e}\""))
    );
}

/// What the version commands need besides the layout.
pub struct VersionCtx<'a> {
    pub layout: &'a Layout,
    pub(crate) fetcher: Box<dyn Fetcher>,
    pub(crate) trash: Box<dyn Trash>,
}

impl<'a> VersionCtx<'a> {
    /// The network, or a local folder (`--catalog-dir`, tests); the Recycle
    /// Bin, or a folder (`--trash-dir`, tests).
    pub fn new(
        layout: &'a Layout,
        catalog_dir: Option<&std::path::Path>,
        trash_dir: Option<&std::path::Path>,
    ) -> Result<Self, Error> {
        let fetcher: Box<dyn Fetcher> = match catalog_dir {
            Some(d) => Box::new(DirFetcher {
                dir: d.to_path_buf(),
            }),
            None => Box::new(HttpFetcher::new()?),
        };
        let trash: Box<dyn Trash> = match trash_dir {
            Some(d) => Box::new(FolderTrash {
                dir: d.to_path_buf(),
            }),
            None => Box::new(RecycleBin),
        };
        Ok(VersionCtx {
            layout,
            fetcher,
            trash,
        })
    }

    /// The tools of a download outside the version commands.
    pub(crate) fn tools<'b>(&'b self, progress: &'b CliProgress) -> Tools<'b> {
        Tools {
            fetcher: self.fetcher.as_ref(),
            trash: self.trash.as_ref(),
            progress,
        }
    }

    pub fn catalog(&self, refresh: Refresh) -> Result<Catalog, Error> {
        let c = catalog::load(self.layout, self.fetcher.as_ref(), refresh)?;
        if let Some(e) = &c.refresh_error {
            eprintln!(
                "warning: could not refresh the list ({e}); using the one from {}",
                c.fetched_at.as_deref().unwrap_or("?")
            );
        }
        Ok(c)
    }
}

/// Progress on stderr; the first Ctrl+C cancels.
pub(crate) struct CliProgress {
    cancel: &'static AtomicBool,
    last: Mutex<String>,
    /// `None` for PHP.
    tool: Option<Tool>,
    /// The update of Workbench itself.
    own: bool,
    /// A managed CLI (phase 25): its id and its executable.
    cli: Option<(String, String)>,
}

impl CliProgress {
    pub(crate) fn new() -> Self {
        CliProgress {
            cancel: winapi::catch_ctrl_c(),
            last: Mutex::new(String::new()),
            tool: None,
            own: false,
            cli: None,
        }
    }

    /// The progress of the install of a managed CLI.
    pub(crate) fn for_cli(id: &str, exe: &str) -> Self {
        CliProgress {
            cli: Some((id.to_string(), exe.to_string())),
            ..CliProgress::new()
        }
    }

    /// The progress of the update of Workbench itself.
    pub(crate) fn for_self() -> Self {
        CliProgress {
            own: true,
            ..CliProgress::new()
        }
    }

    /// The progress of a Node or pnpm install.
    pub(crate) fn for_tool(t: Tool) -> Self {
        CliProgress {
            tool: Some(t),
            ..CliProgress::new()
        }
    }

    pub(crate) fn finish(&self) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.starts_with('\r') {
            eprintln!();
        }
        last.clear();
    }
}

pub fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

impl Progress for CliProgress {
    fn report(&self, stage: Stage) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        let text = match &stage {
            Stage::Downloading { file, done, total } => {
                let pct = total
                    .filter(|t| *t > 0)
                    .map(|t| format!(" ({}%)", done * 100 / t))
                    .unwrap_or_default();
                let of = total.map(|t| format!(" of {}", mb(t))).unwrap_or_default();
                format!("\r  downloading {file}: {}{of}{pct}   ", mb(*done))
            }
            Stage::Resolving => match self.tool {
                Some(Tool::Mysql) => "  reading the MD5".into(),
                _ => "  checking the SHA-256".into(),
            },
            Stage::Verifying { file } => format!("  verifying {file}"),
            Stage::Extracting { done, total } if *total > 0 && self.tool == Some(Tool::Python) => {
                format!(
                    "\r  extracting to tmp\\staging: {} of {}   ",
                    mb(*done),
                    mb(*total)
                )
            }
            Stage::Extracting { done, total } if *total > 0 => {
                format!("\r  extracting to tmp\\staging: {done} of {total} files   ")
            }
            Stage::Extracting { .. } => "  extracting to tmp\\staging".into(),
            Stage::Checking if self.own => {
                "  checking Workbench.exe and wb.exe (product, version, signature)".into()
            }
            Stage::Checking if self.cli.is_some() => {
                let (_, exe) = self.cli.as_ref().expect("a CLI");
                format!("  checking {exe} (signature, version)")
            }
            Stage::Configuring | Stage::Validating if self.cli.is_some() => return,
            Stage::Moving if self.cli.is_some() => {
                let (id, _) = self.cli.as_ref().expect("a CLI");
                format!("  moving into bin\\{id}")
            }
            Stage::Checking => match self.tool {
                None => "  checking php.exe (php -n -v, version resource)".into(),
                Some(Tool::Node) => "  checking node.exe (node -v, version resource)".into(),
                Some(Tool::Pnpm) => "  checking pnpm.exe (pnpm -v)".into(),
                Some(Tool::Mysql) => {
                    r"  checking bin\mysqld.exe (mysqld --version, version resource) and the clients"
                        .into()
                }
                Some(Tool::Mailpit) => "  checking mailpit.exe (the version inside, mailpit -h)".into(),
                Some(Tool::Nginx) => "  checking nginx.exe (the size of the listing, nginx -v)".into(),
                Some(Tool::Postgres) => {
                    r"  checking bin\postgres.exe (postgres --version) and the clients".into()
                }
                Some(Tool::Cloudflared) => {
                    "  checking cloudflared.exe (signature, --version, tunnel --help)".into()
                }
                Some(Tool::Python) => "  checking python.exe (python -V, the core DLL)".into(),
                Some(Tool::Uv) => "  checking uv.exe (uv --version)".into(),
                Some(Tool::Bun) => "  checking bun.exe (bun --version)".into(),
                Some(Tool::Deno) => "  checking deno.exe (deno --version)".into(),
                Some(Tool::Sqlite) => "  checking sqlite3.exe (64-bit, sqlite3 -version)".into(),
                Some(Tool::Java) => {
                    "  checking java.exe and javac.exe (signature, java -version, javac -version)"
                        .into()
                }
                Some(Tool::Composer) => "  checking composer.phar (php composer.phar --version)".into(),
                Some(Tool::Git) => "  checking git.exe (git --version, git lfs version)".into(),
                Some(Tool::Yarn) => "  checking bin\\yarn.js (node bin\\yarn.js --version)".into(),
            },
            Stage::Configuring => match self.tool {
                None => "  PECL extensions and php.ini from the profile".into(),
                Some(Tool::Node) => "  etc\\npmrc: the npm cache in data\\npm\\cache".into(),
                Some(Tool::Python) => {
                    "  python3.exe and the pip launchers (Scripts)".into()
                }
                Some(_) => return,
            },
            Stage::Validating => match self.tool {
                None => "  php -m against the profile".into(),
                Some(Tool::Node) => "  npm -v and npm config get cache".into(),
                Some(Tool::Python) => "  ssl, sqlite3, venv and pip".into(),
                Some(_) => return,
            },
            Stage::Moving => match self.tool {
                None => "  moving into bin\\php".into(),
                Some(t) => format!("  moving into bin\\{}", t.key()),
            },
            Stage::Scanning { what, done, total } => {
                format!("\r  measuring {done}/{total}: {what:<40.40}")
            }
            Stage::Cleaning { what, done, total } => {
                format!("\r  removing {}/{total}: {what:<40.40}", done + 1)
            }
            Stage::Transferring { what, done, .. } => {
                format!("\r  {what}: {:.1} MB", *done as f64 / 1_048_576.0)
            }
            // A step of a new project: each line of the command shows as it comes.
            Stage::Step {
                what,
                done,
                total,
                line,
                ..
            } => match line {
                Some(l) => format!("    {l}"),
                None => format!("[{}/{total}] {what}", done + 1),
            },
            Stage::Done => return,
        };
        if *last == text {
            return;
        }
        if text.starts_with('\r') {
            eprint!("{text}");
            let _ = std::io::stderr().flush();
        } else {
            if last.starts_with('\r') {
                eprintln!();
            }
            eprintln!("{text}");
        }
        *last = text;
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

pub(crate) fn simulation(what: &str) {
    println!();
    println!("Simulation: nothing was changed. Run again with --apply to {what}.");
}

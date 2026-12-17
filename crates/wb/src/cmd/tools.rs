//! The version commands every tool shares (`list|current|use|available|install|
//! update|remove`), for Node, pnpm, Python, uv, MySQL, PostgreSQL, Mailpit, Nginx
//! and cloudflared (phases 7 to 14), with the same model as `wb php`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Subcommand;
use workbench_core::install::download::Tools;
use workbench_core::integration::{self, Leftovers};
use workbench_core::php::catalog::{EntryState, Refresh};
use workbench_core::php::install::UpdateOptions;
use workbench_core::php::remove::RemovePlan;
use workbench_core::platform::env::EnvKey;
use workbench_core::platform::exec::RealRunner;
use workbench_core::platform::{env, pathvar};
use workbench_core::projects::python_project;
use workbench_core::projects::versions::Runtime;
use workbench_core::tools::{
    Channel, Tool, ToolCatalog, ToolInstallPlan, ToolInstaller, ToolOutcome, ToolUpdatePlan,
    packages,
};
use workbench_core::{Error, Layout, tools};

use crate::cmd::system;
use crate::ctx::{CliProgress, Ctx, VersionCtx, print_json, simulation};

/// The commands shared by `wb node` and `wb pnpm`.
#[derive(Subcommand)]
pub enum ToolCommand {
    /// List the versions installed (* = active).
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show the active version (the target of the current junction).
    Current {
        #[arg(long)]
        json: bool,
    },
    /// Switch the active version: 24, 24.22, 24.22.3 or a folder name.
    Use { version: String },
    /// List the versions that can be downloaded.
    Available {
        /// Download the list again (it is cached for 12 hours).
        #[arg(long)]
        refresh: bool,
        /// Show every patch, not only the newest of each line.
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Download (SHA-256 checked) and install a version: 26, 26.13.1,
    /// latest; for Node also lts or lts/<codename>.
    Install {
        version: String,
        #[arg(long)]
        apply: bool,
    },
    /// Install the newest patch of the same major line next to the old one;
    /// the old one goes to the Recycle Bin (--keep-old keeps it).
    Update {
        version: Option<String>,
        #[arg(long, conflicts_with = "version")]
        all: bool,
        /// Keep the junction on the old version.
        #[arg(long)]
        no_use: bool,
        #[arg(long)]
        keep_old: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Move a version to the Recycle Bin (the active one only when it is the
    /// only version of an optional tool: all but Nginx, MySQL and PostgreSQL).
    /// Its downloaded package is deleted too.
    Remove {
        version: String,
        #[arg(long)]
        apply: bool,
        /// Keep the downloaded package in data\downloads.
        #[arg(long)]
        keep_package: bool,
    },
    /// Delete for good the downloaded package of a version (it is deleted
    /// after an install; this is for one that stayed).
    DeletePackage {
        version: String,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand)]
pub enum PnpmCommand {
    #[command(flatten)]
    Common(ToolCommand),
}

const CATALOG_MAX_AGE: Duration = Duration::from_secs(12 * 3600);

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

fn catalog(v: &VersionCtx<'_>, t: Tool, refresh: Refresh) -> Result<ToolCatalog, Error> {
    let c = tools::load_catalog(v.layout, t, v.fetcher.as_ref(), refresh)?;
    if let Some(e) = &c.refresh_error {
        eprintln!(
            "warning: could not refresh the list ({e}); using the one from {}",
            c.fetched_at.as_deref().unwrap_or("?")
        );
    }
    Ok(c)
}

fn active_name(layout: &Layout, t: Tool) -> Result<Option<String>, Error> {
    let found = tools::discover(layout, t)?;
    Ok(tools::active(layout, &found)?
        .install()
        .map(|i| i.name.clone()))
}

fn exit_for(t: Tool, e: Error) -> Result<ExitCode, Error> {
    match e {
        Error::Cancelled => {
            eprintln!();
            eprintln!(
                "Cancelled. bin\\{} was not changed; a partial download is kept and resumed next time.",
                t.key()
            );
            Ok(ExitCode::from(130))
        }
        other => Err(other),
    }
}

// ------------------------------------------------------------- list, current, use

pub fn list(layout: &Layout, t: Tool, json: bool) -> Result<ExitCode, Error> {
    let found = tools::discover(layout, t)?;
    let active = active_name(layout, t)?;
    if json {
        print_json(&serde_json::json!({
            "active": active,
            "installs": found.installs,
            "ignored": found.ignored,
        }));
        return Ok(ExitCode::SUCCESS);
    }
    if found.installs.is_empty() {
        println!(
            "No {} version in {} (see: wb {} available).",
            t.label(),
            t.dir(layout).display(),
            t.cli()
        );
    }
    for i in &found.installs {
        let mark = if active.as_deref() == Some(i.name.as_str()) {
            '*'
        } else {
            ' '
        };
        println!("{mark} {:<10} {}", i.version.to_string(), i.name);
    }
    for ig in &found.ignored {
        println!("  (ignored) {}: {}", ig.name, ig.reason);
    }
    Ok(ExitCode::SUCCESS)
}

pub fn current(layout: &Layout, t: Tool, json: bool) -> Result<ExitCode, Error> {
    let found = tools::discover(layout, t)?;
    let a = tools::active(layout, &found)?;
    if json {
        print_json(&a);
        return Ok(ExitCode::SUCCESS);
    }
    match a.install() {
        Some(i) => {
            println!("{} {} ({})", t.label(), i.version, i.dir.display());
            Ok(ExitCode::SUCCESS)
        }
        None => {
            println!(
                "{} is not active: {} does not point to an installed version (wb {} use <version>).",
                t.label(),
                t.current_link(layout).display(),
                t.cli()
            );
            Ok(ExitCode::FAILURE)
        }
    }
}

pub fn use_cmd(layout: &Layout, user: &EnvKey, t: Tool, query: &str) -> Result<ExitCode, Error> {
    let used = tools::use_version(layout, t, query)?;
    let link = t.current_link(layout);
    let same = used.switch.before.as_ref().is_some_and(|b| {
        pathvar::normalize(&b.to_string_lossy())
            == pathvar::normalize(&used.switch.after.to_string_lossy())
    });
    if same {
        println!(
            "{} {} is already active ({}).",
            t.label(),
            used.install.version,
            used.install.name
        );
    } else {
        let created = if used.switch.created {
            " (junction created)"
        } else {
            ""
        };
        println!(
            "{} {} is now active{created}.",
            t.label(),
            used.install.version
        );
        println!("  {} -> {}", link.display(), used.install.dir.display());
    }
    if t == Tool::Java && !same {
        warn_java_daemons(layout, &used.install.dir)?;
    }
    let Some(entry) = t.path_entry(layout) else {
        return Ok(ExitCode::SUCCESS);
    };
    match env::read_path(user) {
        Ok(v) if pathvar::position(&v.entries(), &entry).is_some() => println!(
            "Open terminals see the change at once: the user PATH has {}.",
            entry.display()
        ),
        _ => println!(
            "warning: the user PATH does not have {}; run: wb integrate --apply",
            entry.display()
        ),
    }
    Ok(ExitCode::SUCCESS)
}

/// A Gradle daemon started before a switch keeps its JDK until it stops.
fn warn_java_daemons(layout: &Layout, active: &std::path::Path) -> Result<(), Error> {
    let pids: Vec<String> = tools::discover(layout, Tool::Java)?
        .installs
        .iter()
        .filter(|i| i.dir != active)
        .flat_map(|i| tools::java::running_from(&i.dir))
        .map(|p| p.to_string())
        .collect();
    if !pids.is_empty() {
        println!(
            "Java processes of another JDK keep running (PID {}); stop Gradle daemons with: gradlew --stop",
            pids.join(", ")
        );
    }
    Ok(())
}

// ------------------------------------------------------------- available

fn line_title(t: Tool, r: &tools::ToolRelease) -> String {
    match (t, r.channel, &r.lts) {
        (Tool::Node, Channel::Lts, Some(name)) => format!("Node {} (LTS {name})", r.version.major),
        (Tool::Node, Channel::Current, _) => format!("Node {} (Current)", r.version.major),
        (Tool::Node, _, _) => format!("Node {}", r.version.major),
        (Tool::Pnpm, _, _) => format!("pnpm {}", r.version.major),
        (Tool::Mysql, _, _) => format!("MySQL {}.{} (LTS)", r.version.major, r.version.minor),
        (Tool::Mailpit, _, _) => format!("Mailpit {}", r.version.major),
        (Tool::Nginx, Channel::Mainline, _) => {
            format!("Nginx {} (mainline)", t.line_of(&r.version))
        }
        (Tool::Nginx, _, _) => format!("Nginx {} (stable)", t.line_of(&r.version)),
        (Tool::Postgres, _, _) => format!("PostgreSQL {}", r.version.major),
        (Tool::Cloudflared, _, _) => "cloudflared".to_string(),
        (Tool::Python, _, _) => format!("Python {}", t.line_of(&r.version)),
        (Tool::Uv, _, _) => format!("uv {}.{}", r.version.major, r.version.minor),
        (Tool::Composer, Channel::Lts, _) => format!("Composer {} (LTS)", t.line_of(&r.version)),
        (Tool::Composer, Channel::Mainline, _) => "Composer (preview)".to_string(),
        (Tool::Composer, _, _) => format!("Composer {} (stable)", r.version.major),
        (Tool::Git, _, _) => "Git for Windows".to_string(),
        (Tool::Yarn, _, _) if r.version.major == 1 => "Yarn 1 (classic)".to_string(),
        (Tool::Yarn, _, _) => format!("Yarn {}", r.version.major),
        (Tool::Bun, _, _) => format!("Bun {}.{}", r.version.major, r.version.minor),
        (Tool::Deno, _, _) => format!("Deno {}.{}", r.version.major, r.version.minor),
        (Tool::Java, Channel::Lts, _) => format!("Java {} (LTS)", r.version.major),
        (Tool::Java, Channel::Release, _) => {
            format!("Java {} (LTS, for old projects)", r.version.major)
        }
        (Tool::Java, _, _) => format!("Java {} (not LTS)", r.version.major),
        (Tool::Sqlite, _, _) => format!("SQLite {}", r.version.major),
    }
}

pub fn available(
    v: &VersionCtx<'_>,
    t: Tool,
    refresh: bool,
    all: bool,
    json: bool,
) -> Result<ExitCode, Error> {
    let c = catalog(
        v,
        t,
        if refresh {
            Refresh::Always
        } else {
            Refresh::IfOlder(CATALOG_MAX_AGE)
        },
    )?;
    let found = tools::discover(v.layout, t)?;
    let active = active_name(v.layout, t)?;
    let entries = tools::entries(&c, v.layout, &found, active.as_deref())?;
    if json {
        print_json(&serde_json::json!({
            "fetchedAt": c.fetched_at,
            "refreshError": c.refresh_error,
            "releases": entries,
        }));
        return Ok(ExitCode::SUCCESS);
    }
    let mut line = None;
    let mut shown_in_line = false;
    let mut hidden = 0;
    for e in &entries {
        let r = &e.release;
        // Composer: a preview shows only with --all (or when installed).
        if t == Tool::Composer
            && r.channel == Channel::Mainline
            && !all
            && matches!(e.state, EntryState::Available)
        {
            hidden += 1;
            continue;
        }
        // Java: 8, 11 and the non-LTS release show only with --all.
        if t == Tool::Java
            && r.channel != Channel::Lts
            && !all
            && matches!(e.state, EntryState::Available)
        {
            hidden += 1;
            continue;
        }
        if line.as_deref() != Some(t.line_of(&r.version).as_str()) {
            line = Some(t.line_of(&r.version));
            shown_in_line = false;
            println!();
            println!("{}", line_title(t, r));
        }
        let notable = !matches!(e.state, EntryState::Available);
        if !(all || notable || !shown_in_line) {
            hidden += 1;
            continue;
        }
        shown_in_line = true;
        let state = match &e.state {
            EntryState::Installed { active: true } => "installed, active".to_string(),
            EntryState::Installed { active: false } => "installed".into(),
            EntryState::Downloaded => "downloaded (install: no network needed)".into(),
            EntryState::Available => match r.size {
                Some(s) => format!("available, ~{}", mb(s)),
                None => "available".into(),
            },
        };
        let mark = match e.state {
            EntryState::Installed { active: true } => '*',
            EntryState::Installed { .. } => '=',
            EntryState::Downloaded => 'v',
            EntryState::Available => '+',
        };
        let npm = r
            .npm
            .as_ref()
            .map(|n| format!("  npm {n}"))
            .unwrap_or_default();
        let sec = if r.security { "  security" } else { "" };
        // Composer only: the PHP a version needs and when an LTS ends.
        let php = r
            .min_php
            .as_ref()
            .map(|p| format!("  PHP {p}+"))
            .unwrap_or_default();
        let until = r
            .until
            .as_ref()
            .map(|u| format!("  support until {u}"))
            .unwrap_or_default();
        println!(
            "  {mark} {:<10} {}  {state}{npm}{sec}{php}{until}",
            r.version.to_string(),
            r.date
        );
    }
    println!();
    if hidden > 0 && t == Tool::Java {
        println!(
            "{hidden} line(s) not shown: Java 8, 11 and the non-LTS release (--all shows them)."
        );
    } else if hidden > 0 {
        println!("{hidden} older patch(es) not shown (--all shows them).");
    }
    match (&c.fetched_at, t) {
        (Some(when), Tool::Node) => println!(
            "List from {when} (nodejs.org/dist/index.json; LTS and Current lines from Node {}).",
            workbench_core::tools::node::MIN_MAJOR
        ),
        (Some(when), Tool::Pnpm) => println!(
            "List from {when} (GitHub releases of pnpm/pnpm; SHA-256 from the asset digest)."
        ),
        (Some(when), Tool::Mysql) => println!(
            "List from {when} (the mysql-8.4 tags of mysql/mysql-server; zips and .md5 from cdn.mysql.com)."
        ),
        (Some(when), Tool::Mailpit) => println!(
            "List from {when} (GitHub releases of axllent/mailpit; SHA-256 from the asset digest)."
        ),
        (Some(when), Tool::Nginx) => println!(
            "List from {when} (nginx.org/download/; even minor = stable, odd = mainline; \"latest\" is the newest stable)."
        ),
        (Some(when), Tool::Postgres) => println!(
            "List from {when} (the binaries page of EDB; zips and .sha256 from get.enterprisedb.com)."
        ),
        (Some(when), Tool::Cloudflared) => println!(
            "List from {when} (GitHub releases of cloudflare/cloudflared; SHA-256 from the asset digest, signed by Cloudflare)."
        ),
        (Some(when), Tool::Python) => println!(
            "List from {when} (the newest release of astral-sh/python-build-standalone: one patch per line from 3.{}; SHA-256 from its SHA256SUMS).",
            workbench_core::tools::python::MIN_MINOR
        ),
        (Some(when), Tool::Uv) => println!(
            "List from {when} (GitHub releases of astral-sh/uv; SHA-256 from the asset digest)."
        ),
        (Some(when), Tool::Composer) => println!(
            "List from {when} (getcomposer.org/versions: the stable line and the {} LTS; any x.y.z of getcomposer.org installs; SHA-256 from its .sha256sum).",
            workbench_core::tools::composer::LTS_LINE
        ),
        (Some(when), Tool::Git) => println!(
            "List from {when} (GitHub releases of git-for-windows/git: the newest stable PortableGit; SHA-256 from the asset digest, signed by the Git for Windows maintainer)."
        ),
        (Some(when), Tool::Yarn) => println!(
            "List from {when} (the npm registry: yarn for 1.x, @yarnpkg/cli-dist for 2+; checked by the SHA-512 integrity of the registry)."
        ),
        (Some(when), Tool::Bun) => println!(
            "List from {when} (GitHub releases of oven-sh/bun: one patch per line; SHA-256 from the asset digest; the -baseline build on a CPU without AVX2)."
        ),
        (Some(when), Tool::Deno) => println!(
            "List from {when} (GitHub releases of denoland/deno; SHA-256 from the asset digest)."
        ),
        (Some(when), Tool::Java) => println!(
            "List from {when} (api.adoptium.net: the newest Temurin JDK of each line; SHA-256 from the API; downloaded from the GitHub releases of adoptium)."
        ),
        (Some(when), Tool::Sqlite) => println!(
            "List from {when} (the product data of sqlite.org/download.html: the current version, with its SHA3-256 and size; older ones only by the SHA-256 recorded on this PC)."
        ),
        (None, _) => println!("No list yet."),
    }
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------- install

fn print_install_plan(layout: &Layout, p: &ToolInstallPlan) {
    let r = &p.release;
    println!(
        "Install {} {} -> {}",
        r.tool.label(),
        r.version,
        p.dest.display()
    );
    let size = r.size.map(|s| format!(", ~{}", mb(s))).unwrap_or_default();
    let state = if p.zip_ready {
        "already downloaded"
    } else {
        "to download"
    };
    let sum = match r.tool {
        Tool::Node => "SHA-256 from SHASUMS256.txt",
        Tool::Pnpm | Tool::Mailpit | Tool::Uv | Tool::Bun | Tool::Deno => {
            "SHA-256 from the GitHub asset digest"
        }
        Tool::Python => "SHA-256 from the SHA256SUMS of the release",
        Tool::Mysql => "the .md5 of cdn.mysql.com; the SHA-256 is recorded in the manifest",
        Tool::Nginx => {
            "no published checksum (only PGP): the SHA-256 is recorded in the manifest, the size is checked"
        }
        Tool::Postgres => "the .sha256 of get.enterprisedb.com",
        Tool::Cloudflared => {
            "SHA-256 from the GitHub asset digest; the Authenticode signature of Cloudflare is checked"
        }
        Tool::Composer => "SHA-256 from the .sha256sum of getcomposer.org",
        Tool::Java => {
            "SHA-256 from api.adoptium.net; the Authenticode signature of java.exe is checked"
        }
        Tool::Sqlite => "SHA3-256 and size from the download page of sqlite.org",
        Tool::Yarn => {
            "the SHA-512 integrity of the npm registry; the SHA-256 is recorded in the manifest"
        }
        Tool::Git => {
            "SHA-256 from the GitHub asset digest; the Authenticode signature is checked before the installer runs"
        }
    };
    println!("  zip:     {}{size}  [{state}; {sum}]", r.url);
    match r.tool {
        Tool::Node => {
            if let Some(n) = &r.npm {
                println!("  npm:     {n} (global packages per version, in the version folder)");
            }
            println!(
                "  npmrc:   etc\\npmrc with cache={}",
                layout.npm_cache().display()
            );
        }
        Tool::Pnpm => println!(
            "  pnpm:    PNPM_HOME={} (set by wb integrate)",
            layout.pnpm_home().display()
        ),
        Tool::Mysql => println!(
            "  data:    {} (apart from the binaries; nothing starts now)",
            layout
                .mysql_data_dir(workbench_core::tools::mysql::SERIES)
                .display()
        ),
        Tool::Mailpit => println!(
            "  data:    {} (nothing starts now)",
            layout.mailpit_data().display()
        ),
        Tool::Nginx => {
            println!(r"  config:  etc\nginx (generated from etc\sites.json; nothing starts now)")
        }
        Tool::Postgres => {
            println!(
                "  data:    {} (apart from the binaries; nothing starts now)",
                layout.postgres_data_dir(r.version.major).display()
            );
            println!(
                "  skipped: {} (not extracted)",
                workbench_core::tools::postgres::SKIPPED.join(", ")
            );
        }
        Tool::Cloudflared => println!(
            "  tunnels: wb share <site> (nothing starts now; the home folder is {})",
            layout.cloudflared_home().display()
        ),
        Tool::Python => {
            println!(
                "  line:    {} (junction to the newest patch of the line; registered for py.exe and uv, PEP 514)",
                workbench_core::tools::python::line_link(layout, &r.version).display()
            );
            println!(
                "  pip:     cache {}, user packages {} (set by wb integrate)",
                layout.pip_cache().display(),
                layout.python_user_base().display()
            );
        }
        Tool::Uv => println!(
            "  uv:      cache {}, Pythons only from Workbench (set by wb integrate)",
            layout.uv_cache().display()
        ),
        Tool::Java => println!(
            "  java:    JAVA_HOME={} and its bin in the user PATH (set by wb integrate)",
            layout.java_current_link().display()
        ),
        Tool::Bun => println!(
            "  bun:     BUN_INSTALL={} (global packages, bin and cache; set by wb integrate); bunx.exe is made on install",
            layout.bun_home().display()
        ),
        Tool::Sqlite => println!(
            "  sqlite:  {} in the user PATH (set by wb integrate); Workbench runs it by its full path",
            layout.sqlite_current_link().display()
        ),
        Tool::Deno => println!(
            "  deno:    DENO_DIR={}, DENO_INSTALL_ROOT={} (set by wb integrate)",
            layout.deno_cache().display(),
            layout.deno_home().display()
        ),
        Tool::Composer => {
            if let Some(p) = &r.min_php {
                println!("  php:     {p} or newer");
            }
            println!(
                "  launchers: composer.bat and composer in {} run the active PHP with current\\composer.phar and refuse self-update (use: wb composer update)",
                layout.composer_dir().display()
            );
        }
        Tool::Git => println!(
            "  git:     {} in the user PATH; the settings of Workbench in {} (included by the Git of every version)",
            layout.git_cmd_dir().display(),
            layout.git_config().display()
        ),
        Tool::Yarn => {
            if r.version.major >= 2 {
                println!("  node:    18.12 or newer (Yarn 2+)");
            }
            println!(
                "  launchers: yarn.cmd, yarnpkg.cmd and yarn in {} pick the version of each project (packageManager, yarnPath) and refuse self-update",
                layout.yarn_dir().display()
            );
        }
    }
    println!(
        "  bin\\{} changes only at the end (a rename from tmp\\staging).",
        r.tool.key()
    );
}

fn print_outcome(o: &ToolOutcome) {
    let how = if o.downloaded {
        "downloaded"
    } else {
        "already downloaded"
    };
    println!("Installed {} ({how}).", o.dir.display());
    println!("  sha256 {} ({})", o.sha256, o.checksum_source);
    match &o.final_problem {
        None => {
            let npm = o
                .npm
                .as_ref()
                .map(|n| match o.tool {
                    // The Python hook gives `pip <x.y>` there.
                    Tool::Python => format!(", {n}"),
                    _ => format!(", npm {n}"),
                })
                .unwrap_or_default();
            println!("  {}{npm}", o.version_output);
        }
        Some(p) => println!("  ! check in bin\\{}: {p}", o.tool.key()),
    }
}

fn installer<'a>(v: &'a VersionCtx<'a>, progress: &'a CliProgress) -> ToolInstaller<'a> {
    ToolInstaller {
        layout: v.layout,
        tools: Tools {
            fetcher: v.fetcher.as_ref(),
            trash: v.trash.as_ref(),
            progress,
        },
        runner: &RealRunner,
    }
}

pub fn install_cmd(
    v: &VersionCtx<'_>,
    t: Tool,
    query: &str,
    apply: bool,
) -> Result<ExitCode, Error> {
    let c = catalog(v, t, Refresh::IfOlder(CATALOG_MAX_AGE))?;
    let plan = tools::plan_install(v.layout, &c, query)?;
    print_install_plan(v.layout, &plan);
    if !apply {
        simulation("install it");
        return Ok(ExitCode::SUCCESS);
    }
    println!();
    let progress = CliProgress::for_tool(t);
    let out = tools::install(&installer(v, &progress), &plan);
    progress.finish();
    match out {
        Ok(o) => {
            print_outcome(&o);
            // Git has one version only: the install already made it the active
            // one, and there is no `wb git use`.
            if t != Tool::Git {
                println!("Use it with: wb {} use {}", t.cli(), plan.release.version);
            }
            Ok(if o.final_problem.is_some() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
        Err(e) => exit_for(t, e),
    }
}

// ------------------------------------------------------------- update

fn update_options(p: &ToolUpdatePlan, no_use: bool, keep_old: bool) -> UpdateOptions {
    let use_new = p.active && !no_use;
    UpdateOptions {
        use_new,
        remove_old: !keep_old && !(p.active && !use_new),
    }
}

fn print_update_plan(layout: &Layout, p: &ToolUpdatePlan, opts: UpdateOptions) {
    println!(
        "Update {} {} -> {}",
        p.tool.label(),
        p.from_version,
        p.install.release.version
    );
    if opts.remove_old {
        println!(
            "  old version: {} goes to the Recycle Bin after the update (--keep-old keeps it)",
            p.from
        );
    } else {
        println!("  old version: {} stays in bin\\{}", p.from, p.tool.key());
    }
    print_install_plan(layout, &p.install);
    if p.active {
        if opts.use_new {
            println!(
                "  junction: bin\\{}\\current will point to {}",
                p.tool.key(),
                p.install.release.name
            );
        } else {
            println!("  junction: stays on {} (--no-use)", p.from);
        }
    }
    if !p.globals.is_empty() {
        let what = if p.tool == Tool::Python {
            "packages installed with pip"
        } else {
            "global npm packages"
        };
        println!(
            "  ! {what} of {} are not carried (install them again): {}",
            p.from,
            p.globals.join(", ")
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_cmd(
    v: &VersionCtx<'_>,
    t: Tool,
    query: Option<&str>,
    all: bool,
    no_use: bool,
    keep_old: bool,
    apply: bool,
) -> Result<ExitCode, Error> {
    let found = tools::discover(v.layout, t)?;
    let targets = match (query, all) {
        (Some(q), false) => vec![found.resolve_one(q)?.clone()],
        (None, true) => found.installs.clone(),
        _ => {
            eprintln!(
                "error: give a version (wb {} update {}) or --all",
                t.cli(),
                match t {
                    Tool::Node => "24",
                    Tool::Python => "3.13",
                    Tool::Composer => "2",
                    _ => "12",
                }
            );
            return Ok(ExitCode::from(2));
        }
    };
    let c = catalog(v, t, Refresh::IfOlder(CATALOG_MAX_AGE))?;
    let mut plans = Vec::new();
    for i in &targets {
        match tools::plan_update(v.layout, &c, i)? {
            None => println!("{} {} is up to date ({}).", t.label(), i.version, i.name),
            Some(p) => plans.push(p),
        }
    }
    for p in &plans {
        println!();
        print_update_plan(v.layout, p, update_options(p, no_use, keep_old));
    }
    if plans.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("update");
        return Ok(ExitCode::SUCCESS);
    }
    let progress = CliProgress::for_tool(t);
    let mut code = ExitCode::SUCCESS;
    for p in &plans {
        println!();
        println!(
            "{} {} -> {}",
            t.label(),
            p.from_version,
            p.install.release.version
        );
        let out = tools::apply_update(
            &installer(v, &progress),
            p,
            update_options(p, no_use, keep_old),
        );
        progress.finish();
        match out {
            Ok(o) => {
                print_outcome(&o.install);
                if o.switched {
                    println!(
                        "  {} {} is now active.",
                        t.label(),
                        p.install.release.version
                    );
                }
                if o.old_removed {
                    println!("  Moved to the Recycle Bin: {}", p.from);
                }
                if let Some(e) = &o.remove_problem {
                    println!("  ! the old version stays in bin\\{}: {e}", t.key());
                }
                if o.install.final_problem.is_some() {
                    code = ExitCode::FAILURE;
                }
            }
            Err(e) => return exit_for(t, e),
        }
    }
    Ok(code)
}

// ------------------------------------------------------------- remove

/// Deletes the packages of a version that stayed in `data\downloads`.
pub fn delete_package_cmd(
    layout: &Layout,
    key: &str,
    query: &str,
    apply: bool,
) -> Result<ExitCode, Error> {
    let name = packages::find_name(layout, key, query)?;
    for p in packages::list(layout, key)
        .iter()
        .filter(|p| p.name == name)
    {
        println!(
            "Delete the downloaded package of {name}: {} ({})",
            p.path.display(),
            mb(p.bytes)
        );
    }
    if !apply {
        simulation("delete it for good (the checksum stays in manifest.json)");
        return Ok(ExitCode::SUCCESS);
    }
    for p in packages::delete(layout, key, &name) {
        println!("Deleted: {}", p.path.display());
    }
    if packages::size(layout, key, &name) > 0 {
        println!("A file is in use and stayed.");
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

/// What happens to the package of a version being removed.
pub fn print_package(bytes: u64, keep: bool) {
    if bytes == 0 {
        return;
    }
    if keep {
        println!("  - the downloaded package stays ({})", mb(bytes));
    } else {
        println!(
            "  - its downloaded package is deleted too ({}; --keep-package keeps it)",
            mb(bytes)
        );
    }
}

fn print_remove_plan(t: Tool, p: &RemovePlan) {
    println!(
        "Move {} {} to the Recycle Bin: {} ({}, {} files)",
        t.label(),
        p.version,
        p.dir.display(),
        mb(p.bytes),
        p.files
    );
    if p.only_build {
        println!(
            "  ! it is the only version: bin\\{}\\current is removed with it",
            t.key()
        );
    }
}

/// What goes along with the only version of an optional tool.
fn print_leftovers(t: Tool, l: &Leftovers) {
    for p in &l.launchers {
        println!("  - launcher to the Recycle Bin: {}", p.display());
    }
    for name in &l.vars {
        println!("  - user variable removed (with a backup): {name}");
    }
    if l.default_manager {
        println!("  - default package manager: back to automatic");
    }
    for p in &l.line_links {
        println!("  - junction removed: {}", p.display());
    }
    for other in &l.needed_by {
        println!(
            "  ! {} runs on {}: it stops working until a {} is installed",
            other.label(),
            t.label(),
            t.label()
        );
    }
}

pub fn remove_cmd(
    v: &VersionCtx<'_>,
    t: Tool,
    query: &str,
    apply: bool,
    keep_package: bool,
    key: &EnvKey,
) -> Result<ExitCode, Error> {
    let plan = tools::plan_remove(v.layout, t, query)?;
    print_remove_plan(t, &plan);
    print_package(plan.package_bytes, keep_package);
    print_leftovers(t, &integration::plan_leftovers(v.layout, t, &plan, key)?);
    if t == Tool::Python {
        let projects = workbench_core::projects::dirs(v.layout).unwrap_or_default();
        let venvs = python_project::venvs_using(v.layout, &plan.dir, &projects);
        for venv in &venvs {
            println!(
                "  ! the venv {} uses it (home = {}): recreate it afterwards (uv sync, or pip install -r)",
                venv.dir.display(),
                venv.home.display()
            );
        }
    }
    if !apply {
        simulation("move it to the Recycle Bin");
        return Ok(ExitCode::SUCCESS);
    }
    let done = integration::remove_version(v.layout, t, &plan, key, v.trash.as_ref())?;
    println!("Moved to the Recycle Bin: {}", plan.dir.display());
    if !keep_package {
        for p in packages::delete(v.layout, t.key(), &plan.name) {
            println!("Package deleted: {}", p.path.display());
        }
    }
    if !done.vars.is_empty() {
        system::broadcast(key)?;
    }
    Ok(ExitCode::SUCCESS)
}

pub fn tool_command(ctx: &Ctx, t: Tool, cmd: &ToolCommand) -> Result<ExitCode, Error> {
    match cmd {
        ToolCommand::List { json } => return list(&ctx.layout, t, *json),
        ToolCommand::Current { json } => return current(&ctx.layout, t, *json),
        ToolCommand::Use { version } => {
            return use_cmd(&ctx.layout, &ctx.user, t, version);
        }
        _ => {}
    }
    let v = VersionCtx::new(
        &ctx.layout,
        ctx.catalog_dir.as_deref(),
        ctx.trash_dir.as_deref(),
    )?;
    match cmd {
        ToolCommand::Available { refresh, all, json } => available(&v, t, *refresh, *all, *json),
        ToolCommand::Install { version, apply } => install_cmd(&v, t, version, *apply),
        ToolCommand::Update {
            version,
            all,
            no_use,
            keep_old,
            apply,
        } => update_cmd(&v, t, version.as_deref(), *all, *no_use, *keep_old, *apply),
        ToolCommand::Remove {
            version,
            apply,
            keep_package,
        } => remove_cmd(&v, t, version, *apply, *keep_package, &ctx.user),
        ToolCommand::DeletePackage { version, apply } => {
            delete_package_cmd(v.layout, t.key(), version, *apply)
        }
        ToolCommand::List { .. } | ToolCommand::Current { .. } | ToolCommand::Use { .. } => {
            unreachable!("handled above")
        }
    }
}

/// Bun and Deno: the commands of every tool, and `which`.
#[derive(Subcommand)]
pub enum RuntimeCommand {
    #[command(flatten)]
    Tool(ToolCommand),
    /// Which version a folder asks for and the installed one that answers
    /// (read only).
    Which {
        /// The project folder (default: the current one).
        folder: Option<PathBuf>,
        /// Print the answer as JSON.
        #[arg(long)]
        json: bool,
    },
}

pub fn runtime_command(ctx: &Ctx, t: Tool, cmd: &RuntimeCommand) -> Result<ExitCode, Error> {
    match cmd {
        RuntimeCommand::Tool(c) => tool_command(ctx, t, c),
        RuntimeCommand::Which { folder, json } => {
            let runtime = if t == Tool::Bun {
                Runtime::Bun
            } else {
                Runtime::Deno
            };
            super::project::which(ctx, runtime, folder.as_deref(), *json)
        }
    }
}

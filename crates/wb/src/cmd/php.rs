//! `wb php list|current|use` and the dispatch of the other `wb php` commands.

use std::process::ExitCode;

use clap::Subcommand;
use workbench_core::php::discovery::BuildCheck;
use workbench_core::php::{Active, discovery};
use workbench_core::platform::junction::LinkState;
use workbench_core::platform::{env, pathvar};
use workbench_core::{Error, Layout, php};

use super::php_profile::{OverrideCommand, ProfileCommand};
use super::tools::delete_package_cmd;
use super::{OnOff, php_profile, php_versions, service};
use crate::Global;
use crate::ctx::{Ctx, VersionCtx, print_json, tray_ctx};

#[derive(Subcommand)]
pub enum PhpCommand {
    /// List the NTS x64 builds in bin\php (* = active).
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show the active version (the target of bin\php\current).
    Current {
        #[arg(long)]
        json: bool,
    },
    /// Switch the active version: 8.3, 8.3.36, 8.3.36-1 or a folder name.
    Use { version: String },
    /// Which PHP a folder asks for (the site settings, .workbench.json,
    /// .php-version or require.php) and the installed one that answers.
    Which {
        /// The project folder (default: the current one).
        folder: Option<std::path::PathBuf>,
        /// Print the answer as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the NTS x64 builds available for download (releases.json and
    /// archives), with their state on this PC.
    Available {
        /// Download the list again (it is cached for 12 hours).
        #[arg(long)]
        refresh: bool,
        /// Show every patch, not only the newest and the ones on this PC.
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Download (SHA-256 checked) and install a build into bin\php, with
    /// php.ini from the profile; --apply does it.
    Install {
        /// 8.3, 8.3.35, 8.3.36-1 or a folder name.
        version: String,
        #[arg(long)]
        apply: bool,
    },
    /// Install the newest patch of an installed build, then move the old
    /// build to the Recycle Bin; --apply does it. Switches the junction when
    /// the old build is active.
    Update {
        /// Installed build (8.3, 8.3.35 or a folder name).
        version: Option<String>,
        /// Every installed build.
        #[arg(long, conflicts_with = "version")]
        all: bool,
        /// Keep the junction on the old build (which then stays).
        #[arg(long)]
        no_use: bool,
        /// Keep the old build in bin\php.
        #[arg(long)]
        keep_old: bool,
        #[arg(long)]
        apply: bool,
    },
    /// Move a build to the Recycle Bin (never the active one); --apply does it.
    /// Its downloaded package is deleted too.
    Remove {
        version: String,
        #[arg(long)]
        apply: bool,
        /// Keep the downloaded package in data\downloads.
        #[arg(long)]
        keep_package: bool,
    },
    /// Delete for good the downloaded package of a build (it is deleted after
    /// an install; this is for one that stayed).
    DeletePackage {
        version: String,
        #[arg(long)]
        apply: bool,
    },
    /// Generate the php.ini of a build again from the profile (diff first,
    /// dated backup); --apply writes it.
    ApplyProfile {
        version: String,
        #[arg(long)]
        apply: bool,
    },
    /// Turn an extension on or off in the php.ini of a build (diff first,
    /// dated backup); --apply writes it.
    Ext {
        version: String,
        #[arg(value_enum)]
        action: OnOff,
        name: String,
        #[arg(long)]
        apply: bool,
    },
    /// The profile (etc\php\profile.json): show it, or change it (diff
    /// first, dated backup); --apply saves, --all also writes every php.ini.
    #[command(subcommand)]
    Profile(ProfileCommand),
    /// Per-build overrides (etc\php\overrides\<build>.json), a layer over the
    /// profile that "Apply profile" keeps.
    #[command(subcommand)]
    Override(OverrideCommand),
}

/// When each php.ini was written: a change after a command means it applied.
pub fn ini_stamps(l: &Layout) -> Vec<(String, Option<std::time::SystemTime>)> {
    discovery::discover(l)
        .map(|f| {
            f.installs
                .into_iter()
                .map(|i| {
                    let t = std::fs::metadata(i.ini()).and_then(|m| m.modified()).ok();
                    (i.name, t)
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn php_list(ctx: &Ctx, json: bool) -> Result<ExitCode, Error> {
    let found = discovery::discover(&ctx.layout)?;
    let active = php::active(&ctx.layout, &found)?;
    let active_name = match &active {
        Active::Build { install } => Some(install.name.clone()),
        Active::Unknown { .. } => None,
    };
    if json {
        print_json(
            &serde_json::json!({ "active": active_name, "builds": found.installs, "ignored": found.ignored }),
        );
        return Ok(ExitCode::SUCCESS);
    }
    if found.installs.is_empty() {
        println!("No NTS x64 build in {}", ctx.layout.php_dir().display());
    }
    for i in &found.installs {
        let mark = if active_name.as_deref() == Some(i.name.as_str()) {
            '*'
        } else {
            ' '
        };
        let note = match &i.check {
            BuildCheck::Ok => String::new(),
            BuildCheck::NoVersionResource => "  (php.exe has no version resource)".into(),
            BuildCheck::VersionMismatch { found } => format!("  (php.exe reports {found})"),
        };
        println!(
            "{mark} {:<10} {}  {}{note}",
            i.build.version.to_string(),
            i.build.compiler,
            i.name
        );
    }
    if !found.ignored.is_empty() {
        println!();
        println!("Ignored:");
        for ig in &found.ignored {
            println!("  {} ({})", ig.name, ig.reason);
        }
    }
    if active_name.is_none() {
        println!();
        println!("No active version: {}", describe_link(&active));
    }
    Ok(ExitCode::SUCCESS)
}

pub fn describe_link(a: &Active) -> String {
    match a {
        Active::Build { install } => install.name.clone(),
        Active::Unknown { link } => match link {
            LinkState::Missing => {
                "bin\\php\\current does not exist (run: wb php use <version>)".into()
            }
            LinkState::NotAJunction => "bin\\php\\current is not a junction".into(),
            LinkState::Dangling(t) => format!(
                "bin\\php\\current points to {}, which does not exist",
                t.display()
            ),
            LinkState::Junction(t) => format!(
                "bin\\php\\current points to {}, which is not a build in bin\\php",
                t.display()
            ),
        },
    }
}

pub fn php_current(ctx: &Ctx, json: bool) -> Result<ExitCode, Error> {
    let found = discovery::discover(&ctx.layout)?;
    let active = php::active(&ctx.layout, &found)?;
    if json {
        print_json(&active);
    } else {
        match &active {
            Active::Build { install } => {
                println!("{} ({})", install.build.version, install.dir.display())
            }
            _ if found.installs.is_empty() => {
                eprintln!("PHP is not installed (run: wb php install <version> --apply)")
            }
            other => eprintln!("{}", describe_link(other)),
        }
    }
    Ok(match active {
        Active::Build { .. } => ExitCode::SUCCESS,
        Active::Unknown { .. } => ExitCode::FAILURE,
    })
}

pub fn php_use(ctx: &Ctx, query: &str) -> Result<ExitCode, Error> {
    let used = php::use_version(&ctx.layout, query)?;
    let link = ctx.layout.current_link();
    match &used.switch.before {
        Some(b)
            if pathvar::normalize(&b.to_string_lossy())
                == pathvar::normalize(&used.switch.after.to_string_lossy()) =>
        {
            println!(
                "PHP {} is already active ({}).",
                used.install.build.version, used.install.name
            );
        }
        Some(b) => {
            let from = b
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            println!("PHP {} is now active.", used.install.build.version);
            println!("  {} -> {}", link.display(), used.install.dir.display());
            println!("  (was {from})");
        }
        None => {
            println!(
                "PHP {} is now active (junction created).",
                used.install.build.version
            );
            println!("  {} -> {}", link.display(), used.install.dir.display());
        }
    }
    // The switch never touches the registry; just warn if the PATH misses the link.
    match env::read_path(&ctx.user) {
        Ok(v) if pathvar::position(&v.entries(), &link).is_some() => {
            println!(
                "Open terminals see the change at once: the user PATH has {}.",
                link.display()
            );
        }
        Ok(_) => println!(
            "warning: the user PATH does not have {}; run: wb path ensure --apply",
            link.display()
        ),
        Err(e) => println!("warning: could not read the user PATH: {e}"),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn php_command(ctx: &Ctx, g: &Global, cmd: &PhpCommand) -> Result<ExitCode, Error> {
    match cmd {
        PhpCommand::List { json } => php_list(ctx, *json),
        PhpCommand::Current { json } => php_current(ctx, *json),
        PhpCommand::Which { folder, json } => super::project::which(
            ctx,
            workbench_core::projects::versions::Runtime::Php,
            folder.as_deref(),
            *json,
        ),
        PhpCommand::Use { version } => {
            let code = php_use(ctx, version)?;
            service::php_versions_changed(&tray_ctx(ctx, g))?;
            Ok(code)
        }
        cmd => {
            let t = tray_ctx(ctx, g);
            // What the sites must follow after the command (phase 9).
            let (folders, ini, versions) = match cmd {
                PhpCommand::Update { apply: true, .. } => (true, false, true),
                PhpCommand::Remove { apply: true, .. } => (true, false, false),
                PhpCommand::Install { apply: true, .. } => (false, false, true),
                PhpCommand::ApplyProfile { apply: true, .. }
                | PhpCommand::Ext { apply: true, .. } => (false, true, false),
                PhpCommand::Profile(_) | PhpCommand::Override(_) => (false, true, false),
                _ => (false, false, false),
            };
            if folders {
                service::guard_php_folders(&t)?;
            }
            let before = if ini {
                ini_stamps(&ctx.layout)
            } else {
                Vec::new()
            };
            let v = VersionCtx::new(
                &ctx.layout,
                ctx.catalog_dir.as_deref(),
                ctx.trash_dir.as_deref(),
            )?;
            let code = match cmd {
                PhpCommand::Available { refresh, all, json } => {
                    php_versions::available(&v, *refresh, *all, *json)
                }
                PhpCommand::Install { version, apply } => {
                    php_versions::install_cmd(&v, version, *apply)
                }
                PhpCommand::Update {
                    version,
                    all,
                    no_use,
                    keep_old,
                    apply,
                } => php_versions::update_cmd(
                    &v,
                    version.as_deref(),
                    *all,
                    *no_use,
                    *keep_old,
                    *apply,
                ),
                PhpCommand::Remove {
                    version,
                    apply,
                    keep_package,
                } => php_versions::remove_cmd(&v, version, *apply, *keep_package),
                PhpCommand::DeletePackage { version, apply } => {
                    delete_package_cmd(v.layout, "php", version, *apply)
                }
                PhpCommand::ApplyProfile { version, apply } => {
                    php_versions::apply_profile_cmd(&v, version, *apply)
                }
                PhpCommand::Ext {
                    version,
                    action,
                    name,
                    apply,
                } => php_versions::ext_cmd(&v, version, *action == OnOff::On, name, *apply),
                PhpCommand::Profile(p) => php_profile::profile_command(&v, p),
                PhpCommand::Override(o) => php_profile::override_command(&v, o),
                PhpCommand::List { .. }
                | PhpCommand::Current { .. }
                | PhpCommand::Use { .. }
                | PhpCommand::Which { .. } => {
                    unreachable!("handled above")
                }
            }?;
            // Only what was really written (not a simulation) moves the sites.
            if ini && ini_stamps(&ctx.layout) != before {
                service::restart_php_groups(&t)?;
            }
            if versions && code == ExitCode::SUCCESS {
                service::php_versions_changed(&t)?;
            }
            Ok(code)
        }
    }
}

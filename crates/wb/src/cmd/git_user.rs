//! `wb git status|config|ignore|ssh` (phase 18): the user's Git (the global
//! `.gitconfig`, the settings of Workbench, the ignore file, the SSH keys).
//!
//! Every write shows the diff first (secrets masked), makes a dated backup and
//! needs `--apply`. A private key is never read, and `ssh-keygen` asks for the
//! passphrase on this console.

use std::process::ExitCode;

use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use workbench_core::git::{self, Change, ConfigView, FilePlan, GitEnv, Scope};
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::{self, Tool};
use workbench_core::util::textdiff;
use workbench_core::{Error, Layout};

use crate::ctx::{Ctx, print_json, simulation};

#[derive(Clone, Copy, ValueEnum)]
pub enum ScopeArg {
    /// The `.gitconfig` of the user.
    Global,
    /// `etc\git\gitconfig`, the settings of Workbench.
    Workbench,
}

impl From<ScopeArg> for Scope {
    fn from(s: ScopeArg) -> Scope {
        match s {
            ScopeArg::Global => Scope::Global,
            ScopeArg::Workbench => Scope::Workbench,
        }
    }
}

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// The keys Workbench changes, with the value Git uses and where it
    /// comes from.
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Set a key (user.name, user.email, init.defaultBranch, core.autocrlf,
    /// core.editor, pull.rebase, core.sshCommand, gpg.format,
    /// user.signingKey, commit.gpgSign). Shows the diff; writes with --apply.
    Set {
        key: String,
        value: String,
        #[arg(long, value_enum, default_value = "global")]
        scope: ScopeArg,
        #[arg(long)]
        apply: bool,
    },
    /// Take a key out of one file (Git then uses the value of the other).
    Unset {
        key: String,
        #[arg(long, value_enum, default_value = "global")]
        scope: ScopeArg,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand)]
pub enum IgnoreCommand {
    /// The patterns of the global ignore file.
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Add a pattern.
    Add {
        pattern: String,
        #[arg(long)]
        apply: bool,
    },
    /// Take a pattern out.
    Remove {
        pattern: String,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand)]
pub enum SshCommand {
    /// The keys in .ssh, from the .pub files (a private key is never read).
    List {
        #[arg(long)]
        json: bool,
    },
    /// Generate an ed25519 key with ssh-keygen, on this console (the
    /// passphrase is typed there). Never overwrites a key.
    New {
        /// The file name in .ssh (default: id_ed25519).
        name: Option<String>,
        /// The comment of the key (default: the e-mail of the Git identity).
        #[arg(long)]
        comment: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// Print the public key.
    Copy { name: String },
    /// Add a key to the ssh-agent of Windows (ssh-add, on this console).
    Add {
        name: String,
        #[arg(long)]
        apply: bool,
    },
}

fn need_git(env: &GitEnv) -> Result<(), Error> {
    if env.exe.is_file() {
        Ok(())
    } else {
        Err(Error::BadData {
            what: env.exe.display().to_string(),
            message: "the Git of Workbench is not installed (wb git install --apply)".into(),
        })
    }
}

fn print_plan(plan: &FilePlan) {
    println!("{}", plan.path.display());
    if !plan.changed {
        println!("  nothing to change.");
        return;
    }
    print!("{}", textdiff::to_text(&plan.hunks));
    if plan.exists {
        println!("  backup: {}", plan.backup.display());
    }
}

fn finish(env: &GitEnv, plan: &FilePlan, apply: bool) -> Result<ExitCode, Error> {
    print_plan(plan);
    if !plan.changed {
        return Ok(ExitCode::SUCCESS);
    }
    if !apply {
        simulation("write it");
        return Ok(ExitCode::SUCCESS);
    }
    plan.apply(env)?;
    println!("Done.");
    Ok(ExitCode::SUCCESS)
}

pub fn config_command(ctx: &Ctx, cmd: &ConfigCommand) -> Result<ExitCode, Error> {
    let env = ctx.git_env()?;
    need_git(&env)?;
    match cmd {
        ConfigCommand::Show { json } => {
            let view = git::read_view(&RealRunner, &env)?;
            if *json {
                print_json(&view);
            } else {
                print_view(&view);
            }
            Ok(ExitCode::SUCCESS)
        }
        ConfigCommand::Set {
            key,
            value,
            scope,
            apply,
        } => {
            let change = Change {
                key: key.clone(),
                value: Some(value.clone()),
            };
            let plan =
                git::plan_changes(&ctx.layout, &RealRunner, &env, (*scope).into(), &[change])?;
            finish(&env, &plan, *apply)
        }
        ConfigCommand::Unset { key, scope, apply } => {
            let change = Change {
                key: key.clone(),
                value: None,
            };
            let plan =
                git::plan_changes(&ctx.layout, &RealRunner, &env, (*scope).into(), &[change])?;
            finish(&env, &plan, *apply)
        }
    }
}

fn print_view(v: &ConfigView) {
    println!("global file:    {}", v.global_path.display());
    println!("workbench file: {}", v.workbench_path.display());
    for k in &v.keys {
        let from = match k.origin {
            Some(o) => format!("{o:?}").to_lowercase(),
            None => "-".to_string(),
        };
        println!(
            "{:<22} {:<28} ({from})",
            k.key,
            k.effective.as_deref().unwrap_or("(not set)")
        );
    }
    println!("credential helper: {}", v.credential_helpers.join(", "));
    println!(
        "http.sslBackend:   {}",
        v.ssl_backend.as_deref().unwrap_or("-")
    );
}

fn ignore_file(ctx: &Ctx, env: &GitEnv) -> Result<std::path::PathBuf, Error> {
    let excludes = if env.exe.is_file() {
        git::read_view(&RealRunner, env)?.excludes_file
    } else {
        None
    };
    let _ = ctx;
    Ok(git::ignore_path(env, excludes.as_deref()))
}

pub fn ignore_command(ctx: &Ctx, cmd: &IgnoreCommand) -> Result<ExitCode, Error> {
    let env = ctx.git_env()?;
    let path = ignore_file(ctx, &env)?;
    match cmd {
        IgnoreCommand::Show { json } => {
            let patterns = git::read_patterns(&path)?;
            if *json {
                print_json(&serde_json::json!({ "path": path, "patterns": patterns }));
            } else {
                println!("{}", path.display());
                for p in &patterns {
                    println!("  {p}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        IgnoreCommand::Add { pattern, apply } => {
            let plan =
                git::plan_edit(&ctx.layout, &env, &path, std::slice::from_ref(pattern), &[])?;
            finish(&env, &plan, *apply)
        }
        IgnoreCommand::Remove { pattern, apply } => {
            let plan =
                git::plan_edit(&ctx.layout, &env, &path, &[], std::slice::from_ref(pattern))?;
            finish(&env, &plan, *apply)
        }
    }
}

pub fn ssh_command(ctx: &Ctx, cmd: &SshCommand) -> Result<ExitCode, Error> {
    let env = ctx.git_env()?;
    let keygen = git::keygen_exe(&ctx.layout);
    match cmd {
        SshCommand::List { json } => {
            let keys = git::list_keys(&RealRunner, &env, &keygen)?;
            if *json {
                print_json(&keys);
            } else if keys.is_empty() {
                println!("No keys in {}", env.ssh_dir().display());
            }
            if !*json {
                for k in &keys {
                    println!(
                        "{:<20} {:<12} {}  {}{}",
                        k.name,
                        k.kind,
                        k.fingerprint.as_deref().unwrap_or("-"),
                        k.comment,
                        if k.private_exists {
                            ""
                        } else {
                            "  (no private key here)"
                        }
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        SshCommand::New {
            name,
            comment,
            apply,
        } => {
            let name = name.clone().unwrap_or_else(|| "id_ed25519".to_string());
            let comment = match comment {
                Some(c) => c.clone(),
                None if env.exe.is_file() => git::read_view(&RealRunner, &env)?
                    .value("user.email")
                    .unwrap_or("workbench")
                    .to_string(),
                None => "workbench".to_string(),
            };
            let key = git::plan_new_key(&env, &name, &comment)?;
            println!(
                "{}  (new ed25519 key, comment: {})",
                key.path.display(),
                key.comment
            );
            if !*apply {
                println!("ssh-keygen {}", key.args.join(" "));
                simulation("generate it");
                return Ok(ExitCode::SUCCESS);
            }
            if !keygen.is_file() {
                return Err(Error::BadData {
                    what: keygen.display().to_string(),
                    message: "the Git of Workbench is not installed (wb git install --apply)"
                        .into(),
                });
            }
            if git::generate(&env, &keygen, &key, false)? {
                println!("Done: {}", key.public_path.display());
                Ok(ExitCode::SUCCESS)
            } else {
                println!("The key was not generated.");
                Ok(ExitCode::FAILURE)
            }
        }
        SshCommand::Copy { name } => {
            println!("{}", git::read_public(&env, name)?);
            Ok(ExitCode::SUCCESS)
        }
        SshCommand::Add { name, apply } => {
            if !*apply {
                let a = git::agent_status();
                println!(
                    "ssh-add {name}  (ssh-agent of Windows: {})",
                    if a.running { "running" } else { "not running" }
                );
                simulation("add it");
                return Ok(ExitCode::SUCCESS);
            }
            let code = git::add_to_agent(&env, name, false)?;
            Ok(if code == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusOut {
    installed: Option<String>,
    newest: Option<String>,
    path_git: Option<String>,
    path_git_is_workbench: bool,
    config: Option<ConfigView>,
    keys: Vec<git::SshKey>,
    agent: git::AgentStatus,
}

pub fn status_command(ctx: &Ctx, layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let env = ctx.git_env()?;
    let found = tools::discover(layout, Tool::Git)?;
    let installed = found.installs.first().map(|i| i.version.to_string());
    let newest = found
        .installs
        .first()
        .and_then(|i| workbench_core::tools::git::newer_in_cache(layout, &i.version))
        .map(|v| v.to_string());
    let config = if env.exe.is_file() {
        git::read_view(&RealRunner, &env).ok()
    } else {
        None
    };
    let keygen = git::keygen_exe(layout);
    let keys = git::list_keys(&RealRunner, &env, &keygen).unwrap_or_default();
    let path_git = git::path_git(layout);
    let out = StatusOut {
        installed,
        newest,
        path_git: path_git.as_ref().map(|(p, _)| p.display().to_string()),
        path_git_is_workbench: path_git.as_ref().is_some_and(|(_, ours)| *ours),
        config,
        keys,
        agent: git::agent_status(),
    };
    if json {
        print_json(&out);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "Git of Workbench: {}",
        out.installed.as_deref().unwrap_or("not installed")
    );
    if let Some(n) = &out.newest {
        println!("  newer in the catalog: {n} (wb git update --apply)");
    }
    match &out.path_git {
        Some(p) => println!(
            "git in the PATH: {p}{}",
            if out.path_git_is_workbench {
                ""
            } else {
                "  (not the Git of Workbench)"
            }
        ),
        None => println!("git in the PATH: none"),
    }
    if let Some(c) = &out.config {
        println!(
            "identity: {} <{}>",
            c.value("user.name").unwrap_or("(no name)"),
            c.value("user.email").unwrap_or("(no e-mail)")
        );
    }
    println!("ssh keys: {}", out.keys.len());
    println!(
        "ssh-agent of Windows: {}",
        if out.agent.running {
            "running"
        } else {
            "not running"
        }
    );
    Ok(ExitCode::SUCCESS)
}

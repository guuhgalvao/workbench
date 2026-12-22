//! The closed list, and the parameters each action takes. Nothing outside it
//! runs elevated, and a value that does not fit is refused before the script.

use std::collections::BTreeMap;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Script, script};
use crate::appsettings;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::env::{self, EnvKey};

/// The names of the user environment the scripts read.
pub const USER_ENV_NAMES: &[&str] = &["Path", "JAVA_HOME"];

/// The actions that may ask for administrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    DnsRule,
    Hosts,
    Vcredist,
    SystemPathPhp,
    NvmSystem,
    GitSystem,
    SshAgent,
    YarnSystem,
    JavaSystem,
    PgService,
    WindowsService,
    CliSystem,
}

impl Action {
    pub const ALL: &[Action] = &[
        Action::DnsRule,
        Action::Hosts,
        Action::Vcredist,
        Action::SystemPathPhp,
        Action::NvmSystem,
        Action::GitSystem,
        Action::SshAgent,
        Action::YarnSystem,
        Action::JavaSystem,
        Action::PgService,
        Action::WindowsService,
        Action::CliSystem,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Action::DnsRule => "dns-rule",
            Action::Hosts => "hosts",
            Action::Vcredist => "vcredist",
            Action::SystemPathPhp => "system-path-php",
            Action::NvmSystem => "nvm-system",
            Action::GitSystem => "git-system",
            Action::SshAgent => "ssh-agent",
            Action::YarnSystem => "yarn-system",
            Action::JavaSystem => "java-system",
            Action::PgService => "pg-service",
            Action::WindowsService => "windows-service",
            Action::CliSystem => "cli-system",
        }
    }

    pub fn parse(id: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| a.id() == id)
    }

    /// The embedded script (`None` for the VC++ installer of Microsoft).
    pub fn script(self) -> Option<&'static Script> {
        script(self.id())
    }

    /// True when the script reads the user environment from the plan.
    pub fn reads_user_env(self) -> bool {
        matches!(
            self,
            Action::SystemPathPhp
                | Action::GitSystem
                | Action::YarnSystem
                | Action::JavaSystem
                | Action::CliSystem
        )
    }
}

/// The options of a step; each action reads only its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    /// `dns-rule`: the address of the DNS of Workbench (loopback).
    pub address: Option<String>,
    /// `dns-rule`: remove the rule instead of making it.
    pub remove: bool,
    /// `hosts`: also remove the lines of Laragon.
    pub remove_laragon: bool,
    /// `hosts`: put the permissions of the file back.
    pub restore_acl: bool,
    /// `system-path-php`: the entries to remove (empty: the ones with a PHP or
    /// a Composer outside the root). `cli-system`: the entries of one copy.
    pub entries: Vec<String>,
    /// `ssh-agent`: `Automatic` or `Manual`.
    pub start_type: Option<String>,
    /// `java-system`: keep the `JAVA_HOME` of the system.
    pub keep_java_home: bool,
    /// `windows-service` and `pg-service`: the service.
    pub service: Option<String>,
    /// `cli-system`: the id of a managed CLI (`gh`, `flyctl`, `kubectl`).
    pub cli: Option<String>,
    /// The user environment, read by the app without elevation.
    pub user_env: BTreeMap<String, String>,
}

/// One action of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub action: Action,
    /// The name of a folder of `data\backup` to undo (never a path).
    #[serde(default)]
    pub undo: Option<String>,
    #[serde(default)]
    pub options: Options,
}

fn refuse(message: impl Into<String>) -> Error {
    Error::Admin {
        message: message.into(),
    }
}

/// A plain name: ASCII letters, digits and `extra`; never `.` or `..`.
fn is_name(s: &str, extra: &str) -> bool {
    !s.is_empty()
        && s.len() <= 120
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

impl Step {
    pub fn new(action: Action) -> Step {
        Step {
            action,
            undo: None,
            options: Options::default(),
        }
    }

    /// The parameters of the script (the hashtable it is called with), or an
    /// error when a value does not fit. `apply` adds `-Apply`.
    pub fn params(&self, layout: &Layout, apply: bool) -> Result<Value> {
        let o = &self.options;
        let mut p = Map::new();
        p.insert("Root".into(), json!(layout.root.to_string_lossy()));
        if apply {
            p.insert("Apply".into(), json!(true));
        }
        if let Some(u) = &self.undo {
            if !is_name(u, "-_.") {
                return Err(refuse(format!(
                    "'{u}' is not the name of a folder of data\\backup"
                )));
            }
            let dir = layout.data_dir().join("backup").join(u);
            p.insert("Undo".into(), json!(dir.to_string_lossy()));
        }
        match self.action {
            Action::DnsRule => {
                // The address of the settings (a DNS that was moved keeps
                // its rule), so the app and `wb` agree.
                let a = match &o.address {
                    Some(a) => a.clone(),
                    None => appsettings::load(layout)?.dns.address,
                };
                if !a.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
                    return Err(refuse(format!("'{a}' is not a loopback address")));
                }
                p.insert("Address".into(), json!(a));
                if o.remove {
                    p.insert("Remove".into(), json!(true));
                }
            }
            Action::Hosts => {
                if o.remove_laragon {
                    p.insert("RemoveLaragon".into(), json!(true));
                }
                if o.restore_acl {
                    p.insert("RestoreAcl".into(), json!(true));
                }
            }
            Action::SystemPathPhp => {
                if !o.entries.is_empty() {
                    let bad = |e: &String| e.len() > 2048 || e.contains(';');
                    if o.entries.len() > 64 || o.entries.iter().any(bad) {
                        return Err(refuse("the PATH entries to remove do not fit"));
                    }
                    p.insert("Entry".into(), json!(o.entries));
                }
            }
            Action::SshAgent => {
                if let Some(t) = &o.start_type {
                    if t != "Automatic" && t != "Manual" {
                        return Err(refuse(format!("'{t}' is not Automatic or Manual")));
                    }
                    p.insert("StartType".into(), json!(t));
                }
            }
            Action::JavaSystem => {
                if o.keep_java_home {
                    p.insert("KeepJavaHome".into(), json!(true));
                }
            }
            Action::PgService | Action::WindowsService => {
                let key = if self.action == Action::PgService {
                    "ServiceName"
                } else {
                    "Name"
                };
                if let Some(s) = &o.service {
                    if !is_name(s, "-_.$") {
                        return Err(refuse(format!("'{s}' is not a service name")));
                    }
                    p.insert(key.into(), json!(s));
                } else if self.action == Action::WindowsService && self.undo.is_none() {
                    return Err(refuse("windows-service needs the name of the service"));
                }
            }
            Action::CliSystem => {
                if self.undo.is_none() {
                    let id = o.cli.as_deref().unwrap_or_default();
                    let cli = crate::clis::find(id)
                        .filter(|c| c.managed.is_some())
                        .ok_or_else(|| refuse(format!("'{id}' is not a CLI Workbench manages")))?;
                    let bad = |e: &String| e.trim().is_empty() || e.len() > 2048 || e.contains(';');
                    if o.entries.is_empty() || o.entries.len() > 16 || o.entries.iter().any(bad) {
                        return Err(refuse("cli-system needs the PATH entries of one copy"));
                    }
                    p.insert("Cli".into(), json!(cli.id));
                    p.insert("Entry".into(), json!(o.entries));
                }
            }
            Action::Vcredist => return Err(refuse("the VC++ installer is not a script")),
            Action::NvmSystem | Action::GitSystem | Action::YarnSystem => {}
        }
        if self.action.reads_user_env() && !o.user_env.is_empty() {
            let known = |k: &String| USER_ENV_NAMES.contains(&k.as_str());
            if !o.user_env.keys().all(known) {
                return Err(refuse(
                    "only Path and JAVA_HOME of the user travel in a plan",
                ));
            }
            let env = serde_json::to_string(&o.user_env).map_err(|e| refuse(e.to_string()))?;
            p.insert("UserEnvJson".into(), json!(env));
        }
        Ok(Value::Object(p))
    }
}

/// The values of the user environment the scripts read, taken without
/// elevation from `key` (`HKCU\Environment`, or the fake key of a test).
pub fn user_env(key: &EnvKey) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for name in USER_ENV_NAMES {
        if let Some(v) = env::read(key, name)? {
            out.insert(name.to_string(), v.raw);
        }
    }
    Ok(out)
}

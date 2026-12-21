//! "Integrate this PC" and "Disconnect this PC".
//!
//! A PC is integrated when the user environment points at the Workbench root:
//! the user PATH has [`Layout::integration_entries`], `COMPOSER_HOME` is
//! `data\composer`, the pnpm variables point at `data\` ([`pnpm::env_vars`]),
//! `NODE_EXTRA_CA_CERTS` at the local CA (phase 10, [`env_vars`])
//! and the `bin\php\current` junction exists (and those of Node and pnpm,
//! when a version is installed).
//!
//! Same pattern as [`crate::platform::userpath`]: a plan first (read-only), then the
//! application with a backup in `data\backup\<ts>-integrate\` (or
//! `-disconnect\`). Neither action touches the system environment (`HKLM`);
//! disconnecting never touches the junction nor anything in the root.
//! The caller broadcasts `WM_SETTINGCHANGE` once, for real keys.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::php::discovery;
use crate::platform::backup;
use crate::platform::env::{self, EnvKey, EnvValue, Hive, Scope, ValueKind};
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::platform::userpath::{self, PathEdit, PathRemoval};
use crate::tools::pnpm;
use crate::tools::{self, Tool};

mod disconnect;
mod integrate;
pub mod java_env;
mod status;
mod system_path;
mod tool_removal;

pub mod layout_migrate;
pub mod root_repair;

pub use disconnect::*;
pub use integrate::*;
pub use status::*;
pub use system_path::*;
pub use tool_removal::{Leftovers, cli_vars, plan_leftovers, remove_cli_vars, remove_version};

/// Name of the Composer home variable.
pub const COMPOSER_HOME: &str = "COMPOSER_HOME";
const PATH: &str = "Path";

/// True when `value` is the Workbench Composer home (compared normalized).
pub fn is_our_composer_home(layout: &Layout, value: &EnvValue) -> bool {
    pathvar::normalize(&value.raw) == pathvar::normalize(&layout.composer_home().to_string_lossy())
}

/// `COMPOSER_HOME` in the user environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum ComposerHome {
    Missing,
    /// Points at `data\composer`.
    Ours {
        value: EnvValue,
    },
    /// Points somewhere else: replaced only with explicit confirmation.
    Other {
        value: EnvValue,
    },
}

impl ComposerHome {
    fn read(layout: &Layout, key: &EnvKey) -> Result<Self> {
        Ok(match env::read(key, COMPOSER_HOME)? {
            None => ComposerHome::Missing,
            Some(v) if is_our_composer_home(layout, &v) => ComposerHome::Ours { value: v },
            Some(v) => ComposerHome::Other { value: v },
        })
    }

    fn value(&self) -> Option<&EnvValue> {
        match self {
            ComposerHome::Missing => None,
            ComposerHome::Ours { value } | ComposerHome::Other { value } => Some(value),
        }
    }
}

/// What integrating does with the `bin\php\current` junction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum JunctionPlan {
    /// It exists (its target is checked by the doctor, not here).
    Present { target: PathBuf },
    /// It is missing: created for the chosen build (default: the newest).
    Create {
        default: String,
        /// Folder names of the builds, newest first.
        candidates: Vec<String>,
    },
    /// It is missing and there is no build to point it at.
    NoBuilds,
    /// Something is there that integrating does not repair (see the doctor).
    Broken { link: LinkState },
}

fn plan_junction(layout: &Layout) -> Result<JunctionPlan> {
    Ok(match junction::read(&layout.current_link())? {
        LinkState::Junction(target) => JunctionPlan::Present { target },
        LinkState::Missing => {
            let found = discovery::discover(layout)?;
            let candidates: Vec<String> = found.installs.iter().map(|i| i.name.clone()).collect();
            match candidates.first() {
                None => JunctionPlan::NoBuilds,
                Some(first) => JunctionPlan::Create {
                    default: first.clone(),
                    candidates,
                },
            }
        }
        link => JunctionPlan::Broken { link },
    })
}

/// A user variable the integration sets besides `COMPOSER_HOME` (the pnpm
/// folders).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VarPlan {
    pub name: String,
    /// The Workbench value.
    pub ours: String,
    #[serde(flatten)]
    pub state: VarState,
}

/// State of a [`VarPlan`] variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum VarState {
    Missing,
    Ours {
        value: EnvValue,
    },
    /// The place the Workbench used before ([`Layout::old_locations`]):
    /// replaced in place, like the obsolete PATH entries.
    Obsolete {
        value: EnvValue,
    },
    /// Replaced only with explicit confirmation.
    Other {
        value: EnvValue,
    },
}

impl VarPlan {
    fn value(&self) -> Option<&EnvValue> {
        match &self.state {
            VarState::Missing => None,
            VarState::Ours { value } | VarState::Obsolete { value } | VarState::Other { value } => {
                Some(value)
            }
        }
    }

    pub fn is_ours(&self) -> bool {
        matches!(self.state, VarState::Ours { .. })
    }

    /// Ours now or ours before: disconnecting removes both.
    pub fn is_workbench(&self) -> bool {
        matches!(
            self.state,
            VarState::Ours { .. } | VarState::Obsolete { .. }
        )
    }
}

/// The CA of the Workbench for Node (phase 10).
pub const NODE_EXTRA_CA_CERTS: &str = "NODE_EXTRA_CA_CERTS";

/// The user variables of the integration besides `COMPOSER_HOME`: the pnpm
/// folders and, when the local CA exists, `NODE_EXTRA_CA_CERTS` (its
/// certificate, `etc\ssl\ca\workbench-ca.crt`).
pub fn env_vars(layout: &Layout) -> Vec<(&'static str, PathBuf)> {
    // pip's and uv's only with a version of ours in `bin\python` and `bin\uv`
    // (phase 14): a uv of its own, without ours, is left alone.
    let installed = |t| crate::tools::discover(layout, t).is_ok_and(|f| !f.installs.is_empty());
    // Each tool's only with a version of ours (the tools are optional).
    let mut v = Vec::new();
    if installed(crate::tools::Tool::Pnpm) {
        v.extend(pnpm::env_vars(layout));
    }
    if installed(crate::tools::Tool::Python) {
        v.extend(crate::tools::python::env_vars(layout));
    }
    if installed(crate::tools::Tool::Uv) {
        v.extend(crate::tools::uv::env_vars(layout));
    }
    if installed(crate::tools::Tool::Bun) {
        v.extend(crate::tools::bun::env_vars(layout));
    }
    if installed(crate::tools::Tool::Deno) {
        v.extend(crate::tools::deno::env_vars(layout));
    }
    // `JAVA_HOME` (phase 20). `GRADLE_USER_HOME` and `ANDROID_USER_HOME` are
    // never part of the integration.
    if installed(crate::tools::Tool::Java) {
        v.extend(crate::tools::java::env_vars(layout));
    }
    // The managed CLIs (phase 25), each with it installed.
    v.extend(crate::clis::env_vars(layout, false));
    let ca = crate::web::ssl::ca_crt(layout);
    if ca.is_file() {
        v.push((NODE_EXTRA_CA_CERTS, ca));
    }
    v
}

/// `all`: also `NODE_EXTRA_CA_CERTS` without a CA (disconnecting takes ours
/// out even after the CA is gone).
fn plan_vars(layout: &Layout, key: &EnvKey, all: bool) -> Result<Vec<VarPlan>> {
    let mut vars = env_vars(layout);
    if all {
        // Disconnecting takes ours out even after the CA or the versions of
        // the tools are gone.
        let extra: Vec<(&'static str, PathBuf)> = pnpm::env_vars(layout)
            .into_iter()
            .chain(crate::tools::python::env_vars(layout))
            .chain(crate::tools::uv::env_vars(layout))
            .chain(crate::tools::bun::env_vars(layout))
            .chain(crate::tools::deno::env_vars(layout))
            .chain(crate::tools::java::env_vars(layout))
            .chain(crate::clis::env_vars(layout, true))
            .chain([(NODE_EXTRA_CA_CERTS, crate::web::ssl::ca_crt(layout))])
            .collect();
        for (n, p) in extra {
            if !vars.iter().any(|(m, _)| *m == n) {
                vars.push((n, p));
            }
        }
    }
    vars.into_iter()
        .map(|(name, ours_path)| var_plan(layout, key, name, &ours_path))
        .collect()
}

/// The state of one variable the Workbench sets to `ours_path`.
fn var_plan(layout: &Layout, key: &EnvKey, name: &str, ours_path: &Path) -> Result<VarPlan> {
    let ours = ours_path.to_string_lossy().into_owned();
    let same = |raw: &str, p: &str| pathvar::normalize(raw) == pathvar::normalize(p);
    let state = match env::read(key, name)? {
        None => VarState::Missing,
        Some(v) if same(&v.raw, &ours) => VarState::Ours { value: v },
        Some(v) if layout_migrate::is_old_value(layout, ours_path, &v.raw) => {
            VarState::Obsolete { value: v }
        }
        Some(v) => VarState::Other { value: v },
    };
    Ok(VarPlan {
        name: name.to_string(),
        ours,
        state,
    })
}

/// The junction of Node or pnpm: like [`plan_junction`], from `bin\<tool>`.
fn plan_tool_junction(layout: &Layout, t: Tool) -> Result<JunctionPlan> {
    Ok(match junction::read(&t.current_link(layout))? {
        LinkState::Junction(target) => JunctionPlan::Present { target },
        LinkState::Missing => {
            let found = tools::discover(layout, t)?;
            let candidates: Vec<String> = found.installs.iter().map(|i| i.name.clone()).collect();
            match candidates.first() {
                None => JunctionPlan::NoBuilds,
                Some(first) => JunctionPlan::Create {
                    default: first.clone(),
                    candidates,
                },
            }
        }
        link => JunctionPlan::Broken { link },
    })
}

/// The user PATH, or an empty `REG_EXPAND_SZ` (the Windows default) when the
/// value does not exist. The flag says whether it exists.
fn read_user_path(key: &EnvKey) -> Result<(bool, EnvValue)> {
    Ok(match env::read(key, PATH)? {
        Some(v) => (true, v),
        None => (
            false,
            EnvValue {
                kind: ValueKind::ExpandSz,
                raw: String::new(),
            },
        ),
    })
}

/// Refuses when the PATH or `COMPOSER_HOME` changed after the plan.
fn check_unchanged(
    key: &EnvKey,
    path_exists: bool,
    path: &EnvValue,
    composer_home: &ComposerHome,
    vars: &[VarPlan],
) -> Result<()> {
    let expected = path_exists.then(|| path.clone());
    if env::read(key, PATH)? != expected {
        return Err(Error::PathChanged { scope: Scope::User });
    }
    if env::read(key, COMPOSER_HOME)?.as_ref() != composer_home.value() {
        return Err(Error::EnvChanged {
            name: COMPOSER_HOME.to_string(),
        });
    }
    for v in vars {
        if env::read(key, &v.name)?.as_ref() != v.value() {
            return Err(Error::EnvChanged {
                name: v.name.clone(),
            });
        }
    }
    Ok(())
}

/// The names backed up before writing: the PATH, `COMPOSER_HOME` and `vars`.
fn backup_names(vars: &[VarPlan]) -> Vec<&str> {
    let mut names = vec![PATH, COMPOSER_HOME];
    names.extend(vars.iter().map(|v| v.name.as_str()));
    names
}

fn refuse_hklm(key: &EnvKey) -> Result<()> {
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;

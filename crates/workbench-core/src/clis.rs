//! The CLIs (phase 25): the ones Workbench manages (one version each, in
//! `bin\<id>\<id>-<v>-win-x64` with the `current` junction and a PATH entry of
//! their own, only while installed) and the ones it only detects (the
//! version, where they are, who installed them and the official link).
//!
//! Each CLI is a JSON manifest embedded here ([`manifest`]), read by a common
//! engine: [`catalog`] (the versions), [`install`](mod@install) (install,
//! update, remove), [`detect`](mod@detect) (the copies in the PATH),
//! [`account`](mod@account) (the identity connected, only that field) and
//! [`latest`] (the newest version of one only detected, on request),
//! [`unpath`] (another copy of a managed CLI out of the PATH); and
//! [`docker`] (the engine, the context and Compose, only detected). The
//! `Tool` enum does not change: the CLIs have ids of their own.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::layout::Layout;

pub mod account;
pub mod catalog;
pub mod detect;
pub mod docker;
pub mod install;
pub mod latest;
pub mod manifest;
pub mod unpath;

pub use account::{AccountView, account};
pub use catalog::{Catalog, Release};
pub use detect::{Found, Origin, account_exe, detect};
pub use install::{
    InstallOutcome, InstallPlan, Installed, RemovePlan, apply_remove, current, install, installed,
    path_entry, plan_install, plan_remove, plan_update,
};
pub use latest::LatestView;
pub use manifest::Cli;
pub use unpath::UnpathPlan;

/// The manifests, in the order of the screen.
const MANIFESTS: &[&str] = &[
    include_str!("clis/manifests/gh.json"),
    include_str!("clis/manifests/flyctl.json"),
    include_str!("clis/manifests/kubectl.json"),
    include_str!("clis/manifests/aws.json"),
    include_str!("clis/manifests/gcloud.json"),
    include_str!("clis/manifests/az.json"),
    include_str!("clis/manifests/docker.json"),
    include_str!("clis/manifests/eas.json"),
    include_str!("clis/manifests/vercel.json"),
    include_str!("clis/manifests/netlify.json"),
    include_str!("clis/manifests/firebase.json"),
    include_str!("clis/manifests/wrangler.json"),
];

/// Every CLI Workbench knows.
pub fn all() -> &'static [Cli] {
    static ALL: OnceLock<Vec<Cli>> = OnceLock::new();
    ALL.get_or_init(|| {
        MANIFESTS
            .iter()
            .map(|t| serde_json::from_str(t).expect("an embedded CLI manifest"))
            .collect()
    })
}

/// The CLI with this id.
pub fn find(id: &str) -> Option<&'static Cli> {
    all().iter().find(|c| c.id.eq_ignore_ascii_case(id))
}

/// The ones Workbench installs.
pub fn managed() -> impl Iterator<Item = &'static Cli> {
    all().iter().filter(|c| c.managed.is_some())
}

/// The variables of the managed CLIs that are installed (`all`: of every
/// managed CLI, for `disconnect`).
pub fn env_vars(layout: &Layout, all: bool) -> Vec<(&'static str, PathBuf)> {
    managed()
        .filter(|c| all || !installed(layout, c).is_empty())
        .flat_map(|c| c.managed.iter().flat_map(|m| m.env.iter()))
        .map(|(k, v)| (k.as_str(), PathBuf::from(v)))
        .collect()
}

/// The user PATH entries of the managed CLIs that are installed (`all`: of
/// every managed CLI, for `disconnect`), in the order of the manifests.
pub fn path_entries(layout: &Layout, all: bool) -> Vec<PathBuf> {
    managed()
        .filter(|c| all || !installed(layout, c).is_empty())
        .filter_map(|c| path_entry(layout, c))
        .collect()
}

#[cfg(test)]
mod tests;

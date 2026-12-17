//! Active PHP version: read from the junction target, switched by version query.

pub mod catalog;
pub mod discovery;
pub mod extensions;
pub mod ini;
pub mod inigen;
pub mod install;
pub mod overrides;
pub mod profile;
pub mod profile_edit;
pub mod remove;
pub mod version;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::install::current;
use crate::layout::Layout;
use crate::php::discovery::{Discovery, PhpInstall};
use crate::platform::junction::Switch;

/// What `bin\php\current` points to.
pub type Active = current::Active<PhpInstall>;

/// The active build, read from the junction target.
pub fn active(layout: &Layout, found: &Discovery) -> Result<Active> {
    current::active(&layout.current_link(), |t| found.find_by_dir(t).cloned())
}

/// Result of [`use_version`].
#[derive(Debug, Clone, Serialize)]
pub struct Used {
    pub install: PhpInstall,
    pub switch: Switch,
}

/// Resolves `query` (see [`Discovery::resolve`]) and points the junction at it.
/// Touches only the junction, never the registry.
pub fn use_version(layout: &Layout, query: &str) -> Result<Used> {
    let found = discovery::discover(layout)?;
    let install = found.resolve(query)?.clone();
    if !install.build.is_supported() {
        return Err(Error::NotNts {
            dir: install.name.clone(),
        });
    }
    let switch = current::switch(&layout.current_link(), &install.dir)?;
    Ok(Used { install, switch })
}

#[cfg(test)]
mod tests;

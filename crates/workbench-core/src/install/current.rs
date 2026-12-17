//! The active version of a runtime, read from its `current` junction.
//!
//! Shared by PHP (`bin\php\current`), Node (`bin\node\current`) and pnpm
//! (`bin\pnpm\current`). The switch itself is [`junction::switch`]: it
//! rewrites the target of the existing junction in place, without admin.

use std::path::Path;

use serde::Serialize;

use crate::error::Result;
use crate::platform::junction::{self, LinkState, Switch};

/// What a `current` junction points to.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Active<T> {
    /// The junction points to an installed version.
    Build { install: T },
    /// The junction points somewhere that is not an installed version.
    Unknown { link: LinkState },
}

impl<T> Active<T> {
    pub fn install(&self) -> Option<&T> {
        match self {
            Active::Build { install } => Some(install),
            Active::Unknown { .. } => None,
        }
    }
}

/// Reads `link` and finds the install it points to with `find`.
pub fn active<T: Clone>(link: &Path, find: impl Fn(&Path) -> Option<T>) -> Result<Active<T>> {
    let link = junction::read(link)?;
    if let LinkState::Junction(t) = &link
        && let Some(i) = find(t)
    {
        return Ok(Active::Build { install: i });
    }
    Ok(Active::Unknown { link })
}

/// Points `link` at the version folder `dir` (creates the junction when it
/// is missing). Touches only the junction, never the registry.
pub fn switch(link: &Path, dir: &Path) -> Result<Switch> {
    junction::switch(link, dir)
}

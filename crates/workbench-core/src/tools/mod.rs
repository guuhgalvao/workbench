//! Versions of Node, pnpm (phase 7), MySQL and Mailpit (phase 8): the same
//! model as PHP, shared by all.
//!
//! - Folders: `bin\node\node-v<x.y.z>-win-x64`, `bin\pnpm\pnpm-<x.y.z>-win-x64`,
//!   each with a `current` junction ([`crate::install::current`]).
//! - Catalog: [`crate::tools::node`] (`nodejs.org/dist/index.json`) and
//!   [`crate::tools::pnpm`] (GitHub releases), cached in `data\downloads\catalog\<tool>`.
//! - Install: verified download ([`download::fetch_verified`]), extraction
//!   and checks in `tmp\staging\<name>`, then a rename ([`crate::install::staging`]).
//!   A failure before the rename leaves `bin\<tool>` untouched.
//! - Update: the newest patch of the same major, next to the old one; the
//!   old one goes to the Recycle Bin by default (never while active).
//! - Remove: never the active version, always to the Recycle Bin.

pub mod bun;
pub mod cloudflared;
pub mod composer;
pub mod deno;
pub mod git;
pub mod java;
pub mod mailpit;
pub mod mysql;
pub mod nginx;
pub mod node;
pub mod nvm;
pub mod packages;
pub mod pep514;
pub mod pnpm;
pub mod postgis;
pub mod postgres;
pub mod python;
pub mod seal;
pub mod sqlite;
pub mod uv;
pub mod yarn;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::archive;
use crate::install::current::{self, Active};
use crate::install::download::{self, Expect, Fetcher, Manifest, Stage, Tools, Trash};
use crate::install::github;
use crate::install::staging;
use crate::layout::Layout;
use crate::php::catalog::{EntryState, Refresh};
use crate::php::discovery::{BuildCheck, Ignored};
use crate::php::install::UpdateOptions;
use crate::php::remove::{RemovePlan, dir_size};
use crate::platform::exec::Output;
use crate::platform::exec::Runner;
use crate::platform::junction::Switch;
use crate::platform::pathvar;
use crate::platform::winapi;
use crate::util::semver::Version;

mod catalog;
mod discover;
mod install;
mod spec;
mod update;

pub use catalog::*;
pub use discover::*;
pub use install::*;
pub use spec::*;
pub use update::*;

#[cfg(test)]
mod runtimes_tests;
#[cfg(test)]
mod tests;

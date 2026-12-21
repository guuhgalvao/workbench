//! `workbench-core`: the logic of Workbench, without UI.
//!
//! The modules are grouped by domain (phase 16):
//!
//! - [`util`]: pure helpers (JSON text in the profile style, line diffs,
//!   `x.y.z` versions).
//! - [`platform`]: Windows (the Win32 wrappers, processes and the Job
//!   Object, junctions, the environment and the user PATH, the Run key,
//!   DPAPI secrets, running programs).
//! - [`install`]: what every install shares (verified downloads, archives,
//!   atomic staging, the `current` junctions, GitHub releases).
//! - [`php`]: PHP builds, their catalog, install and removal, the profile,
//!   the per-build overrides, the generated php.ini and the extensions.
//! - [`tools`]: the other versioned tools on the same model (Node, pnpm,
//!   Python, uv, MySQL, PostgreSQL with PostGIS, Nginx, Mailpit,
//!   cloudflared) and the move away from nvm.
//! - [`services`]: the process supervisor, the services of Workbench and
//!   the pipe between the CLI and the tray.
//! - [`web`]: the sites, the Nginx configuration, local HTTPS, the DNS and
//!   "Compartilhar".
//! - [`db`]: the screen "Bancos" and `wb db`, the MySQL and PostgreSQL
//!   clients and data folders.
//! - [`projects`]: the projects of the PC, "Novo projeto" (with WordPress),
//!   and the Node and Python each project asks for.
//! - [`integration`]: "Integrate this PC" / "Disconnect this PC".
//! - [`selfupdate`]: the update of Workbench itself (phase 24).
//! - [`doctor`]: environment checks. [`cleanup`]: the Cleanup.
//! - [`appsettings`], [`layout`], [`error`]: the base every domain uses.

pub mod admin;
pub mod appsettings;
pub mod cleanup;
pub mod clis;
pub mod db;
pub mod doctor;
pub mod error;
pub mod git;
pub mod install;
pub mod integration;
pub mod layout;
pub mod php;
pub mod platform;
pub mod projects;
pub mod root;
pub mod selfupdate;
pub mod services;
pub mod setup;
pub mod shell;
pub mod tools;
pub mod transfer;
pub mod util;
pub mod web;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{Error, Result};
pub use layout::Layout;

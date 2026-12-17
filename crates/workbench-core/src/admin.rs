//! The administrator (phase 23, 11/12/2026): a closed list of actions, each
//! one asked by the person who uses the app, simulated without elevation
//! first, with a backup and an undo.
//!
//! The elevated side is the same executable with `--admin`: it runs only the
//! scripts embedded in it ([`SCRIPTS`]), sent to Windows PowerShell through
//! its standard input (never a file of a folder the user can write), checks
//! the SHA-256 of the plan and never writes in `HKCU`. What belongs to the
//! user is read by the app without elevation and travels in the plan.
//! The scripts live inside the executable because the repository is private
//! until phase 24, and a download would need a token on every PC.

mod action;
mod pin;
mod plan;
mod run;
mod scripts;
mod vcredist;

pub use action::{Action, Options, Step, USER_ENV_NAMES, user_env};
pub use pin::remember_own_exe;
pub use plan::{PLAN_FORMAT, Plan, plan_sha256, read_plan, write_plan};
pub use run::{
    ARG_ADMIN, EXIT_REFUSED, Outcome, Report, StepResult, elevated_main, request, simulate,
};
pub use scripts::{SCRIPTS, Script, save_script, script};
pub use vcredist::{VC_REDIST_SIGNER, VC_REDIST_URL, download_vcredist, vcredist_path};

#[cfg(test)]
mod tests;

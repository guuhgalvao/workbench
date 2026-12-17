//! The terminal hook of PowerShell (phase 22): what a folder puts in front of
//! the PATH ([`env_for`]), the script the profile loads and the marked block
//! in the profile. It changes only the session of that terminal: the `current`
//! junctions, the registry and the projects stay as they are.

mod env;
mod profile;
mod script;

pub use env::*;
pub use profile::*;
pub use script::*;

#[cfg(test)]
mod tests;

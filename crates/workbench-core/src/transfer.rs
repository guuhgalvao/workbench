//! Export and import of the settings (phase 23): one `.json` with `format`
//! and `version`, without passwords, keys, certificates, databases, projects
//! or absolute paths (`{root}`). Importing is a plan with diffs that never
//! removes anything, backs up what it changes and treats the file as data
//! from outside.

mod document;
mod export;
mod import;
mod read;
mod rules;

pub use document::*;
pub use export::*;
pub use import::*;
pub use read::*;
pub use rules::*;

#[cfg(test)]
mod tests;

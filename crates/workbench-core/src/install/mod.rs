//! What every install shares: verified downloads, archives, atomic staging, the `current` junctions and GitHub releases.

pub mod archive;
pub mod current;
pub mod download;
pub mod github;
pub mod staging;

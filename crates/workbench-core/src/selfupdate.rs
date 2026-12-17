//! The update of Workbench itself (phase 24): seen in the releases of the
//! public repository, checked, and swapped only when the person asks.
//!
//! - [`releases`]: the list of the releases, cached with its `ETag`.
//! - [`stage`]: the download and the checks, in `tmp\staging\self-update-<v>`.
//!   A file that does not check is never run.
//! - [`journal`]: `tmp\staging\self-update.json`, the state of a swap, and
//!   what an executable that opens does with one that stopped half way.
//! - [`swap`]: the copy of the executables in use to `data\backup\<ts>-update`
//!   and their replacement in place.
//! - [`guard`]: the copy of the old `Workbench.exe` that swaps the files,
//!   opens the new one and goes back when it does not answer.
//!
//! Nothing here runs elevated, and nothing is removed for good.

mod guard;
mod journal;
mod releases;
mod stage;
mod swap;
mod version;

pub use guard::*;
pub use journal::*;
pub use releases::*;
pub use stage::*;
pub use swap::*;
pub use version::*;

/// Who signs the executables of the releases, when they are signed.
pub const PUBLISHER: &str = "SignPath Foundation";

pub(crate) const APP: &str = "Workbench.exe";
pub(crate) const CLI: &str = r"bin\wb\wb.exe";

/// What an update may write in the root, relative to it: the executables and
/// the license texts beside `wb.exe`.
pub(crate) const FILES: [&str; 4] = [
    APP,
    CLI,
    r"bin\wb\LICENSE.txt",
    r"bin\wb\THIRD-PARTY-NOTICES.txt",
];

pub(crate) fn refused<T>(message: impl Into<String>) -> crate::Result<T> {
    Err(crate::Error::SelfUpdate {
        message: message.into(),
    })
}

#[cfg(test)]
mod tests;

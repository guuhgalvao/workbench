//! The executable that asks for administrator is the one that gets it
//! (phase 24). The `Workbench.exe` of the root sits in a folder the user
//! writes: between the confirmation and the prompt of Windows another program
//! of the user could put a file in its place. While the [`Pin`] is held the
//! file can be read and run, and not written, renamed or deleted.
//!
//! This is not a security boundary (a program of the user can also ask for
//! administrator by itself): the publisher shown by Windows is, and only a
//! signed build has one.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::platform::winapi::{self, FileId};
use crate::selfupdate::PUBLISHER;

const FILE_SHARE_READ: u32 = 1;
const ERROR_SHARING_VIOLATION: i32 = 32;

/// This build came out of a release that signs its executables.
pub(super) const SIGNED: bool = option_env!("WB_SIGNED").is_some();

/// The file this process was started from.
static OWN: OnceLock<FileId> = OnceLock::new();

/// Called first thing by `Workbench.exe`: later, its name may be of another
/// file (a running executable can be renamed).
pub fn remember_own_exe() {
    if let Some(id) = std::env::current_exe()
        .ok()
        .and_then(|exe| winapi::file_id(&exe).ok())
    {
        let _ = OWN.set(id);
    }
}

#[derive(Debug)]
pub(super) struct Pin {
    _file: File,
}

fn refused<T>(message: String) -> Result<T> {
    Err(Error::Admin { message })
}

/// Holds `exe`. `own`: what it has to be, when it is the one that runs.
pub(super) fn pin(exe: &Path, own: Option<&FileId>, wait: Duration) -> Result<Pin> {
    let start = Instant::now();
    let file = loop {
        match OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(exe)
        {
            Ok(f) => break f,
            // An antivirus may be looking at it.
            Err(e)
                if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) && start.elapsed() < wait =>
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(Error::io(exe, e)),
        }
    };
    let id = winapi::file_id_of(&file).map_err(|e| Error::io(exe, e))?;
    if own.is_some_and(|o| (o.volume, o.index) != (id.volume, id.index)) {
        return refused(format!(
            "{} was replaced after this Workbench opened; nothing was asked. Exit Workbench and open it again",
            exe.display()
        ));
    }
    Ok(Pin { _file: file })
}

/// A signed build asks, and runs elevated, only with its own publisher.
pub(super) fn check_publisher(signed: bool, signer: Option<&str>, exe: &Path) -> Result<()> {
    if !signed || signer == Some(PUBLISHER) {
        return Ok(());
    }
    refused(format!(
        "{} is {}, and not signed by {PUBLISHER}; nothing ran",
        exe.display(),
        signer.map_or("not signed".to_string(), |s| format!("signed by {s}"))
    ))
}

fn signed_as_expected(exe: &Path) -> Result<()> {
    if !SIGNED {
        return Ok(());
    }
    check_publisher(SIGNED, winapi::authenticode_signer(exe)?.as_deref(), exe)
}

/// The side that asks: held until the elevated process ends.
pub(super) fn pin_for_request(exe: &Path) -> Result<Pin> {
    // `wb`, or a development build, asks with the executable of the root.
    let same = std::env::current_exe().is_ok_and(|me| {
        me.to_string_lossy()
            .eq_ignore_ascii_case(&exe.to_string_lossy())
    });
    let own = OWN.get().filter(|_| same);
    let pin = pin(exe, own, Duration::from_secs(2))?;
    signed_as_expected(exe)?;
    Ok(pin)
}

/// The elevated side, about itself.
pub(super) fn check_own(exe: &Path) -> Result<()> {
    signed_as_expected(exe)
}

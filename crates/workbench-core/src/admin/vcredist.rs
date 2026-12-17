//! The VC++ runtime PHP needs: the installer of Microsoft, not a script. No
//! hash is published for it (it changes with every update): the Authenticode
//! signature is what is checked, before it runs elevated.

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::Outcome;
use crate::error::{Error, Result};
use crate::install::download::{Expect, Fetched, Tools, fetch_verified};
use crate::layout::Layout;
use crate::platform::winapi;

pub const VC_REDIST_URL: &str = "https://aka.ms/vc14/vc_redist.x64.exe";
pub const VC_REDIST_SIGNER: &str = "Microsoft Corporation";

const FILE_SHARE_READ: u32 = 1;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn vcredist_path(layout: &Layout) -> PathBuf {
    layout.downloads_dir().join(r"vcredist\vc_redist.x64.exe")
}

fn check_signature(exe: &Path) -> Result<()> {
    match winapi::authenticode_signer(exe)? {
        Some(s) if s == VC_REDIST_SIGNER => Ok(()),
        other => Err(Error::Admin {
            message: format!(
                "{} is not signed by {VC_REDIST_SIGNER} (signer: {}); it did not run",
                exe.display(),
                other.as_deref().unwrap_or("none")
            ),
        }),
    }
}

/// Downloads the installer (without elevation) and checks its signature. An
/// older copy goes to the Recycle Bin first: Microsoft replaces the file.
pub fn download_vcredist(layout: &Layout, tools: &Tools<'_>) -> Result<Fetched> {
    let dest = vcredist_path(layout);
    if dest.is_file() {
        tools.trash.trash(&dest)?;
    }
    let got = fetch_verified(layout, tools, VC_REDIST_URL, &dest, &Expect::Signature)?;
    if let Err(e) = check_signature(&got.path) {
        tools.trash.trash(&got.path)?;
        return Err(e);
    }
    Ok(got)
}

/// Runs the downloaded installer. The file is held open without write or
/// delete sharing from the check until it ends, so it cannot be swapped.
pub(super) fn install(layout: &Layout) -> Result<Outcome> {
    let exe = vcredist_path(layout);
    let _held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&exe)
        .map_err(|e| Error::io(&exe, e))?;
    check_signature(&exe)?;
    let status = Command::new(&exe)
        .args(["/install", "/quiet", "/norestart"])
        .current_dir(winapi::system_directory()?)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| Error::io(&exe, e))?;
    let code = status.code().unwrap_or(-1);
    let output = match code {
        0 => "VC++ runtime installed.\n".to_string(),
        1638 => "A newer VC++ runtime is already installed.\n".to_string(),
        3010 => "VC++ runtime installed; restart Windows to finish.\n".to_string(),
        c => format!("The installer failed with code {c}.\n"),
    };
    Ok(Outcome { code, output })
}

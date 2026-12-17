//! Per-version actions of the window: open the folder, edit php.ini, open a
//! terminal with the version first in the PATH. They only start programs;
//! nothing is written. Paths always come from discovery (inside `bin\php`).

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::i18n;
use crate::tr;
use workbench_core::php::discovery::PhpInstall;

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// Finds `file` in the PATH of this process.
fn find_in_path(file: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join(file))
        .find(|p| p.is_file())
}

fn spawn(cmd: &mut Command, what: &str) -> Result<(), String> {
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| tr!(i18n::t().errors.open_failed, what = what, error = e))
}

/// Opens the build folder in Explorer.
pub fn open_folder(dir: &Path) -> Result<(), String> {
    spawn(
        Command::new("explorer.exe").arg(dir),
        &i18n::t().errors.explorer,
    )
}

/// VS Code (`code.cmd` in the PATH → `Code.exe` next to its `bin`), or None.
fn vs_code() -> Option<PathBuf> {
    let cmd = find_in_path("code.cmd")?;
    let exe = cmd.parent()?.parent()?.join("Code.exe");
    exe.is_file().then_some(exe)
}

/// Opens a folder (a project) in VS Code.
pub fn open_in_code(dir: &Path) -> Result<(), String> {
    match vs_code() {
        Some(code) => spawn(Command::new(code).arg(dir), &i18n::t().errors.vs_code),
        None => Err(i18n::t().errors.no_vs_code.clone()),
    }
}

/// Opens a text file (a log, `my.ini`) in VS Code, or in Notepad.
pub fn edit_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(tr!(i18n::t().errors.missing, path = path.display()));
    }
    match vs_code() {
        Some(code) => spawn(Command::new(code).arg(path), &i18n::t().errors.vs_code),
        None => spawn(
            Command::new("notepad.exe").arg(path),
            &i18n::t().errors.notepad,
        ),
    }
}

/// Opens a site of the Workbench (`https://<name>.test/`, `.localhost`) in
/// the default browser; any other address is refused.
pub fn open_site_url(url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| tr!(i18n::t().errors.bad_url, url = url))?;
    let host = rest.split(['/', ':']).next().unwrap_or("");
    if !workbench_core::web::sites::valid_domain(host) || rest.contains(['"', ' ', '&', '^']) {
        return Err(tr!(i18n::t().errors.bad_url, url = url));
    }
    spawn(
        Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]),
        &i18n::t().errors.browser,
    )
}

/// Opens a local address (`http://127.0.0.1:8025/`) in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("http://127.0.0.1:") {
        return Err(tr!(i18n::t().errors.bad_url, url = url));
    }
    spawn(
        Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]),
        &i18n::t().errors.browser,
    )
}

/// Opens the public URL of a tunnel (`https://<words>.trycloudflare.com`)
/// in the default browser; any other address is refused.
pub fn open_public_url(url: &str) -> Result<(), String> {
    if workbench_core::tools::cloudflared::public_url(url).as_deref() != Some(url) {
        return Err(tr!(i18n::t().errors.bad_url, url = url));
    }
    spawn(
        Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]),
        &i18n::t().errors.browser,
    )
}

/// Opens php.ini in VS Code, or in Notepad when VS Code is not in the PATH.
pub fn edit_ini(install: &PhpInstall) -> Result<(), String> {
    let ini = install.ini();
    if !ini.is_file() {
        return Err(tr!(i18n::t().errors.missing, path = ini.display()));
    }
    match vs_code() {
        Some(code) => spawn(Command::new(code).arg(&ini), &i18n::t().errors.vs_code),
        None => spawn(
            Command::new("notepad.exe").arg(&ini),
            &i18n::t().errors.notepad,
        ),
    }
}

/// Whether a terminal reads the environment again from the registry (a real
/// root). A test root keeps the inherited one: its keys are fake.
static FRESH_ENVIRONMENT: AtomicBool = AtomicBool::new(false);

pub fn set_fresh_environment(on: bool) {
    FRESH_ENVIRONMENT.store(on, Ordering::Relaxed);
}

/// The variables of the user and the `Path` of the system and the user, as
/// a new sign-in would have them. The tray (and a Windows Terminal that was
/// already open) started before the integration keep the old ones, so a
/// terminal opened after it would not find `composer` or `wb`. The other
/// variables of the system are left as inherited (`USERNAME` there is
/// `SYSTEM`). The shell hook, when the profile loaded it, works out its
/// folder again at the first prompt.
const FRESH_ENVIRONMENT_SCRIPT: &str = "$u = [Environment]::GetEnvironmentVariables('User')\r\n\
     foreach ($k in $u.Keys) { if ($k -ne 'Path') { Set-Item -LiteralPath \"env:$k\" -Value $u[$k] } }\r\n\
     $env:Path = (@([Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')) | Where-Object { $_ }) -join ';'\r\n\
     if ($global:__Workbench) { $global:__Workbench.Folder = $null; $global:__Workbench.Added = @(); $global:__Workbench.JavaSet = $null }\r\n";

/// The PowerShell script of the terminal: `dirs` first in the PATH of this
/// session only, then `notes` (lines written as they are) and `check`.
fn terminal_script(dirs: &[&Path], title: &str, notes: &[String], check: &str) -> String {
    script_with(
        FRESH_ENVIRONMENT.load(Ordering::Relaxed),
        dirs,
        title,
        notes,
        check,
    )
}

fn script_with(fresh: bool, dirs: &[&Path], title: &str, notes: &[String], check: &str) -> String {
    let q = |s: &str| s.replace('\'', "''");
    let joined = dirs
        .iter()
        .map(|d| d.display().to_string())
        .collect::<Vec<_>>()
        .join(";");
    let mut s = String::new();
    if fresh {
        s.push_str(FRESH_ENVIRONMENT_SCRIPT);
    }
    s += &format!(
        "$env:Path = '{};' + $env:Path\r\n\
         $Host.UI.RawUI.WindowTitle = '{}'\r\n\
         Write-Host '{}'\r\n",
        q(&joined),
        q(title),
        q(&tr!(i18n::t().terminal.path_first, path = joined))
    );
    for n in notes {
        s.push_str(&format!("Write-Host '{}'\r\n", q(n)));
    }
    s.push_str(check);
    s.push_str("\r\n");
    s
}

/// `-EncodedCommand` value: base64 of the UTF-16LE script. Avoids quoting
/// and the `;` that Windows Terminal treats as a command separator.
fn encode_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Opens Windows Terminal (or `powershell.exe` when it is missing) in
/// `start_dir`, with the build first in the PATH of that session.
pub fn open_terminal(install: &PhpInstall, start_dir: &Path) -> Result<(), String> {
    let title = format!("PHP {}", install.build.version);
    open_terminal_with(&[&install.dir], &title, &[], "php -v", start_dir)
}

/// Opens Windows Terminal (or `powershell.exe`) in `start_dir` with `dirs`
/// first in the PATH of that session; writes `notes` and runs `check`.
pub fn open_terminal_with(
    dirs: &[&Path],
    title: &str,
    notes: &[String],
    check: &str,
    start_dir: &Path,
) -> Result<(), String> {
    let encoded = encode_command(&terminal_script(dirs, title, notes, check));
    let title = title.to_string();
    // `npm.ps1` and the `.ps1` of the globals run in this session even
    // with the `Restricted` of a new Windows: only this process, nothing
    // is written (a group policy still wins).
    let shell = [
        "-NoLogo",
        "-NoExit",
        "-ExecutionPolicy",
        "RemoteSigned",
        "-EncodedCommand",
        &encoded,
    ];
    if let Some(wt) = find_in_path("wt.exe") {
        return spawn(
            Command::new(wt)
                .args(["-w", "new", "new-tab", "--title", &title, "-d"])
                .arg(start_dir)
                .arg("powershell.exe")
                .args(shell),
            &i18n::t().errors.windows_terminal,
        );
    }
    spawn(
        Command::new("powershell.exe")
            .args(shell)
            .current_dir(start_dir)
            .creation_flags(CREATE_NEW_CONSOLE),
        &i18n::t().errors.powershell,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // PowerShell: [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('php -v'))
        assert_eq!(encode_command("php -v"), "cABoAHAAIAAtAHYA");
    }

    #[test]
    fn a_real_root_reads_the_environment_again_before_the_versions() {
        let dir = Path::new(r"C:\wb\bin\php\php-8.4.1-nts-Win32-vs17-x64");
        let real = script_with(true, &[dir], "PHP", &[], "php -v");
        let fresh = real
            .find("GetEnvironmentVariables('User')")
            .expect("refresh");
        let first = real.find(r"$env:Path = 'C:\wb\bin\php").expect("prepend");
        assert!(fresh < first, "{real}");
        let test = script_with(false, &[dir], "PHP", &[], "php -v");
        assert!(!test.contains("GetEnvironmentVariable"), "{test}");
        assert!(test.starts_with(r"$env:Path = 'C:\wb\bin\php"), "{test}");
    }
}

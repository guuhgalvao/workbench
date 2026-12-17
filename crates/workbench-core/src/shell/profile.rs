//! The block of the hook in the PowerShell profile of the user: its state, and
//! installing, removing and undoing it, with the diff and a backup first.
//!
//! Only the block changes: the rest of the file, its encoding and its line
//! breaks stay. The diff shows no other line of the profile.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::{BEGIN, END, hook_block, hook_script};
use crate::error::{Error, Result};
use crate::install::download::write_replace;
use crate::layout::Layout;
use crate::platform::{pathvar, winapi};
use crate::util::textdiff::{self, Hunk};

const PROFILE: &str = "Microsoft.PowerShell_profile.ps1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellHost {
    /// Windows PowerShell 5.1.
    Powershell,
    /// PowerShell 7.
    Pwsh,
}

impl ShellHost {
    pub const ALL: [ShellHost; 2] = [ShellHost::Powershell, ShellHost::Pwsh];

    pub fn key(self) -> &'static str {
        match self {
            ShellHost::Powershell => "powershell",
            ShellHost::Pwsh => "pwsh",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ShellHost::Powershell => "Windows PowerShell",
            ShellHost::Pwsh => "PowerShell 7",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            ShellHost::Powershell => "WindowsPowerShell",
            ShellHost::Pwsh => "PowerShell",
        }
    }
}

/// Where the profiles are. Like the Git of the user, a fake root never reaches
/// the real ones.
#[derive(Debug, Clone)]
pub struct ShellEnv {
    pub documents: PathBuf,
    /// A test: the real profiles are refused.
    pub isolated: bool,
    /// PowerShell 7 is installed.
    pub pwsh: bool,
}

impl ShellEnv {
    pub fn real() -> Result<Self> {
        let documents = winapi::documents_dir()?;
        let on_path = std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("pwsh.exe").is_file()));
        let program = std::env::var_os("ProgramFiles")
            .is_some_and(|p| Path::new(&p).join(r"PowerShell\7\pwsh.exe").is_file());
        Ok(Self {
            documents,
            isolated: false,
            pwsh: on_path || program,
        })
    }

    /// `home` (the hidden `--home`) when given, the real profiles for the real
    /// root, and `tmp\home` for any other root.
    pub fn for_layout(layout: &Layout, home: Option<&Path>) -> Result<Self> {
        match home {
            Some(h) => Self::with_home(h),
            None if !layout.is_real() => Self::with_home(&layout.tmp_dir().join("home")),
            None => Self::real(),
        }
    }

    /// A folder of its own; PowerShell 7 counts when it has its folder.
    pub fn with_home(home: &Path) -> Result<Self> {
        let documents = home.join("Documents");
        let env = Self {
            pwsh: documents.join("PowerShell").is_dir(),
            documents,
            isolated: true,
        };
        env.guard(&env.documents)?;
        Ok(env)
    }

    fn guard(&self, path: &Path) -> Result<()> {
        if !self.isolated {
            return Ok(());
        }
        let mut real = vec![winapi::documents_dir()?];
        if let Some(p) = std::env::var_os("USERPROFILE") {
            real.push(Path::new(&p).join("Documents"));
        }
        let given = path.to_string_lossy();
        if real.iter().any(|r| pathvar::is_within(&given, r)) {
            return Err(Error::BadData {
                what: path.display().to_string(),
                message: "refused: this is the real user profile and the environment is isolated"
                    .into(),
            });
        }
        Ok(())
    }

    pub fn profile(&self, host: ShellHost) -> PathBuf {
        self.documents.join(host.folder()).join(PROFILE)
    }

    pub fn has(&self, host: ShellHost) -> bool {
        host == ShellHost::Powershell || self.pwsh
    }
}

// ------------------------------------------------------------------ the text

/// How the file is written. Without a BOM each byte is kept as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Bytes,
}

fn decode(path: &Path, data: &[u8]) -> Result<(Encoding, String)> {
    let bad = || Error::BadData {
        what: path.display().to_string(),
        message: "the encoding of the profile is broken; fix it by hand".into(),
    };
    let wide = |rest: &[u8], big: bool| -> Result<String> {
        if !rest.len().is_multiple_of(2) {
            return Err(bad());
        }
        let read = if big {
            u16::from_be_bytes
        } else {
            u16::from_le_bytes
        };
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| read(*c)).collect();
        String::from_utf16(&units).map_err(|_| bad())
    };
    Ok(match data {
        [0xEF, 0xBB, 0xBF, rest @ ..] => (
            Encoding::Utf8Bom,
            String::from_utf8(rest.to_vec()).map_err(|_| bad())?,
        ),
        [0xFF, 0xFE, rest @ ..] => (Encoding::Utf16Le, wide(rest, false)?),
        [0xFE, 0xFF, rest @ ..] => (Encoding::Utf16Be, wide(rest, true)?),
        _ => (Encoding::Bytes, data.iter().map(|b| *b as char).collect()),
    })
}

fn encode(encoding: Encoding, text: &str) -> Vec<u8> {
    match encoding {
        Encoding::Utf8Bom => [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(),
        Encoding::Utf16Le => [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Encoding::Utf16Be => [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect(),
        // Only what came from bytes, or ASCII, is here.
        Encoding::Bytes => text.chars().map(|c| c as u32 as u8).collect(),
    }
}

/// The text to show: what has no BOM is read as UTF-8 when it can be.
fn shown(data: &[u8]) -> String {
    match decode(Path::new(""), data) {
        Ok((Encoding::Bytes, _)) | Err(_) => String::from_utf8_lossy(data).into_owned(),
        Ok((_, text)) => text,
    }
}

/// The byte range of the block, its last line break included.
fn find_block(path: &Path, text: &str) -> Result<Option<(usize, usize)>> {
    let mut at = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if start.is_none() && trimmed.starts_with(BEGIN) {
            start = Some(at);
        } else if let Some(s) = start
            && trimmed.starts_with(END)
        {
            return Ok(Some((s, at + line.len())));
        }
        at += line.len();
    }
    match start {
        None => Ok(None),
        Some(_) => Err(Error::BadData {
            what: path.display().to_string(),
            message: format!("it has \"{BEGIN}\" without its END line; fix it by hand"),
        }),
    }
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") || !text.contains('\n') {
        "\r\n"
    } else {
        "\n"
    }
}

fn with_block(path: &Path, text: &str, block: &[String]) -> Result<String> {
    let nl = eol(text);
    let new: String = block.iter().map(|l| format!("{l}{nl}")).collect();
    Ok(match find_block(path, text)? {
        Some((a, b)) => {
            // The same lines, whatever the line breaks: nothing to do.
            if text[a..b].lines().eq(block.iter().map(String::as_str)) {
                text.to_string()
            } else {
                format!("{}{new}{}", &text[..a], &text[b..])
            }
        }
        None if text.is_empty() || text.ends_with('\n') => format!("{text}{new}"),
        None => format!("{text}{nl}{new}"),
    })
}

fn without_block(path: &Path, text: &str) -> Result<String> {
    Ok(match find_block(path, text)? {
        Some((a, b)) => format!("{}{}", &text[..a], &text[b..]),
        None => text.to_string(),
    })
}

// ------------------------------------------------------------------ the state

/// The policy of Windows PowerShell when it keeps a local `.ps1` from
/// running (`npm.ps1`, the `.ps1` of the globals, the profile): `Restricted`
/// (the default of a new Windows) or `AllSigned`. Only read.
pub fn scripts_blocked() -> Option<String> {
    let p = execution_policy_of(Path::new(""), ShellHost::Powershell);
    blocks(&p).then_some(p)
}

fn blocks(policy: &str) -> bool {
    ["restricted", "allsigned"].contains(&policy.to_ascii_lowercase().as_str())
}

/// `Restricted` and `AllSigned` keep an unsigned profile from loading.
fn execution_policy(env: &ShellEnv, host: ShellHost) -> String {
    execution_policy_of(&env.documents, host)
}

fn execution_policy_of(documents: &Path, host: ShellHost) -> String {
    let registry = |hive, key: &str, name: &str| -> Option<String> {
        RegKey::predef(hive)
            .open_subkey(key)
            .ok()?
            .get_value::<String, _>(name)
            .ok()
            .filter(|v| !v.is_empty())
    };
    let group = match host {
        ShellHost::Powershell => r"SOFTWARE\Policies\Microsoft\Windows\PowerShell",
        ShellHost::Pwsh => r"SOFTWARE\Policies\Microsoft\PowerShellCore",
    };
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Some(p) = registry(hive, group, "ExecutionPolicy") {
            return p;
        }
    }
    match host {
        ShellHost::Powershell => {
            let key = r"SOFTWARE\Microsoft\PowerShell\1\ShellIds\Microsoft.PowerShell";
            [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
                .into_iter()
                .find_map(|hive| registry(hive, key, "ExecutionPolicy"))
                .unwrap_or_else(|| "Restricted".into())
        }
        ShellHost::Pwsh => {
            let program =
                std::env::var_os("ProgramFiles").map(|p| Path::new(&p).join(r"PowerShell\7"));
            [Some(documents.join("PowerShell")), program]
                .into_iter()
                .flatten()
                .find_map(|dir| {
                    let t = fs::read_to_string(dir.join("powershell.config.json")).ok()?;
                    let v: serde_json::Value =
                        serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
                    v.get("Microsoft.PowerShell:ExecutionPolicy")?
                        .as_str()
                        .map(str::to_string)
                })
                .unwrap_or_else(|| "RemoteSigned".into())
        }
    }
}

/// Something after the block sets the prompt again, and the hook is lost.
fn prompt_after(path: &Path, text: &str) -> bool {
    let Ok(Some((_, end))) = find_block(path, text) else {
        return false;
    };
    text[end..].lines().any(|l| {
        let l = l.trim().to_ascii_lowercase();
        !l.starts_with('#')
            && (l.contains("oh-my-posh")
                || l.contains("starship")
                || l.contains("function prompt")
                || l.contains("function global:prompt"))
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostState {
    pub host: ShellHost,
    pub name: &'static str,
    /// This PowerShell is on the PC.
    pub found: bool,
    pub profile: PathBuf,
    pub exists: bool,
    pub installed: bool,
    /// The block is the one this version writes.
    pub current: bool,
    pub policy: String,
    /// The policy keeps the profile from loading.
    pub blocked: bool,
    pub prompt_after: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookStatus {
    pub script: PathBuf,
    /// `missing`, `current` or `outdated`.
    pub script_state: &'static str,
    pub hosts: Vec<HostState>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

pub fn hook_status(layout: &Layout, env: &ShellEnv) -> Result<HookStatus> {
    let script = layout.shell_hook();
    let script_state = match read(&script)? {
        None => "missing",
        Some(b) if b == hook_script(layout) => "current",
        Some(_) => "outdated",
    };
    let block = hook_block(&script);
    let mut hosts = Vec::new();
    for host in ShellHost::ALL {
        let profile = env.profile(host);
        let data = read(&profile)?;
        let text = data.as_deref().map(shown).unwrap_or_default();
        let range = find_block(&profile, &text).ok().flatten();
        let policy = execution_policy(env, host);
        hosts.push(HostState {
            host,
            name: host.label(),
            found: env.has(host),
            exists: data.is_some(),
            installed: range.is_some(),
            current: range
                .is_some_and(|(a, b)| text[a..b].lines().eq(block.iter().map(String::as_str))),
            blocked: blocks(&policy),
            policy,
            prompt_after: prompt_after(&profile, &text),
            profile,
        });
    }
    Ok(HookStatus {
        script,
        script_state,
        hosts,
    })
}

// ------------------------------------------------------------------ the plans

/// The change of one profile. The text of the file stays in the core: what
/// leaves is the diff of the block.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePlan {
    pub host: ShellHost,
    pub name: &'static str,
    pub path: PathBuf,
    pub exists: bool,
    pub changed: bool,
    pub hunks: Vec<Hunk>,
    #[serde(skip)]
    old: Option<Vec<u8>>,
    #[serde(skip)]
    new: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookPlan {
    pub profiles: Vec<ProfilePlan>,
    /// `etc\shell\hook.ps1` is written (when installing).
    pub writes_script: bool,
    pub script: PathBuf,
    /// Something would be written.
    pub changed: bool,
    /// Of the whole plan: what is applied must be what was shown.
    pub check: String,
}

fn profile_plan(
    env: &ShellEnv,
    host: ShellHost,
    old: Option<Vec<u8>>,
    new: Vec<u8>,
) -> ProfilePlan {
    let path = env.profile(host);
    let before = old.as_deref().map(shown).unwrap_or_default();
    let after = shown(&new);
    let changed = match &old {
        Some(o) => *o != new,
        None => !new.is_empty(),
    };
    ProfilePlan {
        host,
        name: host.label(),
        exists: old.is_some(),
        changed,
        // No context: the other lines of the profile are not shown.
        hunks: if changed {
            textdiff::hunks(&before, &after, 0)
        } else {
            Vec::new()
        },
        path,
        old,
        new,
    }
}

fn hook_plan(layout: &Layout, profiles: Vec<ProfilePlan>, writes_script: bool) -> Result<HookPlan> {
    let script = layout.shell_hook();
    let writes_script = writes_script && read(&script)?.is_none_or(|b| b != hook_script(layout));
    let mut sum = Sha256::new();
    sum.update([u8::from(writes_script)]);
    for p in &profiles {
        sum.update(p.host.key());
        sum.update(Sha256::digest(p.old.as_deref().unwrap_or_default()));
        sum.update(Sha256::digest(&p.new));
    }
    Ok(HookPlan {
        changed: writes_script || profiles.iter().any(|p| p.changed),
        profiles,
        writes_script,
        script,
        check: crate::util::hex(&sum.finalize()),
    })
}

/// Installs the block in the profile of `hosts`.
pub fn plan_install(layout: &Layout, env: &ShellEnv, hosts: &[ShellHost]) -> Result<HookPlan> {
    let block = hook_block(&layout.shell_hook());
    let mut profiles = Vec::new();
    for &host in hosts {
        if !env.has(host) {
            return Err(Error::BadData {
                what: host.label().into(),
                message: "it is not installed on this PC".into(),
            });
        }
        let path = env.profile(host);
        env.guard(&path)?;
        let old = read(&path)?;
        let (encoding, text) = match &old {
            Some(data) => decode(&path, data)?,
            None => (Encoding::Utf8Bom, String::new()),
        };
        let new = with_block(&path, &text, &block)?;
        // Without a BOM Windows PowerShell would read the path wrong.
        if encoding == Encoding::Bytes && new != text && block.iter().any(|l| !l.is_ascii()) {
            return Err(Error::BadData {
                what: path.display().to_string(),
                message: "the root has characters outside ASCII and the profile has no BOM".into(),
            });
        }
        let bytes = if new == text {
            old.clone().unwrap_or_default()
        } else {
            encode(encoding, &new)
        };
        profiles.push(profile_plan(env, host, old, bytes));
    }
    hook_plan(layout, profiles, true)
}

/// Takes the block out of the profiles of `hosts` that have it.
pub fn plan_remove(layout: &Layout, env: &ShellEnv, hosts: &[ShellHost]) -> Result<HookPlan> {
    let mut profiles = Vec::new();
    for &host in hosts {
        let path = env.profile(host);
        env.guard(&path)?;
        let Some(old) = read(&path)? else { continue };
        let (encoding, text) = decode(&path, &old)?;
        if find_block(&path, &text)?.is_none() {
            continue;
        }
        let new = encode(encoding, &without_block(&path, &text)?);
        profiles.push(profile_plan(env, host, Some(old), new));
    }
    hook_plan(layout, profiles, false)
}

/// `info.json` of a backup.
#[derive(Debug, Serialize, Deserialize)]
struct BackupInfo {
    profiles: Vec<Backed>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Backed {
    host: ShellHost,
    path: PathBuf,
    existed: bool,
    /// SHA-256 of what was written.
    written: String,
}

fn digest(data: &[u8]) -> String {
    crate::util::hex(&Sha256::digest(data))
}

/// Puts back what a backup of [`apply_hook`] kept, when the profiles are still
/// as they were written. A profile that did not exist is left empty.
pub fn plan_undo(layout: &Layout, env: &ShellEnv, backup: &Path) -> Result<HookPlan> {
    let info_path = backup.join("info.json");
    let bad = |message: &str| Error::BadData {
        what: backup.display().to_string(),
        message: message.into(),
    };
    if !pathvar::is_within(&backup.to_string_lossy(), &layout.backup_dir()) {
        return Err(bad("it is not a folder of data\\backup"));
    }
    let info: BackupInfo =
        serde_json::from_slice(&fs::read(&info_path).map_err(|e| Error::io(&info_path, e))?)
            .map_err(|_| bad("its info.json is not valid"))?;
    let mut profiles = Vec::new();
    for b in info.profiles {
        // Only the profile of that host, whatever the file says.
        let path = env.profile(b.host);
        if pathvar::normalize(&path.to_string_lossy())
            != pathvar::normalize(&b.path.to_string_lossy())
        {
            return Err(bad("it is the backup of another profile"));
        }
        env.guard(&path)?;
        let now = read(&path)?;
        if now.as_deref().map(digest) != Some(b.written) {
            return Err(bad(
                "the profile changed after that; undo would lose the change",
            ));
        }
        let new = if b.existed {
            let kept = backup.join(format!("{}.ps1", b.host.key()));
            fs::read(&kept).map_err(|e| Error::io(&kept, e))?
        } else {
            Vec::new()
        };
        profiles.push(profile_plan(env, b.host, now, new));
    }
    hook_plan(layout, profiles, false)
}

/// Writes a plan: the script first, then each profile that still is the one
/// that was shown, with the backup of all of them before any is written.
/// Returns the backup folder.
pub fn apply_hook(layout: &Layout, env: &ShellEnv, plan: &HookPlan) -> Result<Option<PathBuf>> {
    if !plan.changed {
        return Ok(None);
    }
    let changed: Vec<&ProfilePlan> = plan.profiles.iter().filter(|p| p.changed).collect();
    for p in &changed {
        env.guard(&p.path)?;
        if read(&p.path)? != p.old {
            return Err(Error::BadData {
                what: p.path.display().to_string(),
                message: "the file changed after the plan; plan again".into(),
            });
        }
    }
    if plan.writes_script {
        write_replace(&plan.script, &hook_script(layout))?;
    }
    if changed.is_empty() {
        return Ok(None);
    }
    let backup = layout.new_backup_dir("shell-hook");
    fs::create_dir_all(&backup).map_err(|e| Error::io(&backup, e))?;
    let mut info = BackupInfo {
        profiles: Vec::new(),
    };
    for p in &changed {
        if let Some(old) = &p.old {
            let to = backup.join(format!("{}.ps1", p.host.key()));
            fs::write(&to, old).map_err(|e| Error::io(&to, e))?;
        }
        info.profiles.push(Backed {
            host: p.host,
            path: p.path.clone(),
            existed: p.old.is_some(),
            written: digest(&p.new),
        });
    }
    let to = backup.join("info.json");
    let json = serde_json::to_vec_pretty(&info).unwrap_or_default();
    fs::write(&to, json).map_err(|e| Error::io(&to, e))?;
    for p in changed {
        // A profile that is a link (a repository of dotfiles) stays one.
        if fs::symlink_metadata(&p.path).is_ok_and(|m| m.file_type().is_symlink()) {
            fs::write(&p.path, &p.new).map_err(|e| Error::io(&p.path, e))?;
        } else {
            write_replace(&p.path, &p.new)?;
        }
    }
    Ok(Some(backup))
}

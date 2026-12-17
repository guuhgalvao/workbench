//! "Start with Windows": the `Workbench` value of the user's Run key
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`). Never `HKLM`.
//! Off by default: only an explicit `enable` writes the value.

use std::path::Path;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::platform::env::{self, EnvKey, EnvValue, Hive, ValueKind};
use crate::platform::pathvar;

/// Name of the value in the Run key.
pub const VALUE: &str = "Workbench";

/// Argument of `Workbench.exe`: start in the tray, without opening the
/// window (the Run key and `wb`, which opens the tray for its commands).
pub const TRAY_ARG: &str = "--tray";

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Tests use a key
/// under `HKCU\Software\WorkbenchTest\` instead ([`EnvKey::test`]).
pub fn run_key() -> EnvKey {
    EnvKey {
        hive: Hive::CurrentUser,
        subkey: RUN_SUBKEY.into(),
    }
}

/// State of the `Workbench` value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Autostart {
    /// No `Workbench` value.
    Off,
    /// The value starts this `Workbench.exe`.
    On,
    /// The value starts something else (shown as is; changed only on request).
    Other { command: String },
}

/// The command written to the Run key: the quoted path of the exe and
/// [`TRAY_ARG`] (started with Windows, the Workbench stays in the tray).
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\" {TRAY_ARG}", exe.display())
}

/// True when a Run command starts `exe` (quotes, case and slashes ignored),
/// with [`TRAY_ARG`] or with no argument (the value written before it).
fn starts(command: &str, exe: &Path) -> bool {
    let c = command.trim();
    let c = c.strip_suffix(TRAY_ARG).map_or(c, str::trim_end);
    let c = c.trim_matches('"');
    pathvar::normalize(c) == pathvar::normalize(&exe.to_string_lossy())
}

/// The value written before [`TRAY_ARG`] existed starts `exe` with no
/// argument: rewrites it with the argument, so the Windows logon keeps
/// starting in the tray. Only our own value, only when it starts `exe`.
/// Returns `true` when it rewrote it.
pub fn upgrade(key: &EnvKey, exe: &Path) -> Result<bool> {
    refuse_hklm(key)?;
    match env::read(key, VALUE)? {
        Some(v) if starts(&v.raw, exe) && !v.raw.trim_end().ends_with(TRAY_ARG) => {
            env::write(
                key,
                VALUE,
                &EnvValue {
                    kind: ValueKind::Sz,
                    raw: command_for(exe),
                },
            )?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Reads the state. Read-only.
pub fn status(key: &EnvKey, exe: &Path) -> Result<Autostart> {
    Ok(match env::read(key, VALUE)? {
        None => Autostart::Off,
        Some(v) if starts(&v.raw, exe) => Autostart::On,
        Some(v) => Autostart::Other { command: v.raw },
    })
}

fn refuse_hklm(key: &EnvKey) -> Result<()> {
    if key.hive == Hive::LocalMachine {
        return Err(Error::SystemWriteForbidden {
            key: key.to_string(),
        });
    }
    Ok(())
}

/// Writes `"<exe>"` (REG_SZ). A value that starts something else is replaced
/// only with `replace_other`. Returns `false` when it was already on.
pub fn enable(key: &EnvKey, exe: &Path, replace_other: bool) -> Result<bool> {
    refuse_hklm(key)?;
    match status(key, exe)? {
        // Already ours: only the argument may be missing.
        Autostart::On => return upgrade(key, exe),
        Autostart::Other { command } if !replace_other => {
            return Err(Error::AutostartOther { command });
        }
        _ => {}
    }
    env::write(
        key,
        VALUE,
        &EnvValue {
            kind: ValueKind::Sz,
            raw: command_for(exe),
        },
    )?;
    Ok(true)
}

/// Deletes the `Workbench` value. A value that starts something else is
/// deleted only with `remove_other`. Other values of the key are never
/// touched. Returns `false` when there was nothing to delete.
pub fn disable(key: &EnvKey, exe: &Path, remove_other: bool) -> Result<bool> {
    refuse_hklm(key)?;
    match status(key, exe)? {
        Autostart::Off => Ok(false),
        Autostart::Other { command } if !remove_other => Err(Error::AutostartOther { command }),
        _ => env::remove(key, VALUE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestKey;

    const EXE: &str = r"C:\workbench\Workbench.exe";

    fn values(key: &EnvKey) -> Vec<(String, Option<String>)> {
        ["OneDrive", "Other", VALUE]
            .iter()
            .map(|n| (n.to_string(), env::read(key, n).unwrap().map(|v| v.raw)))
            .collect()
    }

    #[test]
    fn enable_and_disable_touch_only_our_value() {
        let k = TestKey::new("autostart");
        let key = k.user();
        k.set_user_value(
            "OneDrive",
            r#""C:\x\OneDrive.exe" /background"#,
            ValueKind::Sz,
        );
        k.set_user_value("Other", r"%LOCALAPPDATA%\y.exe", ValueKind::ExpandSz);
        let exe = Path::new(EXE);
        assert_eq!(status(&key, exe).unwrap(), Autostart::Off);
        let before = values(&key);

        assert!(enable(&key, exe, false).unwrap());
        assert_eq!(status(&key, exe).unwrap(), Autostart::On);
        let v = env::read(&key, VALUE).unwrap().unwrap();
        assert_eq!(v.raw, r#""C:\workbench\Workbench.exe" --tray"#);
        assert_eq!(v.kind, ValueKind::Sz);
        assert!(
            !enable(&key, exe, false).unwrap(),
            "second enable is a no-op"
        );
        assert_eq!(values(&key)[..2], before[..2]);
        assert_eq!(
            env::read(&key, "Other").unwrap().unwrap().kind,
            ValueKind::ExpandSz
        );

        assert!(disable(&key, exe, false).unwrap());
        assert_eq!(status(&key, exe).unwrap(), Autostart::Off);
        assert!(!disable(&key, exe, false).unwrap());
        assert_eq!(values(&key), before);
    }

    #[test]
    fn another_path_is_kept_unless_asked() {
        let k = TestKey::new("autostart-other");
        let key = k.user();
        let exe = Path::new(EXE);
        k.set_user_value(VALUE, r"D:\old\Workbench.exe", ValueKind::Sz);
        assert_eq!(
            status(&key, exe).unwrap(),
            Autostart::Other {
                command: r"D:\old\Workbench.exe".into()
            }
        );
        assert!(matches!(
            enable(&key, exe, false),
            Err(Error::AutostartOther { .. })
        ));
        assert!(matches!(
            disable(&key, exe, false),
            Err(Error::AutostartOther { .. })
        ));
        assert_eq!(
            env::read(&key, VALUE).unwrap().unwrap().raw,
            r"D:\old\Workbench.exe"
        );
        assert!(enable(&key, exe, true).unwrap());
        assert_eq!(status(&key, exe).unwrap(), Autostart::On);

        // Unquoted, other case and slashes: still ours.
        k.set_user_value(VALUE, "c:/WORKBENCH/workbench.exe", ValueKind::Sz);
        assert_eq!(status(&key, exe).unwrap(), Autostart::On);
    }

    #[test]
    fn the_value_without_the_tray_argument_is_upgraded() {
        let k = TestKey::new("autostart-upgrade");
        let key = k.user();
        let exe = Path::new(EXE);
        assert!(!upgrade(&key, exe).unwrap());
        assert_eq!(env::read(&key, VALUE).unwrap(), None);

        k.set_user_value(VALUE, r#""C:\workbench\Workbench.exe""#, ValueKind::Sz);
        assert_eq!(status(&key, exe).unwrap(), Autostart::On);
        assert!(upgrade(&key, exe).unwrap());
        let v = env::read(&key, VALUE).unwrap().unwrap();
        assert_eq!(v.raw, r#""C:\workbench\Workbench.exe" --tray"#);
        assert_eq!(status(&key, exe).unwrap(), Autostart::On);
        assert!(!upgrade(&key, exe).unwrap());
        assert!(!enable(&key, exe, false).unwrap());

        // Something else is never touched.
        k.set_user_value(VALUE, r"D:\old\Workbench.exe", ValueKind::Sz);
        assert!(!upgrade(&key, exe).unwrap());
        assert_eq!(
            env::read(&key, VALUE).unwrap().unwrap().raw,
            r"D:\old\Workbench.exe"
        );
    }

    #[test]
    fn hklm_is_refused() {
        let key = EnvKey {
            hive: Hive::LocalMachine,
            subkey: RUN_SUBKEY.into(),
        };
        let exe = Path::new(EXE);
        assert!(matches!(
            enable(&key, exe, true),
            Err(Error::SystemWriteForbidden { .. })
        ));
        assert!(matches!(
            disable(&key, exe, true),
            Err(Error::SystemWriteForbidden { .. })
        ));
        assert_eq!(run_key().hive, Hive::CurrentUser);
    }
}

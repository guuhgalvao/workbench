//! Visual C++ 2015-2022 redistributable (x64), read from HKLM (read-only).

use serde::Serialize;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE};

use crate::error::{Error, Result};

const KEY: &str = r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64";

/// Installed runtime version (`14.51.36247`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct VcRuntime {
    pub major: u16,
    pub minor: u16,
    pub build: u32,
}

impl VcRuntime {
    /// True when this runtime is at least `(major, minor)`.
    pub fn satisfies(&self, min: (u16, u16)) -> bool {
        (self.major, self.minor) >= min
    }
}

impl std::fmt::Display for VcRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.build)
    }
}

/// The installed x64 runtime, or `None` when it is not installed.
pub fn installed_x64() -> Result<Option<VcRuntime>> {
    let k = match RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(KEY, KEY_QUERY_VALUE) {
        Ok(k) => k,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(Error::Registry {
                key: format!(r"HKLM\{KEY}"),
                source: e,
            });
        }
    };
    let dword = |name: &str| k.get_value::<u32, _>(name).ok();
    if dword("Installed") != Some(1) {
        return Ok(None);
    }
    match (dword("Major"), dword("Minor"), dword("Bld")) {
        (Some(major), Some(minor), Some(build)) => Ok(Some(VcRuntime {
            major: major as u16,
            minor: minor as u16,
            build,
        })),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn satisfies_compares_major_minor() {
        let v = VcRuntime {
            major: 14,
            minor: 29,
            build: 30133,
        };
        assert!(v.satisfies((14, 20)));
        assert!(v.satisfies((14, 29)));
        assert!(!v.satisfies((14, 30)));
        assert_eq!(v.to_string(), "14.29.30133");
    }

    #[test]
    fn reading_does_not_fail() {
        // Read-only; the result depends on the machine.
        installed_x64().unwrap();
    }
}

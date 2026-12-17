//! The WebView2 runtime the window of the app needs (Windows 11 has it; an
//! older or trimmed Windows may not). Read-only: the EdgeUpdate keys say which
//! version is installed, for the machine or for this user.

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE};

/// Where to get it.
pub const DOWNLOAD_PAGE: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

const CLIENT: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// The version installed, or `None`.
pub fn installed_version() -> Option<String> {
    let places = [
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\WOW6432Node\{CLIENT}"),
        ),
        (HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\{CLIENT}")),
        (HKEY_CURRENT_USER, format!(r"Software\{CLIENT}")),
    ];
    places.iter().find_map(|(hive, path)| {
        let key = RegKey::predef(*hive)
            .open_subkey_with_flags(path, KEY_QUERY_VALUE)
            .ok()?;
        let v: String = key.get_value("pv").ok()?;
        usable(&v).then_some(v)
    })
}

/// An uninstalled runtime leaves `pv` empty or `0.0.0.0`.
fn usable(version: &str) -> bool {
    !version.is_empty() && version != "0.0.0.0"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_zero_version_means_not_installed() {
        assert!(!usable(""));
        assert!(!usable("0.0.0.0"));
        assert!(usable("131.0.2903.70"));
    }
}

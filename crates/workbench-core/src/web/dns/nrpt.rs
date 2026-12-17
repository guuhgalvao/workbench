//! The NRPT rules of Windows (read-only): the rule of the Workbench and the
//! others for its zones.

use super::*;

// ------------------------------------------------------------------ NRPT

/// The local rules (`Add-DnsClientNrptRule` without `-GpoName`).
pub const NRPT_LOCAL_KEY: &str =
    r"SYSTEM\CurrentControlSet\Services\Dnscache\Parameters\DnsPolicyConfig";

/// The rules of a group policy: when there is any, Windows ignores the
/// local ones.
pub const NRPT_POLICY_KEY: &str =
    r"SOFTWARE\Policies\Microsoft\Windows NT\DNSClient\DnsPolicyConfig";

/// The display name of the rule of the Workbench.
pub const NRPT_DISPLAY_NAME: &str = "Workbench";

/// The suffixes of the rule, as NRPT writes them.
pub const NRPT_NAMESPACES: [&str; 2] = [".test", ".localhost"];

/// A rule of the Name Resolution Policy Table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NrptRule {
    /// The subkey (`{GUID}`).
    pub key: String,
    pub namespaces: Vec<String>,
    pub servers: Vec<String>,
    pub display_name: String,
    pub comment: String,
    /// From a group policy.
    pub policy: bool,
}

/// The rules under `key` (one subkey each). Read only.
pub fn read_rules(key: &winreg::RegKey, policy: bool) -> Vec<NrptRule> {
    let mut out = Vec::new();
    for sub in key.enum_keys().flatten() {
        let Ok(k) = key.open_subkey(&sub) else {
            continue;
        };
        let namespaces: Vec<String> = k
            .get_value::<Vec<String>, _>("Name")
            .or_else(|_| k.get_value::<String, _>("Name").map(|s| vec![s]))
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let servers = k
            .get_value::<String, _>("GenericDNSServers")
            .unwrap_or_default()
            .split([';', ',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        out.push(NrptRule {
            key: sub,
            namespaces,
            servers,
            display_name: k.get_value("DisplayName").unwrap_or_default(),
            comment: k.get_value("Comment").unwrap_or_default(),
            policy,
        });
    }
    out
}

/// The rules of this PC: the policy ones, then the local ones.
pub fn nrpt_rules() -> Vec<NrptRule> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    for (path, policy) in [(NRPT_POLICY_KEY, true), (NRPT_LOCAL_KEY, false)] {
        if let Ok(k) = hklm.open_subkey_with_flags(path, KEY_READ) {
            out.extend(read_rules(&k, policy));
        }
    }
    out
}

/// Where Windows sends one suffix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneRule {
    /// `.test`.
    pub namespace: String,
    /// The servers of the rule in effect; empty when no rule covers it.
    pub servers: Vec<String>,
    /// Sent to the address of the DNS.
    pub ok: bool,
}

/// The rules seen from the DNS at `address`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NrptCheck {
    pub rules: Vec<NrptRule>,
    /// There are group policy rules: the local ones are ignored.
    pub policy: bool,
    pub zones: Vec<ZoneRule>,
    /// The port is 53 (a rule cannot name another one).
    pub port_ok: bool,
}

impl NrptCheck {
    pub fn ok(&self) -> bool {
        self.port_ok && self.zones.iter().all(|z| z.ok)
    }
}

/// Which rule covers `.test` and `.localhost`, and whether it points to
/// `addr`.
pub fn check_nrpt(rules: Vec<NrptRule>, addr: SocketAddr) -> NrptCheck {
    let policy = rules.iter().any(|r| r.policy);
    let zones = NRPT_NAMESPACES
        .iter()
        .map(|ns| {
            let servers: Vec<String> = rules
                .iter()
                .filter(|r| r.policy == policy)
                .find(|r| {
                    r.namespaces
                        .iter()
                        .any(|n| n.trim_start_matches('.').eq_ignore_ascii_case(&ns[1..]))
                })
                .map(|r| r.servers.clone())
                .unwrap_or_default();
            let ok = servers
                .iter()
                .any(|s| s.parse::<IpAddr>().is_ok_and(|s| s == addr.ip()));
            ZoneRule {
                namespace: (*ns).to_string(),
                servers,
                ok,
            }
        })
        .collect();
    NrptCheck {
        rules,
        policy,
        zones,
        port_ok: addr.port() == 53,
    }
}

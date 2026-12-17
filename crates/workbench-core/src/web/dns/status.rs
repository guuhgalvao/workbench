//! `wb dns status`: the settings, whether it answers, the port, the rule and
//! what Windows resolves.

use super::*;

// ------------------------------------------------------------------ status

/// The names Windows is asked in [`status`] (any name of the zones works).
pub const PROBE_NAMES: [&str; 2] = ["wb-check.test", "wb-check.localhost"];

/// What Windows answered for one name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub name: String,
    pub addrs: Vec<IpAddr>,
    pub error: Option<String>,
    /// Only loopback addresses came back.
    pub ok: bool,
}

/// Asks Windows (`getaddrinfo`) for `name`.
pub fn probe(name: &str) -> Probe {
    match resolve_windows(name) {
        Ok(addrs) => Probe {
            name: name.into(),
            ok: is_loopback_answer(&addrs),
            addrs,
            error: None,
        },
        Err(e) => Probe {
            name: name.into(),
            addrs: Vec::new(),
            error: Some(e),
            ok: false,
        },
    }
}

/// The DNS as the screens, `wb dns status` and the doctor show it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    /// `127.0.0.53:53`, as configured.
    pub address: String,
    /// Why the configured address cannot be used.
    pub invalid: Option<String>,
    /// It answered `wb-check.test` with `127.0.0.1`.
    pub responding: bool,
    /// The sockets on that port, on that address or the wildcard one.
    pub owners: Vec<Owner>,
    pub nrpt: Option<NrptCheck>,
    /// What Windows answers (empty when `probe_windows` was false).
    pub windows: Vec<Probe>,
    /// The elevated script that writes the Windows rule.
    pub command: String,
}

/// The command that writes the Windows rule.
pub const NRPT_COMMAND: &str = "wb admin run dns-rule --apply";

/// Reads everything about the DNS of `settings`. `probe_windows` asks
/// Windows for the probe names (only meaningful for the real root: the rule
/// points to the real address).
pub fn status(settings: &crate::appsettings::Dns, probe_windows: bool) -> Status {
    let (addr, invalid) = match settings.socket_addr() {
        Ok(a) => (Some(a), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Status {
        enabled: settings.enabled,
        address: addr
            .map(|a| a.to_string())
            .unwrap_or_else(|| format!("{}:{}", settings.address, settings.port)),
        invalid,
        responding: addr.is_some_and(responds),
        owners: addr.map(|a| owners(a, None)).unwrap_or_default(),
        nrpt: addr.map(|a| check_nrpt(nrpt_rules(), a)),
        windows: if probe_windows {
            PROBE_NAMES.iter().map(|n| probe(n)).collect()
        } else {
            Vec::new()
        },
        command: NRPT_COMMAND.to_string(),
    }
}

/// The Workbench DNS answers the local names for Windows: it is on, it
/// responds and the NRPT rule points to it. The `hosts` block is then only a
/// reserve.
pub fn serves_windows(layout: &crate::layout::Layout) -> bool {
    let Ok(s) = crate::appsettings::load(layout) else {
        return false;
    };
    s.dns.enabled
        && s.dns
            .socket_addr()
            .is_ok_and(|a| responds(a) && check_nrpt(nrpt_rules(), a).ok())
}

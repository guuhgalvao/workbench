//! Who holds the DNS port (with the service of a `svchost`).

use super::*;

// ------------------------------------------------------------------ the port

/// A process holding the address of the DNS, by protocol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    /// `udp` or `tcp`.
    pub proto: &'static str,
    #[serde(flatten)]
    pub owner: PortOwner,
    /// The Windows services of a `svchost.exe` (`SharedAccess`).
    pub services: Vec<String>,
}

impl std::fmt::Display for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.proto.to_uppercase(), self.owner)?;
        if !self.services.is_empty() {
            write!(f, " [service {}]", self.services.join(", "))?;
        }
        Ok(())
    }
}

/// The sockets (other than the ones of `except`) that hold `addr`: the same
/// address or the wildcard one, on the same port. The wildcard ones (the ICS
/// on `0.0.0.0:53`) do not stop the DNS from binding its own address.
pub fn owners(addr: SocketAddr, except: Option<u32>) -> Vec<Owner> {
    let services = crate::platform::winproc::windows_services("").unwrap_or_default();
    let mut out = Vec::new();
    let lists = [
        ("udp", supervisor::udp_port_owners(addr.port(), except)),
        ("tcp", supervisor::port_owners(addr.port(), except)),
    ];
    for (proto, list) in lists {
        for o in list.unwrap_or_default() {
            let host = o
                .addr
                .rsplit_once(':')
                .map(|(h, _)| h.trim_matches(|c| c == '[' || c == ']'))
                .unwrap_or("");
            let Ok(ip) = host.parse::<IpAddr>() else {
                continue;
            };
            if ip != addr.ip() && !ip.is_unspecified() {
                continue;
            }
            let names = services
                .iter()
                .filter(|s| s.running && s.pid == Some(o.pid))
                .map(|s| s.name.clone())
                .collect();
            out.push(Owner {
                proto,
                owner: o,
                services: names,
            });
        }
    }
    out
}

/// Only the sockets on exactly `addr` (the ones that stop the DNS).
pub fn blocking_owners(addr: SocketAddr, except: Option<u32>) -> Vec<Owner> {
    owners(addr, except)
        .into_iter()
        .filter(|o| !o.owner.addr.starts_with("0.0.0.0:") && !o.owner.addr.starts_with("[::]:"))
        .collect()
}

pub(super) fn owners_text(addr: SocketAddr) -> String {
    let me = std::process::id();
    let all = blocking_owners(addr, None);
    let list: Vec<&Owner> = all.iter().filter(|o| o.owner.pid != me).collect();
    if list.is_empty() && !all.is_empty() {
        format!("this Workbench process (or a program it started) on {addr}")
    } else if list.is_empty() {
        format!("another program on {addr}")
    } else {
        list.iter()
            .map(|o| o.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    }
}

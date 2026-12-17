//! The names of the sites: the DNS of the Workbench, the NRPT rule, what
//! Windows resolves and the `hosts` file kept as a fallback.

use super::*;

/// The `hosts` file of Windows (the real root), or `<root>\hosts` (a fake
/// root, in the tests).
pub fn hosts_path(layout: &Layout) -> PathBuf {
    if is_real_root(layout) {
        PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
    } else {
        layout.root.join("hosts")
    }
}

pub(super) fn is_real_root(layout: &Layout) -> bool {
    layout.is_real()
}

/// The names the `hosts` file sends to the loopback, and whether it has the
/// block of the Workbench.
pub fn hosts_names(text: &str) -> (Vec<String>, bool) {
    let mut names = Vec::new();
    let mut block = false;
    for line in text.lines() {
        let l = line.trim();
        if l.eq_ignore_ascii_case("# BEGIN Workbench") {
            block = true;
        }
        let l = l.split('#').next().unwrap_or("").trim();
        let mut parts = l.split_whitespace();
        let Some(ip) = parts.next() else { continue };
        if ip != "127.0.0.1" && ip != "::1" {
            continue;
        }
        names.extend(parts.map(|n| n.to_ascii_lowercase()));
    }
    (names, block)
}

/// The address of the DNS taken by another program.
fn port_taken(addr: std::net::SocketAddr, blocking: &[dns::Owner]) -> Finding {
    let list = blocking
        .iter()
        .map(|o| o.to_string())
        .collect::<Vec<_>>()
        .join("; ");
    Finding::new(
        "dns-port-conflict",
        Severity::Error,
        format!("{addr} is taken by another program, so the DNS of the Workbench cannot answer: {list}"),
    )
    .subject(addr.to_string())
    .hint("close that program, or move the DNS: wb dns config --address 127.0.0.54 --apply (and the Windows rule: wb admin run dns-rule --address 127.0.0.54 --apply)")
}

/// Only `dns-port-conflict`, for the scan of conflicts (phase 22), with the
/// same conditions as [`check_dns`].
pub(crate) fn dns_port_conflict(l: &Layout, out: &mut Vec<Finding>) {
    let settings = appsettings::load(l).unwrap_or_default().dns;
    if (!is_real_root(l) && settings.is_default()) || !settings.enabled {
        return;
    }
    let Ok(addr) = settings.socket_addr() else {
        return;
    };
    if dns::responds(addr) {
        return;
    }
    let blocking = dns::blocking_owners(addr, None);
    if !blocking.is_empty() {
        out.push(port_taken(addr, &blocking));
    }
}

/// The DNS of the local domains (phase 10). Only for the real root, or a
/// fake one whose `data\settings.json` has its own `dns` section (a high
/// port). `true` when the names resolve through it (the hosts block is then
/// only a reserve).
pub(super) fn check_dns(l: &Layout, out: &mut Vec<Finding>) -> bool {
    let real = is_real_root(l);
    let settings = appsettings::load(l).unwrap_or_default().dns;
    if !real && settings.is_default() {
        return false;
    }
    if !settings.enabled {
        out.push(
            Finding::new(
                "dns-disabled",
                Severity::Info,
                "the DNS of the local domains is turned off: only the names in the hosts file resolve, without subdomains",
            )
            .hint("run: wb dns config --enabled on --apply"),
        );
        return false;
    }
    let addr = match settings.socket_addr() {
        Ok(a) => a,
        Err(err) => {
            out.push(
                Finding::new("dns-address-invalid", Severity::Error, err.to_string())
                    .subject(format!("{}:{}", settings.address, settings.port))
                    .hint("run: wb dns config --address 127.0.0.53 --port 53 --apply"),
            );
            return false;
        }
    };
    let responding = dns::responds(addr);
    if !responding {
        let blocking = dns::blocking_owners(addr, None);
        if blocking.is_empty() {
            out.push(
                Finding::new(
                    "dns-not-responding",
                    Severity::Warning,
                    format!("nothing answers on {addr}: is the Workbench tray open?"),
                )
                .subject(addr.to_string())
                .hint("open the Workbench (the DNS is part of the tray), then: wb dns status"),
            );
        } else {
            out.push(port_taken(addr, &blocking));
        }
    }
    if !real {
        return false;
    }
    let n = dns::check_nrpt(dns::nrpt_rules(), addr);
    let cmd = dns::NRPT_COMMAND;
    if n.policy {
        out.push(
            Finding::new(
                "dns-nrpt-gpo",
                Severity::Warning,
                "a group policy defines NRPT rules: Windows ignores the local rule of the Workbench",
            )
            .subject(dns::NRPT_POLICY_KEY),
        );
    }
    if !n.port_ok {
        out.push(
            Finding::new(
                "dns-nrpt-port",
                Severity::Warning,
                format!(
                    "the DNS is on port {}; the Windows rule only reaches port 53",
                    addr.port()
                ),
            )
            .subject(addr.to_string())
            .hint("run: wb dns config --port 53 --apply"),
        );
    }
    let missing: Vec<&str> = n
        .zones
        .iter()
        .filter(|z| z.servers.is_empty())
        .map(|z| z.namespace.as_str())
        .collect();
    let other: Vec<String> = n
        .zones
        .iter()
        .filter(|z| !z.servers.is_empty() && !z.ok)
        .map(|z| format!("{} -> {}", z.namespace, z.servers.join(", ")))
        .collect();
    if !missing.is_empty() {
        out.push(
            Finding::new(
                "dns-nrpt-missing",
                Severity::Warning,
                format!(
                    "Windows does not send {} to the DNS of the Workbench (no NRPT rule)",
                    missing.join(" and ")
                ),
            )
            .subject(missing.join(", "))
            .hint(format!("run, in an elevated PowerShell: {cmd}")),
        );
    }
    if !other.is_empty() {
        out.push(
            Finding::new(
                "dns-nrpt-other-server",
                Severity::Warning,
                format!(
                    "the NRPT rule sends the local names elsewhere, not to {}: {}",
                    addr.ip(),
                    other.join("; ")
                ),
            )
            .subject(other.join("; "))
            .hint(format!("run, in an elevated PowerShell: {cmd}")),
        );
    }
    if !responding || !n.ok() {
        return false;
    }
    let failed: Vec<dns::Probe> = dns::PROBE_NAMES
        .iter()
        .map(|name| dns::probe(name))
        .filter(|p| !p.ok)
        .collect();
    for p in &failed {
        out.push(
            Finding::new(
                "dns-windows-resolve-failed",
                Severity::Warning,
                format!(
                    "Windows does not resolve {} to the loopback ({})",
                    p.name,
                    p.error.clone().unwrap_or_else(|| p
                        .addrs
                        .iter()
                        .map(|a| a.to_string())
                        .collect::<Vec<_>>()
                        .join(", "))
                ),
            )
            .subject(p.name.clone())
            .hint("run: wb dns status (and ipconfig /flushdns)"),
        );
    }
    failed.is_empty()
}

pub(super) fn check_hosts(l: &Layout, list: &[Site], dns_ok: bool, out: &mut Vec<Finding>) {
    let want = sites::hosts_names(list);
    if want.is_empty() {
        return;
    }
    let path = hosts_path(l);
    let text = fs::read(&path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let (names, block) = hosts_names(&text);
    let missing: Vec<&String> = want.iter().filter(|n| !names.contains(n)).collect();
    if !missing.is_empty() {
        out.push(
            Finding::new(
                "hosts-names-missing",
                // With the DNS answering, the block is only a reserve.
                if dns_ok {
                    Severity::Info
                } else {
                    Severity::Warning
                },
                format!(
                    "{} name(s) of the sites are not in the hosts file: {}",
                    missing.len(),
                    missing
                        .iter()
                        .take(5)
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .subject(path.display().to_string())
            .hint("run: wb admin run hosts --apply"),
        );
    } else if !block {
        out.push(
            Finding::new(
                "hosts-block-missing",
                Severity::Info,
                "the names are in the hosts file, but not in the block of the Workbench (they come from Laragon)",
            )
            .subject(path.display().to_string())
            .hint("run: wb admin run hosts --apply"),
        );
    }
    // Opening for writing changes nothing; it says whether any program of
    // this user can (Laragon gave BUILTIN\Users full control).
    if is_real_root(l) && fs::OpenOptions::new().write(true).open(&path).is_ok() {
        out.push(
            Finding::new(
                "hosts-writable",
                Severity::Info,
                "the hosts file can be written without administrator (a permission Laragon gave)",
            )
            .subject(path.display().to_string())
            .hint("when Laragon is off: wb admin run hosts --restore-acl --apply"),
        );
    }
}

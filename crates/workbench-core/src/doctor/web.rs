//! The "Web" group (phase 9): Nginx, the sites, the `hosts` file and HTTPS.
//! Only with Nginx installed or `etc\sites.json` written.
//!
//! Read-only. The trust of the CA is read only for the real root (the
//! tests never touch the certificate store of Windows).

use std::fs;
use std::path::PathBuf;

use super::{DoctorEnv, Finding, Fix, Host, Severity, conflicts};
use crate::appsettings;
use crate::layout::Layout;
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::services::laragon_uses;
use crate::services::supervisor::PortOwner;
use crate::tools::{self, Tool};
use crate::util::semver::Version;
use crate::web::dns;
use crate::web::nginxconf;
use crate::web::sites::{self, Problem, Site};
use crate::web::ssl::{self, CaState, CertState};

mod domains;
mod tls;

pub use domains::*;
use tls::*;

/// The processes on `port` that are not a program of `ours`.
fn others_on(host: &dyn Host, port: u16, ours: &[PathBuf]) -> Vec<PortOwner> {
    let ours: Vec<String> = ours
        .iter()
        .map(|p| pathvar::normalize(&p.to_string_lossy()))
        .collect();
    host.tcp_owners(port)
        .into_iter()
        .filter(|o| {
            o.exe.as_deref().is_none_or(|e| {
                let e = pathvar::normalize(e);
                !ours.iter().any(|x| e.starts_with(x))
            })
        })
        .collect()
}

/// The ports of Nginx and of the PHP groups held by another program. Nothing
/// when there is no Nginx and no site.
pub(super) fn port_findings(l: &Layout, host: &dyn Host, out: &mut Vec<Finding>) {
    let installed = tools::discover(l, Tool::Nginx).is_ok_and(|f| !f.installs.is_empty());
    if !installed && !sites::exists(l) {
        return;
    }
    let list = sites::list(l).unwrap_or_default();
    let web_settings = appsettings::load(l).unwrap_or_default().web;
    for port in [web_settings.http_port, web_settings.https_port] {
        for owner in others_on(host, port, &[l.nginx_dir()]) {
            let o = owner.to_string();
            let laragon = o.to_ascii_lowercase().contains(r"\laragon\");
            let known = if laragon {
                None
            } else {
                conflicts::owner_hint(host, port, std::slice::from_ref(&owner))
            };
            out.push(
                Finding::new(
                    "web-port-conflict",
                    Severity::Warning,
                    format!("port {port} is in use by {o}"),
                )
                .subject(o)
                .hint(match known {
                    Some(h) => h,
                    None if laragon => {
                        "the Nginx of Laragon: stop it in Laragon (Stop All) before starting the Nginx of the Workbench".to_string()
                    }
                    None => {
                        format!("the Nginx of the Workbench cannot listen on {port} while it runs")
                    }
                }),
            );
        }
    }
    for p in sites::php_lines(&list) {
        let port = web_settings.php_port(p.major, p.minor);
        for owner in others_on(host, port, &[l.php_dir()]) {
            let o = owner.to_string();
            let f = Finding::new(
                "php-cgi-port-conflict",
                Severity::Warning,
                format!("port {port} (the group of PHP {}) is in use by {o}", p.line),
            )
            .subject(o);
            out.push(
                match conflicts::owner_hint(host, port, std::slice::from_ref(&owner)) {
                    Some(h) => f.hint(h),
                    None => f,
                },
            );
        }
    }
}

/// Laragon still starting its Nginx (a note).
pub(super) fn laragon_nginx(l: &Layout, out: &mut Vec<Finding>) {
    let ini = super::laragon_ini(l);
    if laragon_uses(&ini, "nginx") {
        out.push(
            Finding::new(
                "web-laragon-nginx",
                Severity::Info,
                "Laragon still starts its Nginx (ports 80 and 443) when it opens",
            )
            .subject(ini.display().to_string())
            .hint("keep Laragon closed: when it starts or stops, it also stops any mysqld (taskkill) and rewrites its lines in the hosts file"),
        );
    }
}

pub(super) fn check(e: &DoctorEnv, host: &dyn Host, out: &mut Vec<Finding>) {
    let l = e.layout;
    let nginx = tools::discover(l, Tool::Nginx).unwrap_or_else(|_| tools::Found {
        tool: Tool::Nginx,
        installs: Vec::new(),
        ignored: Vec::new(),
    });
    if nginx.installs.is_empty() && !sites::exists(l) {
        return;
    }
    let link = l.nginx_current_link();
    if !nginx.installs.is_empty() {
        match junction::read(&link) {
            Ok(LinkState::Missing) => out.push(
                Finding::new(
                    "nginx-junction-missing",
                    Severity::Warning,
                    format!("{} does not exist", link.display()),
                )
                .subject(link.display().to_string())
                .fixes(&[Fix::Integrate]),
            ),
            Ok(LinkState::Junction(t)) if nginx.find_by_dir(&t).is_some() => {}
            Ok(LinkState::Junction(t)) | Ok(LinkState::Dangling(t)) => out.push(
                Finding::new(
                    "nginx-junction-broken",
                    Severity::Warning,
                    format!(
                        "{} points to {}, which is not a version in bin\\nginx",
                        link.display(),
                        t.display()
                    ),
                )
                .subject(t.display().to_string())
                .hint("run: wb nginx use <version>"),
            ),
            Ok(LinkState::NotAJunction) => out.push(
                Finding::new(
                    "nginx-junction-broken",
                    Severity::Warning,
                    format!("{} exists and is not a junction", link.display()),
                )
                .subject(link.display().to_string()),
            ),
            Err(err) => out.push(Finding::new(
                "nginx-junction-broken",
                Severity::Warning,
                err.to_string(),
            )),
        }
    } else if sites::list(l).is_ok_and(|s| !s.is_empty()) {
        out.push(
            Finding::new(
                "nginx-not-installed",
                Severity::Info,
                "there are sites, but Nginx is not installed",
            )
            .hint("run: wb nginx install latest --apply"),
        );
    }

    let list = sites::list(l).unwrap_or_default();
    check_sites(&list, out);

    // Ports: 80/443 and the PHP groups, held by another program.
    port_findings(l, host, out);

    // The configuration in etc\nginx against the sites.
    if !nginx.installs.is_empty()
        && let Ok(plan) = nginxconf::plan(l)
        && !plan.is_noop()
    {
        out.push(
            Finding::new(
                "nginx-config-outdated",
                Severity::Info,
                format!(
                    "etc\\nginx differs from what the sites give ({} file(s)); it is applied when Nginx starts",
                    plan.changes.len()
                ),
            )
            .hint("run: wb nginx config --apply (and wb nginx reload with Nginx running)"),
        );
    }

    let dns_ok = check_dns(l, out);
    check_hosts(l, &list, dns_ok, out);
    check_ssl(l, &list, out);
    check_ca_outside(e, out);
    laragon_nginx(l, out);
}

fn check_sites(list: &[Site], out: &mut Vec<Finding>) {
    for s in list {
        for p in &s.problems {
            let f = match p {
                Problem::RootMissing => Finding::new(
                    "site-root-missing",
                    Severity::Warning,
                    format!("{}: the folder {} does not exist", s.name, s.root.display()),
                ),
                Problem::PhpMissing { php } => Finding::new(
                    "site-php-missing",
                    Severity::Warning,
                    format!("{}: PHP {php} is not installed", s.name),
                )
                .hint(format!(
                    "run: wb php install {php}  or: wb site set {} --php active",
                    s.name
                )),
                Problem::DomainDuplicate { domain, other } => Finding::new(
                    "site-domain-duplicate",
                    Severity::Warning,
                    format!("{}: {domain} is already the domain of {other}", s.name),
                ),
                Problem::BadName => Finding::new(
                    "site-bad-name",
                    Severity::Info,
                    format!(
                        "{}: the folder name cannot be a domain (only lowercase letters, digits, - and _); left out",
                        s.name
                    ),
                ),
            };
            out.push(f.subject(s.name.clone()));
        }
        if let (Some(c), Some(p)) = (&s.composer_php, &s.php)
            && let (Some(r), Some(v)) = (sites::composer_range(c), Version::parse(&p.version))
            && !r.test(&v)
        {
            out.push(
                Finding::new(
                    "site-php-mismatch",
                    Severity::Info,
                    format!(
                        "{}: composer.json asks for PHP {c}, the site runs {}",
                        s.name, p.version
                    ),
                )
                .subject(s.name.clone())
                .hint(format!("run: wb site set {} --php <x.y>", s.name)),
            );
        }
    }
}

/// The Nginx version and the number of sites, for the summary line.
/// Phase 13: the program of the tunnels, the tunnels that dropped and the
/// new projects that stopped half-way. Read-only.
pub(super) fn check_share(e: &DoctorEnv, out: &mut Vec<Finding>) {
    let l = e.layout;
    if let Ok(found) = tools::discover(l, Tool::Cloudflared) {
        for i in &found.installs {
            let signer = crate::platform::winapi::authenticode_signer(&i.exe())
                .ok()
                .flatten();
            if !signer
                .as_deref()
                .is_some_and(|s| s.contains(crate::tools::cloudflared::SIGNER))
            {
                out.push(
                    Finding::new(
                        "share-cloudflared-unsigned",
                        Severity::Warning,
                        format!(
                            "{} has no valid signature of Cloudflare{}",
                            i.exe().display(),
                            signer
                                .map(|s| format!(" (signed by {s})"))
                                .unwrap_or_default()
                        ),
                    )
                    .subject(i.name.clone())
                    .hint(format!(
                        "run: wb cloudflared remove {} --apply, then install it again",
                        i.version
                    )),
                );
            }
        }
    }
    // A tunnel whose service ended without being asked: its log ends with
    // the exit (the supervisor never restarts a tunnel).
    for s in crate::web::share::load(l) {
        let log = l
            .logs_dir()
            .join(format!("{}.log", crate::web::share::key(&s.site)));
        let lines = crate::services::supervisor::tail(&log, 20);
        let last = lines.iter().rev().find(|x| x.contains("== "));
        if last.is_some_and(|x| x.contains("== exited") || x.contains("== not started")) {
            out.push(
                Finding::new(
                    "share-down",
                    Severity::Warning,
                    format!(
                        "the tunnel of {} is not running; its link no longer opens",
                        s.site
                    ),
                )
                .subject(s.site.clone())
                .hint(format!("share it again (a new link): wb share {}", s.site)),
            );
        }
    }
    for j in crate::projects::newproject::journals(l) {
        if let Some(f) = &j.failed {
            out.push(
                Finding::new(
                    "new-project-stopped",
                    Severity::Warning,
                    format!(
                        "the new project {} stopped at \"{}\": {}",
                        j.request.name,
                        f.step.label(),
                        f.message.lines().next().unwrap_or("")
                    ),
                )
                .subject(j.request.name.clone())
                .hint(format!(
                    "run: wb new resume {name} --apply  or: wb new discard {name} --apply",
                    name = j.request.name
                )),
            );
        }
    }
}

pub(super) fn detail(l: &Layout) -> Option<String> {
    let v = tools::discover(l, Tool::Nginx)
        .and_then(|f| tools::active(l, &f))
        .ok()
        .and_then(|a| a.install().map(|i| format!("Nginx {}", i.version)));
    let n = sites::list(l).map(|s| s.len()).unwrap_or(0);
    match (v, n) {
        (None, 0) => None,
        (Some(v), 0) => Some(v),
        (None, n) => Some(format!("{n} sites")),
        (Some(v), n) => Some(format!("{v} · {n} sites")),
    }
}

#[cfg(test)]
mod tests;

//! The "Serviços" group (phase 8): MySQL and Mailpit. Only when one of them
//! is installed in `bin\mysql` / `bin\mailpit`, like the Node group.

use std::path::{Path, PathBuf};

use super::{DoctorEnv, Finding, Fix, Host, Severity, conflicts};
use crate::db::mysql_data;
use crate::layout::Layout;
use crate::php::discovery::BuildCheck;
use crate::platform::env;
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::services::supervisor::PortOwner;
use crate::services::{WorkbenchServices, laragon_starts_mysql};
use crate::tools::mysql::{self, SERIES};
use crate::tools::{self, Tool};

/// `laragon.ini` of Laragon: `C:\laragon\usr\laragon.ini` for the real root;
/// `<root>\laragon\usr\laragon.ini` for a fake one (the tests).
pub fn laragon_ini(layout: &Layout) -> PathBuf {
    if layout.is_real() {
        PathBuf::from(r"C:\laragon\usr\laragon.ini")
    } else {
        layout.root.join(r"laragon\usr\laragon.ini")
    }
}

fn has_mysql_exe(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("mysql.exe").is_file()
}

/// The processes on `port` that are not a program of `ours` (`bin\mysql`).
fn others_on(host: &dyn Host, port: u16, ours: &Path) -> Vec<PortOwner> {
    let ours = pathvar::normalize(&ours.to_string_lossy());
    host.tcp_owners(port)
        .into_iter()
        .filter(|o| {
            o.exe
                .as_deref()
                .is_none_or(|e| !pathvar::normalize(e).starts_with(&ours))
        })
        .collect()
}

/// The finding of a port of `what` held by another program.
fn port_conflict(
    host: &dyn Host,
    code: &'static str,
    what: &str,
    port: u16,
    owners: &[PortOwner],
) -> Finding {
    let list = owners
        .iter()
        .map(|o| o.to_string())
        .collect::<Vec<_>>()
        .join("; ");
    let f = Finding::new(
        code,
        Severity::Warning,
        format!("port {port} of {what} is in use by {list}"),
    )
    .subject(list);
    match conflicts::owner_hint(host, port, owners) {
        Some(h) => f.hint(h),
        None => f,
    }
}

pub(super) fn check(e: &DoctorEnv, host: &dyn Host, out: &mut Vec<Finding>) {
    let l = e.layout;
    let found = |t| {
        tools::discover(l, t).unwrap_or_else(|_| tools::Found {
            tool: t,
            installs: Vec::new(),
            ignored: Vec::new(),
        })
    };
    let mysql_found = found(Tool::Mysql);
    let mailpit_found = found(Tool::Mailpit);
    if mysql_found.installs.is_empty() && mailpit_found.installs.is_empty() {
        return;
    }
    for (t, f) in [(Tool::Mysql, &mysql_found), (Tool::Mailpit, &mailpit_found)] {
        if f.installs.is_empty() {
            continue;
        }
        let k = t.key();
        for i in &f.installs {
            if let BuildCheck::VersionMismatch { found: v } = &i.check {
                out.push(
                    Finding::new(
                        "mysql-version-mismatch",
                        Severity::Warning,
                        format!("{}: {} reports version {v}", i.name, t.exe()),
                    )
                    .subject(&i.name),
                );
            }
        }
        for ig in &f.ignored {
            out.push(
                Finding::new(
                    if t == Tool::Mysql {
                        "mysql-ignored-folder"
                    } else {
                        "mailpit-ignored-folder"
                    },
                    Severity::Info,
                    format!("bin\\{k}\\{}: ignored ({})", ig.name, ig.reason),
                )
                .subject(&ig.name),
            );
        }
        let link = t.current_link(l);
        let (missing, broken) = if t == Tool::Mysql {
            ("mysql-junction-missing", "mysql-junction-broken")
        } else {
            ("mailpit-junction-missing", "mailpit-junction-broken")
        };
        match junction::read(&link) {
            Ok(LinkState::Missing) => out.push(
                Finding::new(
                    missing,
                    Severity::Warning,
                    format!("{} does not exist", link.display()),
                )
                .subject(link.display().to_string())
                .fixes(&[Fix::Integrate]),
            ),
            Ok(LinkState::Junction(target)) if f.find_by_dir(&target).is_some() => {}
            Ok(LinkState::Junction(target)) | Ok(LinkState::Dangling(target)) => out.push(
                Finding::new(
                    broken,
                    Severity::Warning,
                    format!(
                        "{} points to {}, which is not a version in bin\\{k}",
                        link.display(),
                        target.display()
                    ),
                )
                .subject(target.display().to_string())
                .hint(format!("run: wb {k} use <version>")),
            ),
            Ok(LinkState::NotAJunction) => out.push(
                Finding::new(
                    broken,
                    Severity::Warning,
                    format!("{} exists and is not a junction", link.display()),
                )
                .subject(link.display().to_string())
                .hint("move it out of the way by hand"),
            ),
            Err(err) => out.push(Finding::new(broken, Severity::Warning, err.to_string())),
        }
    }
    let svc = WorkbenchServices::new(l.clone());
    let settings = crate::appsettings::load(l).unwrap_or_default().services;

    if !mysql_found.installs.is_empty() {
        let user_path = env::read_path(&e.user)
            .map(|v| v.entries())
            .unwrap_or_default();
        let bin = l.mysql_client_bin();
        match pathvar::position(&user_path, &bin) {
            None => out.push(
                Finding::new(
                    "mysql-path-missing",
                    Severity::Warning,
                    format!("user PATH does not have {}", bin.display()),
                )
                .subject(bin.display().to_string())
                .fixes(&[Fix::Integrate]),
            ),
            Some(pos) => {
                for entry in &user_path[..pos] {
                    if has_mysql_exe(entry) {
                        out.push(
                            Finding::new(
                                "mysql-path-shadowed",
                                Severity::Warning,
                                format!(
                                    "user PATH has {entry} (with mysql.exe) before {}",
                                    bin.display()
                                ),
                            )
                            .subject(entry),
                        );
                    }
                }
            }
        }
        let data = l.mysql_data_dir(SERIES);
        let has_data = data.join("mysql.ibd").is_file();
        if !has_data {
            out.push(
                Finding::new(
                    "mysql-datadir-missing",
                    Severity::Info,
                    format!(
                        "{} has no data yet: copy the data of Laragon (wb mysql migrate-laragon) or create an empty one (wb mysql init)",
                        data.display()
                    ),
                )
                .subject(data.display().to_string()),
            );
        } else {
            let active = tools::active(l, &mysql_found)
                .ok()
                .and_then(|a| a.install().cloned());
            if let (Some(a), Some(d)) = (&active, mysql::data_version(&data))
                && d > a.version
            {
                out.push(
                    Finding::new(
                        "mysql-data-newer",
                        Severity::Error,
                        format!(
                            "the data was last used by MySQL {d}, newer than {} in bin\\mysql\\current",
                            a.version
                        ),
                    )
                    .subject(d.to_string())
                    .hint(format!("run: wb mysql use {d}")),
                );
            }
            let running = crate::platform::winproc::processes_named("mysqld.exe")
                .unwrap_or_default()
                .into_iter()
                .any(|(_, p)| {
                    p.is_some_and(|p| {
                        pathvar::normalize(&p.to_string_lossy())
                            .starts_with(&pathvar::normalize(&l.mysql_dir().to_string_lossy()))
                    })
                });
            let c = mysql::shutdown_check(&data, Some(&l.logs_dir().join("mysql.log")));
            if !running && !c.pid_files.is_empty() {
                out.push(
                    Finding::new(
                        "mysql-unclean-shutdown",
                        Severity::Info,
                        format!(
                            "the last stop of MySQL was not clean ({} left); InnoDB recovers by itself on the next start",
                            c.pid_files.join(", ")
                        ),
                    )
                    .subject(c.pid_files.join(", ")),
                );
            }
            if laragon_starts_mysql(&laragon_ini(l)) {
                out.push(
                    Finding::new(
                        "laragon-mysql-enabled",
                        Severity::Info,
                        "\"Start All\" of Laragon still starts its own MySQL (with the data of before the copy)",
                    )
                    .subject(laragon_ini(l).display().to_string())
                    .hint("in Laragon: Preferences > Services & Ports, untick MySQL"),
                );
            }
        }
        if l.mysql_ini().exists()
            && let Ok(p) = mysql_data::plan_config(l, Some(svc.mysql_port()))
            && !p.is_noop()
        {
            out.push(
                Finding::new(
                    "mysql-config-outdated",
                    Severity::Info,
                    format!(
                        "{} differs from the one Workbench generates",
                        l.mysql_ini().display()
                    ),
                )
                .subject(l.mysql_ini().display().to_string())
                .hint("run: wb mysql config (shows the diff); wb mysql config --apply"),
            );
        }
        let port = svc.mysql_port();
        let c = others_on(host, port, &l.mysql_dir());
        if !c.is_empty() {
            out.push(port_conflict(
                host,
                "mysql-port-conflict",
                "MySQL",
                port,
                &c,
            ));
        }
    }

    if !mailpit_found.installs.is_empty() {
        for port in [settings.mailpit.smtp_port, settings.mailpit.http_port] {
            let c = others_on(host, port, &l.mailpit_dir());
            if !c.is_empty() {
                out.push(port_conflict(
                    host,
                    "mailpit-port-conflict",
                    "Mailpit",
                    port,
                    &c,
                ));
            }
        }
        if let Ok(p) = crate::php::profile::load(&l.profile_path()) {
            let host = p.settings.get("SMTP").unwrap_or("localhost").to_string();
            let port = p.settings.get("smtp_port").unwrap_or("25").to_string();
            let want_port = settings.mailpit.smtp_port.to_string();
            if host != "127.0.0.1" || port != want_port {
                out.push(
                    Finding::new(
                        "php-smtp-not-mailpit",
                        Severity::Info,
                        format!(
                            "the PHP profile sends mail() to {host}:{port}, not to Mailpit (127.0.0.1:{want_port})"
                        ),
                    )
                    .subject(format!("{host}:{port}"))
                    .hint(format!(
                        "run: wb php profile set SMTP 127.0.0.1 --all, then wb php profile set smtp_port {want_port} --all (shows the diff; --apply writes)"
                    )),
                );
            }
        }
    }
}

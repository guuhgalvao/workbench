//! PostgreSQL in the "Serviços" group (phase 12). Only when a version is
//! installed in `bin\postgresql`:
//!
//! - `postgres-junction-missing` / `postgres-junction-broken`;
//! - `postgres-path-missing` and `postgres-path-shadowed` (another `psql.exe`
//!   first: in the system PATH, or before ours in the user PATH);
//! - `postgres-not-initialized` (no cluster for the active major);
//! - `postgres-port-conflict` (its port in use by another program: the
//!   PostgreSQL service of Windows on 5432, before the switch);
//! - `postgres-not-migrated` (a PostgreSQL service of Windows and no
//!   compared migration) and `postgres-windows-service-auto` (the migration
//!   was compared and the service of Windows still starts or runs).

use std::path::Path;

use super::{DoctorEnv, Finding, Fix, Host, Severity, conflicts};
use crate::db::postgres_client;
use crate::platform::env;
use crate::platform::junction::{self, LinkState};
use crate::platform::pathvar;
use crate::services::WorkbenchServices;
use crate::services::supervisor::PortOwner;
use crate::tools::postgres;
use crate::tools::{self, Tool};

fn has_psql(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("psql.exe").is_file()
}

/// A migration folder whose inventory "after" exists (restored and compared).
pub fn compared_migration(layout: &crate::layout::Layout) -> Option<std::path::PathBuf> {
    postgres_client::list_backups(layout).into_iter().find(|d| {
        d.file_name()
            .is_some_and(|n| n.to_string_lossy().contains("-migrate"))
            && d.join(r"after\inventory.json").is_file()
    })
}

pub(super) fn check(e: &DoctorEnv, host: &dyn Host, out: &mut Vec<Finding>) {
    let l = e.layout;
    let Ok(found) = tools::discover(l, Tool::Postgres) else {
        return;
    };
    if found.installs.is_empty() {
        return;
    }
    let link = l.postgres_current_link();
    let active = match junction::read(&link) {
        Ok(LinkState::Missing) => {
            out.push(
                Finding::new(
                    "postgres-junction-missing",
                    Severity::Warning,
                    format!("{} does not exist", link.display()),
                )
                .subject(link.display().to_string())
                .fixes(&[Fix::Integrate]),
            );
            None
        }
        Ok(LinkState::Junction(t)) => match found.find_by_dir(&t) {
            Some(i) => Some(i.clone()),
            None => {
                out.push(
                    Finding::new(
                        "postgres-junction-broken",
                        Severity::Warning,
                        format!(
                            "{} points to {}, which is not a version in bin\\postgresql",
                            link.display(),
                            t.display()
                        ),
                    )
                    .subject(t.display().to_string())
                    .hint("run: wb postgres use <version>"),
                );
                None
            }
        },
        Ok(_) | Err(_) => {
            out.push(
                Finding::new(
                    "postgres-junction-broken",
                    Severity::Warning,
                    format!("{} is not a junction to a version", link.display()),
                )
                .subject(link.display().to_string())
                .hint("run: wb postgres use <version>"),
            );
            None
        }
    };

    // PATH: our clients first.
    let bin = l.postgres_client_bin();
    let system = env::read_path(&e.system)
        .map(|v| v.entries())
        .unwrap_or_default();
    for entry in system.iter().filter(|x| has_psql(x)) {
        out.push(
            Finding::new(
                "postgres-path-shadowed",
                Severity::Warning,
                format!(
                    "the system PATH has {entry} (with psql.exe), which comes before every entry of the user PATH"
                ),
            )
            .subject(entry),
        );
    }
    let user = env::read_path(&e.user)
        .map(|v| v.entries())
        .unwrap_or_default();
    match pathvar::position(&user, &bin) {
        None => out.push(
            Finding::new(
                "postgres-path-missing",
                Severity::Warning,
                format!("user PATH does not have {}", bin.display()),
            )
            .subject(bin.display().to_string())
            .fixes(&[Fix::Integrate]),
        ),
        Some(pos) => {
            for entry in user[..pos].iter().filter(|x| has_psql(x)) {
                out.push(
                    Finding::new(
                        "postgres-path-shadowed",
                        Severity::Warning,
                        format!(
                            "user PATH has {entry} (with psql.exe) before {}",
                            bin.display()
                        ),
                    )
                    .subject(entry),
                );
            }
        }
    }

    if let Some(i) = &active {
        let data = l.postgres_data_dir(i.version.major);
        if postgres::data_major(&data).is_none() {
            out.push(
                Finding::new(
                    "postgres-not-initialized",
                    Severity::Info,
                    format!("{} has no cluster yet", data.display()),
                )
                .subject(data.display().to_string())
                .hint("run: wb postgres init --apply (or the screen PostgreSQL)"),
            );
        }
    }

    let port = WorkbenchServices::new(l.clone()).postgres_port();
    let ours = pathvar::normalize(&l.postgres_dir().to_string_lossy());
    let owners: Vec<PortOwner> = host
        .tcp_owners(port)
        .into_iter()
        .filter(|o| {
            o.exe
                .as_deref()
                .is_none_or(|x| !pathvar::normalize(x).starts_with(&ours))
        })
        .collect();
    let others: Vec<String> = owners.iter().map(|o| o.to_string()).collect();
    let windows = host.postgres_services();
    if !others.is_empty() {
        let service = windows
            .iter()
            .find(|w| w.running && w.listens.iter().any(|a| a.ends_with(&format!(":{port}"))));
        // The service of Windows has its own hint (the migration).
        let owner_hint = match service {
            Some(_) => None,
            None => conflicts::owner_hint(host, port, &owners),
        };
        out.push(
            Finding::new(
                "postgres-port-conflict",
                Severity::Warning,
                match service {
                    Some(w) => format!(
                        "port {port} of PostgreSQL is in use by the service of Windows {}",
                        w.name
                    ),
                    None => format!(
                        "port {port} of PostgreSQL is in use by {}",
                        others.join("; ")
                    ),
                },
            )
            .subject(
                service
                    .map(|w| w.name.clone())
                    .unwrap_or_else(|| others.join("; ")),
            )
            .hint(owner_hint.unwrap_or_else(|| {
                "during the migration, use another port (wb postgres config --port 5433 --apply)"
                    .into()
            })),
        );
    }
    let migrated = compared_migration(l);
    for w in windows.iter().filter(|w| w.running || w.automatic) {
        match &migrated {
            None => out.push(
                Finding::new(
                    "postgres-not-migrated",
                    Severity::Info,
                    format!(
                        "the service of Windows {} has data not brought to the PostgreSQL of Workbench yet",
                        w.name
                    ),
                )
                .subject(&w.name)
                .hint("run in your console: wb postgres migrate dump --from-port 5432 --apply, then migrate restore"),
            ),
            Some(dir) => out.push(
                Finding::new(
                    "postgres-windows-service-auto",
                    Severity::Warning,
                    format!(
                        "the migration was compared ({}), and the service of Windows {} is still {}",
                        dir.display(),
                        w.name,
                        if w.running { "running" } else { "set to start automatically" }
                    ),
                )
                .subject(&w.name)
                .hint("wb admin run pg-service --apply (asks for administrator: manual start, stopped)"),
            ),
        }
    }
}

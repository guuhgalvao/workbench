//! Two inventories side by side (before and after a migration).

use super::*;

// ------------------------------------------------------------------ compare

/// What changed from `before` to `after`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// Databases, roles, tables, rows, hashes or sequences that differ:
    /// none means the data is the same.
    pub differences: Vec<String>,
    /// Facts that changed and are expected (the version of the server, of
    /// an extension, the size on disk).
    pub notes: Vec<String>,
    pub databases: usize,
    pub tables: usize,
    pub rows: u64,
}

pub fn compare(before: &Inventory, after: &Inventory) -> Comparison {
    let mut d = Vec::new();
    let mut notes = Vec::new();
    for (k, v) in &before.server {
        let now = after.server.get(k);
        if now != Some(v) {
            notes.push(format!(
                "{k}: {v} -> {}",
                now.map(String::as_str).unwrap_or("(none)")
            ));
        }
    }
    for r in &before.roles {
        match after.roles.iter().find(|x| x.name == r.name) {
            None => d.push(format!("role {} is missing", r.name)),
            Some(a) => {
                if a.attributes != r.attributes {
                    d.push(format!(
                        "role {}: [{}] before, [{}] after",
                        r.name,
                        r.attributes.join(", "),
                        a.attributes.join(", ")
                    ));
                }
                if a.password.is_empty() != r.password.is_empty() {
                    d.push(format!(
                        "role {}: {} before, {} after",
                        r.name,
                        if r.password.is_empty() {
                            "no password"
                        } else {
                            "a password"
                        },
                        if a.password.is_empty() {
                            "no password"
                        } else {
                            "a password"
                        }
                    ));
                } else if a.password != r.password {
                    notes.push(format!(
                        "role {}: password {} -> {}",
                        r.name, r.password, a.password
                    ));
                }
            }
        }
    }
    for a in after
        .roles
        .iter()
        .filter(|a| !before.roles.iter().any(|r| r.name == a.name))
    {
        notes.push(format!("role {} is new", a.name));
    }
    for b in &before.databases {
        let Some(a) = after.databases.iter().find(|x| x.name == b.name) else {
            d.push(format!("database {} is missing", b.name));
            continue;
        };
        let n = &b.name;
        for (what, x, y) in [
            ("owner", &b.owner, &a.owner),
            ("encoding", &b.encoding, &a.encoding),
            ("collate", &b.collate, &a.collate),
            ("ctype", &b.ctype, &a.ctype),
        ] {
            if x != y {
                d.push(format!("{n}: {what} {x} before, {y} after"));
            }
        }
        for (e, v) in &b.extensions {
            match a.extensions.get(e) {
                None => d.push(format!("{n}: extension {e} is missing")),
                Some(av) if av != v => notes.push(format!("{n}: extension {e} {v} -> {av}")),
                _ => {}
            }
        }
        for t in &b.tables {
            let Some(at) = a.tables.iter().find(|x| x.name == t.name) else {
                d.push(format!("table {n}.{} is missing", t.name));
                continue;
            };
            if at.rows != t.rows {
                d.push(format!(
                    "{n}.{}: {} rows before, {} after",
                    t.name, t.rows, at.rows
                ));
            } else if at.hash != t.hash {
                d.push(format!("{n}.{}: the content differs", t.name));
            }
        }
        for t in a
            .tables
            .iter()
            .filter(|x| !b.tables.iter().any(|t| t.name == x.name))
        {
            d.push(format!("table {n}.{} is new", t.name));
        }
        for (s, v) in &b.sequences {
            match a.sequences.get(s) {
                None => d.push(format!("{n}: sequence {s} is missing")),
                Some(av) if av != v => {
                    d.push(format!("{n}: sequence {s} at {v} before, {av} after"))
                }
                _ => {}
            }
        }
        for (what, x, y) in [
            ("views", b.views.len() as u64, a.views.len() as u64),
            (
                "materialized views",
                b.matviews.len() as u64,
                a.matviews.len() as u64,
            ),
            ("functions", b.functions, a.functions),
            ("triggers", b.triggers, a.triggers),
        ] {
            if x != y {
                d.push(format!("{n}: {x} {what} before, {y} after"));
            }
        }
    }
    for a in after
        .databases
        .iter()
        .filter(|a| !before.databases.iter().any(|b| b.name == a.name))
    {
        notes.push(format!("database {} is new", a.name));
    }
    Comparison {
        differences: d,
        notes,
        databases: before.databases.len(),
        tables: before.table_count(),
        rows: before.row_count(),
    }
}

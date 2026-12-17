//! The retention of the backups: `data\backup`, `data\backup\mysql`,
//! `data\backup\postgresql` (phase 12; its `-migrate` folders are a kind of
//! their own, so the newest and the oldest stay) and the
//! `php.ini.bak-*` beside each `php.ini`. Of each kind, the newest and the
//! oldest (the state before the Workbench) always stay, and so does every
//! backup newer than the days of the settings. The rest goes to the
//! Recycle Bin.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::walk::{self, is_link};
use super::{Category, Ctx, Item, Removal, Target};

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
pub(crate) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `yyyyMMdd-HHmmss` at the start of `name`: the day number and the rest
/// (`-label[-n]`).
pub(crate) fn stamp(name: &str) -> Option<(i64, &str)> {
    let b = name.as_bytes();
    if b.len() < 15 || b[8] != b'-' || !b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit) {
        return None;
    }
    let y: i64 = name[0..4].parse().ok()?;
    let m: u32 = name[4..6].parse().ok()?;
    let d: u32 = name[6..8].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((days_from_civil(y, m, d), &name[15..]))
}

/// The kind of a backup: its label without the `-n` of a second backup in
/// the same second (`20261125-211629-nginx-2` → `nginx`).
pub(crate) fn kind_of(rest: &str) -> String {
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    if rest.is_empty() {
        return "(no label)".into();
    }
    match rest.rsplit_once('-') {
        Some((label, n))
            if !label.is_empty() && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) =>
        {
            label.to_string()
        }
        _ => rest.to_string(),
    }
}

/// The entries of `kinds` outside the retention, sorted.
fn outside(
    kinds: BTreeMap<String, Vec<(String, i64, PathBuf)>>,
    today: i64,
    days: u32,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (_, mut v) in kinds {
        v.sort_by(|a, b| a.0.cmp(&b.0));
        let n = v.len();
        for (i, (_, day, p)) in v.into_iter().enumerate() {
            let first_or_last = i == 0 || i + 1 == n;
            if !first_or_last && today - day > i64::from(days) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

pub(crate) fn scan(ctx: &Ctx, out: &mut Vec<Item>) {
    let l = ctx.layout;
    let today = (ctx.now / 86_400) as i64;
    let days = ctx.settings.backup_days;

    let collect = |dir: &PathBuf, prefix: &str, skip: &[&str]| {
        let mut kinds: BTreeMap<String, Vec<(String, i64, PathBuf)>> = BTreeMap::new();
        for (p, m) in walk::children(dir) {
            if is_link(&m) {
                continue;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if skip.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                continue;
            }
            let Some((day, rest)) = stamp(&name) else {
                continue;
            };
            kinds
                .entry(format!("{prefix}{}", kind_of(rest)))
                .or_default()
                .push((name.clone(), day, p));
        }
        kinds
    };

    let mut paths = outside(
        collect(&l.backup_dir(), "", &["mysql", "postgresql", "sqlite"]),
        today,
        days,
    );
    for sub in ["mysql", "postgresql", "sqlite"] {
        paths.extend(outside(
            collect(&l.backup_dir().join(sub), &format!("{sub}-"), &[]),
            today,
            days,
        ));
    }
    if !paths.is_empty() {
        out.push(Item::new(
            Category::Backups,
            "backups",
            &l.backup_dir(),
            "data\\backup".into(),
            Target::Entries { paths },
            Removal::Trash,
        ));
    }

    // php.ini.bak-<ts>[-n] beside the php.ini of each version.
    let mut inis = Vec::new();
    for (dir, m) in walk::children(&l.php_dir()) {
        if !m.is_dir() || is_link(&m) {
            continue;
        }
        let mut kinds: BTreeMap<String, Vec<(String, i64, PathBuf)>> = BTreeMap::new();
        for (p, m) in walk::children(&dir) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let Some(ts) = name.strip_prefix("php.ini.bak-") else {
                continue;
            };
            if m.is_dir() || is_link(&m) {
                continue;
            }
            if let Some((day, _)) = stamp(ts) {
                kinds
                    .entry("php.ini".into())
                    .or_default()
                    .push((ts.to_string(), day, p));
            }
        }
        inis.extend(outside(kinds, today, days));
    }
    if !inis.is_empty() {
        out.push(Item::new(
            Category::Backups,
            "php-ini-backups",
            &l.php_dir(),
            "bin\\php\\*\\php.ini.bak-*".into(),
            Target::Entries { paths: inis },
            Removal::Trash,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_and_kinds() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 11, 28), 20_785);
        let (d, rest) = stamp("20261125-211629-nginx-2").unwrap();
        assert_eq!(d, days_from_civil(2026, 11, 25));
        assert_eq!(kind_of(rest), "nginx");
        assert_eq!(
            kind_of(stamp("20261029-125256-01-backup").unwrap().1),
            "01-backup"
        );
        assert_eq!(
            kind_of(stamp("20261111-150210-switch-php-8.4").unwrap().1),
            "switch-php-8.4"
        );
        assert_eq!(kind_of(stamp("20261124-221206").unwrap().1), "(no label)");
        assert!(stamp("mysql").is_none());
        assert!(stamp("20261340-000000").is_none());
    }

    #[test]
    fn keeps_the_newest_the_oldest_and_the_recent() {
        let mut k = BTreeMap::new();
        let today = 1000;
        k.insert(
            "nginx".to_string(),
            (0..6)
                .map(|i| {
                    (
                        format!("{i}"),
                        900 + i64::from(i) * 10,
                        PathBuf::from(format!("n{i}")),
                    )
                })
                .collect(),
        );
        k.insert(
            "dns".to_string(),
            vec![("0".into(), 1, PathBuf::from("d0"))],
        );
        // 900, 910, 920, 930, 940, 950: 30 days keeps >= 970; the first and
        // the last stay.
        let out = outside(k, today, 30);
        assert_eq!(
            out,
            vec![
                PathBuf::from("n1"),
                PathBuf::from("n2"),
                PathBuf::from("n3"),
                PathBuf::from("n4")
            ]
        );
    }

    #[test]
    fn a_backup_of_a_sqlite_file_keeps_its_own_kind() {
        use crate::db::sqlite::backup_label;
        for (project, place) in [
            ("loja", r"database\database.sqlite"),
            ("my.app-v2", "dev.db"),
            ("loja", r"database\store-2"),
            ("loja", r"database\store"),
        ] {
            let label = backup_label(project, place);
            for name in [
                format!("20261210-101010-{label}"),
                format!("20261210-101010-{label}-2"),
            ] {
                assert_eq!(kind_of(stamp(&name).unwrap().1), label, "{name}");
            }
        }
        assert_ne!(
            backup_label("loja", r"database\store-2"),
            backup_label("loja", r"database\store")
        );
    }
}

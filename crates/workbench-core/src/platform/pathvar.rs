//! PATH value helpers. Pure functions: entries are kept exactly as written
//! (no `%VAR%` expansion, no reordering); only comparisons normalize.

use std::path::Path;

/// Splits a raw PATH value on `;`. Empty entries are kept, so `join(split(x)) == x`.
pub fn split(raw: &str) -> Vec<String> {
    raw.split(';').map(str::to_string).collect()
}

/// Joins entries with `;`.
pub fn join(entries: &[String]) -> String {
    entries.join(";")
}

/// Comparison key of an entry: trimmed, `/` to `\`, no trailing `\`,
/// lowercase. `%VARS%` stay unexpanded.
pub fn normalize(entry: &str) -> String {
    let s = entry.trim().replace('/', "\\");
    let s = s.trim_end_matches('\\');
    s.to_lowercase()
}

/// Position of the first entry equal to `wanted` (normalized).
pub fn position(entries: &[String], wanted: &Path) -> Option<usize> {
    let w = normalize(&wanted.to_string_lossy());
    entries.iter().position(|e| normalize(e) == w)
}

/// True when the normalized `entry` is `dir` or lies inside it.
pub fn is_within(entry: &str, dir: &Path) -> bool {
    let e = normalize(entry);
    let d = normalize(&dir.to_string_lossy());
    !e.is_empty() && (e == d || e.starts_with(&format!("{d}\\")))
}

/// Entries present in `b` and not in `a` (normalized), in `b` order.
pub fn added(a: &[String], b: &[String]) -> Vec<String> {
    let set: Vec<String> = a.iter().map(|e| normalize(e)).collect();
    b.iter()
        .filter(|e| !set.contains(&normalize(e)))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_join_round_trip() {
        for raw in [r"C:\a;C:\b", r"C:\a;;C:\b;", "", r"%USERPROFILE%\bin;C:\x\"] {
            assert_eq!(join(&split(raw)), raw);
        }
    }

    #[test]
    fn normalize_ignores_case_slashes_and_trailing_backslash() {
        assert_eq!(
            normalize(r" C:/Workbench/bin\php\current\ "),
            r"c:\workbench\bin\php\current"
        );
        assert_eq!(normalize(r"%USERPROFILE%\bin"), r"%userprofile%\bin");
    }

    #[test]
    fn position_finds_the_entry() {
        let e = split(r"C:\a;C:\workbench\bin\php\current\;C:\b");
        assert_eq!(
            position(&e, Path::new(r"c:\WORKBENCH\bin\php\current")),
            Some(1)
        );
        assert_eq!(position(&e, Path::new(r"C:\c")), None);
    }

    #[test]
    fn within() {
        let d = Path::new(r"C:\workbench\bin\php");
        assert!(is_within(
            r"C:\workbench\bin\php\php-8.3.36-1-nts-Win32-vs16-x64",
            d
        ));
        assert!(is_within(r"c:/workbench/bin/php/", d));
        assert!(!is_within(r"C:\workbench\bin\phpx", d));
        assert!(!is_within("", d));
    }

    #[test]
    fn added_entries() {
        let a = split(r"C:\a;C:\b");
        let b = split(r"C:\A\;C:\c;C:\b");
        assert_eq!(added(&a, &b), vec![r"C:\c".to_string()]);
    }
}

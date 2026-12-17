//! `x.y.z` versions (Node, pnpm, Mailpit; MySQL adds a fourth number) and
//! the version ranges of `package.json` (`engines.node`), without the
//! `semver` crate.
//!
//! Supported: `1.2.3`, `v1.2.3`, partial versions (`1`, `1.2`, `1.x`, `*`),
//! the operators `=`, `>`, `>=`, `<`, `<=`, `^` and `~`, hyphen ranges
//! (`1.2 - 2.3.4`) and `||`. Pre-release tags are ignored.

use std::cmp::Ordering;
use std::fmt;

use serde::{Serialize, Serializer};

/// A `major.minor.patch` version, with the `update` number MySQL adds
/// since 8.4.13 (`8.4.13.1`); `update` is 0 for every other tool and is
/// not shown when 0. PostgreSQL versions have two numbers (`18.7`): `short`
/// is true and `patch` is 0 and not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub update: u32,
    pub short: bool,
}

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Version {
            major,
            minor,
            patch,
            update: 0,
            short: false,
        }
    }

    /// `18.7` (PostgreSQL): exactly two numbers.
    pub fn parse_short(s: &str) -> Option<Version> {
        let s = s.trim();
        let mut it = s.split('.');
        let mut v = Version::new(num(it.next()?)?, num(it.next()?)?, 0);
        v.short = true;
        it.next().is_none().then_some(v)
    }

    /// `8.4.13` or `8.4.13.1` (MySQL): three or four numbers.
    pub fn parse_with_update(s: &str) -> Option<Version> {
        let s = s.trim();
        let mut it = s.split('.');
        let mut v = Version::new(num(it.next()?)?, num(it.next()?)?, num(it.next()?)?);
        if let Some(u) = it.next() {
            v.update = num(u)?;
        }
        it.next().is_none().then_some(v)
    }

    /// `1.2.3` or `v1.2.3`, exactly three numbers and nothing else.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        let mut it = s.split('.');
        let v = Version::new(num(it.next()?)?, num(it.next()?)?, num(it.next()?)?);
        it.next().is_none().then_some(v)
    }

    /// True when the query names this version: `24`, `24.22` or `24.22.3`
    /// (an optional leading `v`); `8.4.13.1` for a version with an update.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim();
        let q = q.strip_prefix(['v', 'V']).unwrap_or(q);
        let parts: Vec<&str> = q.split('.').collect();
        if parts.is_empty() || parts.len() > 4 {
            return false;
        }
        let mine = [self.major, self.minor, self.patch, self.update];
        parts
            .iter()
            .enumerate()
            .all(|(i, p)| num(p).is_some_and(|n| n == mine[i]))
    }
}

fn num(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.short {
            return write!(f, "{}.{}", self.major, self.minor);
        }
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if self.update > 0 {
            write!(f, ".{}", self.update)?;
        }
        Ok(())
    }
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

// ------------------------------------------------------------------ ranges

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Comparator {
    op: Op,
    v: Version,
}

impl Comparator {
    fn test(&self, v: &Version) -> bool {
        let o = v.cmp(&self.v);
        match self.op {
            Op::Lt => o == Ordering::Less,
            Op::Le => o != Ordering::Greater,
            Op::Gt => o == Ordering::Greater,
            Op::Ge => o != Ordering::Less,
            Op::Eq => o == Ordering::Equal,
        }
    }
}

/// A version range: alternatives (`||`) of comparator sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    sets: Vec<Vec<Comparator>>,
}

/// A partial version: `1`, `1.2`, `1.2.3`, with `x`/`*` wildcards.
#[derive(Debug, Clone, Copy)]
struct Partial {
    major: Option<u32>,
    minor: Option<u32>,
    patch: Option<u32>,
}

fn partial(s: &str) -> Option<Partial> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let s = s.strip_prefix('=').unwrap_or(s);
    // Pre-release and build metadata are ignored.
    let s = s.split(['-', '+']).next().unwrap_or("");
    if s.is_empty() {
        return Some(Partial {
            major: None,
            minor: None,
            patch: None,
        });
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut out = [None; 3];
    for (i, p) in parts.iter().enumerate() {
        if matches!(*p, "x" | "X" | "*") {
            break;
        }
        out[i] = Some(num(p)?);
    }
    // `1.x.3` is `1.x`.
    if out[0].is_none() {
        out = [None; 3];
    } else if out[1].is_none() {
        out[2] = None;
    }
    Some(Partial {
        major: out[0],
        minor: out[1],
        patch: out[2],
    })
}

impl Partial {
    fn low(&self) -> Version {
        Version::new(
            self.major.unwrap_or(0),
            self.minor.unwrap_or(0),
            self.patch.unwrap_or(0),
        )
    }

    /// The first version above everything this partial names, or `None`
    /// for `*`.
    fn next(&self) -> Option<Version> {
        match (self.major, self.minor, self.patch) {
            (None, _, _) => None,
            (Some(m), None, _) => Some(Version::new(m + 1, 0, 0)),
            (Some(m), Some(n), None) => Some(Version::new(m, n + 1, 0)),
            (Some(m), Some(n), Some(p)) => Some(Version::new(m, n, p + 1)),
        }
    }

    fn is_full(&self) -> bool {
        self.patch.is_some()
    }
}

fn c(op: Op, v: Version) -> Comparator {
    Comparator { op, v }
}

/// Splits `>=1.2`, `^1`, `~1.2.3`, `1.2` into the operator and the version.
fn split_op(s: &str) -> (&str, &str) {
    for op in [">=", "<=", ">", "<", "=", "^", "~>", "~"] {
        if let Some(rest) = s.strip_prefix(op) {
            return (op, rest.trim_start());
        }
    }
    ("", s)
}

fn comparators(token: &str, out: &mut Vec<Comparator>) -> Option<()> {
    let (op, rest) = split_op(token);
    let p = partial(rest)?;
    let lo = p.low();
    match op {
        "" | "=" => {
            if p.is_full() {
                out.push(c(Op::Eq, lo));
            } else if let Some(hi) = p.next() {
                out.push(c(Op::Ge, lo));
                out.push(c(Op::Lt, hi));
            }
        }
        ">=" => out.push(c(Op::Ge, lo)),
        "<" => {
            if p.major.is_none() {
                out.push(c(Op::Lt, Version::new(0, 0, 0)));
            } else {
                out.push(c(Op::Lt, lo));
            }
        }
        ">" => match p.next() {
            Some(_) if p.is_full() => out.push(c(Op::Gt, lo)),
            Some(v) => out.push(c(Op::Ge, v)),
            None => out.push(c(Op::Lt, Version::new(0, 0, 0))),
        },
        "<=" => match p.next() {
            Some(_) if p.is_full() => out.push(c(Op::Le, lo)),
            Some(v) => out.push(c(Op::Lt, v)),
            None => {}
        },
        "~" | "~>" => {
            let hi = match (p.major, p.minor) {
                (None, _) => None,
                (Some(m), None) => Some(Version::new(m + 1, 0, 0)),
                (Some(m), Some(n)) => Some(Version::new(m, n + 1, 0)),
            };
            out.push(c(Op::Ge, lo));
            if let Some(hi) = hi {
                out.push(c(Op::Lt, hi));
            }
        }
        "^" => {
            let hi = match (p.major, p.minor, p.patch) {
                (None, _, _) => None,
                (Some(m), _, _) if m > 0 => Some(Version::new(m + 1, 0, 0)),
                (Some(0), None, _) => Some(Version::new(1, 0, 0)),
                (Some(0), Some(n), _) if n > 0 => Some(Version::new(0, n + 1, 0)),
                (Some(0), Some(0), None) => Some(Version::new(0, 1, 0)),
                (Some(0), Some(0), Some(z)) => Some(Version::new(0, 0, z + 1)),
                _ => None,
            };
            out.push(c(Op::Ge, lo));
            if let Some(hi) = hi {
                out.push(c(Op::Lt, hi));
            }
        }
        _ => return None,
    }
    Some(())
}

/// Joins `>= 1.2` into `>=1.2` (npm allows a space after the operator).
fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut pending: Option<String> = None;
    for t in s.split_whitespace() {
        if let Some(op) = pending.take() {
            out.push(format!("{op}{t}"));
        } else if matches!(t, ">=" | "<=" | ">" | "<" | "=" | "^" | "~" | "~>") {
            pending = Some(t.to_string());
        } else {
            out.push(t.to_string());
        }
    }
    if let Some(op) = pending {
        out.push(op);
    }
    out
}

impl Range {
    /// Parses a range. `None` when it is not one (a dist-tag like `latest`,
    /// a URL…).
    pub fn parse(s: &str) -> Option<Range> {
        let mut sets = Vec::new();
        for alt in s.split("||") {
            let alt = alt.trim();
            let mut set = Vec::new();
            if let Some((a, b)) = alt.split_once(" - ") {
                let (pa, pb) = (partial(a)?, partial(b)?);
                set.push(c(Op::Ge, pa.low()));
                match pb.next() {
                    Some(_) if pb.is_full() => set.push(c(Op::Le, pb.low())),
                    Some(v) => set.push(c(Op::Lt, v)),
                    None => {}
                }
            } else {
                for t in tokens(alt) {
                    comparators(&t, &mut set)?;
                }
            }
            sets.push(set);
        }
        Some(Range { sets })
    }

    pub fn test(&self, v: &Version) -> bool {
        self.sets.iter().any(|s| s.iter().all(|c| c.test(v)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn ok(range: &str, yes: &[&str], no: &[&str]) {
        let r = Range::parse(range).unwrap_or_else(|| panic!("parse {range}"));
        for y in yes {
            assert!(r.test(&v(y)), "{range} should match {y}");
        }
        for n in no {
            assert!(!r.test(&v(n)), "{range} should not match {n}");
        }
    }

    #[test]
    fn versions_with_update() {
        let v = Version::parse_with_update("8.4.13.1").unwrap();
        assert_eq!((v.major, v.minor, v.patch, v.update), (8, 4, 13, 1));
        assert_eq!(v.to_string(), "8.4.13.1");
        let old = Version::parse_with_update("8.4.13").unwrap();
        assert_eq!(old.to_string(), "8.4.13");
        assert!(v > old && old > Version::new(8, 4, 3));
        assert!(v.matches("8.4") && v.matches("8.4.13") && v.matches("8.4.13.1"));
        assert!(!old.matches("8.4.13.1"));
        assert_eq!(Version::parse("8.4.13.1"), None, "three numbers only");
        assert_eq!(Version::parse_with_update("8.4"), None);
        assert_eq!(Version::parse_with_update("8.4.13.1.2"), None);
    }

    #[test]
    fn versions() {
        assert_eq!(Version::parse("v26.13.1"), Some(Version::new(26, 13, 1)));
        assert_eq!(Version::parse("26.13"), None);
        assert_eq!(Version::parse("27.0.0-alpha.0"), None);
        assert!(v("24.22.3").matches("24"));
        assert!(v("24.22.3").matches("v24.22"));
        assert!(!v("24.22.3").matches("24.2"));
        assert!(v("10.0.0") > v("9.9.9"));
    }

    #[test]
    fn ranges() {
        ok("20", &["20.0.0", "20.11.1"], &["19.9.0", "21.0.0"]);
        ok("v20.11.1", &["20.11.1"], &["20.11.2"]);
        ok("20.x", &["20.1.0"], &["21.0.0"]);
        ok("*", &["0.1.0", "26.0.0"], &[]);
        ok("", &["1.0.0"], &[]);
        ok(">=18", &["18.0.0", "26.1.0"], &["16.20.2"]);
        ok(">= 18.17.0", &["18.17.0"], &["18.16.9"]);
        ok(">=18 <21", &["20.9.0"], &["21.0.0", "17.0.0"]);
        ok("^18.17.0", &["18.17.0", "18.20.8"], &["18.16.0", "19.0.0"]);
        ok("^0.2.3", &["0.2.9"], &["0.3.0"]);
        ok("~20.11", &["20.11.5"], &["20.12.0"]);
        ok("~20", &["20.99.0"], &["21.0.0"]);
        ok(">20", &["21.0.0"], &["20.5.0"]);
        ok(">20.1.2", &["20.1.3"], &["20.1.2"]);
        ok("<=20", &["20.9.9"], &["21.0.0"]);
        ok("<20", &["19.9.9"], &["20.0.0"]);
        ok("18 - 20", &["18.0.0", "20.9.0"], &["21.0.0", "17.9.9"]);
        ok("18.1.0 - 20.2.0", &["20.2.0"], &["20.2.1"]);
        ok(
            "^16 || ^18 || >=20",
            &["16.20.2", "18.0.0", "26.0.0"],
            &["17.0.0", "19.0.0"],
        );
        ok("18.x || 20.x", &["20.1.0"], &["22.0.0"]);
        assert!(Range::parse("latest").is_none());
        assert!(Range::parse("lts/*").is_none());
    }
}

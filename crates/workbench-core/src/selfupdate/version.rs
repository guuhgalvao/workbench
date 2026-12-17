//! The versions of Workbench itself, with pre-releases in the order of SemVer
//! (`rc.2 < rc.10 <` the final one). `util::semver` ignores them.

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A part of a pre-release. Numbers come before words (SemVer 11.4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

/// `0.24.0` or `0.24.0-rc.1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
    pre: Vec<Part>,
}

fn number<T: std::str::FromStr>(s: &str) -> Option<T> {
    let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits && (s == "0" || !s.starts_with('0')))
        .then(|| s.parse().ok())
        .flatten()
}

impl AppVersion {
    /// The version someone asked for, refused when it would go back.
    pub fn parse_newer(text: &str, current: &AppVersion) -> crate::Result<AppVersion> {
        match AppVersion::parse(text) {
            None => super::refused(format!("'{text}' is not a version")),
            Some(v) if v <= *current => super::refused(format!(
                "{v} is not newer than {current}: only wb self rollback goes back"
            )),
            Some(v) => Ok(v),
        }
    }

    /// `0.24.0-rc.1`, with or without the `v` of the tag.
    pub fn parse(s: &str) -> Option<AppVersion> {
        let s = s.trim();
        let s = s.strip_prefix('v').unwrap_or(s);
        if s.len() > 64 {
            return None;
        }
        let (base, pre) = match s.split_once('-') {
            Some((b, p)) => (b, Some(p)),
            None => (s, None),
        };
        let mut it = base.split('.');
        let (major, minor, patch) = (
            number(it.next()?)?,
            number(it.next()?)?,
            number(it.next()?)?,
        );
        if it.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(p) => p
                .split('.')
                .map(|x| {
                    if let Some(n) = number(x) {
                        return Some(Part::Number(n));
                    }
                    let word = !x.is_empty()
                        && x.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        && !x.bytes().all(|b| b.is_ascii_digit());
                    word.then(|| Part::Word(x.to_string()))
                })
                .collect::<Option<_>>()?,
        };
        Some(AppVersion {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn is_pre(&self) -> bool {
        !self.pre.is_empty()
    }

    /// `v0.24.0-rc.1`: the tag of the release.
    pub fn tag(&self) -> String {
        format!("v{self}")
    }

    /// The version this executable was built as: the tag of the release
    /// (`WB_RELEASE`, set by `release.yml`), else the one of `Cargo.toml`.
    pub fn current() -> AppVersion {
        option_env!("WB_RELEASE")
            .and_then(AppVersion::parse)
            .or_else(|| AppVersion::parse(env!("CARGO_PKG_VERSION")))
            .expect("the version of Cargo.toml")
    }
}

impl PartialOrd for AppVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AppVersion {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(o.major, o.minor, o.patch))
            .then_with(|| match (self.is_pre(), o.is_pre()) {
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
                _ => self.pre.cmp(&o.pre),
            })
    }
}

impl fmt::Display for AppVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        for (i, p) in self.pre.iter().enumerate() {
            f.write_str(if i == 0 { "-" } else { "." })?;
            match p {
                Part::Number(n) => write!(f, "{n}")?,
                Part::Word(w) => f.write_str(w)?,
            }
        }
        Ok(())
    }
}

impl Serialize for AppVersion {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for AppVersion {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        AppVersion::parse(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("'{s}' is not a version")))
    }
}

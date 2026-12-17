//! PHP build folder names: `php-<version>[-<rebuild>][-nts]-Win32-<compiler>-<arch>`.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

static DIR_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^php-(\d+)\.(\d+)\.(\d+)(?:-(\d+))?-(nts-)?Win32-(vc15|vs16|vs17)-(x64|x86)$")
        .expect("valid regex")
});

/// MSVC toolset a PHP build was compiled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Compiler {
    Vc15,
    Vs16,
    Vs17,
}

impl Compiler {
    /// Lowest VC++ 2015-2022 redistributable (major, minor) that runs the build.
    pub fn min_runtime(self) -> (u16, u16) {
        match self {
            Compiler::Vc15 => (14, 10),
            Compiler::Vs16 => (14, 20),
            Compiler::Vs17 => (14, 30),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Compiler::Vc15 => "vc15",
            Compiler::Vs16 => "vs16",
            Compiler::Vs17 => "vs17",
        }
    }
}

impl fmt::Display for Compiler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Compiler {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s.to_ascii_lowercase().as_str() {
            "vc15" => Ok(Compiler::Vc15),
            "vs16" => Ok(Compiler::Vs16),
            "vs17" => Ok(Compiler::Vs17),
            _ => Err(()),
        }
    }
}

/// `8.5.12-1`: version plus the optional rebuild suffix of windows.php.net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct PhpVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
    pub rebuild: Option<u16>,
}

impl PhpVersion {
    /// `8.5`.
    pub fn minor_str(&self) -> String {
        format!("{}.{}", self.major, self.minor)
    }

    /// `8.5.12` (without the rebuild suffix).
    pub fn release_str(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }

    /// Compares only major.minor against `rhs` ("8.0").
    pub fn cmp_minor(&self, major: u16, minor: u16) -> Ordering {
        (self.major, self.minor).cmp(&(major, minor))
    }

    /// True when the query names this version: `8`, `8.3`, `8.3.36` or `8.3.36-1`.
    pub fn matches(&self, query: &str) -> bool {
        let (main, rebuild) = match query.split_once('-') {
            Some((m, r)) => match r.parse::<u16>() {
                Ok(r) => (m, Some(r)),
                Err(_) => return false,
            },
            None => (query, None),
        };
        let parts: Vec<&str> = main.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return false;
        }
        let mine = [self.major, self.minor, self.patch];
        for (i, p) in parts.iter().enumerate() {
            match p.parse::<u16>() {
                Ok(n) if n == mine[i] => {}
                _ => return false,
            }
        }
        match rebuild {
            None => true,
            Some(r) => parts.len() == 3 && self.rebuild.unwrap_or(0) == r,
        }
    }
}

impl Ord for PhpVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        (
            self.major,
            self.minor,
            self.patch,
            self.rebuild.unwrap_or(0),
        )
            .cmp(&(
                other.major,
                other.minor,
                other.patch,
                other.rebuild.unwrap_or(0),
            ))
    }
}

impl PartialOrd for PhpVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for PhpVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(r) = self.rebuild {
            write!(f, "-{r}")?;
        }
        Ok(())
    }
}

/// What a build folder name says about the build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildName {
    pub version: PhpVersion,
    pub nts: bool,
    pub compiler: Compiler,
    pub arch: String,
}

impl BuildName {
    /// Only NTS x64 builds are supported.
    pub fn is_supported(&self) -> bool {
        self.nts && self.arch.eq_ignore_ascii_case("x64")
    }
}

/// Parses a build folder name. `None` when it does not follow the pattern.
pub fn parse_dir_name(name: &str) -> Option<BuildName> {
    let c = DIR_NAME.captures(name)?;
    let num = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u16>().ok());
    Some(BuildName {
        version: PhpVersion {
            major: num(1)?,
            minor: num(2)?,
            patch: num(3)?,
            rebuild: match c.get(4) {
                Some(m) => Some(m.as_str().parse().ok()?),
                None => None,
            },
        },
        nts: c.get(5).is_some(),
        compiler: c.get(6)?.as_str().parse().ok()?,
        arch: c.get(7)?.as_str().to_ascii_lowercase(),
    })
}

#[cfg(test)]
mod tests;

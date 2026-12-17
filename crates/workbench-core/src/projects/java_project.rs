//! The JDK a project asks for (phase 20). Read only: nothing is written and
//! there is no switch per project.
//!
//! - **The version**, the first of: `.java-version` (`17`, `temurin-17.0.9`),
//!   `.sdkmanrc` (`java=17.0.9-tem`), `.tool-versions`
//!   (`java temurin-17.0.9+9`), the Java toolchain of Gradle
//!   (`JavaLanguageVersion.of(N)`, `jvmToolchain(N)`), the
//!   `sourceCompatibility` of Gradle (N or newer) and, only inferred, an
//!   explicit version of the Android Gradle plugin (8 asks 17, 7 asks 11) or
//!   `react-native` 0.73 or newer (17 or newer). The Gradle files are read in
//!   the folder and in its `android\`. A version file of a parent folder
//!   loses to the Gradle files of the folder.
//! - A full version asks for its line: only the newest build of a line can be
//!   installed.
//! - **Gradle:** the version of the wrapper, and whether a JDK can run it
//!   (<https://docs.gradle.org/current/userguide/compatibility.html>).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::projects::versions;
use crate::tools::{Found, ToolInstall};
use crate::util::semver::Version;

/// Where the version came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// `.workbench.json` (phase 22).
    Workbench,
    JavaVersion,
    Sdkmanrc,
    ToolVersions,
    Toolchain,
    SourceCompatibility,
    /// Inferred from an explicit version of the Android Gradle plugin.
    Agp,
    /// Inferred from the `react-native` of `package.json`.
    ReactNative,
}

/// What a spec means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Want {
    /// Exactly this line (`17`).
    Line(u32),
    /// This line or a newer one (`17+`).
    AtLeast(u32),
}

impl Want {
    pub fn satisfied_by(self, v: &Version) -> bool {
        match self {
            Want::Line(n) => v.major == n,
            Want::AtLeast(n) => v.major >= n,
        }
    }

    /// `17` or `17+`.
    pub fn label(self) -> String {
        match self {
            Want::Line(n) => n.to_string(),
            Want::AtLeast(n) => format!("{n}+"),
        }
    }

    /// The line to install for it.
    pub fn line(self) -> u32 {
        match self {
            Want::Line(n) | Want::AtLeast(n) => n,
        }
    }
}

/// The version a project asks for, as written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spec {
    pub file: PathBuf,
    pub source: Source,
    pub raw: String,
    /// `None` when the text is not a version (`lts`).
    pub want: Option<Want>,
}

/// The line of a version as the version files write it: `17`, `17.0.9`,
/// `temurin-17.0.9+9`, `17.0.9-tem`, `1.8`.
pub fn parse_line(raw: &str) -> Option<u32> {
    let token = raw
        .split(['-', '@', ' ', '\t'])
        .find(|t| t.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut parts = token.split(['+', '_']).next()?.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let line = match (major, parts.next()) {
        (1, Some(minor)) => minor.parse().ok()?,
        _ => major,
    };
    (line > 0).then_some(line)
}

fn first_line(text: &str) -> Option<&str> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .find(|l| !l.is_empty())
}

/// The version files of one folder.
/// `.workbench.json` and then the version files of one folder.
fn version_file(dir: &Path) -> Option<Spec> {
    versions::pin_at(dir, versions::Runtime::Java)
        .map(|(file, raw)| Spec {
            file,
            source: Source::Workbench,
            want: parse_line(&raw).map(Want::Line),
            raw,
        })
        .or_else(|| tool_file(dir))
}

/// The version file of `dir` or of the closest parent, without
/// `.workbench.json`.
pub fn version_files(dir: &Path) -> Option<Spec> {
    dir.ancestors().find_map(tool_file)
}

fn tool_file(dir: &Path) -> Option<Spec> {
    let read = |name: &str| {
        let file = dir.join(name);
        fs::read_to_string(&file).ok().map(|t| (file, t))
    };
    let spec = |file: PathBuf, source: Source, raw: &str| Spec {
        file,
        source,
        raw: raw.to_string(),
        want: parse_line(raw).map(Want::Line),
    };
    if let Some((file, text)) = read(".java-version")
        && let Some(raw) = first_line(&text)
    {
        return Some(spec(file, Source::JavaVersion, raw));
    }
    if let Some((file, text)) = read(".sdkmanrc")
        && let Some(raw) = text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == "java").then(|| v.trim())
        })
    {
        return Some(spec(file, Source::Sdkmanrc, raw));
    }
    if let Some((file, text)) = read(".tool-versions")
        && let Some(raw) = text.lines().find_map(|l| {
            let mut it = l.split('#').next()?.split_whitespace();
            (it.next()? == "java").then(|| it.next()).flatten()
        })
    {
        return Some(spec(file, Source::ToolVersions, raw));
    }
    None
}

const GRADLE_FILES: [&str; 6] = [
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    r"app\build.gradle",
    r"app\build.gradle.kts",
];

/// The text of a Gradle file without its comments.
fn code_of(text: &str) -> String {
    static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").expect("regex"));
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)(^|\s)//.*$").expect("regex"));
    LINE.replace_all(&BLOCK.replace_all(text, " "), "$1")
        .into_owned()
}

fn gradle_spec(dir: &Path) -> Option<Spec> {
    static TOOLCHAIN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:JavaLanguageVersion\.of|jvmToolchain)\(\s*(\d+)\s*\)").expect("regex")
    });
    static COMPAT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?:JavaVersion\.VERSION_|sourceCompatibility\s*=?\s*['"]?)(1[._])?(\d+)"#)
            .expect("regex")
    });
    let mut compat: Option<(u32, PathBuf, String)> = None;
    for base in [dir.to_path_buf(), dir.join("android")] {
        for name in GRADLE_FILES {
            let file = base.join(name);
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let code = code_of(&text);
            if let Some(c) = TOOLCHAIN.captures(&code)
                && let Ok(n) = c[1].parse()
            {
                return Some(Spec {
                    file,
                    source: Source::Toolchain,
                    raw: c[1].to_string(),
                    want: Some(Want::Line(n)),
                });
            }
            for c in COMPAT.captures_iter(&code) {
                if let Ok(n) = c[2].parse::<u32>()
                    && compat.as_ref().is_none_or(|(max, ..)| n > *max)
                {
                    let raw = format!("{}{}", c.get(1).map_or("", |m| m.as_str()), &c[2]);
                    compat = Some((n, file.clone(), raw));
                }
            }
        }
    }
    compat.map(|(n, file, raw)| Spec {
        file,
        source: Source::SourceCompatibility,
        raw,
        want: Some(Want::AtLeast(n)),
    })
}

/// What an explicit Android Gradle plugin version asks of the JDK.
fn agp_spec(dir: &Path) -> Option<Spec> {
    static AGP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?:com\.android\.tools\.build:gradle:|id\s*\(?\s*["']com\.android\.(?:application|library)["']\s*\)?\s+version\s+["'])(\d+)((?:\.\d+)*)"#,
        )
        .expect("regex")
    });
    let mut best: Option<(u32, PathBuf, String)> = None;
    for base in [dir.to_path_buf(), dir.join("android")] {
        for name in GRADLE_FILES {
            let file = base.join(name);
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            for c in AGP.captures_iter(&code_of(&text)) {
                if let Ok(n) = c[1].parse::<u32>()
                    && best.as_ref().is_none_or(|(max, ..)| n > *max)
                {
                    best = Some((n, file.clone(), format!("{n}{}", &c[2])));
                }
            }
        }
    }
    let (major, file, raw) = best?;
    let line = match major {
        0..=6 => return None,
        7 => 11,
        _ => 17,
    };
    Some(Spec {
        file,
        source: Source::Agp,
        raw,
        want: Some(Want::AtLeast(line)),
    })
}

/// 17 for a `package.json` with `react-native` 0.73 or newer.
fn react_native_spec(dir: &Path) -> Option<Spec> {
    let file = dir.join("package.json");
    let pkg: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).ok()?).ok()?;
    let raw = ["dependencies", "devDependencies"]
        .iter()
        .find_map(|k| pkg.get(k)?.get("react-native")?.as_str())?
        .to_string();
    let mut parts = raw
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    (major > 0 || minor >= 73).then_some(Spec {
        file,
        source: Source::ReactNative,
        raw,
        want: Some(Want::AtLeast(17)),
    })
}

/// The want that asks for more.
fn stronger(a: Option<Spec>, b: Option<Spec>) -> Option<Spec> {
    match (a, b) {
        (Some(a), Some(b)) => match (a.want, b.want) {
            (Some(x), Some(y)) if y.line() > x.line() => Some(b),
            _ => Some(a),
        },
        (a, b) => a.or(b),
    }
}

/// The spec of `dir`: its version files, its Gradle files, the version files
/// of a parent and, last, what is only inferred.
pub fn detect(dir: &Path) -> Option<Spec> {
    if let Some(s) = version_file(dir) {
        return Some(s);
    }
    let inferred = stronger(agp_spec(dir), react_native_spec(dir));
    if let Some(declared) = gradle_spec(dir) {
        // "11 or newer" with a plugin or a react-native that asks 17 means 17.
        return match declared.want {
            Some(Want::AtLeast(_)) => stronger(Some(declared), inferred),
            _ => Some(declared),
        };
    }
    let mut at = dir.parent();
    while let Some(d) = at {
        if let Some(s) = version_file(d) {
            return Some(s);
        }
        at = d.parent();
    }
    inferred
}

/// A Gradle or Maven project at the root of the folder.
pub fn is_java_project(dir: &Path) -> bool {
    [
        "build.gradle",
        "build.gradle.kts",
        "settings.gradle",
        "settings.gradle.kts",
        "pom.xml",
    ]
    .iter()
    .any(|f| dir.join(f).is_file())
}

/// An Android build: an `android` folder with Gradle, or a `react-native`
/// app.
pub fn is_android(dir: &Path) -> bool {
    is_java_project(&dir.join("android"))
        || fs::read_to_string(dir.join("package.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .is_some_and(|p| {
                ["dependencies", "devDependencies"]
                    .iter()
                    .any(|k| p.get(k).and_then(|d| d.get("react-native")).is_some())
            })
}

/// The Gradle version of the wrapper (`9.4.1`), in the folder or `android\`.
pub fn gradle_version(dir: &Path) -> Option<String> {
    static DIST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"gradle-(\d+(?:\.\d+){0,2})(?:-[A-Za-z0-9-]+?)?-(?:bin|all)\.zip")
            .expect("regex")
    });
    [dir.to_path_buf(), dir.join("android")]
        .iter()
        .find_map(|base| {
            let text =
                fs::read_to_string(base.join(r"gradle\wrapper\gradle-wrapper.properties")).ok()?;
            let url = text
                .lines()
                .find(|l| l.trim_start().starts_with("distributionUrl"))?;
            Some(DIST.captures(url)?[1].to_string())
        })
}

/// The first Gradle that runs on each JDK since 17.
const RUNS_ON: [(u32, (u32, u32)); 11] = [
    (17, (7, 3)),
    (18, (7, 5)),
    (19, (7, 6)),
    (20, (8, 3)),
    (21, (8, 5)),
    (22, (8, 8)),
    (23, (8, 10)),
    (24, (8, 14)),
    (25, (9, 1)),
    (26, (9, 4)),
    (27, (9, 8)),
];

/// True when this Gradle is known not to run on JDK `java`. A JDK newer than
/// the table says nothing.
pub fn gradle_cannot_run_on(gradle: &str, java: u32) -> bool {
    let mut parts = gradle.split('.').map(|p| p.parse::<u32>().ok());
    let Some(Some(major)) = parts.next() else {
        return false;
    };
    let minor = parts.next().flatten().unwrap_or(0);
    if major >= 9 && java < 17 {
        return true;
    }
    RUNS_ON
        .iter()
        .any(|(j, min)| *j == java && (major, minor) < *min)
}

/// The installed JDK for a want: the active one when it fits, else the newest
/// that does.
pub fn resolve<'a>(
    want: Want,
    found: &'a Found,
    active: Option<&'a ToolInstall>,
) -> Option<&'a ToolInstall> {
    active
        .filter(|a| want.satisfied_by(&a.version))
        .or_else(|| {
            found
                .installs
                .iter()
                .filter(|i| want.satisfied_by(&i.version))
                .max_by_key(|i| i.version)
        })
}

/// `sdk.dir` of the `local.properties` of the folder or of its `android\`.
/// The value is never shown: it is only compared with `ANDROID_HOME`.
pub fn local_sdk_dir(dir: &Path) -> Option<PathBuf> {
    [dir.join("android"), dir.to_path_buf()]
        .iter()
        .find_map(|base| {
            let text = fs::read_to_string(base.join("local.properties")).ok()?;
            let raw = text.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == "sdk.dir").then(|| v.trim())
            })?;
            // A Java properties file escapes `\` and `:`.
            let mut out = String::new();
            let mut chars = raw.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    out.extend(chars.next());
                } else {
                    out.push(c);
                }
            }
            (!out.is_empty()).then(|| PathBuf::from(out))
        })
}

#[cfg(test)]
mod tests;

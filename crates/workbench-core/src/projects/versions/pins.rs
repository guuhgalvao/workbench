//! `.workbench.json`: the versions someone fixed for a folder. Optional, and
//! written only when asked, with the diff before and a backup.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::de::{MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::{Runtime, range_of, site_of};
use crate::error::Error;
use crate::layout::Layout;
use crate::php::discovery;
use crate::tools;
use crate::util::textdiff::{self, Hunk};
use crate::web::sites;
use crate::{Result, platform::winapi};

pub const PIN_FILE: &str = ".workbench.json";
/// A larger file is not read.
pub const PIN_LIMIT: u64 = 64 * 1024;
/// A longer value is not a version.
const VALUE_LIMIT: usize = 40;

/// The members of the file, in the order they are written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PinFile(Vec<(String, Value)>);

impl PinFile {
    pub fn get(&self, runtime: Runtime) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == runtime.key())
            .and_then(|(_, v)| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
    }

    fn set(&mut self, runtime: Runtime, value: Option<&str>) {
        let at = self.0.iter().position(|(k, _)| k == runtime.key());
        match (at, value) {
            (Some(i), Some(v)) => self.0[i].1 = Value::String(v.to_string()),
            (Some(i), None) => {
                self.0.remove(i);
            }
            (None, Some(v)) => self
                .0
                .push((runtime.key().to_string(), Value::String(v.to_string()))),
            (None, None) => {}
        }
    }

    /// `None` when the text is not a pin file: not an object, or a known key
    /// that is not a short text. Unknown keys are kept and ignored.
    pub fn parse(text: &str) -> Option<PinFile> {
        let file: PinFile = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let known_are_texts = file.0.iter().all(|(k, v)| {
            !Runtime::ALL.iter().any(|r| r.key() == k)
                || v.as_str().is_some_and(|s| s.len() <= VALUE_LIMIT)
        });
        known_are_texts.then_some(file)
    }

    fn text(&self) -> String {
        crate::util::jsonfmt::to_text(self).expect("a pin file always serializes")
    }
}

impl<'de> Deserialize<'de> for PinFile {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Members;
        impl<'de> Visitor<'de> for Members {
            type Value = PinFile;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<PinFile, A::Error> {
                let mut out: Vec<(String, Value)> = Vec::new();
                while let Some((k, v)) = map.next_entry::<String, Value>()? {
                    // A key written twice keeps its first place and last value.
                    match out.iter_mut().find(|(key, _)| *key == k) {
                        Some(old) => old.1 = v,
                        None => out.push((k, v)),
                    }
                }
                Ok(PinFile(out))
            }
        }
        d.deserialize_map(Members)
    }
}

impl Serialize for PinFile {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

/// The text of the file of `dir`: `None` without one, `Err` when it cannot be
/// used.
fn text_of(dir: &Path) -> Option<std::result::Result<String, ()>> {
    let file = dir.join(PIN_FILE);
    let handle = fs::File::open(&file).ok()?;
    if !handle.metadata().is_ok_and(|m| m.is_file()) {
        return None;
    }
    let mut text = String::new();
    let read = handle.take(PIN_LIMIT + 1).read_to_string(&mut text);
    Some(match read {
        Ok(n) if n as u64 <= PIN_LIMIT => Ok(text),
        _ => Err(()),
    })
}

/// The file of `dir` itself.
pub fn read_pins(dir: &Path) -> Option<std::result::Result<PinFile, ()>> {
    Some(text_of(dir)?.and_then(|t| PinFile::parse(&t).ok_or(())))
}

/// The value `dir` itself fixes (its file and the text).
pub(in crate::projects) fn pin_at(dir: &Path, runtime: Runtime) -> Option<(PathBuf, String)> {
    let pins = read_pins(dir)?.ok()?;
    let value = pins.get(runtime)?.to_string();
    Some((dir.join(PIN_FILE), value))
}

/// The value fixed in `dir` or in the closest parent that has one.
pub fn pin_of(dir: &Path, runtime: Runtime) -> Option<(PathBuf, String)> {
    dir.ancestors().find_map(|d| pin_at(d, runtime))
}

/// The files of `dir` and its parents that cannot be used.
pub(super) fn invalid_files(dir: &Path) -> Vec<PathBuf> {
    dir.ancestors()
        .filter(|d| matches!(read_pins(d), Some(Err(()))))
        .map(|d| d.join(PIN_FILE))
        .collect()
}

/// A change of the file of one folder, before it is written.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinPlan {
    pub file: PathBuf,
    pub exists: bool,
    pub noop: bool,
    pub diff: Vec<Hunk>,
    #[serde(skip)]
    pub before: Option<String>,
    pub after: String,
}

fn refuse(dir: &Path, message: impl Into<String>) -> Error {
    Error::Site {
        name: dir.display().to_string(),
        message: message.into(),
    }
}

/// Only a version that is installed can be fixed.
fn check_installed(layout: &Layout, dir: &Path, runtime: Runtime, value: &str) -> Result<()> {
    let plain = !value.is_empty()
        && value.len() <= VALUE_LIMIT
        && value.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !plain {
        return Err(refuse(
            dir,
            format!(
                "{value:?} is not a {} version (8.3, 22.1.0)",
                runtime.label()
            ),
        ));
    }
    let installed = match runtime.tool() {
        None => {
            let range = range_of(runtime, value);
            discovery::discover(layout)?.installs.iter().any(|i| {
                range.as_ref().is_some_and(|r| {
                    crate::util::semver::Version::parse(&i.build.version.release_str())
                        .is_some_and(|v| r.test(&v))
                }) && i.build.is_supported()
            })
        }
        Some(tool) => tools::discover(layout, tool)?
            .installs
            .iter()
            .any(|i| i.version.matches(value)),
    };
    if installed {
        Ok(())
    } else {
        Err(refuse(
            dir,
            format!(
                "{} {value} is not installed: {}",
                runtime.label(),
                runtime.install_command(value)
            ),
        ))
    }
}

/// The plan to fix (`Some`) or free (`None`) versions in the file of `dir`.
pub fn plan_pin(
    layout: &Layout,
    dir: &Path,
    changes: &BTreeMap<Runtime, Option<String>>,
) -> Result<PinPlan> {
    if !dir.is_dir() {
        return Err(refuse(dir, "is not a folder"));
    }
    if matches!(changes.get(&Runtime::Php), Some(Some(_))) {
        let all = sites::list(layout).unwrap_or_default();
        if let Some(s) = site_of(&all, dir) {
            return Err(refuse(
                dir,
                format!(
                    "the PHP of a site is chosen in its settings: wb site set {} --php <x.y> --apply",
                    s.name
                ),
            ));
        }
    }
    let file = dir.join(PIN_FILE);
    let before = match text_of(dir) {
        None => None,
        Some(Ok(t)) => Some(t),
        Some(Err(())) => return Err(refuse(dir, format!("{PIN_FILE} is too large"))),
    };
    let mut pins = match &before {
        None => PinFile::default(),
        Some(t) => PinFile::parse(t)
            .ok_or_else(|| refuse(dir, format!("{PIN_FILE} is not valid: fix it by hand")))?,
    };
    let original = pins.clone();
    for (runtime, value) in changes {
        let value = value.as_deref().map(str::trim);
        if let Some(v) = value {
            check_installed(layout, dir, *runtime, v)?;
        }
        pins.set(*runtime, value);
    }
    let noop = pins == original;
    let after = match &before {
        Some(t) if noop => t.clone(),
        _ => pins.text(),
    };
    let old = before.clone().unwrap_or_default();
    Ok(PinPlan {
        file,
        exists: before.is_some(),
        noop,
        diff: textdiff::hunks(&old.replace("\r\n", "\n"), &after, 3),
        before,
        after,
    })
}

/// Writes the plan; the file there was before goes to
/// `data\backup\<ts>-workbench-json`. Returns that folder.
pub fn apply_pin(layout: &Layout, plan: &PinPlan) -> Result<Option<PathBuf>> {
    let dir = plan.file.parent().unwrap_or(&plan.file).to_path_buf();
    if plan.noop {
        return Ok(None);
    }
    let now = match text_of(&dir) {
        None => None,
        Some(r) => Some(r.map_err(|()| refuse(&dir, format!("{PIN_FILE} changed: try again")))?),
    };
    if now != plan.before {
        return Err(refuse(&dir, format!("{PIN_FILE} changed: try again")));
    }
    let backup = match &plan.before {
        None => None,
        Some(old) => {
            let folder = layout
                .backup_dir()
                .join(format!("{}-workbench-json", winapi::local_timestamp()));
            fs::create_dir_all(&folder).map_err(|e| Error::io(&folder, e))?;
            let copy = folder.join(PIN_FILE);
            fs::write(&copy, old).map_err(|e| Error::io(&copy, e))?;
            let info = serde_json::json!({ "file": plan.file }).to_string();
            let record = folder.join("info.json");
            fs::write(&record, info).map_err(|e| Error::io(&record, e))?;
            Some(folder)
        }
    };
    crate::install::download::write_replace(&plan.file, plan.after.as_bytes())?;
    Ok(backup)
}

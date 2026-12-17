//! The installed versions of a tool, the active one and the switch.

use super::*;

// ------------------------------------------------------------------ installs

/// An installed version.
#[derive(Debug, Clone, Serialize)]
pub struct ToolInstall {
    pub tool: Tool,
    pub dir: PathBuf,
    pub name: String,
    pub version: Version,
    pub check: BuildCheck,
}

impl ToolInstall {
    pub fn exe(&self) -> PathBuf {
        self.dir.join(self.tool.exe())
    }
}

/// Everything found in `bin\<tool>`.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub tool: Tool,
    /// Newest first.
    pub installs: Vec<ToolInstall>,
    pub ignored: Vec<Ignored>,
}

impl Found {
    pub fn find_by_dir(&self, dir: &Path) -> Option<&ToolInstall> {
        let want = pathvar::normalize(&dir.to_string_lossy());
        self.installs
            .iter()
            .find(|i| pathvar::normalize(&i.dir.to_string_lossy()) == want)
    }

    fn not_found(&self, q: &str) -> Error {
        Error::ToolVersionNotFound {
            tool: self.tool.label(),
            query: q.to_string(),
            available: self
                .installs
                .iter()
                .map(|i| i.version.to_string())
                .collect(),
        }
    }

    /// An exact folder name, or the newest version matching `24`, `24.22`
    /// or `24.22.3`.
    pub fn resolve(&self, query: &str) -> Result<&ToolInstall> {
        let q = query.trim();
        self.installs
            .iter()
            .find(|i| i.name.eq_ignore_ascii_case(q))
            .or_else(|| self.installs.iter().find(|i| exact(&i.version, q)))
            .or_else(|| self.installs.iter().find(|i| i.version.matches(q)))
            .ok_or_else(|| self.not_found(q))
    }

    /// Like [`Found::resolve`], but several matches are an error.
    pub fn resolve_one(&self, query: &str) -> Result<&ToolInstall> {
        let q = query.trim();
        if let Some(i) = self
            .installs
            .iter()
            .find(|i| i.name.eq_ignore_ascii_case(q))
        {
            return Ok(i);
        }
        if let Some(i) = self.installs.iter().find(|i| exact(&i.version, q)) {
            return Ok(i);
        }
        let m: Vec<&ToolInstall> = self
            .installs
            .iter()
            .filter(|i| i.version.matches(q))
            .collect();
        match m[..] {
            [one] => Ok(one),
            [] => Err(self.not_found(q)),
            _ => Err(Error::AmbiguousVersion {
                query: q.to_string(),
                candidates: m.iter().map(|i| i.name.clone()).collect(),
            }),
        }
    }
}

/// `8.4.13` names 8.4.13 itself, not 8.4.13.1 (a full version wins over
/// a prefix).
pub(super) fn exact(v: &Version, q: &str) -> bool {
    let q = q.trim();
    v.to_string() == q.strip_prefix(['v', 'V']).unwrap_or(q)
}

const LINK_NAMES: [&str; 2] = ["current", "current.new"];

/// Scans `bin\<tool>`. A missing folder gives an empty result.
pub fn discover(layout: &Layout, tool: Tool) -> Result<Found> {
    let dir = tool.dir(layout);
    let mut out = Found {
        tool,
        installs: Vec::new(),
        ignored: Vec::new(),
    };
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(Error::io(&dir, e)),
    };
    for entry in rd {
        let entry = entry.map_err(|e| Error::io(&dir, e))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if LINK_NAMES.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| Error::io(&path, e))?;
        if !meta.is_dir() {
            continue;
        }
        let ignore = |reason: &str| Ignored {
            name: name.clone(),
            reason: reason.to_string(),
        };
        if crate::platform::junction::is_reparse_point(&path) {
            out.ignored.push(ignore("link, not a version folder"));
            continue;
        }
        let spec = tool.spec();
        let Some(version) = tool.parse_folder(&name) else {
            out.ignored.push(ignore(&format!(
                "name does not follow {}<version>{}",
                spec.prefix, spec.suffix
            )));
            continue;
        };
        let exe = path.join(tool.exe());
        if !exe.is_file() {
            out.ignored
                .push(ignore(&format!("{} not found", tool.exe())));
            continue;
        }
        // pnpm.exe and mailpit.exe have no reliable version resource.
        let check = if spec.version_resource {
            match winapi::file_version(&exe)? {
                None => BuildCheck::NoVersionResource,
                Some(found) => match version_resource_mismatch(&version, found) {
                    None => BuildCheck::Ok,
                    Some(found) => BuildCheck::VersionMismatch { found },
                },
            }
        } else {
            BuildCheck::Ok
        };
        out.installs.push(ToolInstall {
            tool,
            dir: path,
            name,
            version,
            check,
        });
    }
    out.installs
        .sort_by(|a, b| b.version.cmp(&a.version).then(a.name.cmp(&b.name)));
    out.ignored.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// `None` when the version resource `found` names `v`, else what it says.
/// The fourth number is compared only when the resource has one (MySQL).
pub(crate) fn version_resource_mismatch(
    v: &Version,
    (a, b, c, d): (u16, u16, u16, u16),
) -> Option<String> {
    let same = (u32::from(a), u32::from(b), u32::from(c)) == (v.major, v.minor, v.patch)
        && (d == 0 || u32::from(d) == v.update);
    if same {
        None
    } else if d == 0 {
        Some(format!("{a}.{b}.{c}"))
    } else {
        Some(format!("{a}.{b}.{c}.{d}"))
    }
}

/// What `bin\<tool>\current` points to.
pub type ToolActive = Active<ToolInstall>;

/// The active version, read from the junction target.
pub fn active(layout: &Layout, found: &Found) -> Result<ToolActive> {
    current::active(&found.tool.current_link(layout), |t| {
        found.find_by_dir(t).cloned()
    })
}

pub(super) fn is_active(layout: &Layout, found: &Found, name: &str) -> Result<bool> {
    Ok(active(layout, found)?
        .install()
        .is_some_and(|i| i.name.eq_ignore_ascii_case(name)))
}

/// Result of [`use_version`].
#[derive(Debug, Clone, Serialize)]
pub struct Used {
    pub install: ToolInstall,
    pub switch: Switch,
}

/// Resolves `query` and points `bin\<tool>\current` at it. Touches only the
/// junction, never the registry.
pub fn use_version(layout: &Layout, tool: Tool, query: &str) -> Result<Used> {
    let found = discover(layout, tool)?;
    let install = found.resolve(query)?.clone();
    let switch = current::switch(&tool.current_link(layout), &install.dir)?;
    tool.spec().hooks.after_change(layout)?;
    Ok(Used { install, switch })
}

//! The `.env` of a project: the database keys, with a masked diff and a
//! backup before writing.

use super::*;

// ------------------------------------------------------------------ .env

/// The `.env` of a project.
pub fn env_path(project: &Path) -> PathBuf {
    project.join(".env")
}

/// The value of `key` in the text of a `.env` (quotes removed).
pub fn env_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.trim_start();
        let rest = l.strip_prefix(key)?.trim_start();
        let v = rest.strip_prefix('=')?.trim();
        let v = v
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(v);
        Some(v.to_string())
    })
}

/// `text` with `keys` set: a line `KEY=…` is replaced in place (the first
/// one; a commented `# KEY=` too, uncommented), the missing ones are added
/// after the last `DB_` line, or at the end.
pub fn set_env_keys(text: &str, keys: &[(String, String)]) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut missing = Vec::new();
    for (k, v) in keys {
        let line = format!("{k}={v}");
        let pos = lines.iter().position(|l| {
            let t = l.trim_start();
            t.strip_prefix(k.as_str())
                .is_some_and(|r| r.trim_start().starts_with('='))
        });
        let pos = pos.or_else(|| {
            lines.iter().position(|l| {
                let t = l.trim_start().trim_start_matches('#').trim_start();
                l.trim_start().starts_with('#')
                    && t.strip_prefix(k.as_str())
                        .is_some_and(|r| r.trim_start().starts_with('='))
            })
        });
        match pos {
            Some(i) => lines[i] = line,
            None => missing.push(line),
        }
    }
    if !missing.is_empty() {
        let at = lines
            .iter()
            .rposition(|l| l.trim_start().starts_with("DB_"))
            .map(|i| i + 1)
            .unwrap_or(lines.len());
        for (n, l) in missing.into_iter().enumerate() {
            lines.insert(at + n, l);
        }
    }
    let mut out = lines.join(eol);
    if text.is_empty() || text.ends_with('\n') {
        out.push_str(eol);
    }
    out
}

/// The text with the value of `DB_PASSWORD` (and `*_PASSWORD`, `*_SECRET`,
/// `*_KEY`) masked, for a diff on the screen.
pub fn mask_env(text: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let t = l.trim_start();
        if let Some((k, v)) = t.split_once('=') {
            let k = k.trim();
            let secret = k.ends_with("PASSWORD")
                || k.ends_with("SECRET")
                || k.ends_with("_KEY")
                || k == "APP_KEY"
                || k.ends_with("TOKEN");
            if secret && !t.starts_with('#') && !v.trim().is_empty() {
                out.push(format!("{k}=********"));
                continue;
            }
        }
        out.push(l.to_string());
    }
    let mut s = out.join(eol);
    if text.ends_with('\n') {
        s.push_str(eol);
    }
    s
}

/// What [`apply_env`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvPlan {
    pub path: PathBuf,
    pub exists: bool,
    /// The diff, with every secret masked.
    pub hunks: Vec<Hunk>,
    #[serde(skip)]
    before: String,
    #[serde(skip)]
    after: String,
}

impl EnvPlan {
    pub fn is_noop(&self) -> bool {
        self.before == self.after
    }
}

/// Plans writing `keys` into the `.env` of `project`. Without a `.env`,
/// the new one starts from its `.env.example` (when there is one).
pub fn plan_env(project: &Path, keys: &[(String, String)]) -> Result<EnvPlan> {
    let path = env_path(project);
    let (exists, before) = match fs::read_to_string(&path) {
        Ok(t) => (true, t),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (
            false,
            fs::read_to_string(project.join(".env.example")).unwrap_or_default(),
        ),
        Err(e) => return Err(Error::io(&path, e)),
    };
    let after = set_env_keys(&before, keys);
    let hunks = textdiff::hunks(&mask_env(&before), &mask_env(&after), 2);
    Ok(EnvPlan {
        path,
        exists,
        hunks,
        before: if exists { before } else { String::new() },
        after,
    })
}

/// Writes the `.env`, after copying the old one to
/// `data\backup\<ts>-env\<project>.env`. Refused when the file changed
/// since the plan.
pub fn apply_env(layout: &Layout, plan: &EnvPlan) -> Result<Option<PathBuf>> {
    let now = match fs::read_to_string(&plan.path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Error::io(&plan.path, e)),
    };
    if now != plan.before {
        return Err(Error::Service {
            name: ".env".into(),
            message: format!(
                "{} changed since the diff was shown; nothing written",
                plan.path.display()
            ),
        });
    }
    let backup = if plan.exists {
        let dir = layout.new_backup_dir("env");
        fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        let project = plan
            .path
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into());
        let to = dir.join(format!("{project}.env"));
        fs::copy(&plan.path, &to).map_err(|e| Error::io(&to, e))?;
        Some(to)
    } else {
        None
    };
    crate::install::download::write_replace(&plan.path, plan.after.as_bytes())?;
    Ok(backup)
}

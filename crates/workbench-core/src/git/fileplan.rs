//! A change of one text file of the user, shown before it is made.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::GitEnv;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::util::textdiff::{self, Hunk};

/// What a write to a file of the user will do. Only the masked `hunks` leave
/// this crate: the texts stay in it and are written as they are.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePlan {
    pub path: PathBuf,
    pub exists: bool,
    /// The new text differs from the current one.
    pub changed: bool,
    /// The diff, with the secrets masked.
    pub hunks: Vec<Hunk>,
    /// SHA-256 of the file as read (none when it does not exist): the apply
    /// refuses when the file is not the one that was shown.
    pub current_hash: Option<String>,
    /// `data\backup\<ts>-<what>`, made when the file is replaced.
    pub backup: PathBuf,
    #[serde(skip)]
    new: String,
}

pub(super) fn hash(bytes: &[u8]) -> String {
    crate::util::hex(&Sha256::digest(bytes))
}

impl FilePlan {
    pub(super) fn build(
        layout: &Layout,
        path: &Path,
        current: Option<String>,
        new: String,
        what: &str,
        masked: bool,
    ) -> Self {
        let old_text = current.clone().unwrap_or_default();
        let (a, b) = if masked {
            (super::mask(&old_text), super::mask(&new))
        } else {
            (old_text.clone(), new.clone())
        };
        Self {
            path: path.to_path_buf(),
            exists: current.is_some(),
            changed: old_text != new,
            hunks: textdiff::hunks(&a, &b, 3),
            current_hash: current.as_deref().map(|c| hash(c.as_bytes())),
            backup: layout.new_backup_dir(what),
            new,
        }
    }

    /// Writes the new text: the backup of the file first, and only when the
    /// file is still the one that was planned. Returns the backup file.
    pub fn apply(&self, env: &GitEnv) -> Result<Option<PathBuf>> {
        if !self.changed {
            return Ok(None);
        }
        env.guard(&self.path)?;
        let now = match fs::read(&self.path) {
            Ok(b) => Some(hash(&b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io(&self.path, e)),
        };
        if now != self.current_hash {
            return Err(Error::BadData {
                what: self.path.display().to_string(),
                message: "the file changed after the plan; plan again".into(),
            });
        }
        let mut backed = None;
        if self.exists {
            fs::create_dir_all(&self.backup).map_err(|e| Error::io(&self.backup, e))?;
            let name = self.path.file_name().unwrap_or_default();
            let to = self.backup.join(name);
            fs::copy(&self.path, &to).map_err(|e| Error::io(&to, e))?;
            backed = Some(to);
        }
        crate::install::download::write_replace(&self.path, self.new.as_bytes())?;
        Ok(backed)
    }
}

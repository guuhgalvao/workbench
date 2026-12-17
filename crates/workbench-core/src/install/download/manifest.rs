//! `data\downloads\manifest.json`: the hash of each file downloaded.

use super::*;

// ------------------------------------------------------------------ manifest

/// One file of `data\downloads\manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    /// `releases.json`, `spdx`, or "computed on first download (no published checksum)".
    pub source: String,
    pub recorded_at: String,
}

/// `data\downloads\manifest.json` (schema 1, written by phase 1 too).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    #[serde(default)]
    pub files: BTreeMap<String, ManifestEntry>,
}

/// Source label of a hash computed on the first download.
pub const TOFU_SOURCE: &str = "computed on first download (no published checksum)";

impl Manifest {
    pub fn load(layout: &Layout) -> Result<Manifest> {
        let path = layout.manifest_path();
        match fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}'))
                .map_err(|e| Error::Json { path, source: e }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Manifest {
                schema_version: 1,
                files: BTreeMap::new(),
            }),
            Err(e) => Err(Error::io(&path, e)),
        }
    }

    /// Key of a file: its path relative to `data\downloads`, with `/`.
    pub fn key(layout: &Layout, path: &Path) -> String {
        let base = layout.downloads_dir();
        path.strip_prefix(&base)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub fn get(&self, layout: &Layout, path: &Path) -> Option<&ManifestEntry> {
        self.files.get(&Self::key(layout, path))
    }
}

/// Reads, changes and writes the manifest under its lock.
pub fn update_manifest(layout: &Layout, f: impl FnOnce(&mut Manifest)) -> Result<()> {
    let path = layout.manifest_path();
    let _lock = lock(
        &path.with_extension("json.lock"),
        "the download manifest",
        Duration::from_secs(10),
    )?;
    let mut m = Manifest::load(layout)?;
    f(&mut m);
    let json = serde_json::to_string_pretty(&m).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    write_replace(&path, json.as_bytes())
}

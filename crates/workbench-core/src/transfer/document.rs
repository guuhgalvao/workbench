//! The file: what `wb export` writes and `wb import` reads.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::php::profile::OrderedMap;
use crate::web::sites::SitesFile;

pub const FORMAT: &str = "workbench-settings";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Document {
    pub format: String,
    pub version: u32,
    pub exported_by: String,
    pub exported_at: String,
    /// By [`crate::setup::Item::key`].
    pub tools: BTreeMap<String, ToolVersions>,
    pub php: PhpPart,
    pub sites: SitesFile,
    /// `data\settings.json` without `schemaVersion`: only what differs from
    /// the defaults.
    pub app: serde_json::Map<String, serde_json::Value>,
    pub integration: Integration,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolVersions {
    pub versions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhpPart {
    pub profile: ProfilePart,
    /// By line (`8.3`): the build folder is of each PC.
    pub overrides: BTreeMap<String, OverridePart>,
}

/// The part of `profile.json` that travels. The paths, the base and the
/// download addresses are of each Workbench.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfilePart {
    pub extensions: Vec<String>,
    pub pecl: Vec<PeclPart>,
    pub settings: OrderedMap,
    pub comment_out: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeclPart {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverridePart {
    pub extensions: BTreeMap<String, bool>,
    pub settings: OrderedMap,
}

/// What the Workbench of the file had integrated: importing only offers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Integration {
    pub user_path: bool,
    pub autostart: bool,
    /// `powershell`, `pwsh`.
    pub shell_hook: Vec<String>,
}

/// Something of the Workbench that the file does not carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    /// `nginx-extra`, `site-outside`, `path-outside`, `profile-setting`,
    /// `secrets`.
    pub kind: String,
    #[serde(default)]
    pub count: usize,
}

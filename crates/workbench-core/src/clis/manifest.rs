//! The manifest of a CLI: a JSON file embedded in the core, never read from
//! the disk (phase 25). Only Workbench writes them; a manifest is data, with
//! no code to run.

use serde::Deserialize;

/// One CLI: managed by Workbench (it installs it) or only detected.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cli {
    /// `gh`, `aws`: the key of the CLI (`bin\<id>`, `data\downloads\<id>`).
    pub id: String,
    /// `GitHub CLI`.
    pub label: String,
    /// The files to look for in the PATH (`aws.exe`, `gcloud.cmd`).
    pub names: Vec<String>,
    /// The official page (the install instructions of a detected one).
    pub link: String,
    /// How Workbench installs it; `None`: only detected.
    #[serde(default)]
    pub managed: Option<Managed>,
    /// How the version of a copy found in the PATH is read.
    #[serde(default)]
    pub version: Option<VersionHow>,
    /// The account connected to it (only the identity is shown).
    #[serde(default)]
    pub account: Option<Account>,
    /// Where the newest version of a CLI only detected is read, on request
    /// (the official source of the vendor).
    #[serde(default)]
    pub latest: Option<Latest>,
}

/// The newest version of a CLI only detected (each URL is checked against
/// `ORIGINS`).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Latest {
    /// The newest tag of a GitHub repository in a major line (`aws/aws-cli`,
    /// the tags `2.*`).
    #[serde(rename_all = "camelCase")]
    GithubTags { repo: String, major: u32 },
    /// The latest release of a GitHub repository (`azure-cli-2.94.1`).
    #[serde(rename_all = "camelCase")]
    GithubRelease { repo: String, tag_prefix: String },
    /// A field of a JSON document (`/version`): the `latest` of a package on
    /// the npm registry, the components file of the Google Cloud CLI.
    #[serde(rename_all = "camelCase")]
    Json { url: String, pointer: String },
}

impl Cli {
    /// The variables of the manifest, for every run of the CLI itself (the
    /// version, the account): `GH_NO_UPDATE_NOTIFIER`, `FLY_NO_UPDATE_CHECK`.
    pub fn run_env(&self) -> &[(String, String)] {
        self.managed.as_ref().map_or(&[], |m| m.env.as_slice())
    }
}

/// A CLI Workbench installs: one version, in `bin\<id>\<id>-<v>-win-x64`,
/// with the `current` junction.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Managed {
    pub source: Source,
    /// The executable, in the folder of the PATH entry (`gh.exe`).
    pub exe: String,
    /// The folder of the version that goes in the PATH (`bin`): the entry is
    /// `bin\<id>\current\<inner>`. None: `bin\<id>\current`.
    #[serde(default)]
    pub inner: Option<String>,
    /// The zip has one top folder, dropped on extraction.
    #[serde(default)]
    pub strip_top: bool,
    /// Hard links to the executable made at install (`fly.exe`).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// The Authenticode publisher (any of these, contained in the subject).
    /// Empty: the executable may be unsigned.
    #[serde(default)]
    pub signer: Vec<String>,
    /// Records the SHA-256 of the executable: a CLI that updates itself is
    /// found by the Diagnosis (`cli-modified`).
    #[serde(default)]
    pub seal: bool,
    /// The arguments that print the version (`--version`), and the pattern
    /// of it (the first group); checked after the install.
    pub check: Run,
    /// Variables of the user environment, only with it installed.
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Variables only for the version check of the install, never written
    /// anywhere: a CLI that writes its configuration or sends data on every
    /// command (flyctl) runs against `{tmp}` (`tmp\clis\<id>`).
    #[serde(default)]
    pub check_env: Vec<(String, String)>,
}

/// Where the versions come from (each URL is checked against `ORIGINS`).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Source {
    /// The releases of a GitHub repository; each asset checked by its
    /// `digest` (SHA-256).
    #[serde(rename_all = "camelCase")]
    Github {
        /// `cli/cli`.
        repo: String,
        /// `v` in `v2.81.0`.
        #[serde(default)]
        tag_prefix: String,
        /// `gh_{v}_windows_amd64.zip`.
        asset: String,
    },
    /// A text file with the newest version (`stable.txt`), one per minor line
    /// (`stable-1.{minor}.txt`), and a `.sha256` file next to each file.
    #[serde(rename_all = "camelCase")]
    StableTxt {
        /// `https://dl.k8s.io/release`.
        base: String,
        /// How many minor lines before the newest are offered.
        lines: u32,
        /// `v{v}/bin/windows/amd64/kubectl.exe`, under `base`.
        file: String,
    },
}

/// How the version of a copy found in the PATH is read. Nothing runs when it
/// can be read from a file.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum VersionHow {
    /// The version resource of the executable found.
    FileVersion,
    /// The first line of a file, relative to the folder found (`..\VERSION`).
    File { path: String },
    /// A folder named `<prefix><version>.dist-info` in `dir` (Python).
    #[serde(rename_all = "camelCase")]
    DistInfo { dir: String, prefix: String },
    /// `node_modules\<package>\package.json` next to the shim (npm, pnpm).
    Npm { package: String },
    /// A command that does not go to the network, with a time limit.
    Run(Run),
}

/// A command and the pattern of what it prints (the first group).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Run {
    pub args: Vec<String>,
    pub pattern: String,
}

/// The account connected to a CLI.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Account {
    pub args: Vec<String>,
    /// It asks a server: only run when the person asks.
    pub network: bool,
    pub parse: Parse,
}

/// How the identity is taken from the output; the rest is never kept.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Parse {
    /// The first line that is not empty.
    Line,
    /// A JSON pointer into the output (`/user/name`).
    Json { pointer: String },
    /// The rest of the first line that starts with `prefix`.
    After { prefix: String },
}

//! What each tool is ([`Tool`], [`ToolSpec`]) and what it does its own way
//! ([`Hooks`]).

use super::*;

/// A runtime or tool managed like PHP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Node,
    Pnpm,
    Mysql,
    Mailpit,
    Nginx,
    #[serde(rename = "postgresql")]
    Postgres,
    /// The Cloudflare Quick Tunnel client (phase 13).
    Cloudflared,
    /// Python (phase 14).
    Python,
    /// uv, the Python project tool (phase 14).
    Uv,
    /// Composer (phase 18), a loose `composer.phar` per version.
    Composer,
    /// Git for Windows (phase 18): the PortableGit, one version only.
    Git,
    /// Yarn (phase 19): the 1.x and the 2+, from the npm registry.
    Yarn,
    /// Bun (phase 19), from the GitHub releases.
    Bun,
    /// Deno (phase 19), from the GitHub releases.
    Deno,
    /// The Temurin JDK of Adoptium (phase 20).
    Java,
    /// The SQLite command-line tools (phase 21).
    Sqlite,
}

/// What a tool is: names, folders and the program checked in each version.
/// What it does differently when installing is in its [`Hooks`].
pub struct ToolSpec {
    /// `node`: the folder in `bin`, `data\downloads` and the catalog cache.
    pub key: &'static str,
    /// `Node` (in messages).
    pub label: &'static str,
    /// The program of a version folder, relative to it (`node.exe`).
    pub exe: &'static str,
    /// Folder name: `prefix` + version + `suffix` (`node-v` … `-win-x64`).
    pub prefix: &'static str,
    pub suffix: &'static str,
    /// Versions with a fourth number (MySQL `8.4.13.1`).
    pub four_numbers: bool,
    /// Versions with two numbers (PostgreSQL `18.7`).
    pub two_numbers: bool,
    /// The zip has a top folder, dropped on extraction.
    pub strip_root: bool,
    /// The program has a version resource that must match the folder.
    pub version_resource: bool,
    /// A version line is `major.minor` (Nginx 1.30), not the major alone:
    /// an update stays in it.
    pub minor_lines: bool,
    pub(crate) hooks: &'static dyn Hooks,
}

/// What differs between tools when installing and updating.
pub(crate) trait Hooks: Sync {
    fn load_catalog(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        refresh: Refresh,
    ) -> Result<ToolCatalog>;

    /// The release can be verified before anything is downloaded (a
    /// `digest`, an MD5): without it, it is not installable.
    fn verifiable(&self, _r: &ToolRelease) -> bool {
        true
    }

    /// The checksum the zip must match, and where it came from.
    fn expect(
        &self,
        layout: &Layout,
        fetcher: &dyn Fetcher,
        r: &ToolRelease,
    ) -> Result<(Expect, String)>;

    /// Where the zip is downloaded from (MySQL: the current folder or the
    /// archives of the CDN, found by [`Hooks::expect`]).
    fn download_url(
        &self,
        _layout: &Layout,
        _fetcher: &dyn Fetcher,
        r: &ToolRelease,
    ) -> Result<String> {
        Ok(r.url.clone())
    }

    /// An entry of the zip (relative to the version folder) that is not
    /// extracted.
    fn skip_entry(&self, _rel: &Path) -> bool {
        false
    }

    /// After the extraction, before the checks.
    fn arrange(&self, _r: &ToolRelease, _staging: &Path) -> Result<()> {
        Ok(())
    }

    /// The extracted version works (version resource, `-v`).
    fn check_build(&self, ins: &ToolInstaller<'_>, r: &ToolRelease, dir: &Path) -> Result<()>;

    /// Writes the own configuration of the version; `carry` is the folder of
    /// the version it updates, when [`Hooks::carries_config`].
    fn configure(
        &self,
        _ins: &ToolInstaller<'_>,
        _staging: &Path,
        _carry: Option<&Path>,
    ) -> Result<()> {
        Ok(())
    }

    /// The last checks in staging, after [`Hooks::configure`].
    fn validate(&self, _ins: &ToolInstaller<'_>, _r: &ToolRelease, _staging: &Path) -> Result<()> {
        Ok(())
    }

    /// The checks in the final folder: the version printed and an extra
    /// version (npm).
    fn check_final(
        &self,
        ins: &ToolInstaller<'_>,
        r: &ToolRelease,
        dir: &Path,
    ) -> Result<(String, Option<String>)>;

    /// An update carries the own configuration of the old version.
    fn carries_config(&self) -> bool {
        false
    }

    /// Global packages of a version, listed by an update (they are not carried).
    fn globals(&self, _dir: &Path) -> Vec<String> {
        Vec::new()
    }

    /// The download is the program itself, not a zip (cloudflared): it is
    /// copied into the version folder as [`ToolSpec::exe`].
    fn single_file(&self) -> bool {
        false
    }

    /// After a version was installed, removed or made active (Python: the
    /// line junctions and the PEP 514 keys).
    fn after_change(&self, _layout: &Layout) -> Result<()> {
        Ok(())
    }

    /// Only one version of the tool may be installed (Git): a second
    /// `install` is refused, and an update replaces the version.
    fn single_version(&self) -> bool {
        false
    }

    /// Unpacks the download into `staging` itself (Git: the self-extracting
    /// 7-Zip, run after its signature is checked). `Ok(true)` when it did.
    fn extract(
        &self,
        _ins: &ToolInstaller<'_>,
        _downloaded: &Path,
        _staging: &Path,
    ) -> Result<bool> {
        Ok(false)
    }

    /// The processes running from a version folder that keep it from being
    /// removed (Java: a Gradle daemon). `last`: it is the only version, so
    /// also what only the active one runs (the Mailpit service, a tunnel).
    fn running(&self, _dir: &Path, _last: bool) -> Vec<u32> {
        Vec::new()
    }

    /// What to do about [`Hooks::running`], for the error.
    fn in_use_hint(&self) -> &'static str {
        "close them first"
    }

    /// A version the catalog does not list but the source serves (Composer:
    /// any `x.y.z`): its release for an exact `query`.
    fn fallback_release(&self, _query: &str) -> Option<ToolRelease> {
        None
    }
}

impl Tool {
    /// Every tool, in the order of the screens.
    pub const ALL: [Tool; 16] = [
        Tool::Node,
        Tool::Pnpm,
        Tool::Yarn,
        Tool::Bun,
        Tool::Deno,
        Tool::Python,
        Tool::Uv,
        Tool::Java,
        Tool::Composer,
        Tool::Git,
        Tool::Mysql,
        Tool::Mailpit,
        Tool::Nginx,
        Tool::Postgres,
        Tool::Sqlite,
        Tool::Cloudflared,
    ];

    pub fn spec(self) -> &'static ToolSpec {
        match self {
            Tool::Node => &node::SPEC,
            Tool::Pnpm => &pnpm::SPEC,
            Tool::Mysql => &mysql::SPEC,
            Tool::Mailpit => &mailpit::SPEC,
            Tool::Nginx => &nginx::SPEC,
            Tool::Postgres => &postgres::SPEC,
            Tool::Cloudflared => &cloudflared::SPEC,
            Tool::Python => &python::SPEC,
            Tool::Uv => &uv::SPEC,
            Tool::Composer => &composer::SPEC,
            Tool::Git => &git::SPEC,
            Tool::Yarn => &yarn::SPEC,
            Tool::Bun => &bun::SPEC,
            Tool::Deno => &deno::SPEC,
            Tool::Java => &java::SPEC,
            Tool::Sqlite => &sqlite::SPEC,
        }
    }

    /// `a` and `b` are in the same version line ([`ToolSpec::minor_lines`]).
    pub fn same_line(self, a: &Version, b: &Version) -> bool {
        // cloudflared numbers by date (2026.11.2): a single line.
        // Composer has two: the LTS (2.2) and the rest of Composer 2.
        match self {
            Tool::Cloudflared | Tool::Git => true,
            Tool::Composer => composer::is_lts(a) == composer::is_lts(b),
            _ => a.major == b.major && (!self.spec().minor_lines || a.minor == b.minor),
        }
    }

    /// The version line of `v`: `24` (Node), `1.30` (Nginx), `2.2` (the LTS
    /// of Composer).
    pub fn line_of(self, v: &Version) -> String {
        if self == Tool::Composer && composer::is_lts(v) {
            return composer::LTS_LINE.to_string();
        }
        if self.spec().minor_lines {
            format!("{}.{}", v.major, v.minor)
        } else {
            v.major.to_string()
        }
    }

    /// `Node`, `pnpm` (in messages).
    pub fn label(self) -> &'static str {
        self.spec().label
    }

    /// `bin\node`, `bin\pnpm`.
    pub fn dir(self, l: &Layout) -> PathBuf {
        l.root.join("bin").join(self.key())
    }

    /// `bin\node\current`, `bin\pnpm\current`.
    pub fn current_link(self, l: &Layout) -> PathBuf {
        self.dir(l).join("current")
    }

    /// `node.exe`, `pnpm.exe`: the program of a version folder, relative to it.
    pub fn exe(self) -> &'static str {
        self.spec().exe
    }

    /// `node-v26.13.1-win-x64`, `pnpm-12.22.0-win-x64`.
    pub fn folder_name(self, v: &Version) -> String {
        let s = self.spec();
        format!("{}{v}{}", s.prefix, s.suffix)
    }

    /// The version of a folder name of [`Tool::folder_name`].
    pub fn parse_folder(self, name: &str) -> Option<Version> {
        let s = self.spec();
        let lower = name.to_ascii_lowercase();
        let v = lower.strip_prefix(s.prefix)?.strip_suffix(s.suffix)?;
        if s.four_numbers {
            Version::parse_with_update(v)
        } else if s.two_numbers {
            Version::parse_short(v)
        } else {
            Version::parse(v)
        }
    }

    /// `data\downloads\catalog\node`, `…\pnpm`.
    pub fn catalog_dir(self, l: &Layout) -> PathBuf {
        l.catalog_dir().join(self.key())
    }

    /// `data\downloads\node`, `…\pnpm`.
    pub fn downloads_dir(self, l: &Layout) -> PathBuf {
        l.downloads_dir().join(self.key())
    }

    /// `node`, `pnpm`.
    pub fn key(self) -> &'static str {
        self.spec().key
    }

    /// The command of the CLI: `wb node`, `wb postgres` (the folder is
    /// `bin\postgresql`).
    pub fn cli(self) -> &'static str {
        match self {
            Tool::Postgres => "postgres",
            t => t.key(),
        }
    }

    /// The entry of the user PATH for this tool, when it has one:
    /// `bin\node\current`, `bin\mysql\current\bin`; Mailpit and Nginx are
    /// not in the PATH.
    pub fn path_entry(self, l: &Layout) -> Option<PathBuf> {
        match self {
            Tool::Node
            | Tool::Pnpm
            | Tool::Python
            | Tool::Uv
            | Tool::Bun
            | Tool::Deno
            | Tool::Sqlite => Some(self.current_link(l)),
            Tool::Mysql | Tool::Postgres | Tool::Java => Some(self.current_link(l).join("bin")),
            // Composer keeps `bin\composer` (phase 1), where its launchers are.
            Tool::Mailpit | Tool::Nginx | Tool::Cloudflared | Tool::Composer => None,
            Tool::Git => Some(self.current_link(l).join("cmd")),
            // The launchers (phase 19), next to the versions.
            Tool::Yarn => Some(self.dir(l)),
        }
    }
}

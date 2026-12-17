//! Error type shared by every module of the crate.

use std::io;
use std::path::PathBuf;

use crate::platform::env::Scope;

/// Everything that can go wrong in `workbench-core`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },

    #[error("registry key {key}: {source}")]
    Registry { key: String, source: io::Error },

    #[error("{}: invalid JSON: {source}", path.display())]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },

    #[error("{key}\\{name} has value kind {kind}; only REG_SZ and REG_EXPAND_SZ are supported")]
    UnsupportedValueKind {
        key: String,
        name: String,
        kind: String,
    },

    #[error("refusing to write {key}: Workbench never writes the system environment")]
    SystemWriteForbidden { key: String },

    #[error("registry read-back of {key}\\{name} does not match what was written")]
    ReadBackMismatch { key: String, name: String },

    #[error("{key}\\{name} does not exist")]
    ValueMissing { key: String, name: String },

    #[error("no PHP build matches '{query}' (available: {})", available.join(", "))]
    VersionNotFound {
        query: String,
        available: Vec<String>,
    },

    #[error("{dir} is not an NTS x64 build")]
    NotNts { dir: String },

    #[error("{} exists and is not a junction", path.display())]
    NotAJunction { path: PathBuf },

    #[error("{} exists (left over from an interrupted switch); check it by hand", path.display())]
    LeftoverLink { path: PathBuf },

    #[error("junction check failed: {} points to {} instead of {}", link.display(), found.display(), expected.display())]
    JunctionCheck {
        link: PathBuf,
        expected: PathBuf,
        found: PathBuf,
    },

    #[error("{} does not exist", path.display())]
    TargetMissing { path: PathBuf },

    #[error("the {scope} PATH changed: refusing to continue")]
    PathChanged { scope: Scope },

    #[error("the user variable {name} changed: refusing to continue")]
    EnvChanged { name: String },

    #[error("{}: not a PATH backup folder", path.display())]
    NotABackup { path: PathBuf },

    #[error("backup is for the {found} PATH, not the {expected} PATH")]
    BackupScope { expected: Scope, found: Scope },

    #[error("no PATH backup found in {}", path.display())]
    NoBackup { path: PathBuf },

    #[error(
        "the Run value Workbench starts {command}, not this Workbench.exe; refusing to change it without confirmation"
    )]
    AutostartOther { command: String },

    #[error("test registry keys must be under HKCU\\Software\\WorkbenchTest\\ (got {key})")]
    TestKeyRequired { key: String },

    #[error(
        "this is a test root and it has no fake registry key for the user environment or the Run key: pass --user-env-key and --run-key (or put them in etc\\test-root.json); the real registry is never written from a test root"
    )]
    TestRootRealKey,

    /// Administrator (phase 23): a refused plan or a step that does not fit.
    #[error("{message}")]
    Admin { message: String },

    #[error("--home needs a test root (--root, or a root with etc\\test-root.json)")]
    HomeNeedsTestRoot,

    #[error("download URL not allowed: {url} (allowed: https on {}, GitHub and MySQL only for their release paths)", crate::install::download::allowed_hosts().join(", "))]
    HostNotAllowed { url: String },

    #[error("{url}: HTTP {status}")]
    Http { url: String, status: u16 },

    #[error("{url}: {message}")]
    Network { url: String, message: String },

    #[error("SHA-256 mismatch for {}: got {found}, expected {expected}; kept as {}", path.display(), kept.display())]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        found: String,
        kept: PathBuf,
    },

    #[error("MD5 mismatch for {}: got {found}, expected {expected}; kept as {}", path.display(), kept.display())]
    Md5Mismatch {
        path: PathBuf,
        expected: String,
        found: String,
        kept: PathBuf,
    },

    #[error("SHA3-256 mismatch for {}: got {found}, expected {expected}; kept as {}", path.display(), kept.display())]
    Sha3Mismatch {
        path: PathBuf,
        expected: String,
        found: String,
        kept: PathBuf,
    },

    #[error("size mismatch for {}: got {found} bytes, expected {expected}; kept as {}", path.display(), kept.display())]
    SizeMismatch {
        path: PathBuf,
        expected: u64,
        found: u64,
        kept: PathBuf,
    },

    #[error("integrity (SHA-512) mismatch for {}: got {found}, expected {expected}; kept as {}", path.display(), kept.display())]
    IntegrityMismatch {
        path: PathBuf,
        expected: String,
        found: String,
        kept: PathBuf,
    },

    #[error("{name} has no published SHA-256; Workbench only installs verified builds")]
    NoChecksum { name: String },

    /// A settings file that is refused; the app translates `code`.
    #[error("{code}: {subject}")]
    Import { code: &'static str, subject: String },

    #[error("{what}: invalid data: {message}")]
    BadData { what: String, message: String },

    #[error("cancelled")]
    Cancelled,

    #[error("{name} is the active version (bin\\php\\current); switch to another version first")]
    ActiveBuild { name: String },

    #[error("{name} is already installed")]
    AlreadyInstalled { name: String },

    #[error("no build in the catalog matches '{query}'")]
    NotInCatalog { query: String },

    #[error("'{query}' matches several builds ({}); use the full version or folder name", candidates.join(", "))]
    AmbiguousVersion {
        query: String,
        candidates: Vec<String>,
    },

    #[error("{name}: {message}")]
    BuildCheck { name: String, message: String },

    #[error("{what} is busy (another Workbench or wb is working on it)")]
    Busy { what: String },

    #[error("{}: {message}", path.display())]
    Zip { path: PathBuf, message: String },

    #[error("could not move {} to the Recycle Bin: {message}", path.display())]
    Trash { path: PathBuf, message: String },

    #[error("{} changed since the plan was made: refusing to continue", path.display())]
    FileChanged { path: PathBuf },

    #[error("{name}: {message}")]
    Extension { name: String, message: String },

    #[error("no {tool} version matches '{query}' (installed: {})", if available.is_empty() { "none".to_string() } else { available.join(", ") })]
    ToolVersionNotFound {
        tool: &'static str,
        query: String,
        available: Vec<String>,
    },

    #[error("{name} is the active {tool} version ({}); switch to another version first", link.display())]
    ActiveTool {
        tool: &'static str,
        name: String,
        link: PathBuf,
    },

    #[error("{name} is in use (PID {pids}), {hint}")]
    InUse {
        name: String,
        pids: String,
        hint: &'static str,
    },

    #[error("{what}: {message}")]
    Migration { what: String, message: String },

    /// The update of Workbench itself (phase 24).
    #[error("{message}")]
    SelfUpdate { message: String },

    #[error("{name}: {message}")]
    Service { name: String, message: String },

    #[error("{name}: {message}")]
    Sqlite { name: String, message: String },

    #[error("{message}")]
    BadPassword { message: String },

    #[error("port {port} is in use by {owner}")]
    PortBusy { port: u16, owner: String },

    #[error("unknown service '{name}' (known: {})", known.join(", "))]
    UnknownService { name: String, known: Vec<String> },

    #[error("the Workbench tray is not answering ({message})")]
    TrayUnavailable { message: String },

    #[error("site '{name}': {message}")]
    Site { name: String, message: String },

    #[error("nginx -t refused the configuration:\n{output}")]
    NginxTest { output: String },

    #[error("{op} failed: {source}")]
    Win32 {
        op: &'static str,
        source: windows::core::Error,
    },
}

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    pub(crate) fn win32(op: &'static str, source: windows::core::Error) -> Self {
        Error::Win32 { op, source }
    }
}

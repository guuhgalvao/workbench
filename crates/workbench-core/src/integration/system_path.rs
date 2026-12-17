//! The system PATH entries that get in the way of the Workbench (read-only:
//! the Workbench never writes the system PATH).

use super::*;

// ------------------------------------------------------------- system PATH

/// True when the entry has a `php.exe` (entries with `%VARS%` are not expanded).
pub(crate) fn has_php_exe(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("php.exe").is_file()
}

/// What a system PATH entry conflicts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictKind {
    /// A PHP folder: it wins over `bin\php\current` in the user PATH.
    Php,
    /// The old `C:\composer`.
    Composer,
    /// nvm-windows or another Node folder (only reported when a Node version
    /// is installed in `bin\node`): it wins over `bin\node\current`.
    Node,
    /// The Git of the system (`Program Files\Git`): it wins over
    /// `bin\git\current\cmd` in the user PATH (only reported when Git is
    /// installed in `bin\git`).
    Git,
    /// The Yarn of the system (the MSI in `Program Files (x86)\Yarn\bin`): it
    /// wins over `bin\yarn` in the user PATH (only reported when Yarn is
    /// installed in `bin\yarn`; phase 19).
    Yarn,
    /// The Java of the system (the Temurin MSI, `javapath`): it wins over
    /// `bin\java\current\bin` in the user PATH (only reported when a JDK is
    /// installed in `bin\java`; phase 20).
    Java,
}

/// True when the entry has a `node.exe` (entries with `%VARS%` are not expanded).
pub(crate) fn has_node_exe(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("node.exe").is_file()
}

/// True when the entry has a `git.exe` (entries with `%VARS%` are not expanded).
pub(crate) fn has_git_exe(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("git.exe").is_file()
}

/// True when the entry has a `yarn.cmd` (entries with `%VARS%` are not expanded).
pub(crate) fn has_yarn_cmd(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("yarn.cmd").is_file()
}

/// True when the entry has a `java.exe` (entries with `%VARS%` are not expanded).
pub(crate) fn has_java_exe(entry: &str) -> bool {
    let e = entry.trim();
    !e.is_empty() && !e.contains('%') && Path::new(e).join("java.exe").is_file()
}

fn has_git_installed(layout: &Layout) -> bool {
    crate::tools::discover(layout, crate::tools::Tool::Git).is_ok_and(|f| !f.installs.is_empty())
}

fn has_node_installed(layout: &Layout) -> bool {
    crate::tools::discover(layout, crate::tools::Tool::Node).is_ok_and(|f| !f.installs.is_empty())
}

/// A system PATH entry that gets in the way of the Workbench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemConflict {
    pub kind: ConflictKind,
    /// The entry as written in the system PATH.
    pub entry: String,
}

/// The system PATH entries with PHP or the old Composer folder. Read-only.
/// Also shown by the integration plan, which never touches the system PATH.
pub fn system_path_conflicts(layout: &Layout, system: &EnvKey) -> Result<Vec<SystemConflict>> {
    let value = env::read_path(system)?;
    let php_dir = layout.php_dir();
    let node = has_node_installed(layout);
    let git = has_git_installed(layout);
    let own_git = crate::tools::Tool::Git.dir(layout);
    let yarn = crate::tools::discover(layout, crate::tools::Tool::Yarn)
        .is_ok_and(|f| !f.installs.is_empty());
    let own_yarn = crate::tools::Tool::Yarn.dir(layout);
    let java = crate::tools::discover(layout, crate::tools::Tool::Java)
        .is_ok_and(|f| !f.installs.is_empty());
    let own_java = layout.java_dir();
    let nvm_link = pathvar::normalize(&layout.nvm_symlink().to_string_lossy());
    let mut out = Vec::new();
    for entry in value.entries() {
        let n = pathvar::normalize(&entry);
        if n.is_empty() {
            continue;
        }
        let kind = if pathvar::is_within(&entry, &php_dir) || has_php_exe(&entry) {
            ConflictKind::Php
        } else if n == r"c:\composer" {
            ConflictKind::Composer
        } else if node
            && (pathvar::is_within(&entry, &layout.nvm_dir())
                || n == nvm_link
                || has_node_exe(&entry))
        {
            ConflictKind::Node
        } else if git && !pathvar::is_within(&entry, &own_git) && has_git_exe(&entry) {
            ConflictKind::Git
        } else if yarn && !pathvar::is_within(&entry, &own_yarn) && has_yarn_cmd(&entry) {
            ConflictKind::Yarn
        } else if java && !pathvar::is_within(&entry, &own_java) && has_java_exe(&entry) {
            ConflictKind::Java
        } else {
            continue;
        };
        out.push(SystemConflict { kind, entry });
    }
    Ok(out)
}

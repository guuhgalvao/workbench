//! Removing a version, with what goes along when it was the only one of a
//! tool: the fixed launchers, the user
//! variables with the Workbench value, the default package manager and the
//! Python line junctions.

use std::fs;

use super::*;
use crate::appsettings::PackageManager;
use crate::install::download::Trash;
use crate::php::remove::RemovePlan;
use crate::projects::manager;
use crate::tools::{composer, python, yarn};

/// What goes along with the removal of a version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftovers {
    /// The fixed launchers of Composer or Yarn: to the Recycle Bin.
    pub launchers: Vec<PathBuf>,
    /// User variables with the Workbench value, removed (with a backup).
    pub vars: Vec<String>,
    /// The default package manager goes back to Automatic.
    pub default_manager: bool,
    /// Python line junctions left without a version.
    pub line_links: Vec<PathBuf>,
    /// Installed tools that need the one being removed (Yarn runs on Node).
    pub needed_by: Vec<Tool>,
}

/// The user variables of a tool, with the Workbench value. None without a
/// version of ours: `wb integrate` does not set them then.
pub(super) fn tool_vars(layout: &Layout, tool: Tool) -> Vec<(&'static str, PathBuf)> {
    match tool {
        Tool::Pnpm => pnpm::env_vars(layout),
        Tool::Python => python::env_vars(layout),
        Tool::Uv => tools::uv::env_vars(layout),
        Tool::Bun => tools::bun::env_vars(layout),
        Tool::Deno => tools::deno::env_vars(layout),
        Tool::Java => tools::java::env_vars(layout),
        Tool::Composer => vec![(COMPOSER_HOME, layout.composer_home())],
        _ => Vec::new(),
    }
}

/// What removing `plan` takes along. Read-only.
pub fn plan_leftovers(
    layout: &Layout,
    tool: Tool,
    plan: &RemovePlan,
    key: &EnvKey,
) -> Result<Leftovers> {
    let found = tools::discover(layout, tool)?;
    let others: Vec<_> = found
        .installs
        .iter()
        .filter(|i| !i.name.eq_ignore_ascii_case(&plan.name))
        .collect();
    let mut out = Leftovers::default();
    if tool == Tool::Python
        && let Some(i) = found
            .installs
            .iter()
            .find(|i| i.name.eq_ignore_ascii_case(&plan.name))
    {
        let line = python::line_of(&i.version);
        let link = python::line_link(layout, &i.version);
        if others.iter().all(|o| python::line_of(&o.version) != line)
            && junction::is_reparse_point(&link)
        {
            out.line_links.push(link);
        }
    }
    if !others.is_empty() {
        return Ok(out);
    }
    let launchers = match tool {
        Tool::Composer => composer::launcher_files(layout).map(|(p, _)| p).to_vec(),
        Tool::Yarn => yarn::launcher_files(layout)
            .into_iter()
            .map(|(p, _)| p)
            .collect(),
        _ => Vec::new(),
    };
    out.launchers = launchers
        .into_iter()
        .filter(|p| fs::read_to_string(p).is_ok_and(|t| t.contains(composer::MARKER)))
        .collect();
    for (name, ours) in tool_vars(layout, tool) {
        if var_plan(layout, key, name, &ours)?.is_workbench() {
            out.vars.push(name.to_string());
        }
    }
    let manager = match tool {
        Tool::Node => Some(PackageManager::Npm),
        Tool::Pnpm => Some(PackageManager::Pnpm),
        Tool::Yarn => Some(PackageManager::Yarn),
        Tool::Bun => Some(PackageManager::Bun),
        _ => None,
    };
    out.default_manager = manager.is_some() && manager::chosen_default(layout) == manager;
    if tool == Tool::Node && !tools::discover(layout, Tool::Yarn)?.installs.is_empty() {
        out.needed_by.push(Tool::Yarn);
    }
    Ok(out)
}

/// [`tools::apply_remove`], then what goes along ([`plan_leftovers`]).
/// Returns what was done; the environment changed when `vars` is not empty.
pub fn remove_version(
    layout: &Layout,
    tool: Tool,
    plan: &RemovePlan,
    key: &EnvKey,
    trash: &dyn Trash,
) -> Result<Leftovers> {
    // Read before the removal, and before anything is touched.
    let left = plan_leftovers(layout, tool, plan, key)?;
    if !left.vars.is_empty() {
        refuse_hklm(key)?;
    }
    tools::apply_remove(layout, tool, plan, trash)?;
    for launcher in &left.launchers {
        trash.trash(launcher)?;
    }
    for link in &left.line_links {
        // The link only, never the folder it points to.
        if junction::is_reparse_point(link) {
            fs::remove_dir(link).map_err(|e| Error::io(link, e))?;
        }
    }
    if left.default_manager {
        manager::set_default(layout, None)?;
    }
    if !left.vars.is_empty() {
        let names: Vec<&str> = left.vars.iter().map(String::as_str).collect();
        backup::backup_environment(layout, "remove", key, &names)?;
        for name in names {
            env::remove(key, name)?;
        }
    }
    Ok(left)
}

/// The user variables of a managed CLI (phase 25) that have the Workbench
/// value: they leave with its version, like those of a tool. Read-only.
pub fn cli_vars(layout: &Layout, cli: &crate::clis::Cli, key: &EnvKey) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for (name, value) in cli.managed.iter().flat_map(|m| m.env.iter()) {
        if var_plan(layout, key, name, Path::new(value))?.is_workbench() {
            out.push(name.clone());
        }
    }
    Ok(out)
}

/// Removes `names` from the user variables, with a backup first.
pub fn remove_cli_vars(layout: &Layout, key: &EnvKey, names: &[String]) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    refuse_hklm(key)?;
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    backup::backup_environment(layout, "remove", key, &names)?;
    for name in names {
        env::remove(key, name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

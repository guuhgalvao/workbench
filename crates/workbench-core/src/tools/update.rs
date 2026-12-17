//! Updating to the newest patch of a line, and removing a version.

use super::*;
use crate::platform::junction::{self, LinkState};

// ------------------------------------------------------------------ remove

/// Plans the removal of an installed version. Refuses the active one, unless
/// it is the only version of an optional tool ([`Tool::optional`]).
pub fn plan_remove(layout: &Layout, tool: Tool, query: &str) -> Result<RemovePlan> {
    let found = discover(layout, tool)?;
    let i = found.resolve_one(query)?;
    refuse_active(layout, &found, &i.name)?;
    refuse_running(tool, i, found.installs.len() == 1)?;
    let (bytes, files) = dir_size(&i.dir);
    Ok(RemovePlan {
        name: i.name.clone(),
        dir: i.dir.clone(),
        version: i.version.to_string(),
        bytes,
        files,
        only_build: found.installs.len() == 1,
        needed_by_composer: false,
        package_bytes: packages::size(layout, tool.key(), &i.name),
    })
}

/// A version with a process running from it stays ([`Hooks::running`]).
fn refuse_running(tool: Tool, i: &ToolInstall, last: bool) -> Result<()> {
    let hooks = tool.spec().hooks;
    let pids = hooks.running(&i.dir, last);
    if pids.is_empty() {
        return Ok(());
    }
    Err(Error::InUse {
        name: i.name.clone(),
        pids: pids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", "),
        hint: hooks.in_use_hint(),
    })
}

fn refuse_active(layout: &Layout, found: &Found, name: &str) -> Result<()> {
    // Every tool may be absent: with one version there is nothing to switch to.
    if found.installs.len() == 1 {
        return Ok(());
    }
    if is_active(layout, found, name)? {
        return Err(Error::ActiveTool {
            tool: found.tool.label(),
            name: name.to_string(),
            link: found.tool.current_link(layout),
        });
    }
    Ok(())
}

/// Sends the version of `plan` to the Recycle Bin, after checking again that
/// it is not the active one.
pub fn apply_remove(
    layout: &Layout,
    tool: Tool,
    plan: &RemovePlan,
    trash: &dyn Trash,
) -> Result<()> {
    let found = discover(layout, tool)?;
    let i = found
        .installs
        .iter()
        .find(|i| i.name.eq_ignore_ascii_case(&plan.name))
        .ok_or_else(|| Error::TargetMissing {
            path: plan.dir.clone(),
        })?;
    refuse_active(layout, &found, &i.name)?;
    let last = found.installs.len() == 1;
    refuse_running(tool, i, last)?;
    // Without a version left, `current` goes first: the junction only (a
    // link, never the folder it points to).
    let link = tool.current_link(layout);
    let mut unlinked = None;
    if last && junction::is_reparse_point(&link) {
        if let LinkState::Junction(t) | LinkState::Dangling(t) = junction::read(&link)? {
            unlinked = Some(t);
        }
        fs::remove_dir(&link).map_err(|e| Error::io(&link, e))?;
    }
    let trashed = trash.trash(&i.dir).and_then(|()| {
        if !i.dir.exists() {
            return Ok(());
        }
        Err(Error::Trash {
            path: i.dir.clone(),
            message: "the folder is still there (in use?)".into(),
        })
    });
    if let Err(e) = trashed {
        if let Some(target) = unlinked {
            // The version stayed: so does `current`.
            let _ = junction::ensure(&link, &target);
        }
        return Err(e);
    }
    tool.spec().hooks.after_change(layout)
}

// ------------------------------------------------------------------ update

/// What [`apply_update`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUpdatePlan {
    pub tool: Tool,
    pub from: String,
    pub from_version: String,
    /// The installed version is the active one.
    pub active: bool,
    pub install: ToolInstallPlan,
    /// Global npm packages of the old Node version: they are not carried
    /// (native modules depend on the version), to be installed again.
    pub globals: Vec<String>,
}

/// Plans the update of an installed version to the newest patch of its
/// major line. `Ok(None)` when it is up to date or that patch is installed.
pub fn plan_update(
    layout: &Layout,
    catalog: &ToolCatalog,
    from: &ToolInstall,
) -> Result<Option<ToolUpdatePlan>> {
    let Some(release) = catalog.latest_patch(&from.version) else {
        return Ok(None);
    };
    if from.tool.dir(layout).join(&release.name).exists() {
        return Ok(None);
    }
    let mut install = plan_release(layout, release.clone())?;
    let hooks = from.tool.spec().hooks;
    if hooks.carries_config() {
        install.carry_from = Some(from.name.clone());
    }
    let found = discover(layout, from.tool)?;
    Ok(Some(ToolUpdatePlan {
        tool: from.tool,
        from: from.name.clone(),
        from_version: from.version.to_string(),
        active: is_active(layout, &found, &from.name)?,
        install,
        globals: hooks.globals(&from.dir),
    }))
}

/// Result of [`apply_update`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUpdateOutcome {
    pub install: ToolOutcome,
    pub switched: bool,
    pub old_removed: bool,
    pub remove_problem: Option<String>,
}

/// Installs the new patch next to the old one; with `use_new`, points the
/// junction at it; with `remove_old`, then sends the old version to the
/// Recycle Bin. Removing the old version while it stays active is refused
/// before anything is downloaded.
pub fn apply_update(
    ins: &ToolInstaller<'_>,
    plan: &ToolUpdatePlan,
    opts: UpdateOptions,
) -> Result<ToolUpdateOutcome> {
    if opts.remove_old && plan.active && !opts.use_new {
        return Err(Error::ActiveTool {
            tool: plan.tool.label(),
            name: plan.from.clone(),
            link: plan.tool.current_link(ins.layout),
        });
    }
    let out = install(ins, &plan.install)?;
    let switched = if opts.use_new {
        use_version(ins.layout, plan.tool, &out.name)?;
        true
    } else {
        false
    };
    let (mut old_removed, mut remove_problem) = (false, None);
    if opts.remove_old {
        match plan_remove(ins.layout, plan.tool, &plan.from)
            .and_then(|p| apply_remove(ins.layout, plan.tool, &p, ins.tools.trash))
        {
            Ok(()) => {
                old_removed = true;
                // The old version went: so does its package.
                packages::delete(ins.layout, plan.tool.key(), &plan.from);
            }
            Err(e) => remove_problem = Some(e.to_string()),
        }
    }
    Ok(ToolUpdateOutcome {
        install: out,
        switched,
        old_removed,
        remove_problem,
    })
}

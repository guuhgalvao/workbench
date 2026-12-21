//! Whether this PC is integrated, item by item.

use super::*;

// ------------------------------------------------------------------- status

/// One item of the integration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// A PATH entry, `COMPOSER_HOME` or the junction path.
    pub name: String,
    pub present: bool,
}

/// Which items are there: enables "Integrate" (something missing) and
/// "Disconnect" (something to remove) in the UI.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub items: Vec<Item>,
    pub can_integrate: bool,
    pub can_disconnect: bool,
}

/// Reads the integration status. Read-only and cheap (no `php.exe` runs).
pub fn status(layout: &Layout, user: &EnvKey) -> Result<Status> {
    let plan = plan_integrate_user(layout, user)?;
    let entries = plan.path.current.entries();
    let path_entries: Vec<_> = layout
        .integration_entries()
        .into_iter()
        .chain(crate::clis::path_entries(layout, false))
        .collect();
    let mut items: Vec<Item> = path_entries
        .iter()
        .map(|e| Item {
            name: e.to_string_lossy().into_owned(),
            present: pathvar::position(&entries, e).is_some(),
        })
        .collect();
    // Without a Composer of the Workbench, `COMPOSER_HOME` is not needed.
    if plan.composer {
        items.push(Item {
            name: COMPOSER_HOME.to_string(),
            present: matches!(plan.composer_home, ComposerHome::Ours { .. }),
        });
    }
    items.push(Item {
        name: format!("{} (junction)", layout.current_link().display()),
        present: !matches!(
            plan.junction,
            JunctionPlan::Create { .. } | JunctionPlan::NoBuilds
        ),
    });
    for v in &plan.vars {
        items.push(Item {
            name: v.name.clone(),
            present: v.is_workbench(),
        });
    }
    for (link, j) in [
        (layout.node_current_link(), &plan.node_junction),
        (layout.pnpm_current_link(), &plan.pnpm_junction),
        (layout.mysql_current_link(), &plan.mysql_junction),
        (layout.mailpit_current_link(), &plan.mailpit_junction),
        (layout.nginx_current_link(), &plan.nginx_junction),
        (layout.postgres_current_link(), &plan.postgres_junction),
        (layout.python_current_link(), &plan.python_junction),
        (layout.uv_current_link(), &plan.uv_junction),
        (Tool::Composer.current_link(layout), &plan.composer_junction),
        (Tool::Git.current_link(layout), &plan.git_junction),
        (Tool::Yarn.current_link(layout), &plan.yarn_junction),
        (layout.bun_current_link(), &plan.bun_junction),
        (layout.deno_current_link(), &plan.deno_junction),
        (layout.java_current_link(), &plan.java_junction),
        (layout.sqlite_current_link(), &plan.sqlite_junction),
    ] {
        // Without any version installed, the junction is not needed.
        if !matches!(j, JunctionPlan::NoBuilds) {
            items.push(Item {
                name: format!("{} (junction)", link.display()),
                present: !matches!(j, JunctionPlan::Create { .. }),
            });
        }
    }
    let can_disconnect = items[..path_entries.len()].iter().any(|i| i.present)
        || matches!(plan.composer_home, ComposerHome::Ours { .. })
        || plan.vars.iter().any(VarPlan::is_ours);
    Ok(Status {
        can_integrate: !plan.is_noop(),
        can_disconnect,
        items,
    })
}

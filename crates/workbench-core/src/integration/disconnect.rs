//! "Disconnect this PC": the entries and variables of the Workbench leave the
//! user environment, with a backup before.

use super::*;

// --------------------------------------------------------------- disconnect

/// What disconnecting would change. Read-only.
#[derive(Debug, Clone, Serialize)]
pub struct DisconnectPlan {
    pub path_exists: bool,
    /// The integration entries removed from the user PATH.
    pub path: PathRemoval,
    /// Removed only when it is [`ComposerHome::Ours`].
    pub composer_home: ComposerHome,
    /// The pnpm variables: removed only when they have the Workbench value.
    pub vars: Vec<VarPlan>,
    /// The PEP 514 keys of the Python lines (phase 14), removed.
    pub pep514: Vec<crate::tools::pep514::Entry>,
}

impl DisconnectPlan {
    pub fn removes_composer_home(&self) -> bool {
        matches!(self.composer_home, ComposerHome::Ours { .. })
    }

    /// The variables removed (those with the Workbench value, now or before).
    pub fn removed_vars(&self) -> Vec<&VarPlan> {
        self.vars.iter().filter(|v| v.is_workbench()).collect()
    }

    /// True when nothing of the integration is there.
    pub fn is_noop(&self) -> bool {
        self.path.is_noop()
            && !self.removes_composer_home()
            && self.removed_vars().is_empty()
            && self.pep514.is_empty()
    }
}

/// What [`apply_disconnect`] did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DisconnectOutcome {
    pub backup: Option<PathBuf>,
    pub path_removed: Vec<String>,
    pub composer_home_removed: bool,
    pub vars_removed: Vec<String>,
    /// The PEP 514 tags removed (`3.13`).
    pub pep514_removed: Vec<String>,
}

impl DisconnectOutcome {
    pub fn changed_environment(&self) -> bool {
        !self.path_removed.is_empty() || self.composer_home_removed || !self.vars_removed.is_empty()
    }
}

/// Plans disconnecting this PC. Read-only.
pub fn plan_disconnect(layout: &Layout, user: &EnvKey) -> Result<DisconnectPlan> {
    let (path_exists, current) = read_user_path(user)?;
    Ok(DisconnectPlan {
        path_exists,
        path: userpath::remove(
            user,
            current,
            &layout
                .integration_entries()
                .into_iter()
                .chain(crate::clis::path_entries(layout, true))
                .chain(
                    layout
                        .obsolete_integration_entries()
                        .into_iter()
                        .map(|(old, _)| old),
                )
                .collect::<Vec<_>>(),
        ),
        composer_home: ComposerHome::read(layout, user)?,
        vars: plan_vars(layout, user, true)?,
        pep514: crate::tools::pep514::read(layout)?,
    })
}

/// Applies a plan: refuses `HKLM` and values changed after the plan; backs up
/// both values, then removes the entries and our `COMPOSER_HOME`.
pub fn apply_disconnect(layout: &Layout, plan: &DisconnectPlan) -> Result<DisconnectOutcome> {
    let key = &plan.path.key;
    refuse_hklm(key)?;
    let mut out = DisconnectOutcome::default();
    if plan.is_noop() {
        return Ok(out);
    }
    check_unchanged(
        key,
        plan.path_exists,
        &plan.path.current,
        &plan.composer_home,
        &plan.vars,
    )?;
    out.backup = Some(backup::backup_environment(
        layout,
        "disconnect",
        key,
        &backup_names(&plan.vars),
    )?);
    if !plan.path.is_noop() {
        env::write(key, PATH, &plan.path.new)?;
        out.path_removed = plan.path.removed.clone();
    }
    if plan.removes_composer_home() {
        env::remove(key, COMPOSER_HOME)?;
        out.composer_home_removed = true;
    }
    for v in plan.removed_vars() {
        env::remove(key, &v.name)?;
        out.vars_removed.push(v.name.clone());
    }
    if !plan.pep514.is_empty() {
        crate::tools::pep514::clear(layout)?;
        out.pep514_removed = plan.pep514.iter().map(|e| e.tag.clone()).collect();
    }
    Ok(out)
}

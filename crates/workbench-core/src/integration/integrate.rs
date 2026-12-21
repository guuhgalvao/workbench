//! "Integrate this PC": the plan, then the user PATH, the variables and the
//! junctions, with a backup before.

use super::*;
use crate::integration::root_repair;

// ---------------------------------------------------------------- integrate

/// What integrating would change. Read-only.
#[derive(Debug, Clone, Serialize)]
pub struct IntegratePlan {
    /// False when the user PATH value does not exist (it is then created).
    pub path_exists: bool,
    /// Entries added at the start of the user PATH.
    pub path: PathEdit,
    pub composer_home: ComposerHome,
    /// A Composer of the Workbench is installed: only then `COMPOSER_HOME`
    /// is set.
    pub composer: bool,
    pub junction: JunctionPlan,
    /// `PNPM_HOME` and the pnpm cache and state folders.
    pub vars: Vec<VarPlan>,
    /// `bin\node\current` and `bin\pnpm\current` (`NoBuilds` when nothing
    /// is installed: then they are not needed).
    pub node_junction: JunctionPlan,
    pub pnpm_junction: JunctionPlan,
    /// `bin\mysql\current` and `bin\mailpit\current` (phase 8; the same rule).
    pub mysql_junction: JunctionPlan,
    pub mailpit_junction: JunctionPlan,
    /// `bin\nginx\current` (phase 9; the same rule, not in the PATH).
    pub nginx_junction: JunctionPlan,
    /// `bin\postgresql\current` (phase 12; the same rule).
    pub postgres_junction: JunctionPlan,
    /// `bin\python\current` and `bin\uv\current` (phase 14; the same rule).
    pub python_junction: JunctionPlan,
    pub uv_junction: JunctionPlan,
    /// `bin\composer\current` (phase 18; the same rule, not a PATH entry).
    pub composer_junction: JunctionPlan,
    /// `bin\git\current` (phase 18; the same rule; `bin\git\current\cmd` is a
    /// PATH entry).
    pub git_junction: JunctionPlan,
    /// `bin\yarn\current` (phase 19; the same rule; `bin\yarn`, with the
    /// launchers, is the PATH entry).
    pub yarn_junction: JunctionPlan,
    /// The launchers of `bin\yarn` are written (a Yarn version is
    /// installed and they are missing or not ours).
    pub yarn_launchers: bool,
    /// bin/bun/current and bin/deno/current (phase 19; the same rule).
    pub bun_junction: JunctionPlan,
    pub deno_junction: JunctionPlan,
    /// `bin\java\current` (phase 20; the same rule; `current\bin` is the
    /// PATH entry).
    pub java_junction: JunctionPlan,
    /// `bin\sqlite\current` (phase 21; the same rule).
    pub sqlite_junction: JunctionPlan,
    /// Conflicts in the system PATH (never changed here; shown to the user
    /// with [`crate::doctor::SYSTEM_PATH_SCRIPT`]).
    pub system_path: Vec<SystemConflict>,
}

impl IntegratePlan {
    /// True when everything is already integrated.
    pub fn is_noop(&self) -> bool {
        self.path.is_noop()
            && (!self.composer || matches!(self.composer_home, ComposerHome::Ours { .. }))
            && !matches!(self.junction, JunctionPlan::Create { .. })
            && self.vars.iter().all(VarPlan::is_ours)
            && !matches!(self.node_junction, JunctionPlan::Create { .. })
            && !matches!(self.pnpm_junction, JunctionPlan::Create { .. })
            && !matches!(self.mysql_junction, JunctionPlan::Create { .. })
            && !matches!(self.mailpit_junction, JunctionPlan::Create { .. })
            && !matches!(self.nginx_junction, JunctionPlan::Create { .. })
            && !matches!(self.postgres_junction, JunctionPlan::Create { .. })
            && !matches!(self.python_junction, JunctionPlan::Create { .. })
            && !matches!(self.uv_junction, JunctionPlan::Create { .. })
            && !matches!(self.composer_junction, JunctionPlan::Create { .. })
            && !matches!(self.git_junction, JunctionPlan::Create { .. })
            && !matches!(self.yarn_junction, JunctionPlan::Create { .. })
            && !matches!(self.bun_junction, JunctionPlan::Create { .. })
            && !matches!(self.deno_junction, JunctionPlan::Create { .. })
            && !matches!(self.java_junction, JunctionPlan::Create { .. })
            && !matches!(self.sqlite_junction, JunctionPlan::Create { .. })
            && !self.yarn_launchers
    }
}

/// Choices made when confirming a plan.
#[derive(Debug, Clone, Default)]
pub struct IntegrateOptions {
    /// Build for a missing junction (a version query or a folder name);
    /// `None` picks the plan default (the newest build).
    pub version: Option<String>,
    /// Replace a `COMPOSER_HOME` that points somewhere else.
    pub replace_composer_home: bool,
    /// Node version for a missing `bin\node\current` (default: the newest).
    pub node_version: Option<String>,
    /// pnpm version for a missing `bin\pnpm\current` (default: the newest).
    pub pnpm_version: Option<String>,
    /// MySQL version for a missing `bin\mysql\current` (default: the newest).
    pub mysql_version: Option<String>,
    /// Mailpit version for a missing `bin\mailpit\current` (default: the newest).
    pub mailpit_version: Option<String>,
    /// Nginx version for a missing `bin\nginx\current` (default: the newest).
    pub nginx_version: Option<String>,
    /// PostgreSQL version for a missing `bin\postgresql\current` (default:
    /// the newest).
    pub postgres_version: Option<String>,
    /// Python version for a missing `bin\python\current` (default: the newest).
    pub python_version: Option<String>,
    /// uv version for a missing `bin\uv\current` (default: the newest).
    pub uv_version: Option<String>,
    /// Composer version for a missing `bin\composer\current` (default: the newest).
    pub composer_version: Option<String>,
    /// Git version for a missing `bin\git\current` (default: the one installed).
    pub git_version: Option<String>,
    /// Yarn version for a missing `bin\yarn\current` (default: the newest).
    pub yarn_version: Option<String>,
    /// Bun version for a missing bin/bun/current (default: the newest).
    pub bun_version: Option<String>,
    /// Deno version for a missing bin/deno/current (default: the newest).
    pub deno_version: Option<String>,
    /// Java version for a missing `bin\java\current` (default: the newest).
    pub java_version: Option<String>,
    /// SQLite version for a missing `bin\sqlite\current` (default: the newest).
    pub sqlite_version: Option<String>,
    /// Variables of [`IntegratePlan::vars`] to replace when they point
    /// somewhere else (names, case-insensitive).
    pub replace: Vec<String>,
}

/// What [`apply_integrate`] did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct IntegrateOutcome {
    /// Backup folder; `None` when the registry was not written.
    pub backup: Option<PathBuf>,
    pub path_added: Vec<String>,
    pub composer_home_set: bool,
    /// A `COMPOSER_HOME` with another value that was kept.
    pub composer_home_kept: Option<String>,
    /// Target of the junction, when it was created.
    pub junction_created: Option<PathBuf>,
    /// Variables of [`IntegratePlan::vars`] written.
    pub vars_set: Vec<String>,
    /// Variables with another value that were kept (name, value).
    pub vars_kept: Vec<(String, String)>,
    /// Obsolete entries replaced in the user PATH (old, new).
    pub path_replaced: Vec<(String, String)>,
    pub node_junction_created: Option<PathBuf>,
    pub pnpm_junction_created: Option<PathBuf>,
    pub mysql_junction_created: Option<PathBuf>,
    pub mailpit_junction_created: Option<PathBuf>,
    pub nginx_junction_created: Option<PathBuf>,
    pub postgres_junction_created: Option<PathBuf>,
    pub python_junction_created: Option<PathBuf>,
    pub uv_junction_created: Option<PathBuf>,
    pub composer_junction_created: Option<PathBuf>,
    pub git_junction_created: Option<PathBuf>,
    pub yarn_junction_created: Option<PathBuf>,
    pub bun_junction_created: Option<PathBuf>,
    pub deno_junction_created: Option<PathBuf>,
    pub java_junction_created: Option<PathBuf>,
    pub sqlite_junction_created: Option<PathBuf>,
    /// The launchers of `bin\yarn` written (phase 19).
    pub yarn_launchers_written: Vec<String>,
}

impl IntegrateOutcome {
    /// True when the user environment was written (broadcast needed).
    pub fn changed_environment(&self) -> bool {
        !self.path_added.is_empty()
            || !self.path_replaced.is_empty()
            || self.composer_home_set
            || !self.vars_set.is_empty()
    }
}

/// The obsolete entries replaced in place, then the missing ones added at
/// the start.
fn plan_path(layout: &Layout, user: &EnvKey, current: EnvValue) -> PathEdit {
    let (cleaned, replaced) =
        userpath::replace_obsolete(&current, &layout.obsolete_integration_entries());
    // The managed CLIs (phase 25): an entry of their own, only installed.
    let entries: Vec<PathBuf> = layout
        .integration_entries()
        .into_iter()
        .chain(crate::clis::path_entries(layout, false))
        .collect();
    let mut edit = userpath::prepend(user, cleaned, &entries);
    edit.current = current;
    edit.replaced = replaced;
    edit
}

pub(super) fn plan_integrate_user(layout: &Layout, user: &EnvKey) -> Result<IntegratePlan> {
    let (path_exists, current) = read_user_path(user)?;
    Ok(IntegratePlan {
        path_exists,
        path: plan_path(layout, user, current),
        composer_home: ComposerHome::read(layout, user)?,
        composer: crate::tools::composer::phar(layout).is_some(),
        junction: plan_junction(layout)?,
        vars: plan_vars(layout, user, false)?,
        node_junction: plan_tool_junction(layout, Tool::Node)?,
        pnpm_junction: plan_tool_junction(layout, Tool::Pnpm)?,
        mysql_junction: plan_tool_junction(layout, Tool::Mysql)?,
        mailpit_junction: plan_tool_junction(layout, Tool::Mailpit)?,
        nginx_junction: plan_tool_junction(layout, Tool::Nginx)?,
        postgres_junction: plan_tool_junction(layout, Tool::Postgres)?,
        python_junction: plan_tool_junction(layout, Tool::Python)?,
        uv_junction: plan_tool_junction(layout, Tool::Uv)?,
        composer_junction: plan_tool_junction(layout, Tool::Composer)?,
        git_junction: plan_tool_junction(layout, Tool::Git)?,
        yarn_junction: plan_tool_junction(layout, Tool::Yarn)?,
        yarn_launchers: !tools::discover(layout, Tool::Yarn)?.installs.is_empty()
            && crate::tools::yarn::launcher_state(layout)
                != crate::tools::yarn::LauncherState::Ours,
        bun_junction: plan_tool_junction(layout, Tool::Bun)?,
        deno_junction: plan_tool_junction(layout, Tool::Deno)?,
        java_junction: plan_tool_junction(layout, Tool::Java)?,
        sqlite_junction: plan_tool_junction(layout, Tool::Sqlite)?,
        system_path: Vec::new(),
    })
}

/// The version folder for a missing Node or pnpm junction.
fn tool_target(
    layout: &Layout,
    t: Tool,
    plan: &JunctionPlan,
    query: Option<&str>,
) -> Result<Option<PathBuf>> {
    let JunctionPlan::Create { default, .. } = plan else {
        return Ok(None);
    };
    let found = tools::discover(layout, t)?;
    Ok(Some(found.resolve(query.unwrap_or(default))?.dir.clone()))
}

/// Plans integrating this PC. Read-only.
pub fn plan_integrate(layout: &Layout, user: &EnvKey, system: &EnvKey) -> Result<IntegratePlan> {
    let mut plan = plan_integrate_user(layout, user)?;
    plan.system_path = system_path_conflicts(layout, system)?;
    Ok(plan)
}

/// Applies a plan: refuses `HKLM` and a PATH or `COMPOSER_HOME` that changed
/// after the plan; backs up both values, then writes the PATH, `COMPOSER_HOME`
/// and creates the junction. Nothing to do: no write and no backup.
pub fn apply_integrate(
    layout: &Layout,
    plan: &IntegratePlan,
    opts: &IntegrateOptions,
) -> Result<IntegrateOutcome> {
    let key = &plan.path.key;
    refuse_hklm(key)?;
    let write_path = !plan.path.is_noop();
    let (set_home, kept) = match &plan.composer_home {
        _ if !plan.composer => (false, None),
        ComposerHome::Missing => (true, None),
        ComposerHome::Ours { .. } => (false, None),
        ComposerHome::Other { .. } if opts.replace_composer_home => (true, None),
        ComposerHome::Other { value } => (false, Some(value.raw.clone())),
    };
    // Resolve the build before writing anything.
    let target = match &plan.junction {
        JunctionPlan::Create { default, .. } => {
            let found = discovery::discover(layout)?;
            let install = found.resolve(opts.version.as_deref().unwrap_or(default))?;
            if !install.build.is_supported() {
                return Err(Error::NotNts {
                    dir: install.name.clone(),
                });
            }
            Some(install.dir.clone())
        }
        _ => None,
    };
    let node_target = tool_target(
        layout,
        Tool::Node,
        &plan.node_junction,
        opts.node_version.as_deref(),
    )?;
    let pnpm_target = tool_target(
        layout,
        Tool::Pnpm,
        &plan.pnpm_junction,
        opts.pnpm_version.as_deref(),
    )?;
    let mysql_target = tool_target(
        layout,
        Tool::Mysql,
        &plan.mysql_junction,
        opts.mysql_version.as_deref(),
    )?;
    let mailpit_target = tool_target(
        layout,
        Tool::Mailpit,
        &plan.mailpit_junction,
        opts.mailpit_version.as_deref(),
    )?;
    let nginx_target = tool_target(
        layout,
        Tool::Nginx,
        &plan.nginx_junction,
        opts.nginx_version.as_deref(),
    )?;
    let postgres_target = tool_target(
        layout,
        Tool::Postgres,
        &plan.postgres_junction,
        opts.postgres_version.as_deref(),
    )?;
    let python_target = tool_target(
        layout,
        Tool::Python,
        &plan.python_junction,
        opts.python_version.as_deref(),
    )?;
    let uv_target = tool_target(
        layout,
        Tool::Uv,
        &plan.uv_junction,
        opts.uv_version.as_deref(),
    )?;
    let composer_target = tool_target(
        layout,
        Tool::Composer,
        &plan.composer_junction,
        opts.composer_version.as_deref(),
    )?;
    let git_target = tool_target(
        layout,
        Tool::Git,
        &plan.git_junction,
        opts.git_version.as_deref(),
    )?;
    let yarn_target = tool_target(
        layout,
        Tool::Yarn,
        &plan.yarn_junction,
        opts.yarn_version.as_deref(),
    )?;
    let bun_target = tool_target(
        layout,
        Tool::Bun,
        &plan.bun_junction,
        opts.bun_version.as_deref(),
    )?;
    let deno_target = tool_target(
        layout,
        Tool::Deno,
        &plan.deno_junction,
        opts.deno_version.as_deref(),
    )?;
    let java_target = tool_target(
        layout,
        Tool::Java,
        &plan.java_junction,
        opts.java_version.as_deref(),
    )?;
    let sqlite_target = tool_target(
        layout,
        Tool::Sqlite,
        &plan.sqlite_junction,
        opts.sqlite_version.as_deref(),
    )?;
    let mut set_vars = Vec::new();
    let mut vars_kept = Vec::new();
    for v in &plan.vars {
        match &v.state {
            VarState::Missing | VarState::Obsolete { .. } => set_vars.push(v),
            VarState::Ours { .. } => {}
            VarState::Other { value } => {
                if opts.replace.iter().any(|r| r.eq_ignore_ascii_case(&v.name)) {
                    set_vars.push(v);
                } else {
                    vars_kept.push((v.name.clone(), value.raw.clone()));
                }
            }
        }
    }
    let mut out = IntegrateOutcome {
        composer_home_kept: kept,
        vars_kept,
        ..Default::default()
    };
    if !write_path
        && !set_home
        && set_vars.is_empty()
        && target.is_none()
        && node_target.is_none()
        && pnpm_target.is_none()
        && mysql_target.is_none()
        && mailpit_target.is_none()
        && nginx_target.is_none()
        && postgres_target.is_none()
        && python_target.is_none()
        && uv_target.is_none()
        && composer_target.is_none()
        && git_target.is_none()
        && yarn_target.is_none()
        && bun_target.is_none()
        && deno_target.is_none()
        && java_target.is_none()
        && sqlite_target.is_none()
        && !plan.yarn_launchers
    {
        root_repair::record_after_integrate(layout)?;
        return Ok(out);
    }
    check_unchanged(
        key,
        plan.path_exists,
        &plan.path.current,
        &plan.composer_home,
        &plan.vars,
    )?;
    if write_path || set_home || !set_vars.is_empty() {
        out.backup = Some(backup::backup_environment(
            layout,
            "integrate",
            key,
            &backup_names(&plan.vars),
        )?);
    }
    if write_path {
        env::write(key, PATH, &plan.path.new)?;
        out.path_added = plan.path.added.clone();
        out.path_replaced = plan.path.replaced.clone();
    }
    if set_home {
        env::write(
            key,
            COMPOSER_HOME,
            &EnvValue {
                kind: ValueKind::Sz,
                raw: layout.composer_home().to_string_lossy().into_owned(),
            },
        )?;
        out.composer_home_set = true;
    }
    for v in set_vars {
        env::write(
            key,
            &v.name,
            &EnvValue {
                kind: ValueKind::Sz,
                raw: v.ours.clone(),
            },
        )?;
        out.vars_set.push(v.name.clone());
    }
    if let Some(t) = target {
        junction::ensure(&layout.current_link(), &t)?;
        out.junction_created = Some(t);
    }
    if let Some(t) = node_target {
        junction::ensure(&layout.node_current_link(), &t)?;
        out.node_junction_created = Some(t);
    }
    if let Some(t) = pnpm_target {
        junction::ensure(&layout.pnpm_current_link(), &t)?;
        out.pnpm_junction_created = Some(t);
    }
    if let Some(t) = mysql_target {
        junction::ensure(&layout.mysql_current_link(), &t)?;
        out.mysql_junction_created = Some(t);
    }
    if let Some(t) = mailpit_target {
        junction::ensure(&layout.mailpit_current_link(), &t)?;
        out.mailpit_junction_created = Some(t);
    }
    if let Some(t) = nginx_target {
        junction::ensure(&layout.nginx_current_link(), &t)?;
        out.nginx_junction_created = Some(t);
    }
    if let Some(t) = postgres_target {
        junction::ensure(&layout.postgres_current_link(), &t)?;
        out.postgres_junction_created = Some(t);
    }
    if let Some(t) = python_target {
        junction::ensure(&layout.python_current_link(), &t)?;
        out.python_junction_created = Some(t);
    }
    if let Some(t) = uv_target {
        junction::ensure(&layout.uv_current_link(), &t)?;
        out.uv_junction_created = Some(t);
    }
    if let Some(t) = composer_target {
        junction::ensure(&Tool::Composer.current_link(layout), &t)?;
        out.composer_junction_created = Some(t);
        // The fixed launchers follow the `current` junction.
        crate::tools::composer::ensure_launchers(layout)?;
    }
    if let Some(t) = git_target {
        junction::ensure(&Tool::Git.current_link(layout), &t)?;
        out.git_junction_created = Some(t);
    }
    if let Some(t) = yarn_target {
        junction::ensure(&Tool::Yarn.current_link(layout), &t)?;
        out.yarn_junction_created = Some(t);
    }
    if let Some(t) = bun_target {
        junction::ensure(&layout.bun_current_link(), &t)?;
        out.bun_junction_created = Some(t);
    }
    if let Some(t) = deno_target {
        junction::ensure(&layout.deno_current_link(), &t)?;
        out.deno_junction_created = Some(t);
    }
    if let Some(t) = java_target {
        junction::ensure(&layout.java_current_link(), &t)?;
        out.java_junction_created = Some(t);
    }
    if let Some(t) = sqlite_target {
        junction::ensure(&layout.sqlite_current_link(), &t)?;
        out.sqlite_junction_created = Some(t);
    }
    // The fixed launchers of `bin\yarn` (phase 19), with a version installed.
    out.yarn_launchers_written = crate::tools::yarn::ensure_launchers(layout)?;
    // The line junctions and the PEP 514 keys of the Python versions.
    if !tools::discover(layout, Tool::Python)?.installs.is_empty() {
        crate::tools::python::sync_lines(layout)?;
    }
    root_repair::record_after_integrate(layout)?;
    Ok(out)
}

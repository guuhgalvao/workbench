//! Installing a version: the plan, then download, extraction and checks in
//! `tmp\staging`, and the rename into `bin`.

use super::*;

// ------------------------------------------------------------------ install

/// What [`install`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInstallPlan {
    pub release: ToolRelease,
    /// `bin\<tool>\<name>`.
    pub dest: PathBuf,
    pub zip: PathBuf,
    /// The zip is already downloaded (its SHA-256 is checked again).
    pub zip_ready: bool,
    /// After a patch update: the old version whose own configuration is
    /// carried to the new one (Node: the `etc\npmrc` lines).
    pub carry_from: Option<String>,
}

/// Plans the install of a release (see [`ToolCatalog::find`]).
pub fn plan_install(
    layout: &Layout,
    catalog: &ToolCatalog,
    query: &str,
) -> Result<ToolInstallPlan> {
    if catalog.tool.spec().hooks.single_version() {
        let found = discover(layout, catalog.tool)?;
        if let Some(i) = found.installs.first() {
            return Err(Error::BadData {
                what: catalog.tool.label().into(),
                message: format!(
                    "{} is already installed ({}): there is only one version, which `update` replaces",
                    catalog.tool.label(),
                    i.version
                ),
            });
        }
    }
    let release = match catalog.find(query) {
        Ok(r) => r.clone(),
        // A version the source serves but the catalog does not list.
        Err(e) => catalog.tool.spec().hooks.fallback_release(query).ok_or(e)?,
    };
    plan_release(layout, release)
}

pub(super) fn plan_release(layout: &Layout, release: ToolRelease) -> Result<ToolInstallPlan> {
    if !release.tool.spec().hooks.verifiable(&release) {
        return Err(Error::NoChecksum { name: release.name });
    }
    let dest = release.tool.dir(layout).join(&release.name);
    if dest.exists() {
        return Err(Error::AlreadyInstalled { name: release.name });
    }
    let manifest = Manifest::load(layout)?;
    Ok(ToolInstallPlan {
        zip: release.zip_path(layout),
        zip_ready: is_downloaded(layout, &manifest, &release),
        dest,
        release,
        carry_from: None,
    })
}

/// What an install or update uses.
pub struct ToolInstaller<'a> {
    pub layout: &'a Layout,
    pub tools: Tools<'a>,
    pub runner: &'a dyn Runner,
}

/// Result of [`install`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutcome {
    pub tool: Tool,
    pub name: String,
    pub dir: PathBuf,
    /// False when the zip was already in `data\downloads`.
    pub downloaded: bool,
    pub sha256: String,
    /// Where the SHA-256 came from (`SHASUMS256.txt`, `github`).
    pub checksum_source: String,
    /// What `node -v` or `pnpm -v` printed in the final folder.
    pub version_output: String,
    /// `npm -v` (Node).
    pub npm: Option<String>,
    /// Problem found by the check after the move (the folder stays).
    pub final_problem: Option<String>,
}

pub(crate) fn check(name: &str, message: impl Into<String>) -> Error {
    Error::BuildCheck {
        name: name.to_string(),
        message: message.into(),
    }
}

/// First line of the output, trimmed.
pub(crate) fn first_line(out: &Output) -> String {
    out.stdout.lines().next().unwrap_or("").trim().to_string()
}

/// A zip may hold the program at the root or in a single folder (pnpm,
/// Mailpit): in the second case the folder's content moves up.
pub(crate) fn flatten_single_folder(dir: &Path, exe: &str) -> Result<()> {
    if dir.join(exe).is_file() {
        return Ok(());
    }
    let subs: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .flatten()
        .map(|e| e.path())
        .collect();
    let [sub] = &subs[..] else {
        return Ok(());
    };
    if !sub.is_dir() || !sub.join(exe).is_file() {
        return Ok(());
    }
    for e in fs::read_dir(sub).map_err(|e| Error::io(sub, e))?.flatten() {
        let to = dir.join(e.file_name());
        fs::rename(e.path(), &to).map_err(|err| Error::io(&to, err))?;
    }
    fs::remove_dir(sub).map_err(|e| Error::io(sub, e))
}

/// Installs the version of `plan` into `bin\<tool>` (see the module docs).
pub fn install(ins: &ToolInstaller<'_>, plan: &ToolInstallPlan) -> Result<ToolOutcome> {
    let layout = ins.layout;
    let tools = &ins.tools;
    let r = &plan.release;
    let tool = r.tool;
    let spec = tool.spec();
    let hooks = spec.hooks;
    let slot = staging::reserve(layout, &r.name, &plan.dest)?;

    tools.progress.report(Stage::Resolving);
    let (expect, source) = hooks.expect(layout, tools.fetcher, r)?;
    let url = hooks.download_url(layout, tools.fetcher, r)?;
    let fetched = download::fetch_verified(layout, tools, &url, &plan.zip, &expect)?;

    slot.build(tools, |staging| {
        tools
            .progress
            .report(Stage::Extracting { done: 0, total: 0 });
        if hooks.extract(ins, &fetched.path, staging)? {
            // Unpacked by the tool itself.
        } else if hooks.single_file() {
            let to = staging.join(spec.exe);
            fs::copy(&fetched.path, &to).map_err(|e| Error::io(&to, e))?;
        } else {
            archive::extract_filtered(&fetched.path, staging, tools, spec.strip_root, &|p| {
                spec.hooks.skip_entry(p)
            })?;
        }
        hooks.arrange(r, staging)?;

        tools.progress.report(Stage::Checking);
        hooks.check_build(ins, r, staging)?;

        tools.progress.report(Stage::Configuring);
        let carry = plan
            .carry_from
            .as_ref()
            .map(|from| tool.dir(layout).join(from));
        hooks.configure(ins, staging, carry.as_deref())?;

        tools.progress.report(Stage::Validating);
        hooks.validate(ins, r, staging)?;

        if tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        tools.progress.report(Stage::Moving);
        slot.commit()?;

        let fin = hooks
            .after_change(layout)
            .and_then(|_| hooks.check_final(ins, r, &plan.dest));
        let (version_output, npm, final_problem) = match fin {
            Ok((v, npm)) => (v, npm, None),
            Err(e) => (String::new(), None, Some(e.to_string())),
        };
        // Installed and checked: the package is not needed anymore.
        if final_problem.is_none() {
            packages::delete_file(layout, &fetched.path);
        }
        // Phase 25: a tool just installed turns its area on.
        let _ = crate::appsettings::features::enable_on_install(
            layout,
            crate::appsettings::features::Area::of_tool(tool),
        );
        tools.progress.report(Stage::Done);
        Ok(ToolOutcome {
            tool,
            name: r.name.clone(),
            dir: plan.dest.clone(),
            downloaded: fetched.downloaded,
            sha256: fetched.sha256.clone(),
            checksum_source: source.clone(),
            version_output,
            npm,
            final_problem,
        })
    })
}

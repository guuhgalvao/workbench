//! Refaz a integração of a moved or copied root (phase 23).
//!
//! One planner for two halves:
//! - **local**: what is inside the root (the junctions, the files that name
//!   the old place, the pip launchers). Writes nothing outside it.
//! - **integration**: what names the old place for this user (`PATH`,
//!   variables, `Run`, PEP 514, the PowerShell profile). Only for a moved
//!   root, or when the user picks this one as the integrated root.
//!
//! The generated files are rewritten as text (the old root for the new one):
//! it gives what generating them again would give, keeps the edits made by
//! hand and runs nothing. No file is ever removed; the journal in
//! `data\backup\<ts>-root` undoes everything.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;
use crate::platform::autostart::{self, Autostart};
use crate::platform::backup;
use crate::platform::env::{self, EnvKey, EnvValue};
use crate::platform::exec::Runner;
use crate::platform::junction::{self, LinkState};
use crate::platform::{pathvar, winproc};
use crate::shell::{self as hook, HookPlan, ShellEnv, ShellHost};
use crate::tools::{self, Tool, pep514, python};
use crate::util::textdiff::{self, Hunk};
use crate::web::nginxconf;

mod record;
mod text;

pub use record::*;
pub use text::{rebase_path, rebase_text};

const JOURNAL: &str = "changes.json";
const LABEL: &str = "root";
/// The servers of the Workbench: none may run while the root is rewritten.
const SERVERS: [&str; 6] = [
    "php-cgi.exe",
    "nginx.exe",
    "mysqld.exe",
    "postgres.exe",
    "mailpit.exe",
    "cloudflared.exe",
];

/// Where the registry and the profiles of this user are.
pub struct Keys<'a> {
    pub user: &'a EnvKey,
    pub run: &'a EnvKey,
    pub shell: Option<&'a ShellEnv>,
}

/// Which halves to plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Halves {
    pub local: bool,
    pub integration: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkEdit {
    pub link: PathBuf,
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEdit {
    pub path: PathBuf,
    #[serde(skip)]
    pub current: String,
    #[serde(skip)]
    pub new: String,
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VarEdit {
    pub name: String,
    pub before: EnvValue,
    pub after: EnvValue,
}

/// Something the repair does not do: what, and on what.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Followup {
    /// `junction-folder`, `junction-target`, `node-modules`, `uv-tool`,
    /// `pnpm-globals`, `python-script`, `venvs`, `other-pc`.
    pub code: &'static str,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairPlan {
    pub from: PathBuf,
    pub to: PathBuf,
    pub links: Vec<LinkEdit>,
    pub files: Vec<FileEdit>,
    /// Python version folders whose pip launchers name the old place.
    pub pips: Vec<PathBuf>,
    pub vars: Vec<VarEdit>,
    /// The `Run` value now, when it starts the executable of the old place.
    pub run: Option<String>,
    /// The PEP 514 entries of the old place (rewritten for this root).
    #[serde(skip)]
    pub pep514: Vec<pep514::Entry>,
    pub pep514_tags: Vec<String>,
    pub profile: Option<HookPlan>,
    pub followups: Vec<Followup>,
    /// Write `data\root.json`.
    pub record: bool,
    /// Servers running from this root: nothing is applied while they run.
    pub running: Vec<String>,
}

impl RepairPlan {
    pub fn is_noop(&self) -> bool {
        self.links.is_empty()
            && self.files.is_empty()
            && self.pips.is_empty()
            && !self.has_registry()
            && self.profile.is_none()
            && !self.record
    }

    /// The user environment, the `Run` key or PEP 514 change: the caller
    /// broadcasts `WM_SETTINGCHANGE` (real keys).
    pub fn has_registry(&self) -> bool {
        !self.vars.is_empty() || self.run.is_some() || !self.pep514.is_empty()
    }
}

fn entries_of(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn links(layout: &Layout) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![layout.current_link()];
    for t in Tool::ALL {
        out.push(t.current_link(layout));
    }
    // The junction of each Python line (`3.13`), a folder after a copy that
    // followed it.
    out.extend(
        entries_of(&Tool::Python.dir(layout))
            .into_iter()
            .filter(|p| junction::is_reparse_point(p) || is_line_name(p)),
    );
    out.sort();
    out.dedup();
    out
}

fn is_line_name(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.split_once('.').is_some_and(|(major, minor)| {
        [major, minor]
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn plan_links(
    layout: &Layout,
    from: &Path,
    followups: &mut Vec<Followup>,
) -> Result<Vec<LinkEdit>> {
    let mut out = Vec::new();
    for link in links(layout) {
        let target = match junction::read(&link)? {
            LinkState::Junction(t) | LinkState::Dangling(t) => t,
            // A copy that followed the junction: never removed by us.
            LinkState::NotAJunction if link.is_dir() => {
                followups.push(Followup {
                    code: "junction-folder",
                    subject: link.display().to_string(),
                });
                continue;
            }
            _ => continue,
        };
        let Some(to) = rebase_path(&target, from, &layout.root) else {
            continue;
        };
        if to.is_dir() {
            out.push(LinkEdit {
                link,
                from: target,
                to,
            });
        } else {
            followups.push(Followup {
                code: "junction-target",
                subject: link.display().to_string(),
            });
        }
    }
    Ok(out)
}

/// The text files of a root that may name the root itself.
fn candidates(layout: &Layout) -> Vec<PathBuf> {
    let etc = layout.root.join("etc");
    let bin = layout.root.join("bin");
    let data = layout.data_dir();
    let mut out = vec![
        layout.profile_path(),
        layout.sites_path(),
        data.join("settings.json"),
        layout.mysql_ini(),
        layout.shell_hook(),
        layout.git_config(),
        layout.root.join(crate::root::MARKER),
    ];
    let conf = |p: &PathBuf| p.extension().is_some_and(|e| e == "conf");
    for dir in ["nginx", r"nginx\sites", r"nginx\extra"] {
        out.extend(entries_of(&etc.join(dir)).into_iter().filter(conf));
    }
    for (tool, file) in [
        ("php", "php.ini"),
        ("node", r"etc\npmrc"),
        ("git", r"etc\gitconfig"),
    ] {
        for v in entries_of(&bin.join(tool)) {
            // Through `current` the same file would be planned twice.
            if !junction::is_reparse_point(&v) {
                out.push(v.join(file));
            }
        }
    }
    // The shims pnpm writes (text; the `.exe` files are never touched).
    out.extend(
        entries_of(&data.join(r"pnpm\bin"))
            .into_iter()
            .filter(|p| !p.extension().is_some_and(|e| e == "exe")),
    );
    out
}

fn plan_files(layout: &Layout, from: &Path) -> Result<Vec<FileEdit>> {
    let mut out = Vec::new();
    for path in candidates(layout) {
        let Ok(current) = fs::read_to_string(&path) else {
            continue; // Missing, or not text.
        };
        if let Some(new) = rebase_text(&current, from, &layout.root) {
            out.push(FileEdit {
                hunks: textdiff::hunks(&current, &new, 1),
                path,
                current,
                new,
            });
        }
    }
    Ok(out)
}

/// True when the file has the old root in it, in any case and with `\` or `/`.
fn names(path: &Path, from: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    rebase_text(&String::from_utf8_lossy(&bytes), from, from).is_some()
}

fn exe_names(p: &Path) -> Option<String> {
    let n = p.file_name()?.to_string_lossy().to_ascii_lowercase();
    n.ends_with(".exe").then_some(n)
}

fn plan_python(
    layout: &Layout,
    from: &Path,
    followups: &mut Vec<Followup>,
) -> Result<Vec<PathBuf>> {
    let mut pips = Vec::new();
    for i in tools::discover(layout, Tool::Python)?.installs {
        for exe in entries_of(&i.dir.join("Scripts")) {
            let Some(name) = exe_names(&exe) else {
                continue;
            };
            if !names(&exe, from) {
                continue;
            }
            if name.starts_with("pip") {
                if !pips.contains(&i.dir) {
                    pips.push(i.dir.clone());
                }
            } else {
                followups.push(Followup {
                    code: "python-script",
                    subject: exe.display().to_string(),
                });
            }
        }
    }
    Ok(pips)
}

/// pnpm (and npm workspaces) link `node_modules` with junctions, which are
/// absolute. Only the first level is looked at, and nothing is rewritten.
fn links_into(project: &Path, from: &Path, to: &Path) -> bool {
    let into = |p: &PathBuf| {
        junction::is_reparse_point(p)
            && matches!(junction::read(p), Ok(LinkState::Junction(t) | LinkState::Dangling(t))
                if rebase_path(&t, from, to).is_some())
    };
    entries_of(&project.join("node_modules")).iter().any(|p| {
        let scope = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('@'));
        into(p) || (scope && !junction::is_reparse_point(p) && entries_of(p).iter().any(into))
    })
}

fn plan_followups(layout: &Layout, from: &Path, followups: &mut Vec<Followup>) {
    for dir in ["www", "apps"] {
        for project in entries_of(&layout.root.join(dir)) {
            if links_into(&project, from, &layout.root) {
                followups.push(Followup {
                    code: "node-modules",
                    subject: project.display().to_string(),
                });
            }
        }
    }
    let data = layout.data_dir();
    for tool in entries_of(&data.join(r"uv\tools")) {
        if tool.is_dir()
            && let Some(n) = tool.file_name()
        {
            followups.push(Followup {
                code: "uv-tool",
                subject: n.to_string_lossy().into_owned(),
            });
        }
    }
    if data.join(r"pnpm\global").is_dir() {
        followups.push(Followup {
            code: "pnpm-globals",
            subject: String::new(),
        });
    }
    if tools::discover(layout, Tool::Python).is_ok_and(|f| !f.installs.is_empty()) {
        followups.push(Followup {
            code: "venvs",
            subject: String::new(),
        });
    }
}

/// The value with the old root rebased; in `Path`, an entry that would repeat
/// one already there leaves.
fn rebase_value(name: &str, value: &EnvValue, from: &Path, to: &Path) -> Option<EnvValue> {
    let raw = if name.eq_ignore_ascii_case("Path") {
        let mut changed = false;
        let mut entries: Vec<String> = Vec::new();
        let before = value.entries();
        for e in &before {
            let new = rebase_text(e, from, to);
            changed |= new.is_some();
            let entry = new.unwrap_or_else(|| e.clone());
            let repeated = entries
                .iter()
                .any(|x| pathvar::normalize(x) == pathvar::normalize(&entry));
            if !repeated {
                entries.push(entry);
            }
        }
        changed.then(|| pathvar::join(&entries))?
    } else {
        rebase_text(&value.raw, from, to)?
    };
    Some(EnvValue {
        kind: value.kind,
        raw,
    })
}

/// The variables the Workbench writes.
fn variables(layout: &Layout) -> Vec<String> {
    let mut out: Vec<String> = [
        "Path",
        "COMPOSER_HOME",
        "JAVA_HOME",
        "PNPM_HOME",
        "NODE_EXTRA_CA_CERTS",
    ]
    .map(String::from)
    .to_vec();
    for (name, _) in super::env_vars(layout) {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    out
}

/// The executable a `Run` command starts.
pub(crate) fn run_exe(command: &str) -> PathBuf {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => PathBuf::from(rest.split('"').next().unwrap_or(rest)),
        None => PathBuf::from(c.split(" --").next().unwrap_or(c)),
    }
}

fn plan_integration(
    layout: &Layout,
    from: &Path,
    keys: &Keys<'_>,
    plan: &mut RepairPlan,
) -> Result<()> {
    for name in variables(layout) {
        if let Some(before) = env::read(keys.user, &name)?
            && let Some(after) = rebase_value(&name, &before, from, &layout.root)
        {
            plan.vars.push(VarEdit {
                name,
                before,
                after,
            });
        }
    }
    if let Autostart::Other { command } = autostart::status(keys.run, &layout.workbench_exe())?
        && rebase_path(&run_exe(&command), from, &layout.root).is_some()
    {
        plan.run = Some(command);
    }
    let old = layout.at(from);
    plan.pep514 = pep514::read(&old)?
        .into_iter()
        .filter(|e| rebase_path(&e.install_path, from, &layout.root).is_some())
        .collect();
    plan.pep514_tags = plan.pep514.iter().map(|e| e.tag.clone()).collect();
    if let Some(shell) = keys.shell {
        let hosts: Vec<ShellHost> = hook::hook_status(layout, shell)?
            .hosts
            .into_iter()
            .filter(|h| h.installed && !h.current && names(&h.profile, from))
            .map(|h| h.host)
            .collect();
        if !hosts.is_empty() {
            plan.profile = Some(hook::plan_install(layout, shell, &hosts)?);
        }
    }
    Ok(())
}

/// What rewriting `from` into this root would do. Read-only.
pub fn plan_rebase(
    layout: &Layout,
    from: &Path,
    halves: Halves,
    keys: &Keys<'_>,
) -> Result<RepairPlan> {
    let mut plan = RepairPlan {
        from: from.to_path_buf(),
        to: layout.root.clone(),
        links: Vec::new(),
        files: Vec::new(),
        pips: Vec::new(),
        vars: Vec::new(),
        run: None,
        pep514: Vec::new(),
        pep514_tags: Vec::new(),
        profile: None,
        followups: Vec::new(),
        record: false,
        running: Vec::new(),
    };
    if same_folder(from, &layout.root) {
        return Ok(plan);
    }
    if halves.local {
        plan.links = plan_links(layout, from, &mut plan.followups)?;
        plan.files = plan_files(layout, from)?;
        plan.pips = plan_python(layout, from, &mut plan.followups)?;
        plan_followups(layout, from, &mut plan.followups);
    }
    if halves.integration {
        plan_integration(layout, from, keys, &mut plan)?;
    }
    Ok(plan)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    text::same_path(a, b)
}

/// The repair of this root as its record sees it: a moved root gets both
/// halves, a copied one only the local half, and `from` overrides the record.
pub fn plan_repair(
    layout: &Layout,
    id: &Identity,
    from: Option<&Path>,
    keys: &Keys<'_>,
) -> Result<RepairPlan> {
    let status = status(layout, id);
    let old = from
        .or_else(|| status.from())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| layout.root.clone());
    // The old folder still being a root means a copy: the user keeps it
    // integrated until this one is picked.
    let copy = crate::root::is_root(&old) && !same_folder(&old, &layout.root);
    let halves = Halves {
        local: true,
        integration: !copy,
    };
    let mut plan = plan_rebase(layout, &old, halves, keys)?;
    let other_pc = matches!(status, Status::OtherPc { .. });
    if other_pc {
        plan.followups.push(Followup {
            code: "other-pc",
            subject: String::new(),
        });
    }
    plan.record = status != Status::Same && status != Status::Unknown || from.is_some();
    plan.running = running(layout);
    Ok(plan)
}

/// Makes this root the integrated one: rewrites what names the root that is.
pub fn plan_integrate_here(layout: &Layout, keys: &Keys<'_>) -> Result<RepairPlan> {
    // A root still naming its old folder (a copy's junctions point into the
    // original) is repaired first.
    if status(layout, &Identity::current()).from().is_some() {
        return Err(migration(
            &layout.root,
            "repair this root first (wb root repair --apply)".into(),
        ));
    }
    let from = integrated_root(keys.user).unwrap_or_else(|| layout.root.clone());
    let halves = Halves {
        local: false,
        integration: true,
    };
    let mut plan = plan_rebase(layout, &from, halves, keys)?;
    plan.record = !plan.vars.is_empty() || plan.run.is_some();
    Ok(plan)
}

fn running(layout: &Layout) -> Vec<String> {
    let bin = layout.root.join("bin");
    SERVERS
        .iter()
        .filter(|n| !winproc::running_under(&bin, &[n]).is_empty())
        .map(|n| n.to_string())
        .collect()
}

// ------------------------------------------------------------------ apply

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Copied {
    path: PathBuf,
    copy: PathBuf,
    /// Hash of what the repair wrote: the undo refuses a file changed since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    written: Option<String>,
}

fn file_hash(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    fs::read(path)
        .ok()
        .map(|b| crate::util::hex(&Sha256::digest(&b)))
}

/// `changes.json` of the backup folder: what was there before.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Journal {
    schema: u32,
    from: PathBuf,
    links: Vec<LinkEdit>,
    files: Vec<Copied>,
    vars: Vec<VarEdit>,
    run: Option<String>,
    pep514: Vec<(String, String, PathBuf)>,
    profiles: Vec<Copied>,
    record: Option<Record>,
    record_written: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairOutcome {
    /// `None` when there was nothing to write.
    pub backup: Option<PathBuf>,
    pub changed_environment: bool,
}

fn json<T: Serialize>(dir: &Path, v: &T) -> Result<()> {
    let path = dir.join(JOURNAL);
    let text = serde_json::to_string_pretty(v).map_err(|e| Error::Json {
        path: path.clone(),
        source: e,
    })?;
    download::write_replace(&path, text.as_bytes())
}

fn copy_to(dir: &Path, n: usize, path: &Path) -> Result<Copied> {
    let copy = dir.join(format!(
        r"files\{n}-{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    if let Some(p) = copy.parent() {
        fs::create_dir_all(p).map_err(|e| Error::io(p, e))?;
    }
    fs::copy(path, &copy).map_err(|e| Error::io(path, e))?;
    Ok(Copied {
        path: path.to_path_buf(),
        copy,
        written: None,
    })
}

fn migration(what: &Path, message: String) -> Error {
    Error::Migration {
        what: what.display().to_string(),
        message,
    }
}

/// Nginx only gets a configuration that `nginx -t` accepts: the rewritten
/// one is tested before anything changes.
fn test_nginx(layout: &Layout, plan: &RepairPlan, runner: &dyn Runner) -> Result<()> {
    let conf = layout.nginx_conf_dir();
    let edits: Vec<(PathBuf, String)> = plan
        .files
        .iter()
        .filter_map(|f| {
            let rel = f.path.strip_prefix(&conf).ok()?;
            Some((rel.to_path_buf(), f.new.clone()))
        })
        .collect();
    if edits.is_empty() {
        return Ok(());
    }
    let current = Tool::Nginx.dir(layout).join("current");
    let version = plan.links.iter().find(|l| l.link == current);
    let test = nginxconf::test_edited(layout, runner, version.map(|l| l.to.as_path()), &edits)?;
    if !test.ok {
        return Err(Error::NginxTest {
            output: test.output,
        });
    }
    Ok(())
}

/// Applies a plan: refuses while a server runs or when something changed
/// since the plan, writes the journal and then each change.
pub fn apply(
    layout: &Layout,
    plan: &RepairPlan,
    keys: &Keys<'_>,
    runner: &dyn Runner,
    id: &Identity,
) -> Result<RepairOutcome> {
    if plan.is_noop() {
        return Ok(RepairOutcome {
            backup: None,
            changed_environment: false,
        });
    }
    let now = if plan.links.is_empty() && plan.files.is_empty() && plan.pips.is_empty() {
        plan.running.clone()
    } else {
        running(layout)
    };
    if !now.is_empty() {
        return Err(migration(
            &layout.root,
            format!("stop the services first: {} running", now.join(", ")),
        ));
    }
    for f in &plan.files {
        if fs::read_to_string(&f.path).ok().as_deref() != Some(f.current.as_str()) {
            return Err(Error::FileChanged {
                path: f.path.clone(),
            });
        }
    }
    for v in &plan.vars {
        if env::read(keys.user, &v.name)?.as_ref() != Some(&v.before) {
            return Err(Error::EnvChanged {
                name: v.name.clone(),
            });
        }
    }

    test_nginx(layout, plan, runner)?;

    let names: Vec<&str> = plan.vars.iter().map(|v| v.name.as_str()).collect();
    let dir = if names.is_empty() {
        backup::new_backup_dir(layout, LABEL)?.0
    } else {
        backup::backup_environment(layout, LABEL, keys.user, &names)?
    };
    let mut j = Journal {
        schema: 1,
        from: plan.from.clone(),
        links: plan.links.clone(),
        vars: plan.vars.clone(),
        run: plan.run.clone(),
        pep514: plan
            .pep514
            .iter()
            .map(|e| (e.tag.clone(), e.version.clone(), e.install_path.clone()))
            .collect(),
        record: read_record(layout),
        record_written: plan.record,
        ..Journal::default()
    };
    let mut n = 0;
    let mut save = |path: &Path| -> Result<Copied> {
        n += 1;
        copy_to(&dir, n, path)
    };
    for f in &plan.files {
        j.files.push(save(&f.path)?);
    }
    for version in &plan.pips {
        for exe in entries_of(&version.join("Scripts")) {
            if exe_names(&exe).is_some_and(|x| x.starts_with("pip")) {
                j.files.push(save(&exe)?);
            }
        }
    }
    for p in plan.profile.iter().flat_map(|h| &h.profiles) {
        if p.path.is_file() {
            j.profiles.push(save(&p.path)?);
        }
    }
    // Written before the first change: an interruption still leaves the list.
    json(&dir, &j)?;

    for l in &plan.links {
        junction::switch(&l.link, &l.to)?;
    }
    for f in &plan.files {
        download::write_replace(&f.path, f.new.as_bytes())?;
    }
    for version in &plan.pips {
        python::write_launchers(layout, runner, version)?;
    }
    for v in &plan.vars {
        env::write(keys.user, &v.name, &v.after)?;
    }
    if plan.run.is_some() {
        autostart::enable(keys.run, &layout.workbench_exe(), true)?;
    }
    if !plan.pep514.is_empty() {
        let entries: Vec<pep514::Entry> = plan
            .pep514
            .iter()
            .filter_map(|e| {
                let path = rebase_path(&e.install_path, &plan.from, &layout.root)?;
                path.is_dir().then(|| pep514::Entry {
                    install_path: path,
                    ..e.clone()
                })
            })
            .collect();
        // A test root has a key of its own for each path.
        if !layout.is_real() {
            pep514::clear(&layout.at(&plan.from))?;
        }
        pep514::sync(layout, &entries)?;
    }
    if let (Some(h), Some(shell)) = (&plan.profile, keys.shell) {
        hook::apply_hook(layout, shell, h)?;
    }
    if plan.record {
        write_record(layout, id)?;
    }
    for f in j.files.iter_mut().chain(&mut j.profiles) {
        f.written = file_hash(&f.path);
    }
    json(&dir, &j)?;
    Ok(RepairOutcome {
        backup: Some(dir),
        changed_environment: plan.has_registry(),
    })
}

// ------------------------------------------------------------------- undo

/// What [`apply_undo`] puts back, from a `<ts>-root` backup folder.
#[derive(Debug, Clone, Serialize)]
pub struct UndoPlan {
    pub dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub vars: Vec<String>,
    pub links: Vec<LinkEdit>,
    /// Junctions whose old target does not exist: they stay as they are.
    pub links_kept: Vec<PathBuf>,
    #[serde(skip)]
    journal: Journal,
}

pub fn plan_undo(layout: &Layout, dir: &Path) -> Result<UndoPlan> {
    let path = dir.join(JOURNAL);
    let inside = dir
        .parent()
        .is_some_and(|p| same_folder(p, &layout.backup_dir()));
    if !inside {
        return Err(migration(dir, "not a folder of data\\backup".into()));
    }
    let text = fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
    let journal: Journal =
        serde_json::from_str(&text).map_err(|e| Error::Json { path, source: e })?;
    let (links, kept): (Vec<_>, Vec<_>) =
        journal.links.iter().cloned().partition(|l| l.from.is_dir());
    Ok(UndoPlan {
        dir: dir.to_path_buf(),
        files: journal
            .files
            .iter()
            .chain(&journal.profiles)
            .map(|f| f.path.clone())
            .collect(),
        vars: journal.vars.iter().map(|v| v.name.clone()).collect(),
        links,
        links_kept: kept.into_iter().map(|l| l.link).collect(),
        journal,
    })
}

/// Puts back, in the reverse order: the record, the profile, the registry,
/// the files and the junctions.
pub fn apply_undo(layout: &Layout, plan: &UndoPlan, keys: &Keys<'_>) -> Result<()> {
    let j = &plan.journal;
    // What changed after the repair is someone's work: nothing is undone.
    for v in &j.vars {
        if env::read(keys.user, &v.name)?.as_ref() != Some(&v.after) {
            return Err(Error::EnvChanged {
                name: v.name.clone(),
            });
        }
    }
    for f in j.files.iter().chain(&j.profiles) {
        if f.written.is_some() && file_hash(&f.path) != f.written {
            return Err(Error::FileChanged {
                path: f.path.clone(),
            });
        }
    }
    // Without a record before, one with the old path brings the finding back.
    let record = j.record.clone().or_else(|| {
        read_record(layout).map(|r| Record {
            path: j.from.clone(),
            ..r
        })
    });
    match &record {
        Some(r) if j.record_written => {
            let text = serde_json::to_string_pretty(r).map_err(|e| Error::Json {
                path: record_path(layout),
                source: e,
            })?;
            download::write_replace(&record_path(layout), text.as_bytes())?;
        }
        _ => {}
    }
    for f in &j.profiles {
        let bytes = fs::read(&f.copy).map_err(|e| Error::io(&f.copy, e))?;
        download::write_replace(&f.path, &bytes)?;
    }
    if !j.pep514.is_empty() {
        let entries: Vec<pep514::Entry> = j
            .pep514
            .iter()
            .map(|(tag, version, install_path)| pep514::Entry {
                tag: tag.clone(),
                version: version.clone(),
                install_path: install_path.clone(),
            })
            .collect();
        if !layout.is_real() {
            pep514::clear(layout)?;
        }
        pep514::sync(&layout.at(&j.from), &entries)?;
    }
    if let Some(command) = &j.run {
        env::write(
            keys.run,
            "Workbench",
            &EnvValue {
                kind: env::ValueKind::Sz,
                raw: command.clone(),
            },
        )?;
    }
    for v in &j.vars {
        env::write(keys.user, &v.name, &v.before)?;
    }
    for f in &j.files {
        let bytes = fs::read(&f.copy).map_err(|e| Error::io(&f.copy, e))?;
        download::write_replace(&f.path, &bytes)?;
    }
    for l in &plan.links {
        junction::switch(&l.link, &l.from)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

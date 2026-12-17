//! `wb site …` (phase 9).
//!
//! Every change of the sites is simulated without `--apply`: it shows the
//! diff of `etc\sites.json` and the files of `etc\nginx` that change. With
//! `--apply`, `nginx -t` runs first; a refusal changes nothing.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Args, Subcommand};
use workbench_core::platform::exec::RealRunner;
use workbench_core::web::nginxconf::ChangeKind;
use workbench_core::web::sites::{Listen, Problem, Site, SiteEntry, SitesFile, slashes};
use workbench_core::web::{Change, dns, sites};
use workbench_core::{Error, Layout, web};

use super::service::TrayCtx;
use super::{OnOff, service};
use crate::ctx::{print_json, simulation};

/// The options of `wb site add` and `wb site set`.
#[derive(Args, Default)]
pub struct SiteOpts {
    /// The folder (its public\ is the document root when it has one).
    #[arg(long)]
    folder: Option<PathBuf>,
    /// The domains (replace <name>.test); `*.` of each is added.
    #[arg(long = "domain")]
    domains: Vec<String>,
    /// Add a domain.
    #[arg(long = "add-domain")]
    add_domains: Vec<String>,
    /// Remove a domain.
    #[arg(long = "remove-domain")]
    remove_domains: Vec<String>,
    /// PHP of the site: active (default) or a line like 8.4.
    #[arg(long)]
    php: Option<String>,
    /// HTTPS on or off (default on).
    #[arg(long, value_enum)]
    https: Option<OnOff>,
    /// Upload limit (client_max_body_size), like 50M; "default" for 2000M.
    #[arg(long)]
    max_body: Option<String>,
    /// The alias <name>.localhost and *.<name>.localhost (on by default).
    #[arg(long, value_enum)]
    localhost: Option<OnOff>,
    /// An extra listener answering any name, like 127.0.0.1:8000.
    #[arg(long)]
    listen: Option<String>,
    /// The extra listener uses HTTPS.
    #[arg(long)]
    listen_https: bool,
    /// Remove the extra listeners.
    #[arg(long)]
    no_listen: bool,
}

impl SiteOpts {
    fn edit(&self) -> SiteEdit {
        SiteEdit {
            root: self.folder.clone(),
            domains: self.domains.clone(),
            add_domains: self.add_domains.clone(),
            remove_domains: self.remove_domains.clone(),
            php: self.php.clone(),
            https: self.https.map(|o| o == OnOff::On),
            max_body: self.max_body.clone(),
            localhost: self.localhost.map(|o| o == OnOff::On),
            listen: self.listen.clone(),
            listen_https: self.listen_https,
            no_listen: self.no_listen,
        }
    }
}

#[derive(Subcommand)]
pub enum SiteCommand {
    /// The sites (automatic from the roots, and manual), with their problems.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Open a site in the browser.
    Open { name: String },
    /// Add a manual site (any folder).
    Add {
        name: String,
        #[command(flatten)]
        opts: SiteOpts,
        #[arg(long)]
        apply: bool,
    },
    /// Change a site.
    Set {
        name: String,
        #[command(flatten)]
        opts: SiteOpts,
        #[arg(long)]
        apply: bool,
    },
    /// Remove a manual site, or the adjustments of an automatic one.
    Remove {
        name: String,
        #[arg(long)]
        apply: bool,
    },
    /// Leave an automatic site out.
    Hide {
        name: String,
        #[arg(long)]
        apply: bool,
    },
    /// Bring back a hidden site.
    Show {
        name: String,
        #[arg(long)]
        apply: bool,
    },
    /// A GET of each site on 127.0.0.1 (HTTPS with the CA of the Workbench),
    /// with the PHP that answered.
    Check {
        name: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Import the sites of Laragon (roots, extra listeners, PHP by composer.json).
    ImportLaragon {
        /// The Laragon folder (default C:\laragon).
        #[arg(long)]
        from: Option<PathBuf>,
        #[arg(long)]
        apply: bool,
    },
    /// The folders whose subfolders are sites.
    Roots {
        #[arg(long)]
        add: Option<PathBuf>,
        #[arg(long)]
        remove: Option<PathBuf>,
        #[arg(long)]
        apply: bool,
    },
}

/// What `wb site add` and `wb site set` change.
#[derive(Debug, Default)]
pub struct SiteEdit {
    pub root: Option<PathBuf>,
    pub domains: Vec<String>,
    pub add_domains: Vec<String>,
    pub remove_domains: Vec<String>,
    pub php: Option<String>,
    pub https: Option<bool>,
    pub max_body: Option<String>,
    pub localhost: Option<bool>,
    pub listen: Option<String>,
    pub listen_https: bool,
    pub no_listen: bool,
}

fn problem_text(p: &Problem) -> String {
    match p {
        Problem::RootMissing => "the folder does not exist".into(),
        Problem::PhpMissing { php } => format!("PHP {php} is not installed"),
        Problem::DomainDuplicate { domain, other } => format!("{domain} is taken by {other}"),
        Problem::BadName => "the folder name cannot be a domain (letters, digits, - and _)".into(),
    }
}

fn php_text(s: &Site) -> String {
    match (&s.php, s.php_choice.as_str()) {
        (Some(p), "active") => format!("{} (active)", p.version),
        (Some(p), _) => p.version.clone(),
        (None, c) => format!("{c} (missing)"),
    }
}

pub fn list(layout: &Layout, json: bool) -> Result<ExitCode, Error> {
    let sites = sites::list(layout)?;
    if json {
        print_json(&sites);
        return Ok(ExitCode::SUCCESS);
    }
    let f = sites::load(layout)?;
    if sites.is_empty() {
        println!("No sites. Roots: {}", f.roots.join(", "));
        return Ok(ExitCode::SUCCESS);
    }
    for s in &sites {
        let mark = if s.problems.is_empty() { ' ' } else { '!' };
        let https = if s.https { "https" } else { "http " };
        println!(
            "{mark} {:<32} {https}  PHP {:<16} {}",
            s.domains.first().cloned().unwrap_or_else(|| s.name.clone()),
            php_text(s),
            s.root.display()
        );
        for d in s.domains.iter().skip(1) {
            println!("    also {d}");
        }
        for l in &s.listen {
            println!(
                "    also {} ({}{})",
                l.address,
                if l.https { "https" } else { "http" },
                if l.default { ", any name" } else { "" }
            );
        }
        if let (Some(c), Some(p)) = (&s.composer_php, &s.php) {
            println!("    composer.json asks for PHP {c} (site: {})", p.version);
        }
        for p in &s.problems {
            println!("    ! {}", problem_text(p));
        }
    }
    println!();
    println!(
        "{} site(s). Roots: {}. Definition: {}{}",
        sites.len(),
        f.roots.join(", "),
        layout.sites_path().display(),
        if sites::exists(layout) {
            ""
        } else {
            " (not written yet)"
        }
    );
    Ok(ExitCode::SUCCESS)
}

pub fn print_change(c: &Change) {
    if c.sites_diff.is_empty() {
        println!("etc\\sites.json: no change");
    } else {
        println!("etc\\sites.json:");
        print!("{}", c.sites_diff);
    }
    if c.plan.changes.is_empty() {
        println!("etc\\nginx: up to date");
    } else {
        println!("etc\\nginx:");
        for ch in &c.plan.changes {
            let k = match ch.kind {
                ChangeKind::Added => "+",
                ChangeKind::Changed => "~",
                ChangeKind::Removed => "-",
            };
            println!("  {k} {}", ch.path);
            for line in ch.diff.lines() {
                println!("      {line}");
            }
        }
    }
    if !c.plan.without_cert.is_empty() {
        println!(
            "  HTTPS waits for the certificate of: {} (wb ssl init)",
            c.plan.without_cert.join(", ")
        );
    }
}

pub fn after_apply(layout: &Layout, c: &Change) {
    let Some(a) = &c.applied else { return };
    if a.test.tested {
        println!("nginx -t: {}", a.test.output.lines().last().unwrap_or("ok"));
    } else {
        println!("{}", a.test.output);
    }
    if let Some(b) = &a.backup {
        println!("Previous etc\\nginx in {}", b.display());
    }
    if a.hosts_changed {
        println!("{}", web::hosts_hint(dns::serves_windows(layout)));
    }
}

/// With the tray open: the PHP groups follow the sites and Nginx reloads.
pub fn tell_tray(t: &TrayCtx<'_>) -> Result<(), Error> {
    match service::web_apply(t)? {
        Some(lines) => {
            for l in lines.iter().filter(|l| !l.starts_with("nginx -t")) {
                println!("{l}");
            }
        }
        None => println!(
            "The Workbench tray is not running: Nginx uses this configuration when it starts."
        ),
    }
    Ok(())
}

pub fn run_change(
    t: &TrayCtx<'_>,
    new: &SitesFile,
    apply: bool,
    what: &str,
) -> Result<ExitCode, Error> {
    let c = web::change_sites(t.layout, &RealRunner, new, apply)?;
    print_change(&c);
    if apply {
        after_apply(t.layout, &c);
        tell_tray(t)?;
    } else {
        simulation(what);
    }
    Ok(ExitCode::SUCCESS)
}

pub fn find<'a>(sites: &'a [Site], name: &str) -> Result<&'a Site, Error> {
    let n = name.trim().to_ascii_lowercase();
    sites
        .iter()
        .find(|s| s.name == n || s.domains.contains(&n))
        .ok_or_else(|| Error::Site {
            name: name.into(),
            message: "no such site (wb site list)".into(),
        })
}

fn entry_mut<'a>(f: &'a mut SitesFile, name: &str) -> &'a mut SiteEntry {
    f.sites.entry(name.to_string()).or_default()
}

fn apply_edit(e: &mut SiteEntry, name: &str, edit: &SiteEdit) {
    if let Some(r) = &edit.root {
        e.root = Some(slashes(r));
    }
    let mut domains = e
        .domains
        .clone()
        .unwrap_or_else(|| vec![format!("{name}.test")]);
    let mut touched = false;
    if !edit.domains.is_empty() {
        domains = edit
            .domains
            .iter()
            .map(|d| d.to_ascii_lowercase())
            .collect();
        touched = true;
    }
    for d in &edit.add_domains {
        let d = d.to_ascii_lowercase();
        if !domains.contains(&d) {
            domains.push(d);
        }
        touched = true;
    }
    for d in &edit.remove_domains {
        domains.retain(|x| !x.eq_ignore_ascii_case(d));
        touched = true;
    }
    if touched {
        e.domains = if domains == [format!("{name}.test")] {
            None
        } else {
            Some(domains)
        };
    }
    if let Some(p) = &edit.php {
        e.php = (p != "active").then(|| p.clone());
    }
    if let Some(h) = edit.https {
        e.https = (!h).then_some(false);
    }
    if let Some(m) = &edit.max_body {
        e.client_max_body_size = (!m.is_empty() && m != "default").then(|| m.clone());
    }
    if let Some(l) = edit.localhost {
        e.localhost = l.then_some(true);
    }
    if edit.no_listen {
        e.listen.clear();
    }
    if let Some(a) = &edit.listen {
        e.listen.retain(|l| l.address != *a);
        e.listen.push(Listen {
            address: a.clone(),
            https: edit.listen_https,
            default: true,
        });
    }
}

/// `wb site add <name> --folder <folder> …`: a manual site.
pub fn add(t: &TrayCtx<'_>, name: &str, edit: &SiteEdit, apply: bool) -> Result<ExitCode, Error> {
    let layout = t.layout;
    let name = name.trim().to_ascii_lowercase();
    let mut f = sites::load(layout)?;
    if f.sites.get(&name).is_some_and(|e| e.root.is_some()) {
        return Err(Error::Site {
            name,
            message: "already exists (wb site set changes it)".into(),
        });
    }
    let Some(root) = &edit.root else {
        return Err(Error::Site {
            name,
            message: "a manual site needs --folder <folder>".into(),
        });
    };
    if !root.is_absolute() {
        return Err(Error::Site {
            name,
            message: "--folder must be an absolute folder".into(),
        });
    }
    let e = entry_mut(&mut f, &name);
    apply_edit(e, &name, edit);
    // The document root: public\ when the folder has one.
    e.root = Some(slashes(&sites::document_root(root)));
    run_change(t, &f, apply, "add the site")
}

/// `wb site set <name> …`.
pub fn set(t: &TrayCtx<'_>, name: &str, edit: &SiteEdit, apply: bool) -> Result<ExitCode, Error> {
    let layout = t.layout;
    let all = sites::list(layout)?;
    let s = find(&all, name)?;
    let mut f = sites::load(layout)?;
    let key = s.name.clone();
    apply_edit(entry_mut(&mut f, &key), &key, edit);
    if f.sites.get(&key).is_some_and(SiteEntry::is_empty) {
        f.sites.remove(&key);
    }
    run_change(t, &f, apply, "change the site")
}

/// `wb site remove <name>`: a manual site leaves `sites.json`; an
/// automatic one loses its adjustments (`wb site hide` leaves it out).
pub fn remove(t: &TrayCtx<'_>, name: &str, apply: bool) -> Result<ExitCode, Error> {
    let layout = t.layout;
    let all = sites::list(layout)?;
    let s = find(&all, name)?;
    let mut f = sites::load(layout)?;
    if f.sites.remove(&s.name).is_none() {
        println!(
            "{} is an automatic site without adjustments: its folder makes it. To leave it out: wb site hide {}",
            s.name, s.name
        );
        return Ok(ExitCode::SUCCESS);
    }
    run_change(t, &f, apply, "remove the site")
}

/// `wb site hide|show <name>`.
pub fn hide(t: &TrayCtx<'_>, name: &str, hide: bool, apply: bool) -> Result<ExitCode, Error> {
    let layout = t.layout;
    let n = name.trim().to_ascii_lowercase();
    let mut f = sites::load(layout)?;
    if hide {
        if !f.hidden.contains(&n) {
            f.hidden.push(n);
            f.hidden.sort();
        }
    } else {
        f.hidden.retain(|h| *h != n);
    }
    run_change(
        t,
        &f,
        apply,
        if hide {
            "hide the site"
        } else {
            "show the site"
        },
    )
}

/// `wb site roots [add|remove <folder>]`.
pub fn roots(
    t: &TrayCtx<'_>,
    add: Option<&Path>,
    remove: Option<&Path>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let layout = t.layout;
    let mut f = sites::load(layout)?;
    if add.is_none() && remove.is_none() {
        for r in &f.roots {
            println!("{r}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(a) = add {
        let a = slashes(a);
        if !f.roots.iter().any(|r| r.eq_ignore_ascii_case(&a)) {
            f.roots.push(a);
        }
    }
    if let Some(r) = remove {
        let r = slashes(r);
        f.roots.retain(|x| !x.eq_ignore_ascii_case(&r));
    }
    run_change(t, &f, apply, "change the roots")
}

/// `wb site open <name>`: the site in the browser.
pub fn open(layout: &Layout, name: &str) -> Result<ExitCode, Error> {
    let all = sites::list(layout)?;
    let url = find(&all, name)?.url();
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map_err(|e| Error::Io {
            path: PathBuf::from("rundll32.exe"),
            source: e,
        })?;
    println!("Opened {url}");
    Ok(ExitCode::SUCCESS)
}

// ------------------------------------------------------------------ check, import, hosts

/// `wb site check [<site>|--all]`: a GET of each site on the loopback,
/// with the PHP that answered. Fails when a site does not answer or runs
/// another PHP.
pub fn check(layout: &Layout, name: Option<&str>, json: bool) -> Result<ExitCode, Error> {
    let all = sites::list(layout)?;
    let chosen: Vec<&Site> = match name {
        Some(n) => vec![find(&all, n)?],
        None => all.iter().filter(|s| s.servable()).collect(),
    };
    let web_settings = workbench_core::appsettings::load(layout)?.web;
    let results: Vec<web::SiteCheck> = chosen
        .iter()
        .map(|s| web::check_site(layout, s, &web_settings))
        .collect();
    let failed = results
        .iter()
        .filter(|r| !r.ok || r.status.is_none())
        .count();
    if json {
        print_json(&results);
    } else {
        for r in &results {
            let mark = if r.ok && r.status.is_some() {
                "ok"
            } else {
                "!!"
            };
            let status = r
                .status
                .map(|s| s.to_string())
                .unwrap_or_else(|| "---".into());
            let php = match (&r.php, &r.expected_php) {
                (Some(p), _) => format!("PHP {p}"),
                (None, Some(_)) => "PHP not seen".into(),
                (None, None) => "no PHP".into(),
            };
            println!("{mark} {status} {:<44} {php}", r.url);
            if let Some(e) = &r.error {
                println!("     {e}");
            }
        }
        println!();
        println!("{} site(s), {failed} with a problem.", results.len());
    }
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// `wb site import-laragon [--from <folder>]`: the sites of Laragon.
pub fn import_laragon(
    t: &TrayCtx<'_>,
    from: Option<&Path>,
    apply: bool,
) -> Result<ExitCode, Error> {
    let from = from
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(r"C:\laragon"));
    let f = sites::load(t.layout)?;
    let php = sites::PhpChoices::load(t.layout)?;
    let i = sites::import_laragon(&from, &f, &php)?;
    println!("Sites of Laragon ({}): {}", from.display(), i.found.len());
    for (name, domain, root) in &i.found {
        println!("  {name:<32} {domain:<40} {root}");
    }
    println!();
    for n in &i.notes {
        println!("- {n}");
    }
    println!();
    run_change(t, &i.file, apply, "import the sites")
}

pub fn site_command(t: &service::TrayCtx<'_>, cmd: &SiteCommand) -> Result<ExitCode, Error> {
    let l = t.layout;
    match cmd {
        SiteCommand::List { json } => list(l, *json),
        SiteCommand::Open { name } => open(l, name),
        SiteCommand::Add { name, opts, apply } => add(t, name, &opts.edit(), *apply),
        SiteCommand::Set { name, opts, apply } => set(t, name, &opts.edit(), *apply),
        SiteCommand::Remove { name, apply } => remove(t, name, *apply),
        SiteCommand::Hide { name, apply } => hide(t, name, true, *apply),
        SiteCommand::Show { name, apply } => hide(t, name, false, *apply),
        SiteCommand::Roots { add, remove, apply } => {
            roots(t, add.as_deref(), remove.as_deref(), *apply)
        }
        SiteCommand::Check { name, json } => check(l, name.as_deref(), *json),
        SiteCommand::ImportLaragon { from, apply } => import_laragon(t, from.as_deref(), *apply),
    }
}

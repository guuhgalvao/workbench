//! The Sites and Nginx screens (phase 9): the sites, their changes (planned,
//! tested with `nginx -t`, then applied, and the PHP groups following),
//! HTTPS (the CA, its trust, the certificates) and the `hosts` file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use workbench_core::appsettings::{self, Web};
use workbench_core::platform::exec::RealRunner;
use workbench_core::tools::{self, Tool};
use workbench_core::web::nginxconf::{self, ChangeKind, TestResult};
use workbench_core::web::sites::{self, Listen, Site, SiteEntry, SitesFile, slashes};
use workbench_core::web::ssl::{self, Status as SslStatus};
use workbench_core::{doctor, web};

use crate::actions;
use crate::i18n;
use crate::state::{AppState, lock};
use crate::tr;
use crate::tray;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// A PHP line a site can choose.
#[derive(Debug, Serialize)]
pub struct PhpLine {
    pub line: String,
    pub version: String,
}

/// The `hosts` file against the names of the sites.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostsInfo {
    pub path: String,
    pub block: bool,
    pub names: Vec<String>,
    pub missing: Vec<String>,
    /// The command for an elevated PowerShell.
    pub command: String,
}

/// The CA outside the browsers (phase 10): the bundle of PHP and Node.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaOutside {
    pub bundle: ssl::BundleState,
    pub bundle_path: String,
    /// `curl.cainfo` and `openssl.cafile` of the profile point to the bundle.
    pub profile_uses_bundle: bool,
    /// The command that switches the profile (it shows the diff of every
    /// php.ini first; `--apply` writes them, with backups).
    pub profile_command: String,
    /// `NODE_EXTRA_CA_CERTS` in the user environment.
    pub node_env: Option<String>,
    /// What it should be (the certificate of the CA).
    pub node_want: String,
}

fn ca_outside(state: &AppState) -> CaOutside {
    let l = &state.layout;
    let uses = workbench_core::php::profile::load(&l.profile_path())
        .map(|p| {
            ["curl.cainfo", "openssl.cafile"].iter().all(|k| {
                p.paths
                    .get(k)
                    .is_some_and(|v| v.ends_with("/etc/ssl/cacert-workbench.pem"))
            })
        })
        .unwrap_or(false);
    CaOutside {
        bundle: ssl::bundle_state(l),
        bundle_path: l.ca_bundle_path().display().to_string(),
        profile_uses_bundle: uses,
        profile_command: "wb php profile ca-bundle on --all".into(),
        node_env: workbench_core::platform::env::read(
            &state.user,
            workbench_core::integration::NODE_EXTRA_CA_CERTS,
        )
        .ok()
        .flatten()
        .map(|v| v.raw),
        node_want: ssl::ca_crt(l).display().to_string(),
    }
}

/// Everything the Sites and Nginx screens show.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebView {
    pub sites: Vec<Site>,
    pub roots: Vec<String>,
    pub written: bool,
    pub php_lines: Vec<PhpLine>,
    /// The active PHP version (`8.4.28`).
    pub active_php: Option<String>,
    pub nginx_installed: bool,
    pub nginx_active: Option<String>,
    /// Files of `etc\nginx` that differ from what the sites give.
    pub config_changes: usize,
    pub ssl: SslStatus,
    pub ca_outside: CaOutside,
    pub hosts: HostsInfo,
    pub web: Web,
    /// `C:\laragon` has sites to import.
    pub laragon: Option<String>,
    pub conf_dir: String,
    pub logs_dir: String,
}

fn hosts_info(state: &AppState, list: &[Site]) -> HostsInfo {
    let names = sites::hosts_names(list);
    let path = doctor::hosts_path(&state.layout);
    let text = std::fs::read(&path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let (present, block) = doctor::hosts_names(&text);
    let missing = names
        .iter()
        .filter(|n| !present.contains(n))
        .cloned()
        .collect();
    HostsInfo {
        path: path.display().to_string(),
        block,
        names,
        missing,
        command: "wb admin run hosts --apply".to_string(),
    }
}

fn laragon_dir(state: &AppState) -> PathBuf {
    if state.layout.is_real() {
        PathBuf::from(r"C:\laragon")
    } else {
        state.layout.root.join("laragon")
    }
}

fn trust() -> Box<dyn ssl::Trust> {
    Box::new(ssl::UserRoot)
}

fn view(state: &AppState) -> Result<WebView, String> {
    let l = &state.layout;
    let f = sites::load(l).map_err(err)?;
    let choices = sites::PhpChoices::load(l).map_err(err)?;
    let list = sites::resolve(&f, &choices);
    let nginx = tools::discover(l, Tool::Nginx).map_err(err)?;
    let active = tools::active(l, &nginx)
        .ok()
        .and_then(|a| a.install().map(|i| i.version.to_string()));
    let web_settings = appsettings::load(l).map_err(err)?.web;
    let config_changes = nginxconf::plan_with(l, list.clone(), &web_settings)
        .map(|p| p.changes.len())
        .unwrap_or(0);
    let lar = laragon_dir(state);
    Ok(WebView {
        ssl: ssl::status(l, &list, trust().as_ref()),
        ca_outside: ca_outside(state),
        hosts: hosts_info(state, &list),
        roots: f.roots.clone(),
        written: sites::exists(l),
        php_lines: choices
            .lines
            .values()
            .map(|p| PhpLine {
                line: p.line.clone(),
                version: p.version.clone(),
            })
            .collect(),
        active_php: choices.active.as_ref().map(|p| p.version.clone()),
        nginx_installed: !nginx.installs.is_empty(),
        nginx_active: active,
        config_changes,
        web: web_settings,
        laragon: lar
            .join(r"etc\nginx\sites-enabled")
            .is_dir()
            .then(|| lar.display().to_string()),
        conf_dir: l.nginx_conf_dir().display().to_string(),
        logs_dir: l.nginx_logs().display().to_string(),
        sites: list,
    })
}

#[tauri::command]
pub async fn get_web(app: AppHandle) -> Result<WebView, String> {
    blocking(move || {
        use tauri::Manager;
        view(&app.state::<AppState>())
    })
    .await
}

/// The favicons of the sites that have one (read from the document root,
/// the site is not requested), by name, as `data:` URLs.
#[tauri::command]
pub async fn get_site_icons(
    app: AppHandle,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let l = &state.layout;
        let f = sites::load(l).map_err(err)?;
        let choices = sites::PhpChoices::load(l).map_err(err)?;
        Ok(sites::resolve(&f, &choices)
            .into_iter()
            .filter_map(|s| sites::favicon_data_url(&s.root).map(|u| (s.name, u)))
            .collect())
    })
    .await
}

// ------------------------------------------------------------------ changes

/// What the window edits in a site (only the fields given change).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteEdit {
    pub domains: Option<Vec<String>>,
    pub php: Option<String>,
    pub https: Option<bool>,
    /// `""` for the default (2000M).
    pub max_body: Option<String>,
    pub localhost: Option<bool>,
    /// `""` removes the extra listener.
    pub listen: Option<String>,
    #[serde(default)]
    pub listen_https: bool,
}

/// A change of the sites asked by the window.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SiteChange {
    Set {
        name: String,
        edit: SiteEdit,
    },
    Add {
        name: String,
        folder: String,
        edit: SiteEdit,
    },
    Remove {
        name: String,
    },
    Hide {
        name: String,
    },
    Show {
        name: String,
    },
    AddRoot {
        dir: String,
    },
    RemoveRoot {
        dir: String,
    },
    ImportLaragon,
}

fn apply_edit(e: &mut SiteEntry, name: &str, edit: &SiteEdit) {
    if let Some(d) = &edit.domains {
        let d: Vec<String> = d
            .iter()
            .map(|x| x.trim().to_ascii_lowercase())
            .filter(|x| !x.is_empty())
            .collect();
        e.domains = (d != [format!("{name}.test")]).then_some(d);
    }
    if let Some(p) = &edit.php {
        e.php = (p != "active").then(|| p.clone());
    }
    if let Some(h) = edit.https {
        e.https = (!h).then_some(false);
    }
    if let Some(m) = &edit.max_body {
        let m = m.trim();
        e.client_max_body_size = (!m.is_empty()).then(|| m.to_string());
    }
    if let Some(l) = edit.localhost {
        e.localhost = l.then_some(true);
    }
    if let Some(a) = &edit.listen {
        e.listen.clear();
        let a = a.trim();
        if !a.is_empty() {
            e.listen.push(Listen {
                address: a.to_string(),
                https: edit.listen_https,
                default: true,
            });
        }
    }
}

fn changed_file(state: &AppState, change: &SiteChange) -> Result<(SitesFile, Vec<String>), String> {
    let l = &state.layout;
    let mut f = sites::load(l).map_err(err)?;
    let mut notes = Vec::new();
    match change {
        SiteChange::Set { name, edit } => {
            let e = f.sites.entry(name.clone()).or_default();
            apply_edit(e, name, edit);
            if f.sites.get(name).is_some_and(SiteEntry::is_empty) {
                f.sites.remove(name);
            }
        }
        SiteChange::Add { name, folder, edit } => {
            let name = name.trim().to_ascii_lowercase();
            let root = sites::document_root(Path::new(folder));
            let e = f.sites.entry(name.clone()).or_default();
            apply_edit(e, &name, edit);
            e.root = Some(slashes(&root));
        }
        SiteChange::Remove { name } => {
            f.sites.remove(name);
        }
        SiteChange::Hide { name } => {
            if !f.hidden.contains(name) {
                f.hidden.push(name.clone());
                f.hidden.sort();
            }
        }
        SiteChange::Show { name } => f.hidden.retain(|h| h != name),
        SiteChange::AddRoot { dir } => {
            let d = slashes(Path::new(dir));
            if !f.roots.iter().any(|r| r.eq_ignore_ascii_case(&d)) {
                f.roots.push(d);
            }
        }
        SiteChange::RemoveRoot { dir } => {
            f.roots.retain(|r| !r.eq_ignore_ascii_case(dir));
        }
        SiteChange::ImportLaragon => {
            let php = sites::PhpChoices::load(l).map_err(err)?;
            let i = sites::import_laragon(&laragon_dir(state), &f, &php).map_err(err)?;
            notes = i.notes;
            f = i.file;
        }
    }
    Ok((f, notes))
}

/// A file of `etc\nginx` that changes.
#[derive(Debug, Serialize)]
pub struct FileChange {
    pub path: String,
    pub kind: &'static str,
    pub diff: String,
}

/// A planned change of the sites.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePlan {
    pub sites_diff: String,
    pub files: Vec<FileChange>,
    pub without_cert: Vec<String>,
    pub notes: Vec<String>,
    /// The `nginx -t` of the plan (when Nginx is installed).
    pub test: TestResult,
}

/// Plans a change (and runs `nginx -t` on it); the plan waits for
/// [`apply_site_change`].
#[tauri::command]
pub async fn plan_site_change(app: AppHandle, change: SiteChange) -> Result<ChangePlan, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let (f, notes) = changed_file(&state, &change)?;
        let c = web::change_sites(&state.layout, &RealRunner, &f, false).map_err(err)?;
        let test = nginxconf::test(&state.layout, &RealRunner, &c.plan).map_err(err)?;
        *lock(&state.pending_sites) = Some(f);
        Ok(ChangePlan {
            sites_diff: c.sites_diff,
            files: c
                .plan
                .changes
                .iter()
                .map(|ch| FileChange {
                    path: ch.path.clone(),
                    kind: match ch.kind {
                        ChangeKind::Added => "added",
                        ChangeKind::Changed => "changed",
                        ChangeKind::Removed => "removed",
                    },
                    diff: ch.diff.clone(),
                })
                .collect(),
            without_cert: c.plan.without_cert,
            notes,
            test,
        })
    })
    .await
}

/// What applying did.
#[derive(Debug, Serialize)]
pub struct Applied {
    pub lines: Vec<String>,
}

fn reconcile_lines(state: &AppState) -> Vec<String> {
    match state.supervisor.get() {
        Some(s) => match web::reconcile(s, &state.layout) {
            Ok(r) => {
                let mut out = Vec::new();
                if !r.started.is_empty() {
                    out.push(tr!(i18n::t().web.started, names = r.started.join(", ")));
                }
                if r.reloaded {
                    out.push(i18n::t().web.reloaded_no_stop.clone());
                }
                if !r.stopped.is_empty() {
                    out.push(tr!(i18n::t().web.stopped, names = r.stopped.join(", ")));
                }
                for f in r.failed {
                    out.push(tr!(i18n::t().web.not_started, name = f));
                }
                out
            }
            Err(e) => vec![tr!(i18n::t().web.groups_failed, error = e)],
        },
        None => Vec::new(),
    }
}

/// Applies the planned change: `nginx -t` again, `sites.json`, `etc\nginx`,
/// the certificates, then the PHP groups and the reload of Nginx.
#[tauri::command]
pub async fn apply_site_change(app: AppHandle) -> Result<Applied, String> {
    let app2 = app.clone();
    let out = blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let f = lock(&state.pending_sites)
            .take()
            .ok_or_else(|| i18n::t().errors.change_expired.clone())?;
        let c = web::change_sites(&state.layout, &RealRunner, &f, true).map_err(err)?;
        let mut lines = Vec::new();
        if let Some(a) = &c.applied {
            if let Some(b) = &a.backup {
                lines.push(tr!(i18n::t().web.previous, path = b.display()));
            }
            if a.hosts_changed {
                lines.push(if workbench_core::web::dns::serves_windows(&state.layout) {
                    i18n::t().web.hosts_optional.clone()
                } else {
                    i18n::t().web.hosts_run.clone()
                });
            }
        }
        lines.extend(reconcile_lines(&state));
        Ok(Applied { lines })
    })
    .await;
    tray::refresh(&app2);
    out
}

/// Applies the configuration as the sites are, and reloads Nginx.
#[tauri::command]
pub async fn web_reload(app: AppHandle) -> Result<Applied, String> {
    let app2 = app.clone();
    let out = blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let (_, rec) = web::apply_and_reload(&state.layout, &RealRunner, state.supervisor.get())
            .map_err(err)?;
        let mut lines = vec![i18n::t().web.applied.clone()];
        if let Some(r) = rec
            && r.reloaded
        {
            lines.push(i18n::t().web.reloaded.clone());
        }
        Ok(Applied { lines })
    })
    .await;
    tray::refresh(&app2);
    out
}

/// `nginx -t` of the configuration the sites give (nothing changes).
#[tauri::command]
pub async fn test_nginx(app: AppHandle) -> Result<TestResult, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let p = nginxconf::plan(&state.layout).map_err(err)?;
        nginxconf::test(&state.layout, &RealRunner, &p).map_err(err)
    })
    .await
}

/// A GET of each site on the loopback.
#[tauri::command]
pub async fn check_sites(app: AppHandle) -> Result<Vec<web::SiteCheck>, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let l = &state.layout;
        let list = sites::list(l).map_err(err)?;
        let w = appsettings::load(l).map_err(err)?.web;
        Ok(list
            .iter()
            .filter(|s| s.servable())
            .map(|s| web::check_site(l, s, &w))
            .collect())
    })
    .await
}

// ------------------------------------------------------------------ HTTPS

#[tauri::command]
pub async fn ssl_init(app: AppHandle, replace: bool) -> Result<Applied, String> {
    let app2 = app.clone();
    let out = blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let o = ssl::init(&state.layout, replace).map_err(err)?;
        let mut lines = vec![if o.created {
            tr!(
                i18n::t().web.ca_created,
                name = o.meta.name,
                until = o.meta.not_after
            )
        } else {
            tr!(i18n::t().web.ca_exists, name = o.meta.name)
        }];
        web::apply_and_reload(&state.layout, &RealRunner, state.supervisor.get()).map_err(err)?;
        lines.push(i18n::t().web.certs_made.clone());
        Ok(Applied { lines })
    })
    .await;
    tray::refresh(&app2);
    out
}

/// Puts the CA in the trusted roots of the user: Windows shows its own
/// confirmation, which the user answers.
#[tauri::command]
pub async fn ssl_trust(app: AppHandle, on: bool) -> Result<bool, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        if on {
            ssl::trust_ca(&state.layout, &ssl::UserRoot).map_err(err)
        } else {
            ssl::untrust_ca(&state.layout, &ssl::UserRoot).map_err(err)
        }
    })
    .await
}

#[tauri::command]
pub async fn ssl_renew(app: AppHandle, all: bool) -> Result<Applied, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let l = &state.layout;
        let list = sites::list(l).map_err(err)?;
        let made = ssl::ensure(l, &list, all).map_err(err)?;
        web::apply_and_reload(l, &RealRunner, state.supervisor.get()).map_err(err)?;
        Ok(Applied {
            lines: vec![if made.is_empty() {
                i18n::t().web.certs_ok.clone()
            } else {
                tr!(i18n::t().web.certs_renewed, names = made.join(", "))
            }],
        })
    })
    .await
}

/// "Regravar": the bundle of PHP from `cacert.pem` and the CA.
#[tauri::command]
pub async fn write_ca_bundle(app: AppHandle) -> Result<Applied, String> {
    blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let written = ssl::write_bundle(&state.layout).map_err(err)?;
        if ssl::bundle_state(&state.layout) == ssl::BundleState::NoCacert {
            return Err(i18n::t().errors.no_cacert.clone());
        }
        Ok(Applied {
            lines: vec![if written {
                i18n::t().web.bundle_written.clone()
            } else {
                i18n::t().web.bundle_ok.clone()
            }],
        })
    })
    .await
}

// ------------------------------------------------------------------ open

fn site_of(state: &AppState, name: &str) -> Result<Site, String> {
    sites::list(&state.layout)
        .map_err(err)?
        .into_iter()
        .find(|s| s.name == name)
        .ok_or_else(|| tr!(i18n::t().errors.site_missing, name = name))
}

#[tauri::command]
pub fn open_site(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let s = site_of(&state, &name)?;
    let w = appsettings::load(&state.layout).map_err(err)?.web;
    actions::open_site_url(&site_url(&s, &w))
}

/// The address of a site with the ports of the settings.
pub fn site_url(s: &Site, w: &Web) -> String {
    let (scheme, port, default) = if s.https {
        ("https", w.https_port, 443)
    } else {
        ("http", w.http_port, 80)
    };
    let host = &s.domains[0];
    if port == default {
        format!("{scheme}://{host}/")
    } else {
        format!("{scheme}://{host}:{port}/")
    }
}

#[tauri::command]
pub fn open_site_folder(state: State<'_, AppState>, name: String) -> Result<(), String> {
    actions::open_folder(&site_of(&state, &name)?.folder)
}

/// A terminal in the folder of the site, with its PHP first in the PATH
/// (and the Node of the Workbench, as the integration has it).
#[tauri::command]
pub fn open_site_terminal(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let s = site_of(&state, &name)?;
    let node = state.layout.node_current_link();
    let mut dirs: Vec<&Path> = Vec::new();
    if let Some(p) = &s.php {
        dirs.push(&p.dir);
    }
    dirs.push(&node);
    let title = match &s.php {
        Some(p) => format!("{} · PHP {}", s.name, p.version),
        None => s.name.clone(),
    };
    actions::open_terminal_with(&dirs, &title, &[], "php -v", &s.folder)
}

/// Opens a file of Nginx: `conf` (nginx.conf), `error`, `access`, or the
/// rules of a site (`extra:<site>`, created with a comment when missing).
#[tauri::command]
pub fn open_nginx_file(state: State<'_, AppState>, which: String) -> Result<(), String> {
    let l = &state.layout;
    let path = match which.as_str() {
        "conf" => l.nginx_conf_dir().join("nginx.conf"),
        "error" => l.nginx_logs().join("error.log"),
        "access" => l.nginx_logs().join("access.log"),
        other => {
            let name = other
                .strip_prefix("extra:")
                .ok_or_else(|| i18n::t().errors.unknown_file.clone())?;
            site_of(&state, name)?;
            let p = l
                .nginx_conf_dir()
                .join("extra")
                .join(format!("{name}.conf"));
            if !p.is_file() {
                std::fs::create_dir_all(p.parent().expect("dir")).map_err(err)?;
                std::fs::write(
                    &p,
                    format!(
                        "# Regras extras do site {name}: entram dentro do server {{ }} dele.\r\n\
# Exemplos: client_max_body_size 50M;  location /api {{ proxy_pass http://127.0.0.1:3000; }}\r\n\
# Não valem aqui: include, listen, server_name, root, ssl_certificate (esses vêm da tela Sites).\r\n\
# Depois de salvar: Sites ▸ Aplicar (o nginx -t confere antes).\r\n"
                    ),
                )
                .map_err(err)?;
            }
            p
        }
    };
    actions::edit_file(&path)
}

/// The sites, for the tray (name and address).
pub fn tray_sites(state: &AppState) -> Vec<(String, String)> {
    let Ok(list) = sites::list(&state.layout) else {
        return Vec::new();
    };
    let w = appsettings::load(&state.layout).unwrap_or_default().web;
    list.iter()
        .filter(|s| s.servable())
        .map(|s| (s.name.clone(), site_url(s, &w)))
        .collect()
}

//! "Compartilhar" (phase 13): a site on a public URL through a Cloudflare
//! Quick Tunnel, started and stopped by the tray.
//!
//! - **The way in:** each shared site gets its own listener in Nginx,
//!   `127.0.0.1:<port>` on plain HTTP (no certificate on the loopback, so no
//!   CA for the tunnel to trust), that tells PHP the visitor is on HTTPS
//!   (`HTTPS=on`, port 443). The tunnel keeps the public `Host`
//!   (`<words>.trycloudflare.com`), so Laravel and WordPress build their
//!   URLs with it, with no change in the project.
//! - **The tunnel:** the service `share-<site>` of the supervisor
//!   ([`crate::tools::cloudflared::tunnel_args`]), in its Job Object, never
//!   restarted (it would get another URL); its URL is read from its log
//!   ([`crate::services::supervisor::ServiceStatus::found`]).
//! - **State:** `tmp\nginx\shares.json`, the shares of this run of the
//!   tray. The tray clears it when it starts and when Nginx starts: no
//!   tunnel outlives the tray or Nginx. A site that stops being served
//!   (hidden, removed) stops being shared.
//! - **The project is not changed.** [`warnings`] says what may not work
//!   from outside (debug pages, a fixed root URL, the Vite dev server, the
//!   fixed address of WordPress).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::appsettings::{self, Web};
use crate::error::{Error, Result};
use crate::install::download;
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::services::supervisor::{self, ServiceDef, ServiceStatus, Stop, Supervisor};
use crate::tools::cloudflared;
use crate::web;
use crate::web::sites::{self, Site};

/// The prefix of the tunnel services: `share-<site>`.
pub const PREFIX: &str = "share-";

/// `share-<site>`.
pub fn key(site: &str) -> String {
    format!("{PREFIX}{site}")
}

/// The site of a tunnel service key.
pub fn site_of(key: &str) -> Option<&str> {
    key.strip_prefix(PREFIX)
}

/// A shared site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub site: String,
    /// The listener of Nginx the tunnel goes to.
    pub port: u16,
    /// The addresses that get a PIN by e-mail (empty: anyone with the link).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_mail: Vec<String>,
    /// When it was asked (`yyyy-MM-ddTHH:mm:ss`).
    pub since: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SharesFile {
    #[serde(default)]
    shares: Vec<Share>,
}

/// The shares of this run of the tray (`tmp\nginx\shares.json`).
pub fn load(layout: &Layout) -> Vec<Share> {
    fs::read_to_string(layout.shares_file())
        .ok()
        .and_then(|t| serde_json::from_str::<SharesFile>(&t).ok())
        .map(|f| f.shares)
        .unwrap_or_default()
}

fn save(layout: &Layout, shares: &[Share]) -> Result<()> {
    let p = layout.shares_file();
    if shares.is_empty() {
        return match fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&p, e)),
            _ => Ok(()),
        };
    }
    let f = SharesFile {
        shares: shares.to_vec(),
    };
    let text = serde_json::to_string_pretty(&f).expect("serializable");
    download::write_replace(&p, text.as_bytes())
}

/// Forgets every share (the tray starting, Nginx starting).
pub fn clear(layout: &Layout) -> Result<()> {
    save(layout, &[])
}

/// The listener port of each shared site, for the configuration of Nginx.
pub fn ports(layout: &Layout) -> BTreeMap<String, u16> {
    load(layout).into_iter().map(|s| (s.site, s.port)).collect()
}

/// How many ports after [`Web::share_port_base`] are tried.
const PORT_RANGE: u16 = 100;

/// The first free port from [`Web::share_port_base`]: not of another
/// share, of a listener of a site, of Nginx or of the PHP groups, and with
/// no process listening on it.
pub fn pick_port(web: &Web, shares: &[Share], sites: &[Site]) -> Result<u16> {
    let mut taken: Vec<u16> = shares.iter().map(|s| s.port).collect();
    taken.extend([web.http_port, web.https_port]);
    for s in sites {
        for l in &s.listen {
            if let Some((_, p)) = l.address.rsplit_once(':')
                && let Ok(p) = p.parse::<u16>()
            {
                taken.push(p);
            }
        }
        if let Some(p) = &s.php {
            taken.push(web.php_port(p.major, p.minor));
        }
    }
    for p in web.share_port_base..web.share_port_base.saturating_add(PORT_RANGE) {
        if taken.contains(&p) {
            continue;
        }
        if supervisor::port_owners(p, None)?.is_empty() {
            return Ok(p);
        }
    }
    Err(Error::Site {
        name: "share".into(),
        message: format!(
            "no free port from {} to {} (data\\settings.json, web.sharePortBase)",
            web.share_port_base,
            web.share_port_base.saturating_add(PORT_RANGE - 1)
        ),
    })
}

/// The tunnel service of a share.
pub fn def(layout: &Layout, share: &Share) -> Result<ServiceDef> {
    let exe = cloudflared::exe(layout)?.ok_or_else(cloudflared::not_installed)?;
    let home = layout.cloudflared_home();
    fs::create_dir_all(&home).map_err(|e| Error::io(&home, e))?;
    Ok(ServiceDef {
        key: key(&share.site),
        label: format!("Tunnel {}", share.site),
        exe,
        args: cloudflared::tunnel_args(share.port, &share.allowed_mail),
        env: cloudflared::tunnel_env(layout),
        cwd: Some(home),
        // cloudflared only connects out; its metrics listener picks a free
        // port on 127.0.0.1 by itself.
        ports: Vec::new(),
        ready_port: None,
        ready_timeout: Duration::from_secs(45),
        stop: Stop::Terminate,
        stop_timeout: Duration::from_secs(5),
        ready_line: Some(cloudflared::READY_LINE.into()),
        watch: Some(cloudflared::public_url),
        restart: false,
    })
}

/// What may not work from outside, read from the project (values are never
/// returned).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Warning {
    /// `APP_DEBUG=true` in the `.env`: errors show the code to anyone.
    AppDebug,
    /// `URL::forceRootUrl` in `app\Providers`: links go to the `APP_URL`.
    RootUrl,
    /// `public\hot`: the Vite dev server of this PC serves the assets.
    ViteHot,
    /// A WordPress with a fixed address: it sends visitors to `.test`.
    WordpressHome,
}

/// The [`Warning`]s of a site.
pub fn warnings(site: &Site) -> Vec<Warning> {
    let mut w = Vec::new();
    let env = fs::read_to_string(site.folder.join(".env")).unwrap_or_default();
    if env_value(&env, "APP_DEBUG").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
        w.push(Warning::AppDebug);
    }
    if mentions(&site.folder.join(r"app\Providers"), "forceRootUrl") {
        w.push(Warning::RootUrl);
    }
    if site.root.join("hot").is_file() {
        w.push(Warning::ViteHot);
    }
    for dir in [&site.root, &site.folder] {
        let cfg = dir.join("wp-config.php");
        if let Ok(t) = fs::read_to_string(&cfg) {
            if !(t.contains("WP_HOME") && t.contains("HTTP_HOST")) {
                w.push(Warning::WordpressHome);
            }
            break;
        }
    }
    w
}

/// The value of `key` in a `.env` text (quotes removed).
pub fn env_value<'a>(env: &'a str, key: &str) -> Option<&'a str> {
    env.lines().find_map(|l| {
        let (k, v) = l.trim().split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches(['"', '\'']))
    })
}

fn mentions(dir: &Path, needle: &str) -> bool {
    fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            e.path().extension().is_some_and(|x| x == "php")
                && fs::read_to_string(e.path()).is_ok_and(|t| t.contains(needle))
        })
    })
}

/// A share with its state, for the screens and `wb share list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareStatus {
    #[serde(flatten)]
    pub share: Share,
    pub service: ServiceStatus,
    pub warnings: Vec<Warning>,
}

/// The shares and the state of their tunnels.
pub fn list(layout: &Layout, sup: &Supervisor) -> Vec<ShareStatus> {
    let sites = sites::list(layout).unwrap_or_default();
    load(layout)
        .into_iter()
        .map(|share| {
            let warnings = sites
                .iter()
                .find(|s| s.name == share.site)
                .map(warnings)
                .unwrap_or_default();
            ShareStatus {
                service: sup.status_of(&key(&share.site)),
                share,
                warnings,
            }
        })
        .collect()
}

fn site_error(name: &str, message: impl Into<String>) -> Error {
    Error::Site {
        name: name.to_string(),
        message: message.into(),
    }
}

/// Shares a site: its listener in Nginx (with `nginx -t` and a reload),
/// then the tunnel, waited for until it has its URL. A share whose tunnel
/// dropped starts again on the same listener (with a new URL).
pub fn start(
    layout: &Layout,
    runner: &dyn Runner,
    sup: &Supervisor,
    site: &str,
    allowed_mail: &[String],
) -> Result<ShareStatus> {
    let all = sites::list(layout)?;
    let s = all
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(site))
        .ok_or_else(|| site_error(site, "no such site"))?;
    if !s.servable() {
        return Err(site_error(&s.name, "is not served (see wb site list)"));
    }
    if !sup.is_running("nginx") {
        return Err(site_error(
            &s.name,
            "Nginx is not running: a stopped site is not shared (wb service start nginx)",
        ));
    }
    cloudflared::exe(layout)?.ok_or_else(cloudflared::not_installed)?;
    let k = key(&s.name);
    let mut shares = load(layout);
    if let Some(i) = shares.iter().position(|x| x.site == s.name) {
        if sup.status_of(&k).state.is_active() {
            return status_of(layout, sup, &s.name);
        }
        if shares[i].allowed_mail != allowed_mail {
            shares[i].allowed_mail = allowed_mail.to_vec();
            save(layout, &shares)?;
        }
    } else {
        let web = appsettings::load(layout)?.web;
        let port = pick_port(&web, &shares, &all)?;
        shares.push(Share {
            site: s.name.clone(),
            port,
            allowed_mail: allowed_mail.to_vec(),
            since: crate::platform::winapi::local_iso(),
        });
        save(layout, &shares)?;
        if let Err(e) = web::apply_and_reload(layout, runner, Some(sup)) {
            forget(layout, &s.name)?;
            return Err(e);
        }
    }
    if let Err(e) = sup.start(&k) {
        // What cloudflared said, plainly (read before the stop).
        let said = sup
            .log_tail(&k, 40)
            .unwrap_or_default()
            .iter()
            .rev()
            .find_map(|l| cloudflared::known_problem(l));
        let _ = stop(layout, runner, sup, &s.name);
        return Err(match said.map(problem_text) {
            Some(text) => site_error(&s.name, format!("{e}: {text}")),
            None => e,
        });
    }
    status_of(layout, sup, &s.name)
}

/// The known problems of [`cloudflared::known_problem`], for a person.
pub fn problem_text(code: &str) -> &'static str {
    match code {
        "rate-limited" => {
            "trycloudflare.com refused for now (too many quick tunnels from this address); try again in a few minutes"
        }
        "quick-tunnel-refused" => {
            "trycloudflare.com did not give a tunnel (the service may be down, or the network blocks it)"
        }
        "config-file" => "a cloudflared configuration file got in the way of the quick tunnel",
        _ => "see the log of the tunnel",
    }
}

fn status_of(layout: &Layout, sup: &Supervisor, site: &str) -> Result<ShareStatus> {
    list(layout, sup)
        .into_iter()
        .find(|s| s.share.site == site)
        .ok_or_else(|| site_error(site, "is not shared"))
}

fn forget(layout: &Layout, site: &str) -> Result<bool> {
    let mut shares = load(layout);
    let before = shares.len();
    shares.retain(|s| s.site != site);
    if shares.len() == before {
        return Ok(false);
    }
    save(layout, &shares)?;
    Ok(true)
}

/// Stops sharing a site: the tunnel stops (the URL stops answering), then
/// its listener leaves Nginx. `false` when it was not shared.
pub fn stop(layout: &Layout, runner: &dyn Runner, sup: &Supervisor, site: &str) -> Result<bool> {
    let k = key(site);
    let was_active = sup.status_of(&k).state.is_active();
    if was_active {
        sup.stop(&k)?;
    }
    let forgotten = forget(layout, site)?;
    if forgotten && sup.is_running("nginx") {
        web::apply_and_reload(layout, runner, Some(sup))?;
    }
    Ok(was_active || forgotten)
}

/// After a change of the sites: the tunnels of the sites no longer served
/// stop and are forgotten (their listeners are already gone from Nginx).
pub fn drop_unserved(layout: &Layout, sup: &Supervisor) -> Vec<String> {
    let served: Vec<String> = sites::list(layout)
        .unwrap_or_default()
        .into_iter()
        .filter(Site::servable)
        .map(|s| s.name)
        .collect();
    let mut out = Vec::new();
    let mut shares = load(layout);
    shares.retain(|s| {
        if served.contains(&s.site) {
            return true;
        }
        let k = key(&s.site);
        if sup.status_of(&k).state.is_active() {
            let _ = sup.stop(&k);
        }
        out.push(k);
        false
    });
    if !out.is_empty() {
        let _ = save(layout, &shares);
    }
    out
}

#[cfg(test)]
mod tests;

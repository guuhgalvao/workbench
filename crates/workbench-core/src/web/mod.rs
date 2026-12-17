//! The web stack of the sites (phase 9): what the CLI and the app share to
//! change the sites and apply the configuration of Nginx.
//!
//! A change of `etc\sites.json` is planned first (the diff of the file and
//! of `etc\nginx`), tested with `nginx -t`, and only then written: a refusal
//! of Nginx leaves `sites.json` and `etc\nginx` as they were.

pub mod dns;
pub mod nginxconf;
pub mod share;
pub mod sites;
pub mod ssl;

use std::time::Duration;

use serde::Serialize;

use crate::appsettings;
use crate::error::Result;
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::services;
use crate::services::supervisor::{StopOutcome, Supervisor};
use crate::util::textdiff;
use crate::web::nginxconf::{Applied, Plan};
use crate::web::sites::{PhpChoices, SitesFile};

// ------------------------------------------------------------------ the stack

/// The PHP groups (`php-8.4`) the servable sites use now.
pub fn needed_groups(layout: &Layout) -> Result<Vec<String>> {
    let list = sites::list(layout)?;
    Ok(sites::php_lines(&list)
        .iter()
        .map(|p| services::group_key(&p.line))
        .collect())
}

/// The groups that are active in the supervisor.
fn active_groups(sup: &Supervisor) -> Vec<String> {
    sup.active()
        .into_iter()
        .filter(|k| services::group_line(k).is_some())
        .collect()
}

/// What [`reconcile`] did.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconciled {
    pub started: Vec<String>,
    pub stopped: Vec<String>,
    /// Nginx was running and reloaded its configuration.
    pub reloaded: bool,
    /// Groups that did not start (`key: message`).
    pub failed: Vec<String>,
}

/// After a change of the sites or of a PHP build: with Nginx running, the
/// groups that the sites now use are started (and waited for), Nginx
/// reloads its configuration (the old worker finishes its requests), and
/// only then the groups no site uses are stopped. So changing the PHP of a
/// site never stops the others. Without Nginx running, no group runs.
pub fn reconcile(sup: &Supervisor, layout: &Layout) -> Result<Reconciled> {
    let mut r = Reconciled::default();
    // A site no longer served is no longer shared.
    r.stopped.extend(share::drop_unserved(layout, sup));
    let running = sup.is_running("nginx");
    let needed = if running {
        needed_groups(layout)?
    } else {
        Vec::new()
    };
    let active = active_groups(sup);
    for k in needed.iter().filter(|k| !active.contains(k)) {
        match sup.start(k) {
            Ok(_) => r.started.push(k.clone()),
            Err(e) => r.failed.push(format!("{k}: {e}")),
        }
    }
    if running {
        r.reloaded = sup.signal("nginx", services::NGINX_RELOAD)?;
        // The old worker keeps its connections to the old groups for a
        // moment: the requests in flight finish.
        std::thread::sleep(GRACE);
    }
    for k in active.iter().filter(|k| !needed.contains(k)) {
        if sup.stop(k).is_ok() {
            r.stopped.push(k.clone());
        }
    }
    Ok(r)
}

/// How long the groups left by a reload keep running.
pub const GRACE: Duration = Duration::from_secs(3);

/// Starts the stack: the configuration is applied (in the `prepare` of
/// Nginx), the groups start, then Nginx.
pub fn start(sup: &Supervisor, layout: &Layout) -> Result<Reconciled> {
    let mut r = Reconciled::default();
    for k in needed_groups(layout)? {
        if !sup.is_running(&k) {
            match sup.start(&k) {
                Ok(_) => r.started.push(k),
                Err(e) => r.failed.push(format!("{k}: {e}")),
            }
        }
    }
    sup.start("nginx")?;
    r.started.push("nginx".into());
    Ok(r)
}

/// Stops the tunnels of the shared sites, Nginx, then every PHP group.
pub fn stop(sup: &Supervisor) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for k in sup.active() {
        if share::site_of(&k).is_some() && sup.stop(&k)?.was_running {
            out.push(k);
        }
    }
    if sup.stop("nginx")?.was_running {
        out.push("nginx".to_string());
    }
    for k in active_groups(sup) {
        if sup.stop(&k)?.was_running {
            out.push(k);
        }
    }
    Ok(out)
}

/// Starts a service; `nginx` is the stack ([`start`]).
pub fn start_service(sup: &Supervisor, layout: &Layout, key: &str) -> Result<()> {
    if key == "nginx" {
        start(sup, layout).map(|_| ())
    } else {
        sup.start(key).map(|_| ())
    }
}

/// Stops a service; `nginx` is the stack ([`stop`]).
pub fn stop_service(sup: &Supervisor, key: &str) -> Result<StopOutcome> {
    if key == "nginx" {
        let was = sup.is_running("nginx");
        stop(sup)?;
        Ok(StopOutcome {
            was_running: was,
            forced: false,
        })
    } else {
        sup.stop(key)
    }
}

/// Applies the configuration of the sites as they are (with `nginx -t`)
/// and, with the supervisor, reconciles the groups and reloads Nginx.
pub fn apply_and_reload(
    layout: &Layout,
    runner: &dyn Runner,
    sup: Option<&Supervisor>,
) -> Result<(Applied, Option<Reconciled>)> {
    crate::web::ssl::ensure(layout, &sites::list(layout)?, false)?;
    let plan = nginxconf::plan(layout)?;
    let applied = nginxconf::apply(layout, runner, &plan)?;
    let rec = match sup {
        Some(s) => Some(reconcile(s, layout)?),
        None => None,
    };
    Ok((applied, rec))
}

/// The lines `wb` prints for [`apply_and_reload`].
pub fn summary(layout: &Layout, a: &Applied, rec: Option<&Reconciled>) -> Vec<String> {
    let mut out = Vec::new();
    out.push(if a.test.tested {
        format!(
            "nginx -t: {}",
            a.test.output.lines().last().unwrap_or("ok").trim()
        )
    } else {
        a.test.output.clone()
    });
    if let Some(b) = &a.backup {
        out.push(format!("previous etc\\nginx in {}", b.display()));
    }
    if let Some(r) = rec {
        if !r.started.is_empty() {
            out.push(format!("started: {}", r.started.join(", ")));
        }
        if r.reloaded {
            out.push("Nginx reloaded its configuration".into());
        }
        if !r.stopped.is_empty() {
            out.push(format!(
                "stopped (no site uses them): {}",
                r.stopped.join(", ")
            ));
        }
        for f in &r.failed {
            out.push(format!("not started: {f}"));
        }
    }
    if a.hosts_changed {
        out.push(hosts_hint(crate::web::dns::serves_windows(layout)).into());
    }
    out
}

/// What to say when the names of the `hosts` block changed: with the DNS
/// answering for Windows the block is only a reserve.
pub fn hosts_hint(dns_serves: bool) -> &'static str {
    if dns_serves {
        "The names for the hosts file changed. Optional: the Workbench DNS already answers them; `wb admin run hosts --apply` (asks for administrator) updates the reserve block."
    } else {
        "The names for the hosts file changed: run `wb admin run hosts --apply` (asks for administrator) to update its Workbench block."
    }
}

/// The group that runs the build `name` (folder): the one of its line, when
/// it is the newest build of that line.
pub fn group_of_build(layout: &Layout, name: &str) -> Option<String> {
    let choices = PhpChoices::load(layout).ok()?;
    choices
        .lines
        .iter()
        .find(|(_, p)| p.name.eq_ignore_ascii_case(name))
        .map(|(line, _)| services::group_key(line))
}

/// Why the build `name` cannot be removed now: its group is running, or a
/// site uses its line and it is the only build of it.
pub fn php_remove_blocker(
    layout: &Layout,
    running: impl Fn(&str) -> bool,
    name: &str,
) -> Option<String> {
    let key = group_of_build(layout, name)?;
    if running(&key) {
        return Some(format!(
            "{key} runs the sites with this build: stop Nginx first (wb service stop nginx)"
        ));
    }
    let line = services::group_line(&key)?.to_string();
    let found = crate::php::discovery::discover(layout).ok()?;
    let others = found
        .installs
        .iter()
        .filter(|i| i.build.version.minor_str() == line && !i.name.eq_ignore_ascii_case(name))
        .count();
    if others > 0 {
        return None;
    }
    let users: Vec<String> = sites::load(layout)
        .ok()?
        .sites
        .iter()
        .filter(|(_, e)| e.php.as_deref() == Some(line.as_str()))
        .map(|(n, _)| n.clone())
        .collect();
    (!users.is_empty()).then(|| {
        format!(
            "the site(s) {} use PHP {line}, and this is its only build (wb site set <site> --php active)",
            users.join(", ")
        )
    })
}

/// The groups of the PHP builds in `builds` (folder names) that are
/// running: they are restarted after their `php.ini` changed.
pub fn restart_groups_of(sup: &Supervisor, layout: &Layout, builds: &[String]) -> Vec<String> {
    let Ok(choices) = PhpChoices::load(layout) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (line, p) in &choices.lines {
        let key = services::group_key(line);
        if builds.iter().any(|b| b.eq_ignore_ascii_case(&p.name))
            && sup.is_running(&key)
            && sup.restart(&key).is_ok()
        {
            out.push(key);
        }
    }
    out
}

// ------------------------------------------------------------------ check

/// What `wb site check` found on a site.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteCheck {
    pub name: String,
    pub url: String,
    pub status: Option<u16>,
    /// `X-Powered-By: PHP/x.y.z`, when PHP answered.
    pub php: Option<String>,
    /// The version the site should run.
    pub expected_php: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
}

/// A GET of `/` of the site, through `127.0.0.1` only (the domain is
/// resolved there, whatever the `hosts` file says), with HTTPS checked
/// against the CA of the Workbench alone. No redirect is followed.
pub fn check_site(layout: &Layout, site: &sites::Site, web: &appsettings::Web) -> SiteCheck {
    let domain = site.domains.first().cloned().unwrap_or_default();
    let ca = std::fs::read(crate::web::ssl::ca_der_path(layout)).ok();
    let https = site.https
        && ca.is_some()
        && layout
            .ssl_sites_dir()
            .join(format!("{}.crt", site.name))
            .is_file();
    let (scheme, port) = if https {
        ("https", web.https_port)
    } else {
        ("http", web.http_port)
    };
    let url = if (https && port == 443) || (!https && port == 80) {
        format!("{scheme}://{domain}/")
    } else {
        format!("{scheme}://{domain}:{port}/")
    };
    let expected_php = site.php.as_ref().map(|p| p.version.clone());
    let mut out = SiteCheck {
        name: site.name.clone(),
        url: url.clone(),
        status: None,
        php: None,
        expected_php: expected_php.clone(),
        ok: false,
        error: None,
    };
    let mut b = reqwest::blocking::Client::builder()
        .user_agent(concat!(
            "Workbench/",
            env!("CARGO_PKG_VERSION"),
            " (site check)"
        ))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .resolve(&domain, std::net::SocketAddr::from(([127, 0, 0, 1], port)));
    if let Some(der) = &ca
        && https
    {
        match reqwest::Certificate::from_der(der) {
            Ok(c) => b = b.tls_certs_only([c]),
            Err(e) => {
                out.error = Some(e.to_string());
                return out;
            }
        }
    }
    let client = match b.build() {
        Ok(c) => c,
        Err(e) => {
            out.error = Some(e.to_string());
            return out;
        }
    };
    match client.get(&url).send() {
        Ok(r) => {
            out.status = Some(r.status().as_u16());
            out.php = r
                .headers()
                .get("x-powered-by")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("PHP/"))
                .map(str::to_string);
            out.ok = match (&out.php, &expected_php) {
                (Some(got), Some(want)) => got == want,
                _ => true,
            };
            if !out.ok {
                out.error = Some(format!(
                    "PHP {} answered, the site should run {}",
                    out.php.as_deref().unwrap_or("?"),
                    expected_php.as_deref().unwrap_or("?")
                ));
            }
        }
        Err(e) => {
            let mut msg = e.to_string();
            let mut src = std::error::Error::source(&e);
            while let Some(s) = src {
                msg.push_str(": ");
                msg.push_str(&s.to_string());
                src = s.source();
            }
            out.error = Some(msg);
        }
    }
    out
}

/// A change of the sites, planned or applied.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// The diff of `etc\sites.json` (empty when it does not change).
    pub sites_diff: String,
    pub plan: Plan,
    /// After `--apply`.
    pub applied: Option<Applied>,
}

fn text_of(f: &SitesFile) -> String {
    crate::util::jsonfmt::to_text(f).unwrap_or_default()
}

/// Plans `new` as the sites file and, with `apply`, tests and writes it.
pub fn change_sites(
    layout: &Layout,
    runner: &dyn Runner,
    new: &SitesFile,
    apply: bool,
) -> Result<Change> {
    sites::validate(new)?;
    let old = sites::load(layout)?;
    let old_text = if sites::exists(layout) {
        text_of(&old)
    } else {
        String::new()
    };
    let new_text = text_of(new);
    let sites_diff = if old_text == new_text {
        String::new()
    } else {
        textdiff::to_text(&textdiff::hunks(&old_text, &new_text, 2))
    };
    let web = appsettings::load(layout)?.web;
    let list = sites::resolve(new, &PhpChoices::load(layout)?);
    if apply {
        // The certificates of the sites with HTTPS (when the CA is ready).
        crate::web::ssl::ensure(layout, &list, false)?;
    }
    let plan = nginxconf::plan_with(layout, list, &web)?;
    if !apply {
        return Ok(Change {
            sites_diff,
            plan,
            applied: None,
        });
    }
    let test = nginxconf::test(layout, runner, &plan)?;
    if !test.ok {
        return Err(crate::Error::NginxTest {
            output: test.output,
        });
    }
    if !sites_diff.is_empty() {
        sites::save(layout, new)?;
    }
    let applied = nginxconf::apply(layout, runner, &plan)?;
    Ok(Change {
        sites_diff,
        plan,
        applied: Some(applied),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// One HTTP answer on a high port, with `powered` as `X-Powered-By`.
    fn serve_once(powered: &'static str) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let host_ok = req.to_ascii_lowercase().contains("host: blog.test");
                let body = if host_ok { "ok" } else { "wrong host" };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nX-Powered-By: {powered}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    fn site(version: &str) -> sites::Site {
        sites::Site {
            name: "blog".into(),
            kind: sites::Kind::Auto,
            folder: r"C:\x".into(),
            root: r"C:\x".into(),
            domains: vec!["blog.test".into()],
            php_choice: "active".into(),
            php: Some(sites::SitePhp {
                line: "8.4".into(),
                major: 8,
                minor: 4,
                version: version.into(),
                name: "php".into(),
                dir: r"C:\php".into(),
            }),
            https: false,
            client_max_body_size: None,
            listen: Vec::new(),
            composer_php: None,
            problems: Vec::new(),
        }
    }

    #[test]
    fn a_site_is_checked_on_the_loopback_with_its_php() {
        let t = crate::testing::TestDir::new("web-check");
        let l = t.layout();
        let web = appsettings::Web {
            http_port: serve_once("PHP/8.4.28"),
            ..appsettings::Web::default()
        };
        let c = check_site(&l, &site("8.4.28"), &web);
        assert!(c.ok, "{c:?}");
        assert_eq!(c.status, Some(200));
        assert_eq!(c.php.as_deref(), Some("8.4.28"));
        assert!(c.url.starts_with("http://blog.test:"), "{}", c.url);

        let web = appsettings::Web {
            http_port: serve_once("PHP/8.3.37"),
            ..appsettings::Web::default()
        };
        let c = check_site(&l, &site("8.4.28"), &web);
        assert!(!c.ok);
        assert!(c.error.unwrap().contains("PHP 8.3.37 answered"));
    }
}

//! The services of Workbench for the [`Supervisor`](crate::services::supervisor::Supervisor):
//! MySQL and Mailpit, each from the version its `current` junction points
//! to, only on `127.0.0.1` (and `::1` for MySQL), with the ports of
//! `data\settings.json` (MySQL: the port of `etc\mysql\my.ini` when it has
//! one). PostgreSQL (phase 12) the same way, with its cluster in
//! `data\postgresql\<major>`; a PostgreSQL service of Windows still shows
//! up as a state ([`windows_postgres`]).

pub mod ipc;
pub mod supervisor;

use std::fs;
use std::time::Duration;

use serde::Serialize;

use crate::appsettings;
use crate::db::mysql_data;
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::exec::{RealRunner, Runner};
use crate::platform::winproc;
use crate::services::supervisor::{Provider, ServiceDef, Stop};
use crate::tools::mysql::{self, SERIES};
use crate::tools::{self, Tool};
use crate::util::semver::Version;
use crate::{platform::pathvar, tools::mailpit, tools::postgres};
use crate::{web::nginxconf, web::share, web::sites};

/// The fixed services: `mysql`, `postgresql`, `mailpit`, `nginx`. The PHP
/// groups of the sites (`php-8.4`) come after them ([`keys`]).
pub const KEYS: [&str; 4] = ["mysql", "postgresql", "mailpit", "nginx"];

/// The prefix of the PHP groups of the sites: `php-8.4`.
pub const PHP_GROUP: &str = "php-";

/// The event `nginx -s quit` sets in the master (`ngx_unique` is its PID).
pub const NGINX_QUIT: &str = r"Global\ngx_quit_{pid}";
/// The event of `nginx -s reload`.
pub const NGINX_RELOAD: &str = r"Global\ngx_reload_{pid}";

/// `php-8.4`.
pub fn group_key(line: &str) -> String {
    format!("{PHP_GROUP}{line}")
}

/// The line of a group key (`php-8.4` -> `8.4`).
pub fn group_line(key: &str) -> Option<&str> {
    key.strip_prefix(PHP_GROUP)
}

/// Every service: the fixed ones, one PHP group per line used by a
/// servable site (only with Nginx installed), and one tunnel per shared
/// site (`share-<site>`, phase 13).
pub fn keys(layout: &Layout) -> Vec<String> {
    let mut k: Vec<String> = KEYS.iter().map(|k| k.to_string()).collect();
    if layout.nginx_current_link().join("nginx.exe").is_file()
        && let Ok(sites) = sites::list(layout)
    {
        k.extend(sites::php_lines(&sites).iter().map(|p| group_key(&p.line)));
    }
    k.extend(share::load(layout).iter().map(|s| share::key(&s.site)));
    k
}

/// The provider of the tray and of the tests with a fake root.
pub struct WorkbenchServices {
    pub layout: Layout,
    /// Runs `nginx -t` before Nginx starts (a fake in the tests).
    pub runner: Box<dyn Runner>,
}

impl WorkbenchServices {
    pub fn new(layout: Layout) -> WorkbenchServices {
        WorkbenchServices {
            layout,
            runner: Box::new(RealRunner),
        }
    }

    fn active(&self, t: Tool) -> Result<tools::ToolInstall> {
        let found = tools::discover(&self.layout, t)?;
        match tools::active(&self.layout, &found)?.install() {
            Some(i) => Ok(i.clone()),
            None => Err(Error::Service {
                name: t.label().into(),
                message: format!(
                    "not installed (no version in bin\\{}\\current): wb {} install",
                    t.key(),
                    t.key()
                ),
            }),
        }
    }

    /// The MySQL port: the one of `my.ini`, else the settings'.
    pub fn mysql_port(&self) -> u16 {
        fs::read_to_string(self.layout.mysql_ini())
            .ok()
            .and_then(|t| mysql_data::ini_port(&t))
            .unwrap_or_else(|| {
                appsettings::load(&self.layout)
                    .map(|s| s.services.mysql.port)
                    .unwrap_or(3306)
            })
    }

    fn mysql_def(&self) -> Result<ServiceDef> {
        let i = self.active(Tool::Mysql)?;
        let data = self.layout.mysql_data_dir(SERIES);
        if !data.join("mysql.ibd").is_file() {
            return Err(Error::Service {
                name: "MySQL".into(),
                message: format!(
                    "no data in {} yet: copy the data of Laragon (wb mysql migrate-laragon) or create an empty one (wb mysql init)",
                    data.display()
                ),
            });
        }
        if let Some(d) = mysql::data_version(&data)
            && d > i.version
        {
            return Err(Error::Service {
                name: "MySQL".into(),
                message: format!(
                    "the data was last used by MySQL {d}, newer than {} (bin\\mysql\\current): use {d} or newer",
                    i.version
                ),
            });
        }
        let port = self.mysql_port();
        Ok(ServiceDef {
            key: "mysql".into(),
            label: format!("MySQL {}", i.version),
            exe: i.exe(),
            args: mysql::server_args(&self.layout),
            env: Vec::new(),
            cwd: Some(i.dir.clone()),
            ports: vec![port],
            ready_port: Some(port),
            // Crash recovery or a data upgrade can take a while.
            ready_timeout: Duration::from_secs(180),
            stop: Stop::Event(mysql::SHUTDOWN_EVENT.into()),
            stop_timeout: Duration::from_secs(60),
            ready_line: None,
            watch: None,
            restart: true,
        })
    }

    /// The PostgreSQL port (`data\settings.json`).
    pub fn postgres_port(&self) -> u16 {
        appsettings::load(&self.layout)
            .map(|s| s.services.postgresql.port)
            .unwrap_or(postgres::DEFAULT_PORT)
    }

    fn postgres_def(&self) -> Result<ServiceDef> {
        let i = self.active(Tool::Postgres)?;
        let data = self.layout.postgres_data_dir(i.version.major);
        match postgres::data_major(&data) {
            None => {
                return Err(Error::Service {
                    name: "PostgreSQL".into(),
                    message: format!(
                        "no cluster in {} yet: create it (wb postgres init)",
                        data.display()
                    ),
                });
            }
            Some(m) if m != i.version.major => {
                return Err(Error::Service {
                    name: "PostgreSQL".into(),
                    message: format!(
                        "the cluster in {} is of PostgreSQL {m}, not {}",
                        data.display(),
                        i.version.major
                    ),
                });
            }
            Some(_) => {}
        }
        let port = self.postgres_port();
        Ok(ServiceDef {
            key: "postgresql".into(),
            label: format!("PostgreSQL {}", i.version),
            exe: i.exe(),
            args: postgres::server_args(&data, port),
            env: crate::tools::postgis::server_env(&i.dir),
            cwd: Some(i.dir.clone()),
            ports: vec![port],
            ready_port: Some(port),
            // Crash recovery after a forced stop can take a while.
            ready_timeout: Duration::from_secs(120),
            stop: Stop::PgSignal(winproc::PG_SIGINT),
            stop_timeout: Duration::from_secs(60),
            // The port opens before the server accepts sessions ("the
            // database system is starting up").
            ready_line: Some(postgres::READY.into()),
            watch: None,
            restart: true,
        })
    }

    fn mailpit_def(&self) -> Result<ServiceDef> {
        let i = self.active(Tool::Mailpit)?;
        let s = appsettings::load(&self.layout)?.services.mailpit;
        Ok(ServiceDef {
            key: "mailpit".into(),
            label: format!("Mailpit {}", i.version),
            exe: i.exe(),
            args: mailpit::server_args(&self.layout, s.smtp_port, s.http_port),
            env: Vec::new(),
            cwd: Some(self.layout.mailpit_data()),
            ports: vec![s.smtp_port, s.http_port],
            ready_port: Some(s.http_port),
            ready_timeout: Duration::from_secs(30),
            stop: Stop::Terminate,
            stop_timeout: Duration::from_secs(5),
            ready_line: None,
            watch: None,
            restart: true,
        })
    }

    fn nginx_def(&self) -> Result<ServiceDef> {
        let i = self.active(Tool::Nginx)?;
        let web = appsettings::load(&self.layout)?.web;
        let conf = self.layout.nginx_conf_dir().join("nginx.conf");
        let mut args = nginxconf::base_args(&self.layout, &conf);
        args.extend([
            "-e".to_string(),
            nginxconf::nginx_path(&self.layout.nginx_logs().join("error.log")),
        ]);
        Ok(ServiceDef {
            key: "nginx".into(),
            label: format!("Nginx {}", i.version),
            exe: i.exe(),
            args,
            env: Vec::new(),
            cwd: Some(self.layout.nginx_prefix()),
            ports: vec![web.http_port, web.https_port],
            ready_port: Some(web.http_port),
            ready_timeout: Duration::from_secs(30),
            stop: Stop::Event(NGINX_QUIT.into()),
            stop_timeout: Duration::from_secs(10),
            ready_line: None,
            watch: None,
            restart: true,
        })
    }

    /// The group of `php-cgi.exe` of a PHP line: one parent with
    /// `PHP_FCGI_CHILDREN` children on one port (the parent gives the
    /// socket to the children, replaces the ones that exit after
    /// `PHP_FCGI_MAX_REQUESTS`, and ends them with its own Job).
    fn php_group_def(&self, key: &str, line: &str) -> Result<ServiceDef> {
        let choices = sites::PhpChoices::load(&self.layout)?;
        let Some(p) = choices.lines.get(line) else {
            return Err(Error::Service {
                name: format!("PHP {line}"),
                message: format!("not installed: wb php install {line}"),
            });
        };
        let cgi = p.cgi();
        if !cgi.is_file() {
            return Err(Error::Service {
                name: format!("PHP {}", p.version),
                message: format!("{} not found", cgi.display()),
            });
        }
        let web = appsettings::load(&self.layout)?.web;
        let port = web.php_port(p.major, p.minor);
        Ok(ServiceDef {
            key: key.into(),
            label: format!("PHP {} (sites)", p.version),
            exe: cgi,
            args: vec!["-b".into(), format!("127.0.0.1:{port}")],
            env: vec![
                ("PHP_FCGI_CHILDREN".into(), web.php_children.to_string()),
                (
                    "PHP_FCGI_MAX_REQUESTS".into(),
                    web.php_max_requests.to_string(),
                ),
            ],
            cwd: Some(p.dir.clone()),
            ports: vec![port],
            ready_port: Some(port),
            ready_timeout: Duration::from_secs(30),
            stop: Stop::Terminate,
            stop_timeout: Duration::from_secs(5),
            ready_line: None,
            watch: None,
            restart: true,
        })
    }
}

impl Provider for WorkbenchServices {
    fn keys(&self) -> Vec<String> {
        keys(&self.layout)
    }

    fn label(&self, key: &str) -> String {
        match key {
            "mysql" => "MySQL".into(),
            "postgresql" => "PostgreSQL".into(),
            "mailpit" => "Mailpit".into(),
            "nginx" => "Nginx".into(),
            other => match (group_line(other), share::site_of(other)) {
                (Some(line), _) => format!("PHP {line} (sites)"),
                (None, Some(site)) => format!("Tunnel {site}"),
                _ => other.into(),
            },
        }
    }

    fn def(&self, key: &str) -> Result<ServiceDef> {
        match key {
            "mysql" => self.mysql_def(),
            "postgresql" => self.postgres_def(),
            "mailpit" => self.mailpit_def(),
            "nginx" => self.nginx_def(),
            other => match (group_line(other), share::site_of(other)) {
                (Some(line), _) => self.php_group_def(other, line),
                (None, Some(site)) => match share::load(&self.layout)
                    .into_iter()
                    .find(|s| s.site == site)
                {
                    Some(s) => share::def(&self.layout, &s),
                    None => Err(Error::Service {
                        name: format!("Tunnel {site}"),
                        message: "the site is not shared (wb share <site>)".into(),
                    }),
                },
                _ => Err(Error::UnknownService {
                    name: other.into(),
                    known: self.keys(),
                }),
            },
        }
    }

    fn prepare(&self, def: &ServiceDef) -> Result<Vec<String>> {
        let mut notes = Vec::new();
        let mk = |d: &std::path::Path| fs::create_dir_all(d).map_err(|e| Error::io(d, e));
        match def.key.as_str() {
            "mysql" => {
                mk(&self.layout.mysql_tmp())?;
                if mysql_data::ensure_config(&self.layout, None)? {
                    notes.push(format!("created {}", self.layout.mysql_ini().display()));
                } else if !mysql_data::plan_config(&self.layout, Some(self.mysql_port()))?.is_noop()
                {
                    notes.push(format!(
                        "{} differs from the one Workbench generates (wb mysql config shows the diff)",
                        self.layout.mysql_ini().display()
                    ));
                }
                let data = self.layout.mysql_data_dir(SERIES);
                let log = self.layout.logs_dir().join("mysql.log");
                let check = mysql::shutdown_check(&data, Some(&log));
                if !check.pid_files.is_empty() {
                    notes.push(format!(
                        "the last stop of MySQL was not clean ({} left in the data folder): InnoDB recovers by itself on this start",
                        check.pid_files.join(", ")
                    ));
                }
            }
            "mailpit" => mk(&self.layout.mailpit_data())?,
            "nginx" => {
                nginxconf::ensure_dirs(&self.layout)?;
                // No tunnel runs while Nginx is stopped: Nginx starts
                // without the listeners of old shares.
                share::clear(&self.layout)?;
                // The configuration of the sites as they are now; a refusal
                // of nginx -t keeps the service stopped, with its output.
                let made =
                    crate::web::ssl::ensure(&self.layout, &sites::list(&self.layout)?, false)?;
                // The bundle of PHP follows the CA and cacert.pem.
                if crate::web::ssl::write_bundle(&self.layout).unwrap_or(false) {
                    notes.push(r"bundle of PHP written (etc\ssl\cacert-workbench.pem)".into());
                }
                if !made.is_empty() {
                    notes.push(format!("certificates made: {}", made.join(", ")));
                }
                let plan = nginxconf::plan(&self.layout)?;
                if !plan.is_noop() {
                    let a = nginxconf::apply(&self.layout, self.runner.as_ref(), &plan)?;
                    notes.push(format!(
                        "etc\\nginx updated from etc\\sites.json ({} file(s); nginx -t: ok)",
                        plan.changes.len()
                    ));
                    if let Some(b) = a.backup {
                        notes.push(format!("previous etc\\nginx in {}", b.display()));
                    }
                }
                for n in rotate_nginx_logs(&self.layout) {
                    notes.push(n);
                }
            }
            _ => {}
        }
        Ok(notes)
    }
}

/// The size above which a log of Nginx is set aside when it starts.
pub const NGINX_LOG_MAX: u64 = 5 * 1024 * 1024;

/// At the start of Nginx: `error.log` and `access.log` above
/// [`NGINX_LOG_MAX`] are renamed `<name>-<timestamp>.log` (the Cleanup of
/// phase 11 lists the old ones; nothing is deleted here).
pub fn rotate_nginx_logs(layout: &Layout) -> Vec<String> {
    let dir = layout.nginx_logs();
    let mut notes = Vec::new();
    for name in ["error", "access"] {
        let p = dir.join(format!("{name}.log"));
        if fs::metadata(&p).is_ok_and(|m| m.len() > NGINX_LOG_MAX) {
            let to = dir.join(format!(
                "{name}-{}.log",
                crate::platform::winapi::local_timestamp()
            ));
            if fs::rename(&p, &to).is_ok() {
                notes.push(format!("{} set aside as {}", p.display(), to.display()));
            }
        }
    }
    notes
}

/// The tool a fixed service runs (`postgresql` -> PostgreSQL).
pub fn tool_of(key: &str) -> Option<Tool> {
    match key {
        "mysql" => Some(Tool::Mysql),
        "postgresql" => Some(Tool::Postgres),
        "mailpit" => Some(Tool::Mailpit),
        "nginx" => Some(Tool::Nginx),
        _ => None,
    }
}

/// The installed versions of a service tool, for the screens.
pub fn installed(layout: &Layout, t: Tool) -> Vec<Version> {
    tools::discover(layout, t)
        .map(|f| f.installs.into_iter().map(|i| i.version).collect())
        .unwrap_or_default()
}

/// A Windows service shown as a state only (PostgreSQL).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalService {
    pub name: String,
    pub display: String,
    pub running: bool,
    pub automatic: bool,
    pub pid: Option<u32>,
    /// What it listens on (`0.0.0.0:5432`).
    pub listens: Vec<String>,
}

/// The PostgreSQL services of Windows (installed apart; never managed).
pub fn windows_postgres() -> Vec<ExternalService> {
    let listeners = winproc::tcp_listeners().unwrap_or_default();
    winproc::windows_services("postgresql")
        .unwrap_or_default()
        .into_iter()
        .map(|s| {
            let mut listens: Vec<String> = listeners
                .iter()
                .filter(|l| Some(l.pid) == s.pid)
                .map(|l| match l.addr {
                    std::net::IpAddr::V6(a) => format!("[{a}]:{}", l.port),
                    std::net::IpAddr::V4(a) => format!("{a}:{}", l.port),
                })
                .collect();
            listens.sort();
            listens.dedup();
            ExternalService {
                name: s.name,
                display: s.display,
                running: s.running,
                automatic: s.automatic,
                pid: s.pid,
                listens,
            }
        })
        .collect()
}

/// Another `mysqld.exe` (not the one of Workbench) running now, as `PID n,
/// path`: the MySQL of Laragon started by "Start All".
pub fn foreign_mysqld(layout: &Layout) -> Vec<String> {
    let ours = pathvar::normalize(&layout.mysql_dir().to_string_lossy());
    winproc::processes_named("mysqld.exe")
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, p)| {
            p.as_ref()
                .is_none_or(|p| !pathvar::normalize(&p.to_string_lossy()).starts_with(&ours))
        })
        .map(|(pid, p)| match p {
            Some(p) => format!("PID {pid}, {}", p.display()),
            None => format!("PID {pid}"),
        })
        .collect()
}

/// `[mysql] Use=-1` in `C:\laragon\usr\laragon.ini`: "Start All" of Laragon
/// starts its MySQL too (read only; Workbench never writes there).
pub fn laragon_starts_mysql(laragon_ini: &std::path::Path) -> bool {
    laragon_uses(laragon_ini, "mysql")
}

/// `Use` of `[section]` in `laragon.ini` is on (`-1`): Laragon starts that
/// service when it opens (`nginx`, `mysql`). Read only.
pub fn laragon_uses(laragon_ini: &std::path::Path, section: &str) -> bool {
    let want = format!("[{section}]");
    let Ok(bytes) = fs::read(laragon_ini) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut section = String::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            section = l.to_ascii_lowercase();
            continue;
        }
        if section == want
            && let Some((k, v)) = l.split_once('=')
            && k.trim().eq_ignore_ascii_case("use")
        {
            return v.trim() != "0";
        }
    }
    false
}

#[cfg(test)]
mod tests;

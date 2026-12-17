//! The steps on the real PC, with the functions the screens and `wb` already
//! use. What touches the machine outside the root comes from the caller.

use std::path::Path;
use std::time::Duration;

use super::*;
use crate::admin;
use crate::appsettings;
use crate::db::{mysql_client, mysql_data, postgres_data};
use crate::error::{Error, Result};
use crate::install::download::{Fetcher, Tools};
use crate::integration::{self, IntegrateOptions};
use crate::layout::Layout;
use crate::php::catalog::{self, Refresh};
use crate::php::install::{self, Installer, PhpRunner};
use crate::platform::env::EnvKey;
use crate::platform::exec::Runner;
use crate::platform::secret::{self, Password, Secret};
use crate::platform::{autostart, vcredist, winapi};
use crate::root;
use crate::services::WorkbenchServices;
use crate::tools::{self, Tool, ToolInstaller};
use crate::web::ssl::{self, Trust};

/// How old a catalog on disk may be.
const CATALOG_AGE: Duration = Duration::from_secs(12 * 60 * 60);

/// The services of the items that have one.
const SERVICES: [(Item, &str); 4] = [
    (Item::Nginx, "nginx"),
    (Item::Mysql, "mysql"),
    (Item::Postgresql, "postgresql"),
    (Item::Mailpit, "mailpit"),
];

/// What [`System`] uses.
pub struct System<'a> {
    pub layout: &'a Layout,
    pub tools: Tools<'a>,
    pub runner: &'a dyn Runner,
    pub php: &'a dyn PhpRunner,
    pub user: &'a EnvKey,
    pub system: &'a EnvKey,
    /// The `Run` key, for "Iniciar com o Windows".
    pub run_key: &'a EnvKey,
    /// The `Workbench.exe` of the root: elevated, and started with Windows.
    pub exe: &'a Path,
    pub trust: &'a dyn Trust,
    /// Of the databases: `postgres` of a PostgreSQL made here and `root`
    /// of a MySQL made here; remembered on this PC (DPAPI) once applied.
    pub password: Option<&'a Password>,
    /// The tray starts them: it owns the servers.
    pub start_services: &'a dyn Fn(&[&str]) -> Result<()>,
}

/// What the plan of this PC depends on. The registry is only read.
pub fn facts(layout: &Layout) -> Facts {
    let real = layout.is_real();
    Facts {
        real,
        vcredist_missing: real && matches!(vcredist::installed_x64(), Ok(None)),
    }
}

/// The version asked for an item that has none chosen.
pub fn default_version(item: Item) -> &'static str {
    match item {
        Item::Node | Item::Java => "lts",
        Item::Composer => "stable",
        _ => "latest",
    }
}

/// What the setup of `picks` installs, for the summary.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub item: Item,
    /// The version that will be installed, or the one that is there.
    pub version: Option<String>,
    pub installed: bool,
    /// Why the catalog could not say.
    pub problem: Option<String>,
}

/// Reads the catalogs; nothing is downloaded or installed.
pub fn downloads(layout: &Layout, picks: &[Pick], fetcher: &dyn Fetcher) -> Vec<Download> {
    picks
        .iter()
        .filter(|p| p.item != Item::Postgis)
        .map(|p| {
            let (version, installed, problem) = match found_or_listed(layout, p, fetcher) {
                Ok((v, installed)) => (Some(v), installed, None),
                Err(e) => (None, false, Some(e.to_string())),
            };
            Download {
                item: p.item,
                version,
                installed,
                problem,
            }
        })
        .collect()
}

fn found_or_listed(layout: &Layout, p: &Pick, fetcher: &dyn Fetcher) -> Result<(String, bool)> {
    let age = Refresh::IfOlder(CATALOG_AGE);
    let Some(tool) = p.item.tool() else {
        if let Some(i) = crate::php::discovery::discover(layout)?.installs.first() {
            return Ok((i.build.version.to_string(), true));
        }
        let c = catalog::load(layout, fetcher, age)?;
        let r = php_release(&c, p.version.as_deref())?;
        return Ok((r.version.to_string(), false));
    };
    if let Some(i) = tools::discover(layout, tool)?.installs.first() {
        return Ok((i.version.to_string(), true));
    }
    let c = tools::load_catalog(layout, tool, fetcher, age)?;
    let r = c.find(p.version.as_deref().unwrap_or(default_version(p.item)))?;
    Ok((r.version.to_string(), false))
}

fn php_release<'c>(c: &'c catalog::Catalog, query: Option<&str>) -> Result<&'c catalog::Release> {
    match query {
        Some(q) => c.find(q),
        None => c
            .releases
            .iter()
            .filter(|r| r.installable())
            .max_by(|a, b| a.version.cmp(&b.version))
            .ok_or_else(|| problem("the catalog has no PHP to install")),
    }
}

fn problem(message: impl Into<String>) -> Error {
    Error::BadData {
        what: "the setup".into(),
        message: message.into(),
    }
}

impl System<'_> {
    fn admin(&self, request: &Request) -> Result<()> {
        let (vc, dns) = request.admin(facts(self.layout));
        let mut steps = Vec::new();
        if vc {
            admin::download_vcredist(self.layout, &self.tools)?;
            steps.push(admin::Step::new(admin::Action::Vcredist));
        }
        if dns {
            steps.push(admin::Step::new(admin::Action::DnsRule));
        }
        if steps.is_empty() {
            return Ok(());
        }
        let Some(report) = admin::request(self.layout, self.exe, steps)? else {
            return Err(problem(
                "the request of administrator was refused; nothing changed",
            ));
        };
        match report.steps.iter().find(|s| !s.ok()) {
            Some(s) => Err(problem(format!(
                "{:?} failed (code {}): {}",
                s.action,
                s.code,
                s.output.trim()
            ))),
            None => Ok(()),
        }
    }

    pub(crate) fn installer_tools(&self) -> Tools<'_> {
        Tools {
            fetcher: self.tools.fetcher,
            trash: self.tools.trash,
            progress: self.tools.progress,
        }
    }

    fn install_php(&self, query: Option<&str>) -> Result<()> {
        let l = self.layout;
        if crate::php::discovery::discover(l)?.installs.is_empty() {
            let c = catalog::load(l, self.tools.fetcher, Refresh::IfOlder(CATALOG_AGE))?;
            let release = php_release(&c, query)?;
            let plan = install::plan_install(l, &c, &release.name)?;
            let ins = Installer {
                layout: l,
                tools: Tools {
                    fetcher: self.tools.fetcher,
                    trash: self.tools.trash,
                    progress: self.tools.progress,
                },
                php: self.php,
            };
            install::install(&ins, &plan)?;
        }
        // The newest is made active when there is none.
        if !crate::platform::junction::is_reparse_point(&l.current_link()) {
            let found = crate::php::discovery::discover(l)?;
            if let Some(i) = found.installs.first() {
                crate::php::use_version(l, &i.name)?;
            }
        }
        Ok(())
    }

    fn install_tool(&self, tool: Tool, item: Item, query: Option<&str>) -> Result<()> {
        let l = self.layout;
        if tools::discover(l, tool)?.installs.is_empty() {
            let c =
                tools::load_catalog(l, tool, self.tools.fetcher, Refresh::IfOlder(CATALOG_AGE))?;
            let plan = tools::plan_install(l, &c, query.unwrap_or(default_version(item)))?;
            let ins = ToolInstaller {
                layout: l,
                tools: Tools {
                    fetcher: self.tools.fetcher,
                    trash: self.tools.trash,
                    progress: self.tools.progress,
                },
                runner: self.runner,
            };
            tools::install(&ins, &plan)?;
        }
        if !crate::platform::junction::is_reparse_point(&tool.current_link(l)) {
            let found = tools::discover(l, tool)?;
            if let Some(i) = found.installs.first() {
                tools::use_version(l, tool, &i.name)?;
            }
        }
        // The settings of Workbench for Git (`etc\git\gitconfig`, seeded
        // from the Git of the system when there is one), as `wb git
        // install` writes them: without them the Diagnóstico flags it.
        if tool == Tool::Git {
            let source = tools::git::system::system_git_config();
            let repair = tools::git::plan_repair(l, source.as_deref())?;
            if !repair.is_noop() {
                tools::git::apply_repair(l, &repair)?;
            }
        }
        Ok(())
    }

    pub(crate) fn postgis(&self) -> Result<()> {
        let l = self.layout;
        let i = postgres_data::active_install(l)?;
        if tools::postgis::read_record(&i.dir).is_some() {
            return Ok(());
        }
        let bundle = tools::postgis::available(self.tools.fetcher, i.version.major)?
            .into_iter()
            .max_by(|a, b| a.version.cmp(&b.version))
            .ok_or_else(|| problem("there is no PostGIS package for this PostgreSQL"))?;
        tools::postgis::install(l, &self.tools, &bundle, &i.dir)?;
        Ok(())
    }

    fn https(&self) -> Result<()> {
        ssl::init(self.layout, false)?;
        // A test root never writes in the certificate store of the user.
        if self.layout.is_real() {
            ssl::trust_ca(self.layout, self.trust)?;
        }
        ssl::write_bundle(self.layout)?;
        Ok(())
    }

    fn database(&self, item: Item) -> Result<()> {
        let l = self.layout;
        match item {
            Item::Mysql => {
                let plan = mysql_data::plan_init(l)?;
                // A data folder that is there is never touched.
                if !plan.dest.exists() {
                    mysql_data::apply_init(l, &plan, &self.tools, self.runner)?;
                }
            }
            Item::Postgresql => {
                let plan = postgres_data::plan_init(l, None)?;
                if !plan.dest.exists() {
                    let password = self
                        .password
                        .ok_or_else(|| problem("PostgreSQL needs a password for postgres"))?;
                    postgres_data::apply_init(l, &plan, password, &self.tools, self.runner)?;
                    secret::remember_for(l, Secret::Postgres, password)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// `root` of the MySQL this setup made has no password: it gets the one
    /// of the databases (through the standard input), then it is remembered.
    /// A root that already takes it (a resume) is only remembered.
    fn root_password(&self) -> Result<()> {
        let l = self.layout;
        let password = self
            .password
            .ok_or_else(|| problem("MySQL needs a password for root"))?;
        let client = |pw| mysql_client::Client {
            bin: l.mysql_client_bin(),
            port: WorkbenchServices::new(l.clone()).mysql_port(),
            user: "root".into(),
            password: pw,
            runner: self.runner,
        };
        if mysql_client::can_connect(&client(None))? {
            mysql_client::set_root_password(&client(None), password)?;
        } else if !mysql_client::can_connect(&client(Some(password)))? {
            return Err(problem(
                "root of MySQL already has another password: it was left as it is",
            ));
        }
        secret::remember(l, password)
    }
}

impl Host for System<'_> {
    fn step(&self, step: Step, request: &Request) -> Result<()> {
        let l = self.layout;
        match step {
            Step::Prepare => {
                root::ensure_structure(l)?;
                root::fetch_cacert(l, &self.tools)?;
                let mut s = appsettings::load(l)?;
                s.dns.enabled = request.dns;
                appsettings::save(l, &s)
            }
            Step::Admin => self.admin(request),
            Step::Install { item } => {
                let query = request
                    .picks
                    .iter()
                    .find(|p| p.item == item)
                    .and_then(|p| p.version.as_deref());
                match item.tool() {
                    Some(tool) => self.install_tool(tool, item, query),
                    None if item == Item::Php => self.install_php(query),
                    None => self.postgis(),
                }
            }
            Step::Integrate => {
                let plan = integration::plan_integrate(l, self.user, self.system)?;
                let out = integration::apply_integrate(l, &plan, &IntegrateOptions::default())?;
                if out.changed_environment() && l.is_real() {
                    winapi::broadcast_environment_change()?;
                }
                Ok(())
            }
            Step::Autostart => {
                autostart::enable(self.run_key, self.exe, false)?;
                Ok(())
            }
            Step::Https => self.https(),
            Step::Database { item } => self.database(item),
            Step::Services => {
                let keys: Vec<&str> = SERVICES
                    .iter()
                    .filter(|(i, _)| request.picks.iter().any(|p| p.item == *i))
                    .map(|(_, k)| *k)
                    .collect();
                if keys.is_empty() {
                    return Ok(());
                }
                (self.start_services)(&keys)
            }
            Step::MysqlRoot => self.root_password(),
        }
    }
}

//! "Ferramentas em uso" (phase 25): the areas of the app a person uses.
//!
//! An area that is off leaves the window (the navigation pane, the search,
//! the dashboard, the tray and the New project) and is not scanned by the
//! state of the window, the Diagnosis, the conflicts and the Cleanup. Nothing
//! leaves the disk, the integration does not change and the CLI keeps every
//! command.
//!
//! In `data\settings.json` the choice is a map of area ids (`"java": false`).
//! The app writes it once ([`settle`]): an area missing from the map is on
//! when something of it is installed. After that only the person and an
//! installation change it: installing a tool of an area that is off turns it
//! on ([`enable_on_install`]); removing the last version never turns it off.
//! An id this version does not know stays in the file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::AppSettings;
use crate::cleanup::Category;
use crate::doctor::Check;
use crate::error::Result;
use crate::layout::Layout;
use crate::tools::Tool;

/// An area of the app that can be turned off. The pages that are always
/// there (the dashboard, Projects, the Diagnosis, the Cleanup and the
/// settings) have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Area {
    /// PHP, its extensions and profile, and Composer.
    Php,
    /// Node, pnpm, Yarn, Bun and Deno.
    Node,
    /// Python and uv.
    Python,
    Java,
    Mysql,
    Postgresql,
    Sqlite,
    Mailpit,
    /// Nginx, the sites and the domains.
    Web,
    /// The Quick Tunnel of the sites (`cloudflared`).
    Share,
    Git,
    /// The CLIs (the managed ones and the detected ones).
    Clis,
}

impl Area {
    pub const ALL: [Area; 12] = [
        Area::Php,
        Area::Node,
        Area::Python,
        Area::Java,
        Area::Mysql,
        Area::Postgresql,
        Area::Sqlite,
        Area::Mailpit,
        Area::Web,
        Area::Share,
        Area::Git,
        Area::Clis,
    ];

    /// The id in `data\settings.json` and in the window.
    pub fn key(self) -> &'static str {
        match self {
            Area::Php => "php",
            Area::Node => "node",
            Area::Python => "python",
            Area::Java => "java",
            Area::Mysql => "mysql",
            Area::Postgresql => "postgresql",
            Area::Sqlite => "sqlite",
            Area::Mailpit => "mailpit",
            Area::Web => "web",
            Area::Share => "share",
            Area::Git => "git",
            Area::Clis => "clis",
        }
    }

    pub fn parse(key: &str) -> Option<Area> {
        Area::ALL.into_iter().find(|a| a.key() == key)
    }

    /// The tools of `bin` that belong to the area (PHP itself is not a
    /// [`Tool`]).
    pub fn tools(self) -> &'static [Tool] {
        match self {
            Area::Php => &[Tool::Composer],
            Area::Node => &[Tool::Node, Tool::Pnpm, Tool::Yarn, Tool::Bun, Tool::Deno],
            Area::Python => &[Tool::Python, Tool::Uv],
            Area::Java => &[Tool::Java],
            Area::Mysql => &[Tool::Mysql],
            Area::Postgresql => &[Tool::Postgres],
            Area::Sqlite => &[Tool::Sqlite],
            Area::Mailpit => &[Tool::Mailpit],
            Area::Web => &[Tool::Nginx],
            Area::Share => &[Tool::Cloudflared],
            Area::Git => &[Tool::Git],
            // The CLIs are not tools: they have ids of their own.
            Area::Clis => &[],
        }
    }

    pub fn of_tool(tool: Tool) -> Area {
        Area::ALL
            .into_iter()
            .find(|a| a.tools().contains(&tool))
            .unwrap_or(Area::Php)
    }

    /// The area of a finding of the Diagnosis, by its code; `None` for the
    /// ones of the whole root (the user PATH of `wb`, the root, the layout,
    /// the conflicts of the machine).
    pub fn of_finding(code: &str) -> Option<Area> {
        let starts = |prefixes: &[&str]| prefixes.iter().any(|p| code.starts_with(p));
        let area = match code {
            "system-path-node" | "system-path-nvm-vars" | "system-path-yarn" => Area::Node,
            "system-path-java" => Area::Java,
            "system-path-git" | "user-path-missing-git" => Area::Git,
            "system-path-php"
            | "system-path-composer"
            | "user-path-missing-current"
            | "user-path-missing-composer"
            | "user-path-missing-composer-vendor"
            | "not-junction"
            | "no-builds"
            | "no-version-resource"
            | "version-mismatch"
            | "discovery-failed"
            | "ignored-folder" => Area::Php,
            "dns-port-conflict" | "web-laragon-nginx" => Area::Web,
            "laragon-mysql-enabled" => Area::Mysql,
            _ if starts(&["node-ca-"]) => Area::Web,
            _ if starts(&["node-", "pnpm-", "yarn-", "bun-", "deno-"]) => Area::Node,
            _ if starts(&["python-", "uv-", "venv-"]) => Area::Python,
            _ if starts(&["java-", "android-"]) => Area::Java,
            // `php-sqlite-*` is the extension of PHP (the group of the profile):
            // a Laravel project uses it without the `sqlite3` of Workbench.
            _ if starts(&["php-sqlite-"]) => Area::Php,
            _ if starts(&["sqlite-"]) => Area::Sqlite,
            _ if starts(&["mysql-"]) => Area::Mysql,
            _ if starts(&["postgres-"]) => Area::Postgresql,
            _ if starts(&["mailpit-", "php-smtp-"]) => Area::Mailpit,
            _ if starts(&["share-"]) => Area::Share,
            _ if starts(&[
                "nginx-", "dns-", "php-ca-", "php-cgi-", "web-", "hosts-", "ssl-", "site-",
            ]) =>
            {
                Area::Web
            }
            _ if starts(&["git-"]) => Area::Git,
            _ if starts(&["cli-"]) => Area::Clis,
            _ if starts(&[
                "php-",
                "composer-",
                "junction-",
                "profile-",
                "override-",
                "ini-",
                "vcredist-",
            ]) =>
            {
                Area::Php
            }
            _ => return None,
        };
        Some(area)
    }

    /// The area of a group of the Diagnosis; `None` for the groups of the
    /// whole root and for the ones of several areas (Services: MySQL and
    /// Mailpit).
    pub fn of_check(check: Check) -> Option<Area> {
        match check {
            Check::Builds
            | Check::Junction
            | Check::ComposerHome
            | Check::Composer
            | Check::VcRuntime
            | Check::Profile => Some(Area::Php),
            Check::Git => Some(Area::Git),
            Check::Node => Some(Area::Node),
            Check::Python => Some(Area::Python),
            Check::Java => Some(Area::Java),
            Check::Sqlite => Some(Area::Sqlite),
            Check::Web => Some(Area::Web),
            Check::SystemPath | Check::Conflicts | Check::UserPath | Check::Services => None,
        }
    }

    /// The area of a category of the Cleanup; `None` for the ones of the
    /// projects and of the whole root.
    pub fn of_category(c: Category) -> Option<Area> {
        match c {
            Category::Composer => Some(Area::Php),
            Category::Npm | Category::Pnpm | Category::Yarn | Category::Bun | Category::Deno => {
                Some(Area::Node)
            }
            Category::Python => Some(Area::Python),
            _ => None,
        }
    }

    /// The area of a service of the supervisor (`mysql`, `php-8.4`,
    /// `share-<site>`).
    pub fn of_service(key: &str) -> Option<Area> {
        match key {
            "mysql" => Some(Area::Mysql),
            "postgresql" => Some(Area::Postgresql),
            "mailpit" => Some(Area::Mailpit),
            "nginx" => Some(Area::Web),
            k if k.starts_with("php-") => Some(Area::Php),
            k if k.starts_with("share-") => Some(Area::Share),
            _ => None,
        }
    }

    /// Something of the area is installed (a folder listing, nothing runs):
    /// the default of an area missing from the settings.
    pub fn in_use(self, layout: &Layout) -> bool {
        let tools = self.tools().iter().any(|&t| {
            crate::tools::discover(layout, t)
                .map(|f| !f.installs.is_empty())
                .unwrap_or(false)
        });
        tools
            || match self {
                Area::Php => crate::php::discovery::discover(layout)
                    .map(|d| !d.installs.is_empty())
                    .unwrap_or(false),
                Area::Web => crate::web::sites::exists(layout),
                // A page that only reads the PC: on until the person turns
                // it off (a root that existed before it is not hidden).
                Area::Clis => true,
                _ => false,
            }
    }
}

/// The areas that are on, read from the settings. An area the settings do
/// not name is on: before the app writes the map ([`settle`]) nothing is
/// hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Areas {
    off: Vec<Area>,
}

impl Areas {
    /// Every area on (the CLI, the tests).
    pub fn all() -> Areas {
        Areas { off: Vec::new() }
    }

    pub fn from_settings(s: &AppSettings) -> Areas {
        Areas {
            off: Area::ALL
                .into_iter()
                .filter(|a| s.features.get(a.key()) == Some(&false))
                .collect(),
        }
    }

    /// Only these areas on (the tests).
    pub fn only(on: &[Area]) -> Areas {
        Areas {
            off: Area::ALL.into_iter().filter(|a| !on.contains(a)).collect(),
        }
    }

    pub fn is_on(&self, a: Area) -> bool {
        !self.off.contains(&a)
    }

    pub fn tool_on(&self, t: Tool) -> bool {
        self.is_on(Area::of_tool(t))
    }

    /// A finding stays unless its area is off.
    pub fn finding_on(&self, code: &str) -> bool {
        Area::of_finding(code).is_none_or(|a| self.is_on(a))
    }

    pub fn category_on(&self, c: Category) -> bool {
        Area::of_category(c).is_none_or(|a| self.is_on(a))
    }

    /// A group of the Diagnosis that has an area that is on, or none.
    /// Services is on with MySQL, PostgreSQL or Mailpit on.
    pub fn check_on(&self, check: Check) -> bool {
        match check {
            Check::Services => [Area::Mysql, Area::Postgresql, Area::Mailpit]
                .into_iter()
                .any(|a| self.is_on(a)),
            c => Area::of_check(c).is_none_or(|a| self.is_on(a)),
        }
    }

    pub fn off(&self) -> &[Area] {
        &self.off
    }

    /// Every area, on or off (the window reads it with the state).
    pub fn map(&self) -> BTreeMap<&'static str, bool> {
        Area::ALL
            .into_iter()
            .map(|a| (a.key(), self.is_on(a)))
            .collect()
    }

    /// The categories of the Cleanup of the areas that are on (all of them
    /// when every area is on).
    pub fn categories(&self) -> Vec<Category> {
        Category::ALL
            .into_iter()
            .filter(|&c| self.category_on(c))
            .collect()
    }
}

/// Writes in `s` the areas the map does not name yet: on when something of
/// them is installed. True when the map changed (the app saves it). Ids this
/// version does not know stay.
pub fn settle(layout: &Layout, s: &mut AppSettings) -> bool {
    let mut changed = false;
    for a in Area::ALL {
        if !s.features.contains_key(a.key()) {
            s.features.insert(a.key().to_string(), a.in_use(layout));
            changed = true;
        }
    }
    changed
}

/// Turns on the area of a tool just installed, when the settings say it is
/// off. Nothing is written when the map does not name it (the app writes the
/// map when it opens, from what is installed).
pub fn enable_on_install(layout: &Layout, area: Area) -> Result<bool> {
    let mut s = super::load(layout)?;
    if s.features.get(area.key()) != Some(&false) {
        return Ok(false);
    }
    s.features.insert(area.key().to_string(), true);
    super::save(layout, &s)?;
    Ok(true)
}

/// Why an area cannot be turned off now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Blocker {
    /// A service of the area is running (its key).
    Running { service: String },
    /// A service of the area starts with Workbench.
    Autostart { service: String },
    /// Sites use it (PHP and the Web), with their number.
    Sites { count: usize },
}

/// What keeps `area` on: the running services (keys of the supervisor),
/// "Start with Workbench" and the sites.
pub fn blockers(layout: &Layout, s: &AppSettings, area: Area, running: &[String]) -> Vec<Blocker> {
    let mut out: Vec<Blocker> = running
        .iter()
        .filter(|k| Area::of_service(k) == Some(area))
        .map(|k| Blocker::Running { service: k.clone() })
        .collect();
    for key in ["mysql", "postgresql", "mailpit", "nginx"] {
        if Area::of_service(key) == Some(area) && s.services.autostart(key) {
            out.push(Blocker::Autostart {
                service: key.to_string(),
            });
        }
    }
    if matches!(area, Area::Php | Area::Web) {
        let count = crate::web::sites::list(layout)
            .map(|l| l.len())
            .unwrap_or(0);
        if count > 0 {
            out.push(Blocker::Sites { count });
        }
    }
    out
}

/// The map of the settings for the window: every area of this version, on
/// or off.
pub fn view(s: &AppSettings) -> BTreeMap<&'static str, bool> {
    Areas::from_settings(s).map()
}

#[cfg(test)]
mod tests;

//! The steps of a setup, in order, each one recorded before the next.

use serde::{Deserialize, Serialize};

use super::*;
use crate::db::mysql_data;
use crate::error::Result;
use crate::layout::Layout;
use crate::platform::winapi;

/// What the person chose. No password here: a database that needs one asks
/// for it again when a setup is resumed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub picks: Vec<Pick>,
    /// User PATH and variables.
    pub integrate: bool,
    pub autostart: bool,
    /// The `.test` domains: the DNS of Workbench and the Windows rule.
    pub dns: bool,
    /// The local CA, trusted by the user.
    pub https: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "kebab-case")]
pub enum Step {
    /// Folders, profile and `cacert.pem`.
    Prepare,
    /// One request of administrator: Visual C++ and the DNS rule.
    Admin,
    Install {
        item: Item,
    },
    Integrate,
    Autostart,
    Https,
    /// The data folder of MySQL or PostgreSQL.
    Database {
        item: Item,
    },
    Services,
    /// The password of `root` on the MySQL this setup made (it starts
    /// with none: `--initialize-insecure`), after the services.
    MysqlRoot,
}

/// What the plan needs to know about this PC.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Facts {
    /// A real root: only it asks for administrator.
    pub real: bool,
    /// The Visual C++ runtime is missing.
    pub vcredist_missing: bool,
}

impl Request {
    /// The VC++ and DNS actions that need administrator.
    pub fn admin(&self, facts: Facts) -> (bool, bool) {
        let has = |i: Item| self.picks.iter().any(|p| p.item == i);
        (
            facts.real && facts.vcredist_missing && has(Item::Php),
            facts.real && self.dns,
        )
    }

    /// A PostgreSQL to initialize asks for the password of `postgres`.
    /// The password of the databases: `root` of MySQL and `postgres`.
    pub fn needs_password(&self) -> bool {
        self.picks
            .iter()
            .any(|p| matches!(p.item, Item::Mysql | Item::Postgresql))
    }

    pub fn steps(&self, facts: Facts) -> Vec<Step> {
        let (vc, dns) = self.admin(facts);
        let mut out = vec![Step::Prepare];
        if vc || dns {
            out.push(Step::Admin);
        }
        out.extend(self.picks.iter().map(|p| Step::Install { item: p.item }));
        // The CA before the integration: `NODE_EXTRA_CA_CERTS` only goes in
        // with the CA there.
        if self.https {
            out.push(Step::Https);
        }
        if self.integrate {
            out.push(Step::Integrate);
        }
        if self.autostart {
            out.push(Step::Autostart);
        }
        for p in &self.picks {
            if matches!(p.item, Item::Mysql | Item::Postgresql) {
                out.push(Step::Database { item: p.item });
            }
        }
        out.push(Step::Services);
        if self.picks.iter().any(|p| p.item == Item::Mysql) {
            out.push(Step::MysqlRoot);
        }
        out
    }
}

/// What runs each step. The real one is [`System`]; the tests use a fake.
pub trait Host {
    fn step(&self, step: Step, request: &Request) -> Result<()>;
    /// Before step `done + 1` of `total`.
    fn progress(&self, _step: Step, _done: usize, _total: usize) {}
    /// Asked between steps.
    fn cancelled(&self) -> bool {
        false
    }
}

/// Runs what is left of the setup of `request`: a step that is done is not
/// done again, and a failure is recorded to be resumed.
pub fn run(layout: &Layout, request: &Request, facts: Facts, host: &dyn Host) -> Result<bool> {
    let mut j = match journal(layout) {
        Some(j) if j.request == *request && !j.finished => j,
        _ => Journal {
            request: request.clone(),
            started: winapi::local_iso(),
            done: Vec::new(),
            failed: None,
            finished: false,
            mysql_made: false,
        },
    };
    j.failed = None;
    save_journal(layout, &j)?;
    let steps = request.steps(facts);
    for (i, step) in steps.iter().enumerate() {
        if j.done.contains(step) {
            continue;
        }
        if host.cancelled() {
            return Ok(false);
        }
        // A data folder that was there keeps its root as it is: only the
        // MySQL this setup made gets the password (recorded before the
        // step, so a resume still knows).
        if let Step::Database { item: Item::Mysql } = step {
            j.mysql_made = !mysql_data::plan_init(layout).is_ok_and(|p| p.dest.exists());
            save_journal(layout, &j)?;
        }
        if *step == Step::MysqlRoot && !j.mysql_made {
            j.done.push(*step);
            save_journal(layout, &j)?;
            continue;
        }
        host.progress(*step, i, steps.len());
        if let Err(e) = host.step(*step, request) {
            j.failed = Some(Failure {
                step: *step,
                message: e.to_string(),
            });
            save_journal(layout, &j)?;
            return Err(e);
        }
        j.done.push(*step);
        save_journal(layout, &j)?;
    }
    j.finished = true;
    save_journal(layout, &j)?;
    finish(layout)?;
    Ok(true)
}

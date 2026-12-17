//! "Novo projeto" (phase 13): a Laravel (the skeleton or a starter kit, by
//! Composer), a WordPress (the official zip) or a blank folder, with its
//! site, its database (the user `workbench`) and its `.env` or
//! `wp-config.php`, in one job.
//!
//! - **Nothing half-made in `www`:** the project is built in
//!   `tmp\staging\new-<name>` and moved to `www\<name>` by a rename at the
//!   end; only then the site appears.
//! - **A journal:** `tmp\staging\new-<name>.json` says the request, the steps
//!   done, the database created and the failure. A failed job can be
//!   resumed from the step that failed ([`plan_resume`]) or discarded
//!   ([`discard`]: the staging folder goes to the Recycle Bin). The database
//!   it created is never dropped here: the failure names it.
//! - **Secrets:** the password of the database goes to the `.env` or the
//!   `wp-config.php` only (never to the journal, the log or the output);
//!   the shared user's is remembered (DPAPI), so a resume finds it.
//! - **Commands:** `php.exe composer.phar` with the PHP of the site, `php
//!   artisan`, `npm`/`pnpm` with the Node chosen first in the `PATH`, each
//!   with its folder on the command line; their output goes to
//!   `data\logs\new-<name>.log`.
//! - **`ext-pcntl`, `ext-posix`:** they do not exist on Windows. When
//!   Composer refuses for them, the error says so, and the request can
//!   ignore exactly those two (`ignore_pcntl`), never every requirement.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::appsettings::{self, PackageManager};
use crate::db::{self, CreatePlan, Engine};
use crate::error::{Error, Result};
use crate::install::download::{self, Stage, Tools};
use crate::layout::Layout;
use crate::platform::exec::Runner;
use crate::platform::secret::{self, Password};
use crate::projects::wordpress;
use crate::tools::{self, Tool};
use crate::util::semver::Version;
use crate::web::sites::{self, PhpChoices, SitePhp};
use crate::web::{self, SiteCheck};

mod journal;
mod plan;
mod run;

pub use journal::*;
pub use plan::*;
pub use run::*;

/// What kind of project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Blank,
    Laravel,
    Wordpress,
    /// Apps (02/12/2026), in `apps\<name>`, with no site nor database.
    Next,
    Expo,
    Vite,
}

impl Kind {
    /// A front end or a mobile app (in `apps`), not a site (in `www`).
    pub fn is_app(self) -> bool {
        matches!(self, Kind::Next | Kind::Expo | Kind::Vite)
    }

    pub fn parse(s: &str) -> Option<Kind> {
        match s.to_ascii_lowercase().as_str() {
            "blank" => Some(Kind::Blank),
            "laravel" => Some(Kind::Laravel),
            "wordpress" => Some(Kind::Wordpress),
            "next" | "nextjs" => Some(Kind::Next),
            "expo" => Some(Kind::Expo),
            "vite" => Some(Kind::Vite),
            _ => None,
        }
    }

    /// The templates of an app (the first is the default).
    pub fn templates(self) -> &'static [&'static str] {
        match self {
            Kind::Vite => &["react-ts", "vue-ts", "svelte-ts"],
            Kind::Expo => &["default", "blank-typescript", "tabs"],
            _ => &[],
        }
    }

    /// The npm package of the scaffolder of an app.
    pub fn creator(self) -> Option<&'static str> {
        match self {
            Kind::Next => Some("create-next-app"),
            Kind::Expo => Some("create-expo-app"),
            Kind::Vite => Some("create-vite"),
            _ => None,
        }
    }
}

/// A starter kit of Laravel (with Inertia or Livewire, built by Vite).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kit {
    React,
    Vue,
    Svelte,
    Livewire,
}

impl Kit {
    pub fn parse(s: &str) -> Option<Kit> {
        match s.to_ascii_lowercase().as_str() {
            "react" => Some(Kit::React),
            "vue" => Some(Kit::Vue),
            "svelte" => Some(Kit::Svelte),
            "livewire" => Some(Kit::Livewire),
            _ => None,
        }
    }

    /// The package of Packagist.
    pub fn package(self) -> &'static str {
        match self {
            Kit::React => "laravel/react-starter-kit",
            Kit::Vue => "laravel/vue-starter-kit",
            Kit::Svelte => "laravel/svelte-starter-kit",
            Kit::Livewire => "laravel/livewire-starter-kit",
        }
    }
}

/// The Composer package of the skeleton of Laravel.
pub const LARAVEL: &str = "laravel/laravel";

/// The oldest Node the kits build with (Vite).
pub const MIN_NODE: u32 = 20;

/// What to make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// The folder in `www` and the site (`<name>.test`).
    pub name: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<Kit>,
    /// The PHP line of the site (`8.4`); none: the active one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub php: Option<String>,
    /// The database (WordPress: MySQL); none: Laravel keeps SQLite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db: Option<Engine>,
    /// The Node of the build of a kit (`24`); none: the newest installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// pnpm instead of npm for a kit.
    #[serde(default)]
    pub pnpm: bool,
    /// The package manager, when chosen (phase 19); it wins over `pnpm`.
    /// A journal of before has none: `pnpm` says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<PackageManager>,
    /// WordPress: `pt_BR` (default) or `en_US`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Composer ignores `ext-pcntl` and `ext-posix` (and nothing else).
    #[serde(default)]
    pub ignore_pcntl: bool,
    /// Blank: `index.html` instead of `index.php`.
    #[serde(default)]
    pub html: bool,
    /// The template of an app (Vite: `react-ts`; Expo: `default`); none:
    /// the first of [`Kind::templates`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

impl Request {
    /// The package manager of the project: the chosen one, else pnpm or npm
    /// by `pnpm`.
    pub fn manager(&self) -> PackageManager {
        self.manager.unwrap_or(if self.pnpm {
            PackageManager::Pnpm
        } else {
            PackageManager::Npm
        })
    }
}

/// A step of the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// The folder: `composer create-project`, or the blank page.
    Create,
    /// The zip of WordPress, checked and extracted.
    Download,
    /// `php artisan package:discover` (Composer ran without scripts).
    Discover,
    /// The database and its keys (`DB_*`, `wp-config.php`).
    Database,
    /// `APP_NAME`, `APP_URL` and the SMTP of Mailpit.
    Env,
    /// `php artisan key:generate`.
    Key,
    /// `php artisan migrate`.
    Migrate,
    /// `npm ci` and `npm run build` (a kit).
    Front,
    /// The rename to `www\<name>`.
    Move,
    /// The site in Nginx (the PHP of the site, the certificate, the reload).
    Site,
    /// A GET of the site.
    Verify,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::Create => "create the project",
            Step::Download => "download WordPress",
            Step::Discover => "php artisan package:discover",
            Step::Database => "create the database",
            Step::Env => "write the .env",
            Step::Key => "php artisan key:generate",
            Step::Migrate => "php artisan migrate",
            Step::Front => "build the front end",
            Step::Move => "move into www or apps",
            Step::Site => "serve the site",
            Step::Verify => "open the site",
        }
    }
}

/// The steps of a request, in order.
pub fn steps(req: &Request) -> Vec<Step> {
    let mut s = Vec::new();
    match req.kind {
        Kind::Blank => {
            s.push(Step::Create);
            if req.db.is_some() {
                s.push(Step::Database);
            }
        }
        Kind::Laravel => {
            s.extend([
                Step::Create,
                Step::Discover,
                Step::Database,
                Step::Env,
                Step::Key,
                Step::Migrate,
            ]);
            if req.kit.is_some() {
                s.push(Step::Front);
            }
        }
        Kind::Wordpress => s.extend([Step::Download, Step::Database]),
        // An app: the scaffolder makes it and installs its packages; no
        // site, no database.
        Kind::Next | Kind::Expo | Kind::Vite => {
            s.extend([Step::Create, Step::Move]);
            return s;
        }
    }
    s.extend([Step::Move, Step::Site, Step::Verify]);
    s
}

impl Step {
    /// How long a step usually takes, relative to the others: the share of
    /// the bar it gets. An app is mostly its scaffolder.
    pub fn weight(self, app: bool) -> u32 {
        match (self, app) {
            (Step::Create, true) => 85,
            (Step::Move, true) => 15,
            (Step::Create, false) => 50,
            (Step::Download, _) => 30,
            (Step::Front, _) => 25,
            (Step::Migrate, _) => 8,
            (Step::Database, _) => 6,
            (Step::Site, _) => 6,
            (Step::Discover, _) => 4,
            (Step::Move, false) => 3,
            (Step::Verify, _) => 3,
            (Step::Env, _) | (Step::Key, _) => 2,
        }
    }
}

#[cfg(test)]
mod tests;

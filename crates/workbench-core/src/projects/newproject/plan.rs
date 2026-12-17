//! The plan of a new project: the steps, the creator command, the database
//! and the Node it uses.

use super::*;

/// What [`run`] will do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub request: Request,
    /// `www\<name>` (a site) or `apps\<name>` (an app).
    pub folder: PathBuf,
    pub staging: PathBuf,
    /// `https://<name>.test/` (or `http://`, without the CA); empty for an app.
    pub url: String,
    /// The command that makes an app (shown before; never a secret).
    pub command: Option<String>,
    /// The template of an app.
    pub template: Option<String>,
    pub php: Option<SitePhp>,
    /// `active` or the line (`8.4`), for `sites.json`.
    pub php_choice: String,
    /// The Composer package (Laravel).
    pub package: Option<String>,
    /// The Node folder of the build of a kit.
    pub node: Option<PathBuf>,
    pub node_version: Option<String>,
    /// The database it will get.
    pub database: Option<String>,
    /// The keys the `.env` gets besides the database (no secret).
    pub env: Vec<(String, String)>,
    pub steps: Vec<Step>,
    /// A resume of a job that failed (its journal is kept).
    pub resume: bool,
    /// The steps already done (a resume).
    pub done: Vec<Step>,
    pub problems: Vec<String>,
}

impl Plan {
    pub fn ready(&self) -> bool {
        self.problems.is_empty()
    }

    /// Where the project is made: the staging folder itself (a site), or
    /// `<staging>\<name>` for an app, so its scaffolder names the package
    /// after the project.
    pub fn project_dir(&self) -> PathBuf {
        if self.request.kind.is_app() {
            self.staging.join(&self.request.name)
        } else {
            self.staging.clone()
        }
    }
}

/// The arguments of the scaffolder of an app: `(program, args)` run in the
/// staging folder, with the target `<name>`.
pub(super) fn creator_args(
    layout: &Layout,
    kind: Kind,
    name: &str,
    template: &str,
    manager: PackageManager,
    node: Option<&Path>,
) -> Option<(PathBuf, Vec<String>)> {
    let pnpm = manager == PackageManager::Pnpm;
    // Yarn and Bun: the creator does not install; Workbench does, with the
    // manager (Next: `--skip-install`; Expo: `--no-install`).
    let skip = matches!(manager, PackageManager::Yarn | PackageManager::Bun);
    let creator = kind.creator()?;
    let mut flags: Vec<String> = match kind {
        Kind::Next => [
            "--ts",
            "--tailwind",
            "--eslint",
            "--app",
            "--src-dir",
            "--import-alias",
            "@/*",
            match manager {
                PackageManager::Pnpm => "--use-pnpm",
                PackageManager::Npm => "--use-npm",
                PackageManager::Yarn => "--use-yarn",
                PackageManager::Bun => "--use-bun",
            },
            "--yes",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        Kind::Expo => vec!["--template".into(), template.into(), "--yes".into()],
        Kind::Vite => vec![
            "--template".into(),
            template.into(),
            "--no-interactive".into(),
        ],
        _ => return None,
    };
    if skip {
        match kind {
            Kind::Next => flags.insert(flags.len() - 1, "--skip-install".into()),
            Kind::Expo => flags.push("--no-install".into()),
            _ => {}
        }
    }
    if pnpm {
        // `pnpm create next-app` runs `create-next-app` (pnpm dlx).
        let short = creator.trim_start_matches("create-");
        let mut a = vec!["create".to_string(), short.to_string(), name.to_string()];
        a.append(&mut flags);
        Some((layout.pnpm_current_link().join("pnpm.exe"), a))
    } else {
        let node = node?;
        let mut a = vec![
            node.join(r"node_modules\npm\bin\npm-cli.js")
                .display()
                .to_string(),
            "exec".into(),
            "--yes".into(),
            format!("--package={creator}@latest"),
            "--".into(),
            creator.into(),
            name.into(),
        ];
        a.append(&mut flags);
        Some((node.join("node.exe"), a))
    }
}

/// The command line of [`creator_args`], for a person (`pnpm create …`).
fn creator_text(kind: Kind, name: &str, template: &str, manager: PackageManager) -> Option<String> {
    let pnpm = manager == PackageManager::Pnpm;
    let l = Layout::new(r"C:\workbench");
    let (exe, args) = creator_args(
        &l,
        kind,
        name,
        template,
        manager,
        Some(Path::new(r"C:\node")),
    )?;
    let first = if pnpm {
        "pnpm".to_string()
    } else {
        let _ = exe;
        "npm".to_string()
    };
    let rest: Vec<String> = if pnpm {
        args
    } else {
        // `npm exec …`: the npm-cli.js path is not shown.
        args.into_iter().skip(1).collect()
    };
    Some(format!(
        "{first} {}",
        rest.iter()
            .map(|a| if a.contains(['*', ' ']) {
                format!("\"{a}\"")
            } else {
                a.clone()
            })
            .collect::<Vec<_>>()
            .join(" ")
    ))
}

/// `<name>`'s database: letters, digits and `_`.
pub fn database_name(name: &str, engine: Engine) -> String {
    db::name_for(name, engine.max_name())
}

/// The newest Node installed of [`MIN_NODE`] or newer (or the one asked).
fn pick_node(layout: &Layout, query: Option<&str>) -> Result<Option<tools::ToolInstall>> {
    let found = tools::discover(layout, Tool::Node)?;
    Ok(match query {
        Some(q) => found.resolve(q).ok().cloned(),
        None => found
            .installs
            .iter()
            .find(|i| i.version.major >= MIN_NODE)
            .cloned(),
    })
}

/// Plans a new project (nothing is written).
pub fn plan(layout: &Layout, req: &Request) -> Result<Plan> {
    plan_with(layout, req, None)
}

fn plan_with(layout: &Layout, req: &Request, resume: Option<Vec<Step>>) -> Result<Plan> {
    let mut problems = Vec::new();
    let resuming = resume.is_some();
    let done = resume.unwrap_or_default();
    let name = req.name.trim().to_string();
    if !sites::valid_name(&name) {
        problems.push(format!(
            "{name:?} is not a valid name: lowercase letters, digits, - and _ (it becomes {name}.test)"
        ));
    }
    let file = sites::load(layout)?;
    let app = req.kind.is_app();
    let www = file
        .roots
        .first()
        .map(|r| PathBuf::from(r.replace('/', "\\")))
        .unwrap_or_else(|| layout.www_dir());
    let folder = if app {
        layout.apps_dir().join(&name)
    } else {
        www.join(&name)
    };
    if folder.exists() {
        problems.push(format!("{} already exists", folder.display()));
    }
    if !app
        && (file.sites.contains_key(&name) || sites::list(layout)?.iter().any(|s| s.name == name))
    {
        problems.push(format!("there is already a site {name}"));
    }
    let staging = staging_dir(layout, &name);
    if !resuming && (staging.exists() || journal_path(layout, &name).exists()) {
        problems.push(format!(
            "a job for {name} was left in {} (resume it or discard it: wb new resume|discard {name})",
            layout.staging_dir().display()
        ));
    }
    let choices = PhpChoices::load(layout)?;
    let php_choice = req.php.clone().unwrap_or_else(|| "active".into());
    let php = choices.resolve(&php_choice);
    let needs_php = !(req.kind == Kind::Blank && req.html) && !app;
    if php.is_none() && needs_php {
        problems.push(match &req.php {
            Some(l) => format!("PHP {l} is not installed"),
            None => "there is no active PHP (wb php use)".into(),
        });
    }
    let package = match req.kind {
        Kind::Laravel => Some(req.kit.map_or(LARAVEL, Kit::package).to_string()),
        _ => None,
    };
    if req.kind == Kind::Laravel && crate::tools::composer::phar(layout).is_none() {
        problems.push(format!(
            "Composer is not in {} (screen Composer, or wb composer install stable --apply)",
            layout.composer_dir().display()
        ));
    }
    if req.kind != Kind::Laravel && req.kit.is_some() {
        problems.push("a starter kit is for Laravel only".into());
    }
    let (mut node, mut node_version) = (None, None);
    let template = if app {
        let t = req.template.clone().unwrap_or_else(|| {
            req.kind
                .templates()
                .first()
                .copied()
                .unwrap_or("")
                .to_string()
        });
        if !req.kind.templates().is_empty() && !req.kind.templates().contains(&t.as_str()) {
            problems.push(format!(
                "the template {t} is not offered ({})",
                req.kind.templates().join(", ")
            ));
        }
        if req.db.is_some() {
            problems.push("an app has no database here (make it in Bancos)".into());
        }
        Some(t)
    } else {
        None
    };
    if (req.kind == Kind::Laravel && req.kit.is_some()) || app {
        match pick_node(layout, req.node.as_deref())? {
            Some(n) if n.version.major >= MIN_NODE => {
                node_version = Some(n.version.to_string());
                node = Some(n.dir);
            }
            Some(n) => problems.push(format!(
                "the kits build with Node {MIN_NODE} or newer, not {}",
                n.version
            )),
            None => problems.push(format!(
                "Node {MIN_NODE} or newer must be installed (screen Node, or wb node install lts --apply)"
            )),
        }
        let manager = req.manager();
        if !crate::projects::manager::installed(layout, manager) {
            problems.push(
                match manager {
                    PackageManager::Pnpm => "pnpm is not installed (bin\\pnpm\\current)",
                    PackageManager::Yarn => "Yarn is not installed (bin\\yarn)",
                    PackageManager::Bun => "Bun is not installed (bin\\bun\\current)",
                    PackageManager::Npm => "npm is not installed",
                }
                .to_string(),
            );
        }
    }
    if req.kind == Kind::Wordpress && req.db != Some(Engine::Mysql) {
        problems.push("WordPress needs MySQL".into());
    }
    if let Some(l) = &req.lang
        && !wordpress::LANGS.contains(&l.as_str())
    {
        problems.push(format!("the language {l} is not offered (pt_BR, en_US)"));
    }
    let https = crate::web::ssl::ca_der_path(layout).is_file();
    let domain = format!("{name}.test");
    let url = if app {
        String::new()
    } else {
        format!("{}://{domain}/", if https { "https" } else { "http" })
    };
    let command = template
        .as_deref()
        .and_then(|t| creator_text(req.kind, &name, t, req.manager()));
    let smtp = appsettings::load(layout)?.services.mailpit.smtp_port;
    let env = match req.kind {
        Kind::Laravel => vec![
            ("APP_NAME".to_string(), name.clone()),
            ("APP_URL".to_string(), url.trim_end_matches('/').to_string()),
            ("MAIL_MAILER".to_string(), "smtp".to_string()),
            ("MAIL_HOST".to_string(), "127.0.0.1".to_string()),
            ("MAIL_PORT".to_string(), smtp.to_string()),
        ],
        _ => Vec::new(),
    };
    Ok(Plan {
        database: req.db.map(|e| database_name(&name, e)),
        request: Request {
            name,
            ..req.clone()
        },
        folder,
        staging,
        url,
        command,
        template,
        php,
        php_choice,
        package,
        node,
        node_version,
        env,
        steps: steps(req),
        resume: resuming,
        done,
        problems,
    })
}

/// Plans the resume of a job that failed (from its journal).
pub fn plan_resume(layout: &Layout, name: &str) -> Result<Plan> {
    let j = journal(layout, name).ok_or_else(|| Error::Site {
        name: name.into(),
        message: "no job of a new project was left for it".into(),
    })?;
    plan_with(layout, &j.request, Some(j.done))
}

/// `--db sqlite`: the project is the same as with no database (Laravel keeps
/// `database\database.sqlite`); this only refuses what could not use it.
pub fn require_sqlite(layout: &Layout, plan: &mut Plan) -> Result<()> {
    if plan.request.kind != Kind::Laravel {
        plan.problems
            .push("only a Laravel project is made with SQLite".into());
        return Ok(());
    }
    // No PHP: the plan already says it.
    let Some(php) = &plan.php else {
        return Ok(());
    };
    let found = crate::php::discovery::discover(layout)?;
    let Some(install) = found.installs.iter().find(|i| i.name == php.name) else {
        return Ok(());
    };
    let effective = crate::php::overrides::load_effective(layout, install)?;
    let (off, missing) = crate::db::sqlite::php_extensions(&effective.profile, &install.dir);
    if off.contains(&"pdo_sqlite") {
        plan.problems.push(format!(
            "PHP {} does not turn on pdo_sqlite: {}",
            php.version,
            crate::db::sqlite::turn_on_command(
                &effective.base,
                &install.build.version,
                "pdo_sqlite"
            )
        ));
    } else if missing.contains(&"pdo_sqlite") {
        plan.problems.push(format!(
            "PHP {} has no ext\\php_pdo_sqlite.dll",
            php.version
        ));
    }
    Ok(())
}

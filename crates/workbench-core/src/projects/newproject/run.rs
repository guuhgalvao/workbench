//! Running the plan, step by step, with the database and the site through
//! [`Host`].

use super::*;

/// What the job needs from the tray or the CLI.
pub trait Host {
    /// Creates `database` and its user (the user of Workbench by default),
    /// as the Bancos screen does. Returns the plan and the password.
    fn create_database(&self, engine: Engine, database: &str) -> Result<(CreatePlan, Password)>;
    /// Applies the configuration of the sites (certificates, `nginx -t`)
    /// and reloads Nginx when it runs.
    fn apply_sites(&self) -> Result<()>;
    /// Nginx is running (the site can be opened).
    fn nginx_running(&self) -> bool;
}

/// What [`run`] uses.
pub struct Ctx<'a> {
    pub layout: &'a Layout,
    pub runner: &'a dyn Runner,
    pub tools: Tools<'a>,
    pub host: &'a dyn Host,
}

/// The result of a job.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub name: String,
    pub folder: PathBuf,
    pub url: String,
    pub database: Option<CreatedDb>,
    /// The GET of the site (none when Nginx is stopped).
    pub check: Option<SiteCheck>,
    pub log: PathBuf,
}

fn failed(step: Step, message: impl Into<String>) -> Error {
    Error::Service {
        name: format!("new project ({})", step.label()),
        message: message.into(),
    }
}

struct Job<'a> {
    ctx: &'a Ctx<'a>,
    plan: &'a Plan,
    log: PathBuf,
    step: Step,
    index: u64,
    total: u64,
    /// Output lines of the step that runs.
    lines: std::cell::Cell<u64>,
}

/// The band (in percent) of the `i`-th step of `steps`: the bands follow
/// one another from 0 to 100, each as wide as its weight.
pub fn band(steps: &[Step], app: bool, i: usize) -> (u8, u8) {
    let total: u32 = steps.iter().map(|s| s.weight(app)).sum::<u32>().max(1);
    let before: u32 = steps.iter().take(i).map(|s| s.weight(app)).sum();
    let this = steps.get(i).map_or(0, |s| s.weight(app));
    let pct = |w: u32| ((w * 100 + total / 2) / total).min(100) as u8;
    (pct(before), pct(before + this))
}

impl Job<'_> {
    fn log_line(&self, line: &str) {
        if let Some(d) = self.log.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
        {
            let _ = writeln!(f, "{line}");
        }
    }

    fn report(&self, line: Option<String>) {
        if line.is_some() {
            self.lines.set(self.lines.get() + 1);
        }
        let (from, to) = band(
            &self.plan.steps,
            self.plan.request.kind.is_app(),
            self.index as usize,
        );
        self.ctx.tools.progress.report(Stage::Step {
            what: self.step.label().into(),
            key: serde_json::to_value(self.step)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
            done: self.index,
            total: self.total,
            line,
            from,
            to,
            lines: self.lines.get(),
        });
    }

    /// The environment of the commands: the PHP of the site (and the Node of
    /// the build) first in the `PATH`, Composer's home in `data\`.
    fn env(&self) -> Vec<(String, String)> {
        let l = self.ctx.layout;
        let mut path = Vec::new();
        if let Some(p) = &self.plan.php {
            path.push(p.dir.display().to_string());
        }
        if let Some(n) = &self.plan.node {
            path.push(n.display().to_string());
        }
        match self.plan.request.manager() {
            PackageManager::Pnpm => path.push(l.pnpm_current_link().display().to_string()),
            // The launchers of Yarn, for a creator that calls `yarn`.
            PackageManager::Yarn => path.push(l.yarn_dir().display().to_string()),
            PackageManager::Bun => path.push(l.root.join(r"bin\bun\current").display().to_string()),
            PackageManager::Npm => {}
        }
        if let Ok(p) = std::env::var("PATH") {
            path.push(p);
        }
        let mut env = vec![
            ("PATH".to_string(), path.join(";")),
            (
                "COMPOSER_HOME".to_string(),
                l.composer_home().display().to_string(),
            ),
            ("COMPOSER_NO_INTERACTION".to_string(), "1".to_string()),
            ("NO_COLOR".to_string(), "1".to_string()),
        ];
        if self.plan.request.manager() == PackageManager::Pnpm {
            for (k, v) in crate::tools::pnpm::env_vars(l) {
                env.push((k.to_string(), v.display().to_string()));
            }
            // pnpm 11 and newer stop the install on a dependency whose build
            // script they blocked (esbuild in the kits). The script stays
            // blocked; only the error becomes a warning, in the project the
            // Workbench makes (`pnpm approve-builds` is still there).
            env.push(("pnpm_config_strict_dep_builds".into(), "false".into()));
        }
        env
    }

    /// Runs a command in `cwd`; a non-zero exit fails the step with the end
    /// of its output.
    fn command(&self, exe: &Path, args: &[String], cwd: &Path) -> Result<String> {
        self.command_with(exe, args, cwd, &[])
    }

    /// [`Job::command`] with more variables (the ones of Yarn, by major).
    fn command_with(
        &self,
        exe: &Path,
        args: &[String],
        cwd: &Path,
        extra: &[(String, String)],
    ) -> Result<String> {
        self.log_line(&format!("> {} {}", exe.display(), args.join(" ")));
        let mut tail: Vec<String> = Vec::new();
        let mut env = self.env();
        env.extend(extra.iter().cloned());
        let out = self
            .ctx
            .runner
            .run_lines(exe, args, &env, cwd, &mut |l: &str| {
                self.log_line(l);
                let t = l.trim();
                if !t.is_empty() {
                    if tail.len() == 12 {
                        tail.remove(0);
                    }
                    tail.push(t.to_string());
                    self.report(Some(t.chars().take(160).collect()));
                }
            })?;
        if out.code != 0 {
            // The lines that name ext-pcntl/ext-posix are kept even when
            // they scrolled out of the tail.
            for l in out.stdout.lines().chain(out.stderr.lines()) {
                let l = l.trim();
                if needs_pcntl(l) && !tail.iter().any(|t| t == l) {
                    tail.push(l.to_string());
                }
            }
            return Err(failed(
                self.step,
                format!(
                    "{} exited with code {}:\n{}",
                    exe.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    out.code,
                    tail.join("\n")
                ),
            ));
        }
        Ok(format!("{}{}", out.stdout, out.stderr))
    }

    fn php(&self) -> Result<PathBuf> {
        self.plan
            .php
            .as_ref()
            .map(|p| p.dir.join("php.exe"))
            .ok_or_else(|| failed(self.step, "no PHP"))
    }

    /// `<manager> <args>` in `cwd` for pnpm, Yarn and Bun (npm has its own
    /// lines: it runs with the Node of the build). Yarn runs as its
    /// launcher does: the version of Workbench, with the Node of the build
    /// and the caches by major.
    fn manager_run(&self, m: PackageManager, args: &[&str], cwd: &Path) -> Result<String> {
        let l = self.ctx.layout;
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match m {
            PackageManager::Pnpm => {
                self.command(&l.pnpm_current_link().join("pnpm.exe"), &args, cwd)
            }
            PackageManager::Bun => {
                self.command(&l.root.join(r"bin\bun\current\bun.exe"), &args, cwd)
            }
            PackageManager::Yarn => {
                let path = self
                    .plan
                    .node
                    .as_ref()
                    .and_then(|n| std::env::join_paths([n]).ok());
                let has = |k: &str| std::env::var_os(k).is_some();
                let launch = crate::tools::yarn::plan_run(l, cwd, &args, path.as_deref(), &has)
                    .map_err(|e| failed(self.step, e))?;
                if let Some(w) = launch.choice.warning() {
                    self.log_line(&w);
                }
                self.command_with(&launch.node, &launch.args, cwd, &launch.env)
            }
            PackageManager::Npm => Err(failed(self.step, "npm is run with the Node of the build")),
        }
    }

    /// Before the first install of a project of Yarn 2+: `node_modules`
    /// instead of Plug'n'Play (the default of Yarn), which the kits and
    /// Expo do not build with. Only in the project Workbench makes.
    fn yarn_node_modules(&self, dir: &Path) -> Result<()> {
        let rc = dir.join(".yarnrc.yml");
        let berry = crate::tools::yarn::resolve(self.ctx.layout, dir)
            .ok()
            .and_then(|c| c.version())
            .is_some_and(|v| v.major >= 2);
        if berry && !rc.exists() {
            download::write_replace(&rc, b"nodeLinker: node-modules\n")?;
        }
        Ok(())
    }

    /// Installs with pnpm, Yarn or Bun (the ones of [`Job::manager_run`]).
    fn manager_install(&self, m: PackageManager, dir: &Path) -> Result<()> {
        if m == PackageManager::Yarn {
            self.yarn_node_modules(dir)?;
        }
        self.manager_run(m, &["install"], dir)?;
        Ok(())
    }

    fn artisan(&self, args: &[&str]) -> Result<String> {
        let mut a = vec!["artisan".to_string()];
        a.extend(args.iter().map(|s| s.to_string()));
        a.push("--no-ansi".into());
        self.command(&self.php()?, &a, &self.plan.staging)
    }
}

/// Makes the project of `plan` (a new one, or the resume of a failure).
pub fn run(ctx: &Ctx<'_>, plan: &Plan) -> Result<Outcome> {
    if !plan.ready() {
        return Err(failed(Step::Create, plan.problems.join("; ")));
    }
    let l = ctx.layout;
    let name = &plan.request.name;
    fs::create_dir_all(l.staging_dir()).map_err(|e| Error::io(l.staging_dir(), e))?;
    let _lock = download::try_lock(
        &l.staging_dir().join(format!("new-{name}.lock")),
        &format!("the new project {name}"),
    )?;
    let mut j = journal(l, name)
        .filter(|_| plan.resume)
        .unwrap_or_else(|| Journal {
            request: plan.request.clone(),
            started: crate::platform::winapi::local_iso(),
            done: Vec::new(),
            database: None,
            failed: None,
        });
    j.failed = None;
    save_journal(l, &j)?;
    let mut job = Job {
        ctx,
        plan,
        log: l.logs_dir().join(format!("new-{name}.log")),
        step: Step::Create,
        index: 0,
        total: plan.steps.len() as u64,
        lines: std::cell::Cell::new(0),
    };
    job.log_line(&format!(
        "== {} new project {name} ({:?})",
        crate::platform::winapi::local_iso(),
        plan.request.kind
    ));
    let mut check = None;
    for (i, step) in plan.steps.iter().copied().enumerate() {
        if j.done.contains(&step) {
            continue;
        }
        if ctx.tools.progress.cancelled() {
            return Err(Error::Cancelled);
        }
        job.step = step;
        job.index = i as u64;
        job.lines.set(0);
        job.report(None);
        job.log_line(&format!("== {}", step.label()));
        let r = run_step(&job, &mut j, &mut check);
        if let Err(e) = r {
            let message = e.to_string();
            job.log_line(&format!("== failed: {message}"));
            j.failed = Some(Failure {
                step,
                message: message.clone(),
            });
            save_journal(l, &j)?;
            return Err(e);
        }
        j.done.push(step);
        save_journal(l, &j)?;
    }
    job.log_line("== done");
    let _ = fs::remove_file(journal_path(l, name));
    ctx.tools.progress.report(Stage::Done);
    Ok(Outcome {
        name: name.clone(),
        folder: plan.folder.clone(),
        url: plan.url.clone(),
        database: j.database.clone(),
        check,
        log: job.log.clone(),
    })
}

/// The marks Composer prints when the platform lacks `ext-pcntl`/`ext-posix`.
fn needs_pcntl(text: &str) -> bool {
    text.contains("ext-pcntl") || text.contains("ext-posix")
}

fn run_step(job: &Job<'_>, j: &mut Journal, check: &mut Option<SiteCheck>) -> Result<()> {
    let ctx = job.ctx;
    let l = ctx.layout;
    let p = job.plan;
    let req = &p.request;
    match job.step {
        Step::Create => {
            if p.staging.exists() {
                ctx.tools.trash.trash(&p.staging)?;
            }
            match req.kind {
                Kind::Laravel => {
                    let mut args = vec![
                        crate::tools::composer::phar(l)
                            .unwrap_or_else(|| crate::tools::composer::legacy_phar(l))
                            .display()
                            .to_string(),
                        "create-project".into(),
                        p.package.clone().unwrap_or_else(|| LARAVEL.into()),
                        p.staging.display().to_string(),
                        "--no-scripts".into(),
                        "--no-interaction".into(),
                        "--prefer-dist".into(),
                        "--no-progress".into(),
                        "--no-ansi".into(),
                    ];
                    if req.ignore_pcntl {
                        args.push("--ignore-platform-req=ext-pcntl".into());
                        args.push("--ignore-platform-req=ext-posix".into());
                    }
                    match job.command(&job.php()?, &args, &l.staging_dir()) {
                        Ok(_) => {}
                        Err(e) if !req.ignore_pcntl && needs_pcntl(&e.to_string()) => {
                            return Err(failed(
                                Step::Create,
                                format!(
                                    "{e}\nA package asks for ext-pcntl/ext-posix, which do not exist on Windows: try again ignoring only those two (wb new … --ignore-pcntl)."
                                ),
                            ));
                        }
                        Err(e) => return Err(e),
                    }
                    if !p.staging.join("artisan").is_file() {
                        return Err(failed(Step::Create, "Composer made no Laravel project"));
                    }
                }
                Kind::Blank => {
                    let public = &p.staging;
                    fs::create_dir_all(public).map_err(|e| Error::io(public, e))?;
                    let (file, text) = if req.html {
                        ("index.html", blank_html(&req.name))
                    } else {
                        ("index.php", blank_php(&req.name))
                    };
                    download::write_replace(&public.join(file), text.as_bytes())?;
                }
                Kind::Wordpress => {}
                Kind::Next | Kind::Expo | Kind::Vite => create_app(job, p)?,
            }
        }
        Step::Download => {
            if p.staging.exists() {
                ctx.tools.trash.trash(&p.staging)?;
            }
            let (version, f) =
                wordpress::fetch(l, &ctx.tools, req.lang.as_deref().unwrap_or("pt_BR"))?;
            job.log_line(&format!("WordPress {version}: {}", f.path.display()));
            fs::create_dir_all(&p.staging).map_err(|e| Error::io(&p.staging, e))?;
            crate::install::archive::extract_filtered(
                &f.path,
                &p.staging,
                &ctx.tools,
                true,
                &|_| false,
            )?;
            if !p.staging.join("wp-config-sample.php").is_file() {
                return Err(failed(
                    Step::Download,
                    "the zip has no wp-config-sample.php",
                ));
            }
        }
        Step::Discover => {
            job.artisan(&["package:discover"])?;
        }
        Step::Database => match req.db {
            None => {
                // Laravel keeps SQLite (the default of its .env.example).
                let db = p.staging.join(r"database\database.sqlite");
                if req.kind == Kind::Laravel && !db.exists() {
                    if let Some(d) = db.parent() {
                        fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
                    }
                    fs::write(&db, b"").map_err(|e| Error::io(&db, e))?;
                }
            }
            Some(engine) => {
                let database = p
                    .database
                    .clone()
                    .unwrap_or_else(|| database_name(&req.name, engine));
                let (created, password) = match &j.database {
                    // A resume after the database was made: only the user of
                    // Workbench has its password remembered.
                    Some(c) => {
                        if c.user != db::SHARED_USER {
                            return Err(failed(
                                Step::Database,
                                format!(
                                    "the database {} was made with a user of its own, whose password is not known now: drop it in Bancos and try again",
                                    c.database
                                ),
                            ));
                        }
                        let pw =
                            secret::recall_for(l, db::shared_secret(engine))?.ok_or_else(|| {
                                failed(
                                    Step::Database,
                                    "the password of workbench is not remembered",
                                )
                            })?;
                        (c.clone(), pw)
                    }
                    None => {
                        let (cp, pw) = ctx.host.create_database(engine, &database)?;
                        let c = CreatedDb {
                            engine,
                            database: cp.database.clone(),
                            user: cp.user.clone(),
                            port: cp.port,
                        };
                        j.database = Some(c.clone());
                        save_journal(l, j)?;
                        job.log_line(&format!(
                            "{}: database {} for {} (port {})",
                            engine.label(),
                            c.database,
                            c.user,
                            c.port
                        ));
                        (c, pw)
                    }
                };
                match req.kind {
                    Kind::Wordpress => {
                        let smtp = appsettings::load(l)?.services.mailpit.smtp_port;
                        wordpress::configure(
                            &p.staging,
                            &wordpress::Config {
                                database: &created.database,
                                user: &created.user,
                                password: &password,
                                port: created.port,
                            },
                            smtp,
                        )?;
                    }
                    _ => {
                        let keys = vec![
                            ("DB_CONNECTION".to_string(), engine.laravel().to_string()),
                            ("DB_HOST".into(), "127.0.0.1".into()),
                            ("DB_PORT".into(), created.port.to_string()),
                            ("DB_DATABASE".into(), created.database.clone()),
                            ("DB_USERNAME".into(), created.user.clone()),
                            ("DB_PASSWORD".into(), password.as_str().to_string()),
                        ];
                        let env = db::plan_env(&p.staging, &keys)?;
                        db::apply_env(l, &env)?;
                    }
                }
            }
        },
        Step::Env => {
            let env = db::plan_env(&p.staging, &p.env)?;
            db::apply_env(l, &env)?;
        }
        Step::Key => {
            job.artisan(&["key:generate", "--force"])?;
        }
        Step::Migrate => {
            job.artisan(&["migrate", "--force"])?;
        }
        Step::Front => {
            let node_dir = p
                .node
                .as_ref()
                .ok_or_else(|| failed(Step::Front, "no Node"))?;
            if let Some(v) = &p.node_version
                && let Some(major) = Version::parse(v).map(|v| v.major)
            {
                download::write_replace(
                    &p.staging.join(".nvmrc"),
                    format!("{major}\n").as_bytes(),
                )?;
            }
            let manager = req.manager();
            if manager != PackageManager::Npm {
                // The kit comes with a `package-lock.json`; another manager
                // would leave two lockfiles (Lixeira, still in staging).
                let lock = p.staging.join("package-lock.json");
                if lock.is_file() {
                    job.log_line("package-lock.json to the Recycle Bin (another manager)");
                    ctx.tools.trash.trash(&lock)?;
                }
                job.manager_install(manager, &p.staging)?;
                job.manager_run(manager, &["run", "build"], &p.staging)?;
            } else {
                let node = node_dir.join("node.exe");
                let npm = node_dir
                    .join(r"node_modules\npm\bin\npm-cli.js")
                    .display()
                    .to_string();
                let install = if p.staging.join("package-lock.json").is_file() {
                    "ci"
                } else {
                    "install"
                };
                job.command(
                    &node,
                    &[
                        npm.clone(),
                        install.into(),
                        "--no-audit".into(),
                        "--no-fund".into(),
                    ],
                    &p.staging,
                )?;
                job.command(&node, &[npm, "run".into(), "build".into()], &p.staging)?;
            }
        }
        Step::Move => {
            if p.folder.exists() {
                return Err(failed(
                    Step::Move,
                    format!("{} appeared meanwhile", p.folder.display()),
                ));
            }
            if let Some(parent) = p.folder.parent() {
                fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
            }
            fs::rename(p.project_dir(), &p.folder).map_err(|e| Error::io(&p.folder, e))?;
            // An app leaves its (now empty) staging folder: its parent.
            if p.request.kind.is_app() {
                let _ = fs::remove_dir(&p.staging);
            }
        }
        Step::Site => {
            if p.php_choice != "active" {
                let mut f = sites::load(l)?;
                f.sites.entry(req.name.clone()).or_default().php = Some(p.php_choice.clone());
                sites::save(l, &f)?;
            }
            ctx.host.apply_sites()?;
        }
        Step::Verify => {
            if ctx.host.nginx_running() {
                let web = appsettings::load(l)?.web;
                if let Some(site) = sites::list(l)?.into_iter().find(|s| s.name == req.name) {
                    let c = web::check_site(l, &site, &web);
                    job.log_line(&format!(
                        "GET {}: {}",
                        c.url,
                        c.status
                            .map_or_else(|| c.error.clone().unwrap_or_default(), |s| s.to_string())
                    ));
                    *check = Some(c);
                }
            }
        }
    }
    Ok(())
}

/// An app: its scaffolder in the staging folder (the target `<name>`, so
/// its package is named after it), then the install when the scaffolder
/// does not do it (Vite), and the `.nvmrc` of the Node used.
fn create_app(job: &Job<'_>, p: &Plan) -> Result<()> {
    let l = job.ctx.layout;
    let req = &p.request;
    fs::create_dir_all(&p.staging).map_err(|e| Error::io(&p.staging, e))?;
    let template = p.template.clone().unwrap_or_default();
    let (exe, args) = creator_args(
        l,
        req.kind,
        &req.name,
        &template,
        req.manager(),
        p.node.as_deref(),
    )
    .ok_or_else(|| failed(Step::Create, "no Node for the scaffolder"))?;
    job.command(&exe, &args, &p.staging)?;
    let dir = p.project_dir();
    if !dir.join("package.json").is_file() {
        return Err(failed(
            Step::Create,
            format!(
                "{} made no package.json",
                req.kind.creator().unwrap_or("the scaffolder")
            ),
        ));
    }
    let manager = req.manager();
    // Vite never installs; Next and Expo do not when the manager is Yarn
    // or Bun (their creators were told to skip it).
    let no_install = req.kind == Kind::Vite
        || (matches!(manager, PackageManager::Yarn | PackageManager::Bun)
            && matches!(req.kind, Kind::Next | Kind::Expo));
    if no_install {
        if manager != PackageManager::Npm {
            job.manager_install(manager, &dir)?;
        } else if let Some(node) = &p.node {
            let npm = node
                .join(r"node_modules\npm\bin\npm-cli.js")
                .display()
                .to_string();
            job.command(
                &node.join("node.exe"),
                &[
                    npm,
                    "install".into(),
                    "--no-audit".into(),
                    "--no-fund".into(),
                ],
                &dir,
            )?;
        }
    }
    if !dir.join("node_modules").is_dir() {
        return Err(failed(
            Step::Create,
            "the packages were not installed (node_modules is missing)",
        ));
    }
    if let Some(v) = &p.node_version
        && let Some(major) = Version::parse(v).map(|v| v.major)
    {
        download::write_replace(&dir.join(".nvmrc"), format!("{major}\n").as_bytes())?;
    }
    Ok(())
}

fn blank_php(name: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"pt-BR\">\n<meta charset=\"utf-8\">\n<title>{name}</title>\n<body style=\"font-family: Segoe UI, sans-serif; margin: 3rem\">\n<h1>{name}</h1>\n<p>Projeto novo do Workbench, com o PHP <?= PHP_VERSION ?>.</p>\n</body>\n</html>\n"
    )
}

fn blank_html(name: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"pt-BR\">\n<meta charset=\"utf-8\">\n<title>{name}</title>\n<body style=\"font-family: Segoe UI, sans-serif; margin: 3rem\">\n<h1>{name}</h1>\n<p>Projeto novo do Workbench.</p>\n</body>\n</html>\n"
    )
}

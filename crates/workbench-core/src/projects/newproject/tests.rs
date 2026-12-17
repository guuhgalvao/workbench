//! "Novo projeto" with fake commands: Composer makes a Laravel-like folder,
//! artisan writes `APP_KEY`, npm makes `public\build`; a fake host makes
//! the database and counts the site applications.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::platform::exec::Output;
use crate::testing::{TestDir, fake_build, write_zip};

#[derive(Default)]
struct Commands {
    calls: Mutex<Vec<String>>,
    /// `migrate`: the migration fails; `pcntl`: Composer refuses for ext-pcntl.
    fail: Mutex<Vec<&'static str>>,
}

fn ok(text: &str) -> Result<Output> {
    Ok(Output {
        code: 0,
        stdout: text.into(),
        stderr: String::new(),
    })
}

fn bad(text: &str) -> Result<Output> {
    Ok(Output {
        code: 1,
        stdout: String::new(),
        stderr: text.into(),
    })
}

impl Runner for Commands {
    fn run(&self, _: &Path, _: &[String], _: &[(String, String)]) -> Result<Output> {
        bad("not used")
    }

    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }

    fn run_lines(
        &self,
        exe: &Path,
        args: &[String],
        env: &[(String, String)],
        cwd: &Path,
        line: &mut dyn FnMut(&str),
    ) -> Result<Output> {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let exe_name = exe.file_name().unwrap().to_string_lossy().to_string();
        self.calls.lock().unwrap().push(format!(
            "{exe_name} {} @ {}",
            a.iter()
                .map(|s| if s.contains('\\') { "<path>" } else { s })
                .collect::<Vec<_>>()
                .join(" "),
            cwd.file_name().unwrap().to_string_lossy()
        ));
        let path = env
            .iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.clone());
        assert!(
            path.as_deref()
                .is_some_and(|p| p.starts_with(r"C:\") || p.contains("php-")),
            "PATH first entry is the PHP or the Node: {path:?}"
        );
        let fail = self.fail.lock().unwrap().clone();
        match (exe_name.as_str(), &a[..]) {
            ("php.exe", [phar, "create-project", pkg, dest, rest @ ..])
                if phar.ends_with("composer.phar") =>
            {
                assert!(rest.contains(&"--no-scripts"));
                if fail.contains(&"pcntl") && !rest.contains(&"--ignore-platform-req=ext-pcntl") {
                    line(
                        "Your requirements could not be resolved to an installable set of packages.",
                    );
                    return bad(
                        "laravel/horizon requires ext-pcntl * -> it is missing from your system.",
                    );
                }
                assert!(!rest.contains(&"--ignore-platform-reqs"));
                let d = Path::new(dest);
                fs::create_dir_all(d.join("public")).unwrap();
                fs::create_dir_all(d.join("database")).unwrap();
                fs::write(d.join("artisan"), "<?php").unwrap();
                fs::write(d.join(r"public\index.php"), "<?php").unwrap();
                fs::write(
                    d.join(".env.example"),
                    "APP_NAME=Laravel\nAPP_KEY=\nAPP_URL=http://localhost\n\nDB_CONNECTION=sqlite\n# DB_HOST=127.0.0.1\n# DB_PORT=3306\n# DB_DATABASE=laravel\n# DB_USERNAME=root\n# DB_PASSWORD=\n\nMAIL_MAILER=log\nMAIL_HOST=127.0.0.1\nMAIL_PORT=2525\n",
                )
                .unwrap();
                if pkg.contains("starter-kit") {
                    fs::write(d.join("package.json"), "{}").unwrap();
                    fs::write(d.join("package-lock.json"), "{}").unwrap();
                }
                line("Creating a \"laravel/laravel\" project");
                ok("done")
            }
            ("php.exe", ["artisan", "package:discover", ..]) => ok("discovered"),
            ("php.exe", ["artisan", "key:generate", ..]) => {
                let env = cwd.join(".env");
                let t = fs::read_to_string(&env).unwrap();
                fs::write(&env, t.replace("APP_KEY=", "APP_KEY=base64:fake")).unwrap();
                ok("Application key set successfully.")
            }
            ("php.exe", ["artisan", "migrate", ..]) => {
                if fail.contains(&"migrate") {
                    line("SQLSTATE[HY000] [2002] connection refused");
                    bad("migration failed")
                } else {
                    ok("Migrated")
                }
            }
            // A scaffolder of an app: `pnpm create <x> <name> …` or
            // `npm exec … -- create-<x> <name> …`, in the staging folder.
            ("pnpm.exe", ["create", _, name, ..]) => {
                let d = cwd.join(name);
                fs::create_dir_all(&d).unwrap();
                fs::write(d.join("package.json"), format!("{{\"name\":\"{name}\"}}")).unwrap();
                if !fail.contains(&"no-install") && !a.contains(&"--no-interactive") {
                    fs::create_dir_all(d.join("node_modules")).unwrap();
                }
                ok("scaffolded")
            }
            ("pnpm.exe", ["install", ..]) => {
                // pnpm 11+ fails on a blocked build script (esbuild) unless
                // that is only a warning.
                assert!(
                    env.iter()
                        .any(|(k, v)| k == "pnpm_config_strict_dep_builds" && v == "false"),
                    "the blocked build scripts are not an error: {env:?}"
                );
                fs::create_dir_all(cwd.join("node_modules")).unwrap();
                ok("installed")
            }
            ("node.exe", [cli, "exec", _, _, "--", _creator, name, rest @ ..])
                if cli.ends_with("npm-cli.js") =>
            {
                let d = cwd.join(name);
                fs::create_dir_all(&d).unwrap();
                fs::write(d.join("package.json"), format!("{{\"name\":\"{name}\"}}")).unwrap();
                if !rest.contains(&"--no-interactive")
                    && !rest.contains(&"--skip-install")
                    && !rest.contains(&"--no-install")
                {
                    fs::create_dir_all(d.join("node_modules")).unwrap();
                }
                ok("scaffolded")
            }
            // Yarn (phase 19), as the launcher runs it: node <yarn.js> <args>.
            ("node.exe", [js, "install", ..]) if js.ends_with("yarn.js") => {
                fs::create_dir_all(cwd.join("node_modules")).unwrap();
                ok("yarn installed")
            }
            ("node.exe", [js, "run", "build"]) if js.ends_with("yarn.js") => {
                fs::create_dir_all(cwd.join(r"public\build")).unwrap();
                fs::write(cwd.join(r"public\build\manifest.json"), "{}").unwrap();
                ok("yarn built")
            }
            ("node.exe", [cli, "install", ..]) if cli.ends_with("npm-cli.js") => {
                fs::create_dir_all(cwd.join("node_modules")).unwrap();
                ok("installed")
            }
            ("node.exe", [cli, cmd, ..]) if cli.ends_with("npm-cli.js") => {
                assert!(cwd.ends_with(cwd.file_name().unwrap()));
                if *cmd == "run" {
                    fs::create_dir_all(cwd.join(r"public\build")).unwrap();
                    fs::write(cwd.join(r"public\build\manifest.json"), "{}").unwrap();
                }
                ok("npm ok")
            }
            _ => bad(&format!("unexpected {exe_name} {a:?}")),
        }
    }
}

#[derive(Default)]
struct FakeHost {
    created: AtomicUsize,
    applied: AtomicUsize,
}

impl Host for FakeHost {
    fn create_database(&self, engine: Engine, database: &str) -> Result<(CreatePlan, Password)> {
        self.created.fetch_add(1, Ordering::SeqCst);
        Ok((
            CreatePlan {
                engine,
                project: None,
                database: database.into(),
                user: db::SHARED_USER.into(),
                shared: true,
                new_user: false,
                port: 47306,
                problems: Vec::new(),
            },
            Password::new("s3cret-of-the-test".into()),
        ))
    }

    fn apply_sites(&self) -> Result<()> {
        self.applied.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn nginx_running(&self) -> bool {
        false
    }
}

struct Env {
    t: TestDir,
    l: Layout,
    cmds: Commands,
    host: FakeHost,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    fake_build(&l, "php-8.4.28-nts-Win32-vs17-x64", None);
    fake_build(&l, "php-8.3.37-nts-Win32-vs16-x64", None);
    crate::php::use_version(&l, "8.4").unwrap();
    fs::create_dir_all(l.composer_dir()).unwrap();
    fs::write(l.composer_dir().join("composer.phar"), "phar").unwrap();
    fs::create_dir_all(l.www_dir()).unwrap();
    Env {
        fetcher: DirFetcher {
            dir: t.path.join("server"),
        },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        cmds: Commands::default(),
        host: FakeHost::default(),
        l,
        t,
    }
}

impl Env {
    fn run(&self, p: &Plan) -> Result<Outcome> {
        let ctx = Ctx {
            layout: &self.l,
            runner: &self.cmds,
            tools: Tools {
                fetcher: &self.fetcher,
                trash: &self.trash,
                progress: &NoProgress,
            },
            host: &self.host,
        };
        run(&ctx, p)
    }

    fn calls(&self) -> Vec<String> {
        self.cmds.calls.lock().unwrap().clone()
    }
}

fn laravel(name: &str) -> Request {
    Request {
        name: name.into(),
        kind: Kind::Laravel,
        kit: None,
        php: None,
        db: Some(Engine::Mysql),
        node: None,
        pnpm: false,
        manager: None,
        lang: None,
        ignore_pcntl: false,
        html: false,
        template: None,
    }
}

fn app(name: &str, kind: Kind, pnpm: bool) -> Request {
    Request {
        name: name.into(),
        kind,
        kit: None,
        php: None,
        db: None,
        node: None,
        pnpm,
        manager: None,
        lang: None,
        ignore_pcntl: false,
        html: false,
        template: None,
    }
}

/// Node 24 and pnpm in the fake root (only their files: the commands are fakes).
fn node_and_pnpm(l: &Layout) {
    let node = l.root.join(r"bin\node\node-v24.22.3-win-x64");
    fs::create_dir_all(node.join(r"node_modules\npm\bin")).unwrap();
    fs::write(node.join("node.exe"), "node 24.22.3").unwrap();
    fs::write(node.join(r"node_modules\npm\bin\npm-cli.js"), "").unwrap();
    let pnpm = l.root.join(r"bin\pnpm\pnpm-12.22.0-win-x64");
    fs::create_dir_all(&pnpm).unwrap();
    fs::write(pnpm.join("pnpm.exe"), "pnpm 12.22.0").unwrap();
    crate::tools::use_version(l, crate::tools::Tool::Pnpm, "12").unwrap();
}

#[test]
fn apps_are_made_by_their_scaffolder_in_apps() {
    let e = env("new-apps");
    node_and_pnpm(&e.l);

    // Next with pnpm: `pnpm create next-app <name>` in the staging folder.
    let p = plan(&e.l, &app("painel-web", Kind::Next, true)).unwrap();
    assert!(p.ready(), "{:?}", p.problems);
    assert_eq!(p.folder, e.l.root.join(r"apps\painel-web"));
    assert_eq!(p.steps, [Step::Create, Step::Move]);
    assert!(p.url.is_empty());
    let cmd = p.command.clone().unwrap();
    assert!(
        cmd.starts_with("pnpm create next-app painel-web --ts"),
        "{cmd}"
    );
    assert!(
        cmd.contains("--use-pnpm") && cmd.contains("\"@/*\""),
        "{cmd}"
    );
    e.run(&p).unwrap();
    let dir = e.l.root.join(r"apps\painel-web");
    assert!(dir.join("package.json").is_file());
    assert_eq!(fs::read_to_string(dir.join(".nvmrc")).unwrap(), "24\n");
    assert!(
        !staging_dir(&e.l, "painel-web").exists(),
        "the staging folder leaves"
    );
    assert!(journal(&e.l, "painel-web").is_none());
    let calls = e.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("pnpm.exe create next-app painel-web")
                && c.ends_with("@ new-painel-web")),
        "{calls:?}"
    );
    assert_eq!(e.host.applied.load(Ordering::SeqCst), 0, "no site");

    // Vite with npm: `npm exec … create-vite <name> --template vue-ts`, then the install.
    let mut r = app("loja-vue", Kind::Vite, false);
    r.template = Some("vue-ts".into());
    let p = plan(&e.l, &r).unwrap();
    assert!(p.ready(), "{:?}", p.problems);
    assert!(p.command.as_deref().unwrap().starts_with("npm exec --yes --package=create-vite@latest -- create-vite loja-vue --template vue-ts --no-interactive"));
    e.run(&p).unwrap();
    assert!(e.l.root.join(r"apps\loja-vue\node_modules").is_dir());
    let calls = e.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("node.exe <path> install --no-audit")
                && c.ends_with("@ loja-vue")),
        "{calls:?}"
    );

    // A template that is not offered, a database for an app, a taken folder.
    let mut r = app("x", Kind::Expo, true);
    r.template = Some("bare".into());
    r.db = Some(Engine::Mysql);
    let p = plan(&e.l, &r).unwrap();
    assert_eq!(p.problems.len(), 2, "{:?}", p.problems);
    assert!(
        !plan(&e.l, &app("loja-vue", Kind::Vite, true))
            .unwrap()
            .ready()
    );
}

#[test]
fn an_app_without_its_packages_fails_and_stays_in_staging() {
    let e = env("new-app-fail");
    node_and_pnpm(&e.l);
    e.cmds.fail.lock().unwrap().push("no-install");
    let p = plan(&e.l, &app("movel", Kind::Expo, true)).unwrap();
    let err = e.run(&p).unwrap_err().to_string();
    assert!(err.contains("node_modules"), "{err}");
    assert!(!e.l.root.join(r"apps\movel").exists());
    assert_eq!(
        journal(&e.l, "movel").unwrap().failed.unwrap().step,
        Step::Create
    );
}

#[test]
fn a_tool_that_is_not_installed_is_named_with_how_to_get_it() {
    // Composer and Node are optional.
    let e = env("new-optional");
    fs::remove_file(e.l.composer_dir().join("composer.phar")).unwrap();
    let p = plan(&e.l, &laravel("shop")).unwrap();
    assert!(
        p.problems
            .iter()
            .any(|x| x.contains("wb composer install stable --apply")),
        "{:?}",
        p.problems
    );
    let p = plan(&e.l, &app("site", Kind::Next, true)).unwrap();
    assert!(
        p.problems
            .iter()
            .any(|x| x.contains("wb node install lts --apply")),
        "{:?}",
        p.problems
    );
}

#[test]
fn the_plan_refuses_what_cannot_be_made() {
    let e = env("new-plan");
    let p = plan(&e.l, &laravel("Bad Name")).unwrap();
    assert!(!p.ready());
    fs::create_dir_all(e.l.www_dir().join("taken")).unwrap();
    let p = plan(&e.l, &laravel("taken")).unwrap();
    assert!(
        p.problems.iter().any(|x| x.contains("already exists")),
        "{:?}",
        p.problems
    );
    let mut wp = laravel("blog");
    wp.kind = Kind::Wordpress;
    wp.db = Some(Engine::Postgres);
    assert!(
        plan(&e.l, &wp)
            .unwrap()
            .problems
            .iter()
            .any(|x| x.contains("MySQL"))
    );
    let mut kit = laravel("shop");
    kit.kit = Some(Kit::React);
    let p = plan(&e.l, &kit).unwrap();
    assert!(
        p.problems.iter().any(|x| x.contains("Node 20")),
        "{:?}",
        p.problems
    );
    let mut php = laravel("old");
    php.php = Some("7.2".into());
    assert!(
        plan(&e.l, &php)
            .unwrap()
            .problems
            .iter()
            .any(|x| x.contains("7.2"))
    );

    let p = plan(&e.l, &laravel("app")).unwrap();
    assert!(p.ready(), "{:?}", p.problems);
    assert_eq!(p.folder, e.l.www_dir().join("app"));
    assert_eq!(p.url, "http://app.test/", "no CA: http");
    assert_eq!(p.database.as_deref(), Some("app"));
    assert_eq!(p.package.as_deref(), Some(LARAVEL));
    assert_eq!(
        p.steps,
        [
            Step::Create,
            Step::Discover,
            Step::Database,
            Step::Env,
            Step::Key,
            Step::Migrate,
            Step::Move,
            Step::Site,
            Step::Verify
        ]
    );
    assert!(
        p.env
            .contains(&("MAIL_PORT".to_string(), "1025".to_string()))
    );
    assert_eq!(database_name("my-app.v2", Engine::Mysql), "my_app_v2");
}

#[test]
fn a_blank_project_is_a_page_and_a_site() {
    let e = env("new-blank");
    let mut r = laravel("hello");
    r.kind = Kind::Blank;
    r.db = None;
    r.php = Some("8.3".into());
    let p = plan(&e.l, &r).unwrap();
    assert_eq!(
        p.steps,
        [Step::Create, Step::Move, Step::Site, Step::Verify]
    );
    let out = e.run(&p).unwrap();
    let index = e.l.www_dir().join(r"hello\index.php");
    assert!(index.is_file());
    assert!(fs::read_to_string(&index).unwrap().contains("PHP_VERSION"));
    assert!(!staging_dir(&e.l, "hello").exists());
    assert!(
        !journal_path(&e.l, "hello").exists(),
        "the journal leaves at the end"
    );
    assert_eq!(e.host.applied.load(Ordering::SeqCst), 1);
    assert_eq!(e.host.created.load(Ordering::SeqCst), 0);
    // The PHP of the site is the one asked (not the active).
    let f = sites::load(&e.l).unwrap();
    assert_eq!(f.sites["hello"].php.as_deref(), Some("8.3"));
    assert!(out.log.is_file());
    assert!(e.calls().is_empty(), "no command for a blank page");
}

#[test]
fn laravel_with_mysql_gets_its_env_key_and_migrations() {
    let e = env("new-laravel");
    let p = plan(&e.l, &laravel("app")).unwrap();
    let out = e.run(&p).unwrap();
    let dir = e.l.www_dir().join("app");
    let env_text = fs::read_to_string(dir.join(".env")).unwrap();
    for want in [
        "APP_NAME=app\n",
        "APP_KEY=base64:fake\n",
        "APP_URL=http://app.test\n",
        "DB_CONNECTION=mysql\n",
        "DB_HOST=127.0.0.1\n",
        "DB_PORT=47306\n",
        "DB_DATABASE=app\n",
        "DB_USERNAME=workbench\n",
        "DB_PASSWORD=s3cret-of-the-test\n",
        "MAIL_MAILER=smtp\n",
        "MAIL_PORT=1025\n",
    ] {
        assert!(env_text.contains(want), "{want}: {env_text}");
    }
    assert_eq!(e.host.created.load(Ordering::SeqCst), 1);
    assert_eq!(out.database.as_ref().unwrap().database, "app");
    let calls = e.calls();
    assert!(
        calls[0].starts_with("php.exe <path> create-project laravel/laravel <path> --no-scripts"),
        "{calls:?}"
    );
    assert!(calls[0].ends_with("@ staging"), "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("php.exe artisan migrate --force") && c.ends_with("@ new-app"))
    );
    // The secret never reaches the log or the journal.
    let log = fs::read_to_string(&out.log).unwrap();
    assert!(!log.contains("s3cret"), "{log}");
    // The PHP of the site is the active one: sites.json does not change.
    assert!(!sites::load(&e.l).unwrap().sites.contains_key("app"));
}

#[test]
fn a_failure_keeps_the_journal_and_the_resume_goes_on() {
    let e = env("new-resume");
    e.cmds.fail.lock().unwrap().push("migrate");
    let p = plan(&e.l, &laravel("app")).unwrap();
    let err = e.run(&p).unwrap_err().to_string();
    assert!(err.contains("connection refused"), "{err}");
    assert!(
        !e.l.www_dir().join("app").exists(),
        "nothing half-made in www"
    );
    let j = journal(&e.l, "app").unwrap();
    assert_eq!(j.failed.as_ref().unwrap().step, Step::Migrate);
    assert_eq!(j.database.as_ref().unwrap().database, "app");
    assert!(
        !fs::read_to_string(journal_path(&e.l, "app"))
            .unwrap()
            .contains("s3cret")
    );
    // A new plan with the same name is refused while the job is left.
    assert!(!plan(&e.l, &laravel("app")).unwrap().ready());
    assert_eq!(journals(&e.l).len(), 1);

    e.cmds.fail.lock().unwrap().clear();
    let r = plan_resume(&e.l, "app").unwrap();
    assert!(r.ready(), "{:?}", r.problems);
    assert!(r.done.contains(&Step::Database));
    e.run(&r).unwrap();
    assert_eq!(
        e.host.created.load(Ordering::SeqCst),
        1,
        "the database is not made twice"
    );
    assert!(e.l.www_dir().join(r"app\.env").is_file());
    assert!(journal(&e.l, "app").is_none());
}

#[test]
fn discard_trashes_the_staging_and_names_the_database() {
    let e = env("new-discard");
    e.cmds.fail.lock().unwrap().push("migrate");
    let p = plan(&e.l, &laravel("app")).unwrap();
    e.run(&p).unwrap_err();
    let db = discard(&e.l, &e.trash, "app").unwrap();
    assert_eq!(db.unwrap().database, "app");
    assert!(!staging_dir(&e.l, "app").exists());
    assert!(!journal_path(&e.l, "app").exists());
    assert!(e.trash.dir.read_dir().unwrap().count() >= 2);
    assert!(plan(&e.l, &laravel("app")).unwrap().ready());
}

#[test]
fn pcntl_is_named_and_only_it_is_ignored() {
    let e = env("new-pcntl");
    e.cmds.fail.lock().unwrap().push("pcntl");
    let p = plan(&e.l, &laravel("app")).unwrap();
    let err = e.run(&p).unwrap_err().to_string();
    assert!(err.contains("--ignore-pcntl"), "{err}");
    discard(&e.l, &e.trash, "app").unwrap();
    let mut r = laravel("app");
    r.ignore_pcntl = true;
    e.run(&plan(&e.l, &r).unwrap()).unwrap();
    assert!(
        e.calls()
            .iter()
            .any(|c| c.contains("--ignore-platform-req=ext-pcntl --ignore-platform-req=ext-posix"))
    );
}

#[test]
fn a_kit_builds_with_node_and_writes_nvmrc() {
    let e = env("new-kit");
    let node = e.l.root.join(r"bin\node\node-v24.22.3-win-x64");
    fs::create_dir_all(node.join(r"node_modules\npm\bin")).unwrap();
    fs::write(node.join("node.exe"), "node 24.22.3").unwrap();
    fs::write(node.join(r"node_modules\npm\bin\npm-cli.js"), "").unwrap();
    let mut r = laravel("shop");
    r.kit = Some(Kit::Livewire);
    r.db = None;
    let p = plan(&e.l, &r).unwrap();
    assert!(p.ready(), "{:?}", p.problems);
    assert_eq!(p.package.as_deref(), Some("laravel/livewire-starter-kit"));
    e.run(&p).unwrap();
    let dir = e.l.www_dir().join("shop");
    assert_eq!(fs::read_to_string(dir.join(".nvmrc")).unwrap(), "24\n");
    assert!(dir.join(r"public\build\manifest.json").is_file());
    assert!(
        dir.join(r"database\database.sqlite").is_file(),
        "SQLite without a database"
    );
    let calls = e.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("node.exe <path> ci --no-audit")),
        "{calls:?}"
    );
    let env_text = fs::read_to_string(dir.join(".env")).unwrap();
    assert!(env_text.contains("DB_CONNECTION=sqlite"), "{env_text}");
    assert_eq!(e.host.created.load(Ordering::SeqCst), 0);
}

#[test]
fn wordpress_comes_from_the_checked_zip_with_its_config() {
    let e = env("new-wp");
    let server = &e.fetcher.dir;
    let api = server.join(r"core\version-check\1.7");
    fs::create_dir_all(&api).unwrap();
    fs::write(
        api.join("locale_pt_BR.html"),
        r#"{"offers":[{"response":"upgrade","current":"7.1.5"}]}"#,
    )
    .unwrap();
    let zip = server.join("wordpress-7.1.5-pt_BR.zip");
    write_zip(
        &zip,
        &[
            ("wordpress/index.php".into(), b"<?php".to_vec()),
            (
                "wordpress/wp-config-sample.php".into(),
                crate::projects::wordpress::tests_sample()
                    .as_bytes()
                    .to_vec(),
            ),
        ],
    );
    let (_, md5) = download::hash_file(&zip, true).unwrap();
    fs::write(server.join("wordpress-7.1.5-pt_BR.zip.md5"), md5.unwrap()).unwrap();
    let mut r = laravel("blog");
    r.kind = Kind::Wordpress;
    let p = plan(&e.l, &r).unwrap();
    assert_eq!(
        p.steps,
        [
            Step::Download,
            Step::Database,
            Step::Move,
            Step::Site,
            Step::Verify
        ]
    );
    e.run(&p).unwrap();
    let dir = e.l.www_dir().join("blog");
    let cfg = fs::read_to_string(dir.join("wp-config.php")).unwrap();
    assert!(cfg.contains("define( 'DB_NAME', 'blog' );"), "{cfg}");
    assert!(cfg.contains("127.0.0.1:47306"));
    assert!(
        dir.join(r"wp-content\mu-plugins\workbench-mailpit.php")
            .is_file()
    );
    assert!(
        dir.join("index.php").is_file(),
        "the top folder of the zip is dropped"
    );
    // The zip is kept, with its SHA-256 in the manifest.
    let kept = crate::projects::wordpress::zip_path(&e.l, "7.1.5", "pt_BR");
    assert!(kept.is_file());
    assert!(
        download::Manifest::load(&e.l)
            .unwrap()
            .get(&e.l, &kept)
            .is_some()
    );
    let _ = &e.t;
}

#[test]
fn the_bands_follow_the_weight_of_each_step() {
    for (kind, app) in [
        (Kind::Laravel, false),
        (Kind::Wordpress, false),
        (Kind::Blank, false),
        (Kind::Next, true),
    ] {
        let mut r = laravel("x");
        r.kind = kind;
        r.kit = None;
        let s = steps(&r);
        let mut last = 0;
        for i in 0..s.len() {
            let (from, to) = band(&s, app, i);
            assert_eq!(
                from, last,
                "{kind:?} step {i}: the bands follow one another"
            );
            assert!(to >= from);
            last = to;
        }
        assert_eq!(last, 100, "{kind:?}");
    }
    // An app is mostly its scaffolder: create gets 0-85 %.
    let s = steps(&app("a", Kind::Expo, true));
    assert_eq!(band(&s, true, 0), (0, 85));
    assert_eq!(band(&s, true, 1), (85, 100));
}

fn node_and_yarn(l: &Layout, yarn: &str) {
    let node = l.root.join(r"bin\node\node-v24.22.3-win-x64");
    fs::create_dir_all(node.join(r"node_modules\npm\bin")).unwrap();
    fs::write(node.join("node.exe"), "node 24.22.3").unwrap();
    fs::write(node.join(r"node_modules\npm\bin\npm-cli.js"), "").unwrap();
    crate::testing::fake_yarn_install(l, yarn);
    crate::tools::use_version(l, crate::tools::Tool::Yarn, yarn).unwrap();
}

fn with_manager(mut r: Request, m: PackageManager) -> Request {
    r.manager = Some(m);
    r
}

#[test]
fn the_manager_of_a_request_follows_pnpm_until_one_is_chosen() {
    let mut r = app("x", Kind::Next, false);
    assert_eq!(r.manager(), PackageManager::Npm);
    r.pnpm = true;
    assert_eq!(r.manager(), PackageManager::Pnpm);
    r.manager = Some(PackageManager::Yarn);
    assert_eq!(r.manager(), PackageManager::Yarn, "the choice wins");
    // A request saved before phase 19 has no manager, and says none now.
    let old = r#"{"name":"x","kind":"next","pnpm":true}"#;
    let r: Request = serde_json::from_str(old).unwrap();
    assert_eq!(r.manager, None);
    assert_eq!(r.manager(), PackageManager::Pnpm);
    assert!(!serde_json::to_string(&r).unwrap().contains("manager"));
}

#[test]
fn the_creators_are_told_the_manager_and_skip_the_install_for_yarn_and_bun() {
    let l = Layout::new(r"C:\workbench");
    let node = Path::new(r"C:\node");
    let flags = |k: Kind, m: PackageManager| -> Vec<String> {
        creator_args(&l, k, "p", "default", m, Some(node))
            .unwrap()
            .1
    };
    let next_npm = flags(Kind::Next, PackageManager::Npm);
    assert!(next_npm.contains(&"--use-npm".to_string()));
    assert!(
        !next_npm
            .iter()
            .any(|a| a.contains("skip") || a.contains("install"))
    );
    let next_yarn = flags(Kind::Next, PackageManager::Yarn);
    assert!(next_yarn.contains(&"--use-yarn".to_string()));
    let i = next_yarn
        .iter()
        .position(|a| a == "--skip-install")
        .unwrap();
    assert_eq!(
        next_yarn.last().unwrap(),
        "--yes",
        "still the last one: {i}"
    );
    assert!(flags(Kind::Next, PackageManager::Bun).contains(&"--use-bun".to_string()));
    let expo = flags(Kind::Expo, PackageManager::Yarn);
    assert_eq!(expo.last().unwrap(), "--no-install");
    assert!(!flags(Kind::Expo, PackageManager::Npm).contains(&"--no-install".to_string()));
    // pnpm still runs its own `create`; the others, `npm exec` with the Node.
    let (exe, _) = creator_args(&l, Kind::Next, "p", "", PackageManager::Pnpm, None).unwrap();
    assert!(exe.ends_with("pnpm.exe"));
    assert!(creator_args(&l, Kind::Next, "p", "", PackageManager::Yarn, None).is_none());
}

#[test]
fn an_app_with_yarn_is_installed_by_workbench_with_node_modules_on_yarn_4() {
    let e = env("new-yarn-app");
    node_and_yarn(&e.l, "4.19.0");
    let p = plan(
        &e.l,
        &with_manager(app("painel", Kind::Next, false), PackageManager::Yarn),
    )
    .unwrap();
    assert!(p.ready(), "{:?}", p.problems);
    let cmd = p.command.clone().unwrap();
    assert!(cmd.starts_with("npm exec"), "{cmd}");
    assert!(cmd.contains("--use-yarn --skip-install --yes"), "{cmd}");
    e.run(&p).unwrap();
    let dir = e.l.root.join(r"apps\painel");
    assert!(dir.join("node_modules").is_dir());
    assert_eq!(
        fs::read_to_string(dir.join(".yarnrc.yml")).unwrap(),
        "nodeLinker: node-modules\n"
    );
    let calls = e.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("node.exe <path> install @ new-painel")
                || c.starts_with("node.exe <path> install @ painel")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|c| c.starts_with("pnpm.exe")),
        "{calls:?}"
    );

    // Yarn 1 keeps its own file layout: no .yarnrc.yml.
    let e = env("new-yarn1-app");
    node_and_yarn(&e.l, "1.22.22");
    let mut r = with_manager(app("lojinha", Kind::Vite, false), PackageManager::Yarn);
    r.template = Some("react-ts".into());
    let p = plan(&e.l, &r).unwrap();
    e.run(&p).unwrap();
    let dir = e.l.root.join(r"apps\lojinha");
    assert!(dir.join("node_modules").is_dir());
    assert!(!dir.join(".yarnrc.yml").exists());
}

#[test]
fn a_kit_with_yarn_sends_its_package_lock_to_the_bin_and_builds() {
    let e = env("new-yarn-kit");
    node_and_yarn(&e.l, "1.22.22");
    let mut r = laravel("shop");
    r.kit = Some(Kit::Livewire);
    r.db = None;
    r.manager = Some(PackageManager::Yarn);
    let p = plan(&e.l, &r).unwrap();
    assert!(p.ready(), "{:?}", p.problems);
    e.run(&p).unwrap();
    let dir = e.l.www_dir().join("shop");
    assert!(dir.join(r"public\build\manifest.json").is_file());
    assert!(!dir.join("package-lock.json").exists(), "only one lockfile");
    assert!(
        e.t.path.join("trash").join("package-lock.json").is_file(),
        "in the Recycle Bin, not deleted"
    );
    let calls = e.calls();
    assert!(
        !calls.iter().any(|c| c.starts_with("node.exe <path> ci")),
        "npm did not run: {calls:?}"
    );
}

#[test]
fn a_manager_that_is_not_installed_is_a_problem_of_the_plan() {
    let e = env("new-no-manager");
    let node = e.l.root.join(r"bin\node\node-v24.22.3-win-x64");
    fs::create_dir_all(node.join(r"node_modules\npm\bin")).unwrap();
    fs::write(node.join("node.exe"), "node 24.22.3").unwrap();
    fs::write(node.join(r"node_modules\npm\bin\npm-cli.js"), "").unwrap();
    for (m, text) in [
        (PackageManager::Yarn, "Yarn is not installed"),
        (PackageManager::Bun, "Bun is not installed"),
        (PackageManager::Pnpm, "pnpm is not installed"),
    ] {
        let p = plan(&e.l, &with_manager(app("z", Kind::Vite, false), m)).unwrap();
        assert!(!p.ready());
        assert!(
            p.problems.iter().any(|x| x.contains(text)),
            "{:?}",
            p.problems
        );
    }
    assert!(
        plan(
            &e.l,
            &with_manager(app("z", Kind::Vite, false), PackageManager::Npm)
        )
        .unwrap()
        .ready()
    );
}

#[test]
fn a_laravel_with_sqlite_needs_pdo_sqlite_and_only_a_laravel_asks_for_it() {
    let e = env("new-sqlite");
    crate::testing::install_profile(&e.l);
    let name = "php-8.4.28-nts-Win32-vs17-x64";
    fs::write(e.l.php_dir().join(name).join(r"ext\php_pdo_sqlite.dll"), "").unwrap();
    let mut req = laravel("loja");
    req.db = None;
    let added = |req: &Request| {
        let mut p = plan(&e.l, req).unwrap();
        let before = p.problems.len();
        require_sqlite(&e.l, &mut p).unwrap();
        p.problems.split_off(before)
    };
    assert_eq!(added(&req), Vec::<String>::new());

    // An override of the version turns it off.
    let over = crate::php::overrides::path(&e.l, name);
    fs::create_dir_all(over.parent().unwrap()).unwrap();
    let mut o = crate::php::overrides::Override::new(name);
    o.extensions.insert("pdo_sqlite".into(), false);
    fs::write(&over, serde_json::to_string(&o).unwrap()).unwrap();
    assert_eq!(
        added(&req),
        ["PHP 8.4.28 does not turn on pdo_sqlite: wb php ext 8.4.28 on pdo_sqlite --apply"]
    );
    fs::remove_file(&over).unwrap();

    // The profile does not have it.
    let path = e.l.profile_path();
    let text = fs::read_to_string(&path).unwrap();
    let without = text.replace("\"pdo_sqlite\",", "");
    assert_ne!(text, without);
    fs::write(&path, without).unwrap();
    assert_eq!(
        added(&req),
        ["PHP 8.4.28 does not turn on pdo_sqlite: wb php profile ext add pdo_sqlite --all --apply"]
    );
    fs::write(&path, text).unwrap();

    for kind in [Kind::Blank, Kind::Wordpress] {
        let mut other = req.clone();
        other.kind = kind;
        assert_eq!(
            added(&other),
            ["only a Laravel project is made with SQLite"]
        );
    }
}

use super::*;
use crate::testing::TestDir;

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

#[test]
fn projects_of_www_and_apps_are_told_by_their_files() {
    let t = TestDir::new("projects-list");
    let l = t.layout();
    let www = l.www_dir();
    let apps = l.apps_dir();

    // A Laravel with its lock, a .env with a password and a dev script.
    write(
        &www.join(r"loja\composer.json"),
        r#"{"require":{"php":"^8.3","laravel/framework":"^13.0"},"scripts":{"dev":["x"],"post-autoload-dump":["y"]}}"#,
    );
    write(
        &www.join(r"loja\composer.lock"),
        r#"{"packages":[{"name":"laravel/framework","version":"v13.38.0"}]}"#,
    );
    write(&www.join(r"loja\public\index.php"), "<?php");
    write(
        &www.join(r"loja\.env"),
        "DB_CONNECTION=mysql\nDB_DATABASE=loja\nDB_PASSWORD=s3cret\n",
    );
    // A WordPress.
    write(&www.join(r"blog\wp-config.php"), "<?php");
    write(
        &www.join(r"blog\wp-includes\version.php"),
        "<?php\n$wp_version = '7.1.5';\n",
    );
    // A Next with pnpm and an .nvmrc; a Vite with Vue and npm.
    write(
        &apps.join(r"painel\package.json"),
        r#"{"name":"painel","scripts":{"dev":"next dev","build":"next build"},"dependencies":{"next":"16.1.0","react":"19"}}"#,
    );
    write(&apps.join(r"painel\pnpm-lock.yaml"), "");
    write(&apps.join(r"painel\.nvmrc"), "24\n");
    write(
        &apps.join(r"loja-vue\package.json"),
        r#"{"scripts":{"dev":"vite"},"dependencies":{"vue":"^3.5"},"devDependencies":{"vite":"^7.0.0"}}"#,
    );
    write(&apps.join(r"loja-vue\package-lock.json"), "{}");
    // Hidden folders stay out.
    fs::create_dir_all(apps.join(".cache")).unwrap();

    let all = list(&l).unwrap();
    let names: Vec<(&str, Location)> = all.iter().map(|p| (p.name.as_str(), p.location)).collect();
    assert_eq!(
        names,
        [
            ("blog", Location::Www),
            ("loja", Location::Www),
            ("loja-vue", Location::Apps),
            ("painel", Location::Apps)
        ]
    );
    let get = |n: &str| all.iter().find(|p| p.name == n).unwrap();

    let loja = get("loja");
    assert_eq!(loja.kind, "laravel");
    assert_eq!(loja.version.as_deref(), Some("13.38.0"));
    assert_eq!(loja.database.as_deref(), Some("MySQL loja"));
    assert_eq!(loja.dev_command.as_deref(), Some("composer run dev"));
    assert_eq!(loja.package_manager.as_deref(), Some("composer"));
    assert!(!loja.scripts.iter().any(|s| s.starts_with("post-")));
    let site = loja.site.as_ref().expect("a site of www");
    assert_eq!(site.url, "https://loja.test/");
    let json = serde_json::to_string(&all).unwrap();
    assert!(!json.contains("s3cret"), "no secret of a .env");

    let blog = get("blog");
    assert_eq!(blog.kind, "wordpress");
    assert_eq!(blog.version.as_deref(), Some("7.1.5"));

    let painel = get("painel");
    assert_eq!(painel.kind, "next");
    assert_eq!(painel.package_manager.as_deref(), Some("pnpm"));
    assert_eq!(painel.dev_command.as_deref(), Some("pnpm dev"));
    assert!(painel.site.is_none());
    let node = painel.node.as_ref().unwrap();
    assert_eq!((node.wants.as_str(), node.file.as_str()), ("24", ".nvmrc"));
    assert_eq!(node.installed, None, "no Node in the fake root");

    let vue = get("loja-vue");
    assert_eq!(vue.kind, "vite-vue");
    assert_eq!(vue.dev_command.as_deref(), Some("npm run dev"));
    assert!(vue.git.is_none(), "no .git of its own");
}

#[test]
fn the_node_of_a_project_is_written_only_for_a_project() {
    let t = TestDir::new("projects-node");
    let l = t.layout();
    let dir = l.apps_dir().join("app");
    write(&dir.join("package.json"), "{}");
    assert_eq!(set_node(&l, &dir, "22").unwrap(), None);
    assert_eq!(fs::read_to_string(dir.join(".nvmrc")).unwrap(), "22\n");
    assert_eq!(set_node(&l, &dir, "24").unwrap().as_deref(), Some("22\n"));
    assert!(set_node(&l, &dir, "lts; rm").is_err());
    assert!(set_node(&l, &t.path, "24").is_err(), "not a project");
}

#[test]
fn the_issues_say_what_to_look_at() {
    let t = TestDir::new("projects-issues");
    let l = t.layout();
    let dir = l.apps_dir().join("app");
    write(&dir.join("package.json"), "{}");
    write(&dir.join(".nvmrc"), "24.16.0\n");
    let p = list(&l)
        .unwrap()
        .into_iter()
        .find(|p| p.name == "app")
        .unwrap();
    assert_eq!(
        p.issues,
        [Issue {
            code: "node-missing".into(),
            detail: "24.16.0|.nvmrc".into()
        }]
    );
    write(&dir.join(".nvmrc"), "lts/banana\n");
    let p = list(&l)
        .unwrap()
        .into_iter()
        .find(|p| p.name == "app")
        .unwrap();
    assert_eq!(
        p.issues[0].code, "node-missing",
        "without Node installed nothing is resolved"
    );
    let g = ProjectGit {
        branch: "feat/x".into(),
        changed: 3,
    };
    let i = issues_of(None, None, None, Some(&g));
    assert_eq!(i[0].code, "git-changes");
    assert_eq!(i[0].detail, "3|feat/x");
    assert!(
        issues_of(
            None,
            None,
            None,
            Some(&ProjectGit {
                branch: "main".into(),
                changed: 0
            })
        )
        .is_empty()
    );
}

#[test]
fn python_projects_their_version_and_venvs() {
    let t = TestDir::new("projects-python");
    let l = t.layout();
    let py = crate::testing::fake_python_install(&l, "3.12.16");
    crate::tools::python::sync_lines(&l).unwrap();
    let dj = l.apps_dir().join("site-dj");
    write(&dj.join("manage.py"), "");
    write(&dj.join("uv.lock"), "");
    write(
        &dj.join(".python-version"),
        "3.12
",
    );
    write(
        &dj.join(r".venv\pyvenv.cfg"),
        &format!(
            "home = {}
version_info = 3.12.16
",
            l.python_current_link().display()
        ),
    );
    let lib = l.apps_dir().join("lib");
    write(
        &lib.join("pyproject.toml"),
        "[project]
name = \"lib\"
requires-python = \">=3.13\"
",
    );
    write(
        &lib.join(r"venv\pyvenv.cfg"),
        &format!(
            "home = {}
version_info = 3.12.16
",
            py.display()
        ),
    );
    let all = list(&l).unwrap();
    let get = |n: &str| all.iter().find(|p| p.name == n).unwrap();

    let p = get("site-dj");
    assert_eq!(p.kind, "django");
    assert_eq!(p.package_manager.as_deref(), Some("uv"));
    assert_eq!(
        p.dev_command.as_deref(),
        Some("uv run python manage.py runserver")
    );
    let pp = p.python.as_ref().unwrap();
    assert_eq!(pp.installed.as_deref(), Some("3.12.16"));
    // current does not exist in this root: the venv is broken.
    assert_eq!(p.issues[0].code, "venv-broken", "{:?}", p.issues);

    let p = get("lib");
    assert_eq!(p.kind, "python");
    assert_eq!(p.dev_command, None);
    let codes: Vec<&str> = p.issues.iter().map(|i| i.code.as_str()).collect();
    assert_eq!(codes, ["python-missing", "venv-on-patch"]);
    assert_eq!(p.issues[0].detail, ">=3.13|pyproject.toml");
    assert_eq!(p.issues[1].detail, "venv|python-3.12.16-win-x64");
}

// ----------------------------------------------------------------- delete

mod deleting {
    use super::*;
    use crate::db::Engine;
    use crate::install::download::{FolderTrash, NoProgress};
    use crate::projects::delete::{self, DeleteDb, DeleteHost, DeleteOptions};
    use crate::services::WorkbenchServices;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeHost {
        calls: RefCell<Vec<String>>,
    }

    impl DeleteHost for FakeHost {
        fn stop_share(&self, site: &str) -> Result<()> {
            self.calls.borrow_mut().push(format!("share {site}"));
            Ok(())
        }
        fn drop_database(
            &self,
            db: &DeleteDb,
            backup: bool,
            user: bool,
            _: &dyn Fn(&str),
        ) -> Result<Option<PathBuf>> {
            self.calls
                .borrow_mut()
                .push(format!("drop {} backup={backup} user={user}", db.name));
            Ok(backup.then(|| PathBuf::from("backup")))
        }
        fn apply_sites(&self) -> Result<()> {
            self.calls.borrow_mut().push("sites".into());
            Ok(())
        }
    }

    fn env(dir: &Path, conn: &str, host: &str, port: u16, db: &str, user: &str) {
        write(
            &dir.join(".env"),
            &format!(
                "DB_CONNECTION={conn}\nDB_HOST={host}\nDB_PORT={port}\nDB_DATABASE={db}\nDB_USERNAME={user}\nDB_PASSWORD=x\n"
            ),
        );
    }

    fn unlimited(_: &Path) -> std::result::Result<u64, String> {
        Ok(u64::MAX)
    }

    #[test]
    fn only_a_local_database_of_workbench_of_a_site_is_offered() {
        let t = TestDir::new("projects-delete-db");
        let l = t.layout();
        let my = WorkbenchServices::new(l.clone()).mysql_port();
        let pg = WorkbenchServices::new(l.clone()).postgres_port();
        let www = l.www_dir();
        for n in ["loja", "remota", "porta", "lite", "um", "dois", "pg"] {
            write(&www.join(n).join("index.php"), "<?php");
        }
        env(
            &www.join("loja"),
            "mysql",
            "127.0.0.1",
            my,
            "loja",
            "loja_user",
        );
        env(&www.join("remota"), "mysql", "10.0.0.5", my, "remota", "u");
        env(
            &www.join("porta"),
            "mysql",
            "localhost",
            my + 1,
            "porta",
            "u",
        );
        write(&www.join(r"lite\.env"), "DB_CONNECTION=sqlite\n");
        env(
            &www.join("um"),
            "mysql",
            "127.0.0.1",
            my,
            "comum",
            "workbench",
        );
        env(&www.join("dois"), "mysql", "::1", my, "comum", "workbench");
        env(&www.join("pg"), "pgsql", "127.0.0.1", pg, "pg", "loja_user");
        let app = l.apps_dir().join("painel");
        write(&app.join("package.json"), "{}");
        env(&app, "mysql", "127.0.0.1", my, "painel", "p");

        let plan = |dir: PathBuf| delete::plan(&l, &dir, &unlimited).unwrap();
        let loja = plan(www.join("loja"));
        assert!(loja.ready());
        let db = loja.database.expect("a database of Workbench");
        assert_eq!((db.engine, db.name.as_str()), (Engine::Mysql, "loja"));
        assert_eq!(db.user.as_deref(), Some("loja_user"), "its own user");
        // The same user name on the other server is another user.
        let pgp = plan(www.join("pg"));
        assert_eq!(pgp.database.unwrap().user.as_deref(), Some("loja_user"));

        let reason = |dir: PathBuf| {
            let p = plan(dir);
            assert!(p.database.is_none());
            p.database_kept.map(|k| (k.reason, k.detail)).unwrap()
        };
        assert_eq!(
            reason(www.join("remota")),
            ("remote".into(), "10.0.0.5".into())
        );
        assert_eq!(reason(www.join("porta")).0, "other-port");
        assert_eq!(reason(www.join("lite")), ("engine".into(), String::new()));
        assert_eq!(reason(www.join("um")), ("shared".into(), "dois".into()));
        assert_eq!(
            reason(app.clone()).0,
            "app",
            "an app never loses a database"
        );
    }

    #[test]
    fn a_shared_user_stays() {
        let t = TestDir::new("projects-delete-user");
        let l = t.layout();
        let my = WorkbenchServices::new(l.clone()).mysql_port();
        let www = l.www_dir();
        env(&www.join("a"), "mysql", "127.0.0.1", my, "a", "dev");
        env(&www.join("b"), "mysql", "127.0.0.1", my, "b", "dev");
        let db = delete::plan(&l, &www.join("a"), &unlimited)
            .unwrap()
            .database
            .unwrap();
        assert_eq!(db.user, None);
        assert_eq!(db.user_shared_with.as_deref(), Some("b"));
    }

    #[test]
    fn what_cannot_be_deleted_is_refused() {
        let t = TestDir::new("projects-delete-refuse");
        let l = t.layout();
        let www = l.www_dir();
        write(&www.join(r"wb\crates\workbench-core\Cargo.toml"), "");
        write(&www.join(r"big\index.php"), "<?php");
        write(&www.join(r"big\node_modules\x.js"), &"x".repeat(4096));
        assert!(
            !delete::plan(&l, &www.join("wb"), &unlimited)
                .unwrap()
                .ready()
        );
        assert!(
            delete::plan(&l, &t.path, &unlimited).is_err(),
            "not a project"
        );
        // The dependencies do not count: they are removed for good.
        let small = |_: &Path| -> std::result::Result<u64, String> { Ok(1024) };
        assert!(delete::plan(&l, &www.join("big"), &small).unwrap().ready());
        write(&www.join(r"big\data.bin"), &"x".repeat(2048));
        assert!(!delete::plan(&l, &www.join("big"), &small).unwrap().ready());
        let nuke = |_: &Path| -> std::result::Result<u64, String> { Err("deletes at once".into()) };
        let p = delete::plan(&l, &www.join("big"), &nuke).unwrap();
        assert_eq!(p.problems, ["deletes at once"]);
        let host = FakeHost::default();
        let trash = FolderTrash {
            dir: t.path.join("bin"),
        };
        assert!(
            delete::apply(&l, &p, DeleteOptions::default(), &host, &trash, &NoProgress).is_err()
        );
        assert!(www.join("big").is_dir(), "nothing done");
    }

    #[test]
    fn a_site_goes_with_what_belongs_to_it() {
        let t = TestDir::new("projects-delete-site");
        let l = t.layout();
        let my = WorkbenchServices::new(l.clone()).mysql_port();
        let www = l.www_dir();
        let loja = www.join("loja");
        write(&loja.join(r"public\index.php"), "<?php");
        write(&loja.join(r"vendor\autoload.php"), "<?php");
        write(&loja.join(r"node_modules\x\index.js"), "");
        env(&loja, "mysql", "127.0.0.1", my, "loja", "loja_user");
        write(&www.join(r"outro\index.php"), "<?php");
        let mut f = sites::load(&l).unwrap();
        for n in ["loja", "outro"] {
            f.sites.insert(
                n.into(),
                sites::SiteEntry {
                    https: Some(false),
                    ..Default::default()
                },
            );
        }
        sites::save(&l, &f).unwrap();
        let cert = l.ssl_sites_dir().join("loja.crt");
        write(&cert, "pem");
        let rules = l.nginx_conf_dir().join(r"extra\loja.conf");
        write(&rules, "# rules");
        let log = l.logs_dir().join("new-loja.log");
        write(&log, "log");
        write(&l.logs_dir().join("new-lojas.log"), "another project");

        let plan = delete::plan(&l, &loja, &unlimited).unwrap();
        assert_eq!(plan.site.as_deref(), Some("loja"));
        assert!(plan.site_entry);
        assert_eq!(plan.deps.len(), 2);
        assert_eq!(plan.site_files, [cert.clone(), rules.clone()]);
        assert_eq!(plan.logs, std::slice::from_ref(&log));

        let host = FakeHost::default();
        let trash = FolderTrash {
            dir: t.path.join("bin"),
        };
        let o = delete::apply(
            &l,
            &plan,
            DeleteOptions::default(),
            &host,
            &trash,
            &NoProgress,
        )
        .unwrap();
        assert_eq!(
            *host.calls.borrow(),
            ["drop loja backup=true user=true", "sites"]
        );
        assert!(!loja.exists());
        let bin = t.path.join("bin");
        assert!(
            bin.join(r"loja\public\index.php").is_file(),
            "the folder in the bin"
        );
        assert!(
            !bin.join(r"loja\vendor").exists(),
            "the dependencies for good"
        );
        assert!(!bin.join(r"loja\node_modules").exists());
        assert!(bin.join("loja.crt").is_file() && bin.join("loja.conf").is_file());
        assert!(bin.join("new-loja.log").is_file());
        assert!(
            l.logs_dir().join("new-lojas.log").is_file(),
            "only its logs"
        );
        let f = sites::load(&l).unwrap();
        assert!(!f.sites.contains_key("loja") && f.sites.contains_key("outro"));
        assert_eq!(o.removed.len(), 2);
        assert!(o.database_dropped && o.user_dropped);
    }

    #[test]
    fn the_options_keep_what_is_unchecked() {
        let t = TestDir::new("projects-delete-keep");
        let l = t.layout();
        let my = WorkbenchServices::new(l.clone()).mysql_port();
        let www = l.www_dir();
        let loja = www.join("loja");
        env(&loja, "mysql", "127.0.0.1", my, "loja", "loja_user");
        let cert = l.ssl_sites_dir().join("loja.crt");
        write(&cert, "pem");
        let plan = delete::plan(&l, &loja, &unlimited).unwrap();
        let host = FakeHost::default();
        let trash = FolderTrash {
            dir: t.path.join("bin"),
        };
        let opts = DeleteOptions {
            database: false,
            site_config: false,
            ..DeleteOptions::default()
        };
        delete::apply(&l, &plan, opts, &host, &trash, &NoProgress).unwrap();
        assert_eq!(*host.calls.borrow(), ["sites"]);
        assert!(cert.is_file());
        assert!(!loja.exists());
    }
}

#[test]
fn the_manager_of_a_folder_follows_packagemanager_then_the_lockfiles() {
    let t = TestDir::new("projects-manager");
    let d = |n: &str| t.path.join(n);
    // The old order put package-lock.json before yarn.lock: now it is last.
    write(&d("both").join("yarn.lock"), "");
    write(&d("both").join("package-lock.json"), "{}");
    assert_eq!(package_manager(&d("both")), Some("yarn"));
    assert_eq!(
        manager::conflicting_lockfiles(&d("both")).unwrap(),
        ["yarn.lock", "package-lock.json"]
    );
    // pnpm before yarn before bun before deno before npm.
    write(&d("all").join("package-lock.json"), "{}");
    write(&d("all").join("deno.lock"), "{}");
    write(&d("all").join("bun.lockb"), "");
    assert_eq!(package_manager(&d("all")), Some("bun"));
    write(&d("all").join("pnpm-lock.yaml"), "");
    assert_eq!(package_manager(&d("all")), Some("pnpm"));
    // bun.lock and bun.lockb are one manager: no conflict by themselves.
    write(&d("bun").join("bun.lock"), "");
    write(&d("bun").join("bun.lockb"), "");
    assert_eq!(manager::conflicting_lockfiles(&d("bun")), None);
    // package.json says it: it wins over the lockfiles; an unknown name is ignored.
    write(
        &d("said").join("package.json"),
        r#"{"packageManager":"yarn@1.22.22+sha512.abc"}"#,
    );
    write(&d("said").join("package-lock.json"), "{}");
    assert_eq!(package_manager(&d("said")), Some("yarn"));
    write(
        &d("odd").join("package.json"),
        r#"{"packageManager":"@x/pm@1.0.0"}"#,
    );
    assert_eq!(package_manager(&d("odd")), None);
    // Only a deno.json(c): Deno; an empty folder: none.
    write(&d("deno").join("deno.jsonc"), "{}");
    assert_eq!(package_manager(&d("deno")), Some("deno"));
    fs::create_dir_all(d("empty")).unwrap();
    assert_eq!(package_manager(&d("empty")), None);
}

#[test]
fn the_default_manager_starts_a_project_without_a_lockfile_and_the_issues_follow() {
    let t = TestDir::new("projects-default");
    let l = t.layout();
    let apps = l.apps_dir();
    write(
        &apps.join(r"plain\package.json"),
        r#"{"scripts":{"dev":"vite","start":"x"}}"#,
    );
    write(
        &apps.join(r"locked\package.json"),
        r#"{"scripts":{"dev":"vite"}}"#,
    );
    write(&apps.join(r"locked\pnpm-lock.yaml"), "");
    write(
        &apps.join(r"deno-app\deno.json"),
        r#"{"tasks":{"dev":"deno run main.ts"}}"#,
    );
    write(
        &apps.join(r"two\package.json"),
        r#"{"scripts":{"dev":"vite"}}"#,
    );
    write(&apps.join(r"two\yarn.lock"), "");
    write(&apps.join(r"two\package-lock.json"), "{}");
    write(
        &apps.join(r"pinned\package.json"),
        r#"{"packageManager":"yarn@1.22.22","scripts":{"dev":"vite"}}"#,
    );
    let by = |all: &[Project], n: &str| all.iter().find(|p| p.name == n).cloned().unwrap();
    let codes = |p: &Project| -> Vec<String> { p.issues.iter().map(|i| i.code.clone()).collect() };

    // Automatic: as before (npm), and the lockfile still wins.
    let all = list(&l).unwrap();
    assert_eq!(
        by(&all, "plain").dev_command.as_deref(),
        Some("npm run dev")
    );
    assert_eq!(by(&all, "locked").dev_command.as_deref(), Some("pnpm dev"));
    assert_eq!(
        by(&all, "deno-app").dev_command.as_deref(),
        Some("deno task dev")
    );
    assert_eq!(
        by(&all, "deno-app").package_manager.as_deref(),
        Some("deno")
    );
    let two = by(&all, "two");
    assert_eq!(two.package_manager.as_deref(), Some("yarn"));
    assert_eq!(two.dev_command.as_deref(), Some("yarn dev"));
    let lock = two
        .issues
        .iter()
        .find(|i| i.code == "lockfiles-multiple")
        .unwrap();
    assert_eq!(lock.detail, "yarn.lock, package-lock.json");
    // Yarn is not installed: a project that uses it says so.
    assert!(codes(&two).contains(&"yarn-missing".to_string()));
    assert!(codes(&by(&all, "plain")).is_empty());

    // Yarn 1 installed: the one `packageManager` asks for is there; 4.x is not.
    crate::testing::fake_yarn_install(&l, "1.22.22");
    crate::tools::use_version(&l, Tool::Yarn, "1").unwrap();
    let all = list(&l).unwrap();
    assert!(!codes(&by(&all, "two")).contains(&"yarn-missing".to_string()));
    assert!(codes(&by(&all, "pinned")).is_empty());
    write(
        &apps.join(r"pinned\package.json"),
        r#"{"packageManager":"yarn@1.22.19","scripts":{"dev":"vite"}}"#,
    );
    let all = list(&l).unwrap();
    let issue = by(&all, "pinned")
        .issues
        .into_iter()
        .find(|i| i.code == "yarn-version-missing")
        .unwrap();
    assert_eq!(issue.detail, "1.22.19");

    // The chosen default (Yarn): only a project with no lockfile follows it.
    manager::set_default(&l, Some(crate::appsettings::PackageManager::Yarn)).unwrap();
    let all = list(&l).unwrap();
    assert_eq!(by(&all, "plain").dev_command.as_deref(), Some("yarn dev"));
    assert_eq!(by(&all, "locked").dev_command.as_deref(), Some("pnpm dev"));
    // A manager that is not installed is refused, and one that goes away
    // leaves Automatic in use.
    assert!(manager::set_default(&l, Some(crate::appsettings::PackageManager::Bun)).is_err());
    assert!(manager::set_default(&l, Some(crate::appsettings::PackageManager::Pnpm)).is_err());
    // Automatic (15/12/2026): the manager installed (Yarn here), not npm.
    manager::set_default(&l, None).unwrap();
    assert_eq!(
        manager::automatic(&l),
        crate::appsettings::PackageManager::Yarn
    );
    assert_eq!(
        manager::manager_for_new(&l, None),
        crate::appsettings::PackageManager::Yarn
    );
    let all = list(&l).unwrap();
    assert_eq!(by(&all, "plain").dev_command.as_deref(), Some("yarn dev"));
    manager::set_default(&l, Some(crate::appsettings::PackageManager::Yarn)).unwrap();
    fs::remove_dir_all(l.yarn_dir()).unwrap();
    assert_eq!(
        manager::automatic(&l),
        crate::appsettings::PackageManager::Npm
    );
    assert_eq!(manager::effective_default(&l), None);
    let all = list(&l).unwrap();
    assert_eq!(
        by(&all, "plain").dev_command.as_deref(),
        Some("npm run dev")
    );
    manager::set_default(&l, None).unwrap();
    assert_eq!(manager::chosen_default(&l), None);
}

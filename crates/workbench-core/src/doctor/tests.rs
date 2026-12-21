use super::*;
use crate::php::discovery::PhpInstall;
use crate::platform::env::ValueKind;
use crate::testing::{FAKE_INI, TestDir, TestKey, fake_build, install_profile};
use crate::tools::Tool;
use std::fs;

struct Probe;
impl ModuleProbe for Probe {
    fn builtins(&self, _: &PhpInstall) -> crate::Result<Vec<String>> {
        Ok(vec!["core".into()])
    }
}

const VC: Option<VcRuntime> = Some(VcRuntime {
    major: 14,
    minor: 51,
    build: 36247,
});

struct World {
    t: TestDir,
    l: Layout,
    k: TestKey,
}

/// A healthy fake environment: one 8.3 build in profile, junction, PATHs.
fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    let k = TestKey::new(tag);
    let name = "php-8.3.36-1-nts-Win32-vs16-x64";
    let dir = l.php_dir().join(name);
    let ini = FAKE_INI
        .replace("\r\n", "\n")
        .replace("{root}", &l.root.to_string_lossy().replace('\\', "/"))
        .replace("{versionDir}", &dir.to_string_lossy().replace('\\', "/"));
    fake_build(&l, name, Some(&ini));
    // Every real build has these (the Diagnostics looks for them).
    for ext in ["php_pdo_sqlite.dll", "php_sqlite3.dll"] {
        fs::write(dir.join("ext").join(ext), b"").unwrap();
    }
    install_profile(&l);
    crate::platform::junction::switch(&l.current_link(), &dir).unwrap();
    let ours: Vec<String> = l
        .integration_entries()
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    k.set_user_path(
        &format!(r"{};C:\Users\x\bin", ours.join(";")),
        ValueKind::Sz,
    );
    k.set_user_value(
        "COMPOSER_HOME",
        &l.composer_home().to_string_lossy(),
        ValueKind::Sz,
    );
    k.set_system_path(
        r"C:\Windows\System32;C:\Windows;%SystemRoot%\System32\Wbem",
        ValueKind::ExpandSz,
    );
    World { t, l, k }
}

fn run_with(w: &World, vc: Option<VcRuntime>) -> Vec<Finding> {
    run(&DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc,
        probe: &Probe,
        git_global: None,
    })
}

fn codes(f: &[Finding]) -> Vec<&'static str> {
    f.iter()
        .filter(|f| f.severity != Severity::Info)
        .map(|f| f.code)
        .collect()
}

#[test]
fn healthy_environment() {
    let w = world("doc-ok");
    let f = run_with(&w, VC);
    // Fake php.exe files have no version resource.
    assert_eq!(codes(&f), ["no-version-resource"], "{f:#?}");
    assert!(!has_errors(&f));
}

#[test]
fn simulated_php_in_the_system_path() {
    let w = world("doc-syspath");
    let build = w.l.php_dir().join("php-8.3.36-1-nts-Win32-vs16-x64");
    let other = w.t.path.join("otherphp");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("php.exe"), b"").unwrap();
    w.k.set_system_path(
        &format!(
            r"C:\Windows\System32;{};C:\composer\;{}",
            build.display(),
            other.display()
        ),
        ValueKind::Sz,
    );
    let f = run_with(&w, VC);
    let sys: Vec<_> = f.iter().filter(|f| f.code == "system-path-php").collect();
    assert_eq!(sys.len(), 2, "{f:#?}");
    assert!(sys[0].message.contains("php-8.3.36-1-nts-Win32-vs16-x64"));
    assert!(f.iter().any(|f| f.code == "system-path-composer"));
    assert!(has_errors(&f));
    assert_eq!(f[0].severity, Severity::Error);
}

#[test]
fn a_root_that_is_not_the_integrated_one_says_so_once() {
    let w = world("doc-other-root");
    // The user PATH names another root (with its wb.exe), as on the other PC
    // with the zip extracted in a second folder (15/12).
    let other = w.t.path.join("other-root");
    fs::create_dir_all(other.join(r"bin\wb")).unwrap();
    fs::write(other.join(r"bin\wb\wb.exe"), b"").unwrap();
    w.k.set_user_path(
        &format!(r"{}\bin\wb;C:\Users\x\bin", other.display()),
        ValueKind::Sz,
    );
    w.k.set_user_value(
        "COMPOSER_HOME",
        r"C:\elsewhere\data\composer",
        ValueKind::Sz,
    );
    let f = run_with(&w, VC);
    let c = codes(&f);
    assert!(c.contains(&"root-not-integrated"), "{f:#?}");
    for gone in [
        "user-path-missing-current",
        "user-path-missing-wb",
        "composer-home-other",
    ] {
        assert!(!c.contains(&gone), "{gone}: {f:#?}");
    }
    let n = f.iter().find(|f| f.code == "root-not-integrated").unwrap();
    assert_eq!(n.fixes, [Fix::IntegrateRootHere]);
    assert_eq!(n.check, Check::UserPath);
    assert_eq!(n.subject.as_deref(), Some(other.to_string_lossy().as_ref()));

    // No root integrated yet: the entries are listed one by one, as before.
    w.k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    let c = codes(&run_with(&w, VC));
    assert!(c.contains(&"user-path-missing-current"));
    assert!(!c.contains(&"root-not-integrated"));
}

#[test]
fn junction_and_user_path_problems() {
    let w = world("doc-junction");
    std::fs::remove_dir(w.l.current_link()).unwrap();
    w.k.set_user_path(r"C:\Users\x\bin", ValueKind::Sz);
    std::fs::create_dir_all(junction::new_link_path(&w.l.current_link())).unwrap();
    let f = run_with(&w, VC);
    let c = codes(&f);
    for code in [
        "junction-missing",
        "user-path-missing-current",
        "junction-leftover",
    ] {
        assert!(c.contains(&code), "{code}: {f:#?}");
    }
    let missing = f
        .iter()
        .find(|f| f.code == "user-path-missing-current")
        .unwrap();
    assert_eq!(missing.fixes, [Fix::AddCurrentToUserPath, Fix::Integrate]);
    assert_eq!(
        missing.hint.as_deref(),
        Some("run: wb path ensure --apply  or: wb integrate --apply")
    );

    assert_eq!(missing.check, Check::UserPath);
    assert_eq!(
        missing.subject.as_deref(),
        Some(w.l.current_link().to_string_lossy().as_ref())
    );
    let env = DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc: VC,
        probe: &Probe,
        git_global: None,
    };
    let state_of = |r: &[CheckStatus], c: Check| r.iter().find(|s| s.check == c).unwrap().state;
    let r = report(&env);
    assert_eq!(r.len(), Check::ALL.len());
    assert_eq!(state_of(&r, Check::UserPath), CheckState::Error);
    assert_eq!(state_of(&r, Check::Junction), CheckState::Error);
    assert_eq!(state_of(&r, Check::SystemPath), CheckState::Ok);

    // Applying the fix clears the finding.
    let edit = crate::platform::userpath::plan_ensure_current(&w.l, &w.k.user()).unwrap();
    crate::platform::userpath::apply(&w.l, &edit).unwrap();
    assert!(!codes(&run_with(&w, VC)).contains(&"user-path-missing-current"));
    let r = report(&env);
    let up = r.iter().find(|s| s.check == Check::UserPath).unwrap();
    assert!(
        up.findings
            .iter()
            .all(|f| f.code != "user-path-missing-current")
    );
}

#[test]
fn report_details_of_a_healthy_environment() {
    let w = world("doc-report");
    let r = report(&DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc: VC,
        probe: &Probe,
        git_global: None,
    });
    let get = |c: Check| r.iter().find(|s| s.check == c).unwrap();
    // Fake php.exe has no version resource: a warning in `builds`.
    assert_eq!(get(Check::Builds).state, CheckState::Warning);
    assert_eq!(get(Check::Builds).detail.as_deref(), Some("1"));
    for c in [
        Check::Junction,
        Check::SystemPath,
        Check::UserPath,
        Check::ComposerHome,
        Check::VcRuntime,
        Check::Profile,
    ] {
        assert_eq!(get(c).state, CheckState::Ok, "{c:?}: {:#?}", get(c));
    }
    assert_eq!(get(Check::Junction).detail.as_deref(), Some("8.3.36-1"));
    assert_eq!(get(Check::VcRuntime).detail.as_deref(), Some("14.51.36247"));
}

#[test]
fn checks_of_codes() {
    for (code, check) in [
        ("no-builds", Check::Builds),
        ("ignored-folder", Check::Builds),
        ("not-junction", Check::Junction),
        ("junction-leftover", Check::Junction),
        ("system-path-php", Check::SystemPath),
        ("user-path-shadowed", Check::UserPath),
        ("composer-home-other", Check::ComposerHome),
        ("vcredist-old", Check::VcRuntime),
        ("ini-extra-extension", Check::Profile),
        ("profile-deviation", Check::Profile),
    ] {
        assert_eq!(Check::of(code), check, "{code}");
    }
}

#[test]
fn integration_checks_offer_integrate() {
    let w = world("doc-integrate");
    w.k.set_user_path(
        &format!(r"{};C:\Users\x\bin", w.l.current_link().display()),
        ValueKind::Sz,
    );
    w.k.remove_user_value("COMPOSER_HOME");
    // `COMPOSER_HOME` is only asked for with a Composer installed.
    let composer = w.l.composer_dir().join("composer-2.11.0");
    fs::create_dir_all(&composer).unwrap();
    fs::write(composer.join("composer.phar"), "composer 2.11.0 (fake)").unwrap();
    crate::platform::junction::switch(&Tool::Composer.current_link(&w.l), &composer).unwrap();
    crate::tools::composer::ensure_launchers(&w.l).unwrap();
    let f = run_with(&w, VC);
    for code in [
        "user-path-missing-composer",
        "user-path-missing-composer-vendor",
        "user-path-missing-wb",
        "composer-home-missing",
    ] {
        let x = f.iter().find(|x| x.code == code).expect(code);
        assert_eq!(x.fixes, [Fix::Integrate], "{code}");
        assert_eq!(x.severity, Severity::Warning);
    }
    w.k.set_user_value("COMPOSER_HOME", r"C:\elsewhere", ValueKind::Sz);
    let f = run_with(&w, VC);
    let other = f.iter().find(|x| x.code == "composer-home-other").unwrap();
    assert!(other.message.contains(r"C:\elsewhere"));

    // Integrating clears them all.
    let plan = crate::integration::plan_integrate(&w.l, &w.k.user(), &w.k.system()).unwrap();
    crate::integration::apply_integrate(
        &w.l,
        &plan,
        &crate::integration::IntegrateOptions {
            replace_composer_home: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(codes(&run_with(&w, VC)), ["no-version-resource"]);
}

#[test]
fn junction_to_a_ts_build() {
    let w = world("doc-ts");
    let ts = w.l.php_dir().join("php-8.3.36-Win32-vs16-x64");
    std::fs::create_dir_all(&ts).unwrap();
    crate::platform::junction::switch(&w.l.current_link(), &ts).unwrap();
    let f = run_with(&w, VC);
    assert!(codes(&f).contains(&"junction-not-nts"), "{f:#?}");
}

#[test]
fn shadowed_user_path_entry() {
    let w = world("doc-shadow");
    let other = w.t.path.join("otherphp");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("php.exe"), b"").unwrap();
    w.k.set_user_path(
        &format!("{};{}", other.display(), w.l.current_link().display()),
        ValueKind::Sz,
    );
    assert!(codes(&run_with(&w, VC)).contains(&"user-path-shadowed"));
}

#[test]
fn vcredist_missing_or_old() {
    let w = world("doc-vc");
    assert!(codes(&run_with(&w, None)).contains(&"vcredist-missing"));
    let old = Some(VcRuntime {
        major: 14,
        minor: 16,
        build: 27012,
    });
    assert!(codes(&run_with(&w, old)).contains(&"vcredist-old"));
}

#[test]
fn profile_deviation_and_missing_profile() {
    let w = world("doc-profile");
    let ini =
        w.l.php_dir()
            .join(r"php-8.3.36-1-nts-Win32-vs16-x64\php.ini");
    let text = std::fs::read_to_string(&ini)
        .unwrap()
        .replace("memory_limit = 2048M", "memory_limit = 128M");
    std::fs::write(&ini, text).unwrap();
    let f = run_with(&w, VC);
    let dev: Vec<_> = f.iter().filter(|f| f.code == "profile-deviation").collect();
    assert_eq!(dev.len(), 1, "{f:#?}");
    assert!(dev[0].message.contains("memory_limit = 128M"));
    assert!(matches!(
        &dev[0].deviation,
        Some(Deviation::ValueDiffers { key, .. }) if key == "memory_limit"
    ));

    std::fs::remove_file(w.l.profile_path()).unwrap();
    assert!(codes(&run_with(&w, VC)).contains(&"profile-missing"));
}

#[test]
fn node_checks_only_with_node_installed() {
    let w = world("doc-node");
    // nvm in the system PATH: not a conflict while Node is not managed here.
    let nvm = w.l.nvm_dir();
    std::fs::create_dir_all(&nvm).unwrap();
    w.k.set_system_path(
        &format!(
            r"C:\Windows;{};{}",
            nvm.display(),
            w.l.nvm_symlink().display()
        ),
        ValueKind::Sz,
    );
    assert_eq!(codes(&run_with(&w, VC)), ["no-version-resource"]);

    crate::testing::fake_node_install(&w.l, "24.22.3", &[]);
    w.k.set_user_value("NVM_HOME", &nvm.to_string_lossy(), ValueKind::ExpandSz);
    let f = run_with(&w, VC);
    let c = codes(&f);
    for want in [
        "system-path-node",
        "node-junction-missing",
        "node-nvm-leftover",
    ] {
        assert!(c.contains(&want), "{want}: {c:?}");
    }
    // The world's user PATH has every integration entry.
    assert!(!c.contains(&"node-path-missing"), "{c:?}");
    let leftover = f.iter().find(|f| f.code == "node-nvm-leftover").unwrap();
    assert_eq!(leftover.fixes, [Fix::MigrateNvm]);
    assert_eq!(Check::of("node-path-missing"), Check::Node);
    assert_eq!(Check::of("pnpm-env-other"), Check::Node);
    assert_eq!(Check::of("system-path-node"), Check::SystemPath);

    crate::tools::use_version(&w.l, crate::tools::Tool::Node, "24").unwrap();
    let r = report(&DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc: VC,
        probe: &Probe,
        git_global: None,
    });
    let node = r.iter().find(|s| s.check == Check::Node).unwrap();
    assert_eq!(node.detail.as_deref(), Some("24.22.3"));
}

#[test]
fn python_checks_only_with_python_installed() {
    let w = world("doc-python");
    let all = |f: &[Finding]| -> Vec<&'static str> { f.iter().map(|f| f.code).collect() };
    assert!(
        !all(&run_with(&w, VC))
            .iter()
            .any(|c| c.starts_with("python-") || c.starts_with("uv-"))
    );
    let dir = crate::testing::fake_python_install(&w.l, "3.12.16");
    let f = all(&run_with(&w, VC));
    for want in [
        "python-junction-missing",
        "python-line-stale",
        "python-env-missing",
        "python-registry-stale",
    ] {
        assert!(f.contains(&want), "{want}: {f:?}");
    }
    assert!(
        !f.contains(&"python-path-missing"),
        "the world has every entry"
    );
    crate::tools::use_version(&w.l, crate::tools::Tool::Python, "3.12").unwrap();
    for (name, value) in crate::tools::python::env_vars(&w.l) {
        w.k.set_user_value(name, &value.to_string_lossy(), ValueKind::Sz);
    }
    // A project with a venv made through current, another python.exe
    // in the system PATH.
    let proj = w.l.apps_dir().join("api");
    std::fs::create_dir_all(proj.join(".venv")).unwrap();
    std::fs::write(proj.join("requirements.txt"), "").unwrap();
    std::fs::write(
        proj.join(r".venv\pyvenv.cfg"),
        format!("home = {}\n", w.l.python_current_link().display()),
    )
    .unwrap();
    let other = w.t.path.join("Python314");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("python.exe"), b"x").unwrap();
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{}", other.display()),
        ValueKind::Sz,
    );
    let r = run_with(&w, VC);
    let f = all(&r);
    for gone in [
        "python-junction-missing",
        "python-line-stale",
        "python-env-missing",
        "python-registry-stale",
    ] {
        assert!(!f.contains(&gone), "{gone}: {f:?}");
    }
    assert!(f.contains(&"python-venv-on-current"), "{f:?}");
    assert!(f.contains(&"python-path-shadowed"), "{f:?}");
    assert_eq!(Check::of("python-venv-broken"), Check::Python);
    assert_eq!(Check::of("uv-env-other"), Check::Python);
    let _ = dir;
}

#[test]
fn postgres_checks_only_with_postgres_installed() {
    let w = world("doc-postgres");
    let all = |f: &[Finding]| -> Vec<&'static str> { f.iter().map(|f| f.code).collect() };
    assert!(
        !all(&run_with(&w, VC))
            .iter()
            .any(|c| c.starts_with("postgres-"))
    );
    let dir = crate::testing::fake_postgres_install(&w.l, "18.7");
    let f = all(&run_with(&w, VC));
    assert!(f.contains(&"postgres-junction-missing"), "{f:?}");
    assert!(
        !f.contains(&"postgres-path-missing"),
        "the world has every entry: {f:?}"
    );
    crate::install::current::switch(&w.l.postgres_current_link(), &dir).unwrap();
    let f = all(&run_with(&w, VC));
    assert!(f.contains(&"postgres-not-initialized"), "{f:?}");
    assert_eq!(Check::of("postgres-not-initialized"), Check::Services);
    // The PostgreSQL 17 of Windows in the system PATH wins over ours.
    let pg17 = w.t.path.join(r"PostgreSQL\17\bin");
    std::fs::create_dir_all(&pg17).unwrap();
    std::fs::write(pg17.join("psql.exe"), b"x").unwrap();
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{}", pg17.display()),
        ValueKind::ExpandSz,
    );
    let fs = run_with(&w, VC);
    let shadow = fs
        .iter()
        .find(|f| f.code == "postgres-path-shadowed")
        .unwrap();
    assert_eq!(
        shadow.subject.as_deref(),
        Some(pg17.to_string_lossy().as_ref())
    );
    std::fs::create_dir_all(w.l.postgres_data_dir(18)).unwrap();
    std::fs::write(w.l.postgres_data_dir(18).join("PG_VERSION"), "18\n").unwrap();
    assert!(!all(&run_with(&w, VC)).contains(&"postgres-not-initialized"));
}

#[test]
fn service_checks_only_with_mysql_or_mailpit_installed() {
    use crate::tools::Tool;
    let w = world("doc-services");
    let all = |f: &[Finding]| -> Vec<&'static str> { f.iter().map(|f| f.code).collect() };
    assert!(
        !all(&run_with(&w, VC))
            .iter()
            .any(|c| Check::of(c) == Check::Services)
    );

    // MySQL installed, no junction, no data; a mysql.exe (scoop) first
    // in the user PATH; Laragon starts its MySQL.
    let dir = crate::testing::fake_mysql_install(&w.l, "8.4.13.1");
    let f = all(&run_with(&w, VC));
    assert!(f.contains(&"mysql-junction-missing"), "{f:?}");
    assert!(f.contains(&"mysql-datadir-missing"), "{f:?}");
    assert!(
        !f.contains(&"mysql-path-missing"),
        "the world has every entry: {f:?}"
    );
    let scoop = w.t.path.join(r"scoop\shims");
    std::fs::create_dir_all(&scoop).unwrap();
    std::fs::write(scoop.join("mysql.exe"), b"x").unwrap();
    let ours: Vec<String> =
        w.l.integration_entries()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    w.k.set_user_path(
        &format!("{};{}", scoop.display(), ours.join(";")),
        ValueKind::Sz,
    );
    crate::install::current::switch(&w.l.mysql_current_link(), &dir).unwrap();
    let data = w.l.mysql_data_dir("8.4");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("mysql.ibd"), b"x").unwrap();
    std::fs::write(data.join("PC.pid"), b"1").unwrap();
    std::fs::write(
        data.join("mysql_upgrade_history"),
        r#"{"upgrade_history":[{"version":"8.4.14"}]}"#,
    )
    .unwrap();
    let laragon = laragon_ini(&w.l);
    std::fs::create_dir_all(laragon.parent().unwrap()).unwrap();
    std::fs::write(&laragon, "[mysql]\r\nUse=-1\r\n").unwrap();
    let findings = run_with(&w, VC);
    let f = all(&findings);
    for want in [
        "mysql-path-shadowed",
        "mysql-data-newer",
        "mysql-unclean-shutdown",
        "laragon-mysql-enabled",
    ] {
        assert!(f.contains(&want), "{want}: {f:?}");
        assert_eq!(Check::of(want), Check::Services);
    }
    assert!(!f.contains(&"mysql-junction-missing"));

    // Mailpit with a profile that sends mail elsewhere.
    crate::testing::fake_mailpit_install(&w.l, "1.34.0");
    let text = std::fs::read_to_string(w.l.profile_path()).unwrap();
    std::fs::write(
        w.l.profile_path(),
        text.replace("\"SMTP\": \"127.0.0.1\"", "\"SMTP\": \"localhost\""),
    )
    .unwrap();
    let f = all(&run_with(&w, VC));
    assert!(f.contains(&"php-smtp-not-mailpit"), "{f:?}");
    assert!(f.contains(&"mailpit-junction-missing"), "{f:?}");
    let r = report(&DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc: VC,
        probe: &Probe,
        git_global: None,
    });
    let s = r.iter().find(|s| s.check == Check::Services).unwrap();
    assert_eq!(s.state, CheckState::Error);
    assert_eq!(s.detail.as_deref(), Some("MySQL 8.4.13.1"));
    let _ = Tool::Mailpit;
}

#[test]
fn web_checks_only_with_nginx_or_sites() {
    let w = world("doc-web");
    let all = |f: &[Finding]| -> Vec<&'static str> { f.iter().map(|f| f.code).collect() };
    std::fs::create_dir_all(w.l.www_dir().join(r"blog\public")).unwrap();
    assert!(
        !all(&run_with(&w, VC))
            .iter()
            .any(|c| Check::of(c) == Check::Web),
        "no Nginx and no sites.json: no Web group"
    );

    // Nginx without its junction; a site asks for PHP ^8.5 (8.3 here), a
    // manual one whose folder is gone; the hosts file lacks the names.
    crate::testing::fake_nginx_install(&w.l, "1.30.8");
    std::fs::write(
        w.l.www_dir().join(r"blog\composer.json"),
        r#"{"require":{"php":"^8.5"}}"#,
    )
    .unwrap();
    let mut f = crate::web::sites::load(&w.l).unwrap();
    f.sites.insert(
        "gone".into(),
        crate::web::sites::SiteEntry {
            root: Some("C:/nowhere/gone".into()),
            php: Some("7.4".into()),
            ..Default::default()
        },
    );
    crate::web::sites::save(&w.l, &f).unwrap();
    std::fs::write(
        w.l.root.join("hosts"),
        "127.0.0.1 localhost\r\n127.0.0.1 gone.test\r\n",
    )
    .unwrap();
    let found = all(&run_with(&w, VC));
    for want in [
        "nginx-junction-missing",
        "site-php-mismatch",
        "site-root-missing",
        "site-php-missing",
        "hosts-names-missing",
        "ssl-ca-missing",
        "nginx-config-outdated",
    ] {
        assert!(found.contains(&want), "{want}: {found:?}");
        assert_eq!(Check::of(want), Check::Web);
    }
    assert!(
        !found.contains(&"hosts-writable"),
        "only the real hosts file"
    );

    // The names in a block of the Workbench, a CA and its certificates.
    std::fs::write(
        w.l.root.join("hosts"),
        "# BEGIN Workbench\r\n127.0.0.1 blog.test\r\n# END Workbench\r\n",
    )
    .unwrap();
    crate::web::ssl::init(&w.l, false).unwrap();
    let found = all(&run_with(&w, VC));
    assert!(!found.contains(&"hosts-names-missing"), "{found:?}");
    assert!(!found.contains(&"hosts-block-missing"), "{found:?}");
    assert!(found.contains(&"ssl-cert-missing"), "{found:?}");
    assert!(
        !found.contains(&"ssl-ca-not-trusted"),
        "never the real store in tests"
    );
    let sites = crate::web::sites::list(&w.l).unwrap();
    crate::web::ssl::ensure(&w.l, &sites, false).unwrap();
    assert!(!all(&run_with(&w, VC)).contains(&"ssl-cert-missing"));
    let r = report(&DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc: VC,
        probe: &Probe,
        git_global: None,
    });
    let s = r.iter().find(|s| s.check == Check::Web).unwrap();
    assert_eq!(
        s.detail.as_deref(),
        Some("2 sites"),
        "no junction: no version"
    );
}

#[test]
fn shares_cloudflared_and_new_projects() {
    let w = world("doc-share");
    let all = |f: &[Finding]| -> Vec<&'static str> { f.iter().map(|f| f.code).collect() };
    let found = all(&run_with(&w, VC));
    assert!(
        !found
            .iter()
            .any(|c| c.starts_with("share-") || c.starts_with("new-project-")),
        "{found:?}"
    );
    // An unsigned cloudflared, a tunnel that ended, a project that stopped.
    let dir =
        w.l.root
            .join(r"bin\cloudflared\cloudflared-2026.11.2-win-x64");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cloudflared.exe"), "not signed").unwrap();
    std::fs::create_dir_all(w.l.nginx_prefix()).unwrap();
    std::fs::write(
        w.l.shares_file(),
        r#"{"shares":[{"site":"blog","port":47900,"since":"2026-12-01T10:00:00"}]}"#,
    )
    .unwrap();
    std::fs::create_dir_all(w.l.logs_dir()).unwrap();
    std::fs::write(
        w.l.logs_dir().join("share-blog.log"),
        "[x] == starting Tunnel blog\n[x] == running\n[x] ERR lost\n[x] == exited with code 1; see the log\n",
    )
    .unwrap();
    std::fs::create_dir_all(w.l.staging_dir()).unwrap();
    std::fs::write(
        crate::projects::newproject::journal_path(&w.l, "app"),
        r#"{"request":{"name":"app","kind":"laravel","pnpm":false,"ignorePcntl":false,"html":false},"started":"x","done":["create"],"failed":{"step":"migrate","message":"SQLSTATE refused"}}"#,
    )
    .unwrap();
    let f = run_with(&w, VC);
    let found = all(&f);
    for c in [
        "share-cloudflared-unsigned",
        "share-down",
        "new-project-stopped",
    ] {
        assert!(found.contains(&c), "{c}: {found:?}");
        assert_eq!(Check::of(c), Check::Web);
    }
    let stopped = f.iter().find(|x| x.code == "new-project-stopped").unwrap();
    assert!(
        stopped
            .hint
            .as_deref()
            .unwrap()
            .contains("wb new resume app")
    );
}

#[test]
fn dns_and_the_ca_outside_the_browsers() {
    let w = world("doc-dns");
    let all = |f: &[Finding]| -> Vec<&'static str> { f.iter().map(|f| f.code).collect() };
    std::fs::create_dir_all(w.l.www_dir().join(r"blog\public")).unwrap();
    crate::testing::fake_nginx_install(&w.l, "1.30.8");
    crate::web::sites::save(&w.l, &crate::web::sites::load(&w.l).unwrap()).unwrap();
    // The default settings in a fake root: no DNS checks (it would be
    // the real tray's DNS).
    let found = all(&run_with(&w, VC));
    assert!(!found.iter().any(|c| c.starts_with("dns-")), "{found:?}");

    // A DNS on a free high port that nothing answers.
    let port = {
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        s.local_addr().unwrap().port()
    };
    let mut s = crate::appsettings::load(&w.l).unwrap();
    s.dns.address = "127.0.0.1".into();
    s.dns.port = port;
    crate::appsettings::save(&w.l, &s).unwrap();
    let found = all(&run_with(&w, VC));
    assert!(found.contains(&"dns-not-responding"), "{found:?}");
    assert_eq!(Check::of("dns-not-responding"), Check::Web);
    assert!(
        !found.iter().any(|c| c.starts_with("dns-nrpt")),
        "the Windows rule only for the real root"
    );

    // Another socket on the address: a conflict, with who holds it.
    let other = std::net::UdpSocket::bind(("127.0.0.1", port)).unwrap();
    let f = run_with(&w, VC);
    let c = f
        .iter()
        .find(|f| f.code == "dns-port-conflict")
        .expect("conflict");
    assert!(
        c.message.contains(&format!("PID {}", std::process::id())),
        "{}",
        c.message
    );
    drop(other);

    // The DNS answering: nothing about it.
    let server = crate::web::dns::Server::start(([127, 0, 0, 1], port).into()).unwrap();
    let found = all(&run_with(&w, VC));
    assert!(!found.iter().any(|c| c.starts_with("dns-")), "{found:?}");
    drop(server);
    s.dns.enabled = false;
    crate::appsettings::save(&w.l, &s).unwrap();
    assert!(all(&run_with(&w, VC)).contains(&"dns-disabled"));

    // The CA: the profile points to the bundle, which needs cacert.pem.
    crate::testing::install_profile(&w.l);
    crate::web::ssl::init(&w.l, false).unwrap();
    let found = all(&run_with(&w, VC));
    assert!(found.contains(&"php-ca-bundle-missing"), "{found:?}");
    assert!(found.contains(&"node-ca-env-missing"), "{found:?}");
    assert_eq!(Check::of("node-ca-env-missing"), Check::Web);
    std::fs::write(w.l.cacert_path(), "ROOTS\n").unwrap();
    let found = all(&run_with(&w, VC));
    assert!(found.contains(&"php-ca-bundle-missing"), "not written yet");
    crate::web::ssl::write_bundle(&w.l).unwrap();
    std::fs::write(w.l.cacert_path(), "ROOTS 2\n").unwrap();
    assert!(all(&run_with(&w, VC)).contains(&"php-ca-bundle-outdated"));
    crate::web::ssl::write_bundle(&w.l).unwrap();
    w.k.set_user_value(
        crate::integration::NODE_EXTRA_CA_CERTS,
        &crate::web::ssl::ca_crt(&w.l).display().to_string(),
        ValueKind::Sz,
    );
    let found = all(&run_with(&w, VC));
    for gone in [
        "php-ca-bundle-missing",
        "php-ca-bundle-outdated",
        "php-ca-profile-old",
        "node-ca-env-missing",
    ] {
        assert!(!found.contains(&gone), "{gone}: {found:?}");
    }
}

#[test]
fn the_old_layout_offers_the_migration() {
    let w = world("doc-layout");
    assert!(!run_with(&w, VC).iter().any(|x| x.code == "layout-old"));
    std::fs::create_dir_all(w.l.data_dir().join("uv-cache")).unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "layout-old").unwrap();
    assert_eq!(x.check, Check::UserPath);
    assert_eq!(x.fixes, [Fix::MigrateLayout]);
    assert!(x.subject.as_deref().unwrap().contains("uv-cache"));
    // With the new folder there too, the fix is by hand.
    std::fs::create_dir_all(w.l.uv_cache()).unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "layout-old").unwrap();
    assert!(x.fixes.is_empty());
    assert!(x.hint.as_deref().unwrap().contains("by hand"));
}

#[test]
fn composer_findings_follow_the_state_of_the_phar() {
    use crate::tools::composer::{ensure_launchers, legacy_phar};
    let w = world("doc-composer");
    let has = |f: &[Finding], code: &str| f.iter().any(|x| x.code == code);
    // Nothing: Composer is optional, so no finding.
    let f = run_with(&w, VC);
    assert!(!f.iter().any(|x| x.code.starts_with("composer-")), "{f:#?}");
    assert_eq!(Check::of("composer-unmanaged"), Check::Composer);
    assert_eq!(Check::of("composer-home-other"), Check::ComposerHome);

    // The loose phar of before phase 18: offered the migration.
    let phar = legacy_phar(&w.l);
    fs::create_dir_all(phar.parent().unwrap()).unwrap();
    fs::write(&phar, "composer 2.11.0 (fake)").unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "composer-unmanaged").unwrap();
    assert_eq!(x.fixes, [Fix::MigrateComposer]);
    assert_eq!(x.severity, Severity::Warning);

    // A version folder without the junction: integrate makes it.
    let dir = w.l.composer_dir().join("composer-2.11.0");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("composer.phar"), "composer 2.11.0 (fake)").unwrap();
    let f = run_with(&w, VC);
    let x = f
        .iter()
        .find(|x| x.code == "composer-current-missing")
        .unwrap();
    assert_eq!(x.fixes, [Fix::Integrate]);

    // Active, with launchers that are not ours.
    crate::platform::junction::switch(&Tool::Composer.current_link(&w.l), &dir).unwrap();
    fs::write(
        w.l.composer_dir().join("composer.bat"),
        "@echo off\r\nphp composer.phar %*\r\n",
    )
    .unwrap();
    let f = run_with(&w, VC);
    assert!(has(&f, "composer-launcher-other"), "{f:#?}");
    ensure_launchers(&w.l).unwrap();
    let f = run_with(&w, VC);
    assert!(!has(&f, "composer-launcher-other"), "{f:#?}");
    assert!(!has(&f, "composer-unmanaged"));

    // A broken junction is an error.
    fs::remove_dir_all(&dir).unwrap();
    let f = run_with(&w, VC);
    let x = f
        .iter()
        .find(|x| x.code == "composer-current-broken")
        .unwrap();
    assert_eq!(x.severity, Severity::Error);
}

#[test]
fn git_findings_follow_the_state_of_bin_git() {
    use crate::testing::fake_git_releases;
    let w = world("doc-git");
    let has = |f: &[Finding], code: &str| f.iter().any(|x| x.code == code);
    // Nothing installed: Git is optional, so no finding, and no PATH finding
    // (the entry is not needed).
    let f = run_with(&w, VC);
    assert!(!f.iter().any(|x| x.code.starts_with("git-")), "{f:#?}");
    assert_eq!(Check::of("git-current-missing"), Check::Git);
    assert_eq!(Check::of("system-path-git"), Check::SystemPath);
    assert_eq!(Check::of("user-path-missing-git"), Check::UserPath);
    assert!(!has(&f, "user-path-missing-git"));

    // A version folder without the junction: integrate makes it.
    let dir = Tool::Git.dir(&w.l).join("git-2.56.1.2-win-x64");
    fs::create_dir_all(dir.join("cmd")).unwrap();
    fs::write(dir.join(r"cmd\git.exe"), "git 2.56.1.2").unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "git-current-missing").unwrap();
    assert_eq!(x.fixes, [Fix::Integrate]);
    assert!(has(&f, "git-system-config-missing"), "{f:#?}");

    // The junction and the settings of Workbench: healthy.
    crate::platform::junction::switch(&Tool::Git.current_link(&w.l), &dir).unwrap();
    fs::create_dir_all(w.l.git_etc_dir()).unwrap();
    fs::write(w.l.git_config(), "[core]\n\tautocrlf = true\n").unwrap();
    fs::create_dir_all(dir.join("etc")).unwrap();
    fs::write(
        dir.join(r"etc\gitconfig"),
        crate::tools::git::include_text(&w.l),
    )
    .unwrap();
    let f = run_with(&w, VC);
    assert!(!f.iter().any(|x| x.code.starts_with("git-")), "{f:#?}");

    // The user PATH without the entry: integrate adds it.
    let ours: Vec<String> =
        w.l.integration_entries()
            .iter()
            .filter(|p| **p != w.l.git_cmd_dir())
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    w.k.set_user_path(&ours.join(";"), ValueKind::Sz);
    let f = run_with(&w, VC);
    let x = f
        .iter()
        .find(|x| x.code == "user-path-missing-git")
        .unwrap();
    assert_eq!(x.fixes, [Fix::Integrate]);

    // The Git of the system in the system PATH wins over ours.
    let sys = w.t.path.join("Program Files").join("Git").join("cmd");
    fs::create_dir_all(&sys).unwrap();
    fs::write(sys.join("git.exe"), b"").unwrap();
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{}", sys.display()),
        ValueKind::Sz,
    );
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "system-path-git").unwrap();
    assert!(
        x.hint
            .as_deref()
            .unwrap()
            .contains("wb admin run git-system")
    );

    // A newer release in the catalog read last time: a note.
    let server = w.t.path.join("server");
    fake_git_releases(&server, &[("v2.57.0.windows.1", "2.57.0")], &[]);
    let fetcher = crate::install::download::DirFetcher { dir: server };
    crate::tools::load_catalog(
        &w.l,
        Tool::Git,
        &fetcher,
        crate::php::catalog::Refresh::Always,
    )
    .unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "git-update-available").unwrap();
    assert_eq!(x.severity, Severity::Info);
    assert_eq!(x.subject.as_deref(), Some("2.57.0"));
}

#[test]
fn the_git_identity_is_read_from_the_global_file_and_never_written() {
    let w = world("doc-git-identity");
    let dir = Tool::Git.dir(&w.l).join("git-2.56.1.2-win-x64");
    fs::create_dir_all(dir.join("cmd")).unwrap();
    fs::write(dir.join(r"cmd\git.exe"), "git 2.56.1.2").unwrap();
    crate::platform::junction::switch(&Tool::Git.current_link(&w.l), &dir).unwrap();
    let global = w.t.path.join("home").join(".gitconfig");
    let run_global = |g: Option<&std::path::Path>| {
        run(&DoctorEnv {
            layout: &w.l,
            user: w.k.user(),
            system: w.k.system(),
            vc: VC,
            probe: &Probe,
            git_global: g,
        })
    };
    let has = |f: &[Finding], c: &str| f.iter().any(|x| x.code == c);
    // Without the file: no identity.
    let f = run_global(Some(&global));
    let x = f.iter().find(|x| x.code == "git-identity-missing").unwrap();
    assert!(
        x.fixes.is_empty(),
        "nothing is written to the profile by a fix"
    );
    assert!(!global.exists(), "the check only reads");
    // Only a name: still missing.
    fs::create_dir_all(global.parent().unwrap()).unwrap();
    fs::write(&global, "[user]\n\tname = Ada\n").unwrap();
    assert!(has(&run_global(Some(&global)), "git-identity-missing"));
    // Both: fine. Not given a file (a test): the check is off.
    fs::write(&global, "[user]\n\tname = Ada\n\temail = ada@example.com\n").unwrap();
    assert!(!has(&run_global(Some(&global)), "git-identity-missing"));
    assert!(!has(&run_global(None), "git-identity-missing"));
    // The system-config finding has a real fix now.
    let f = run_global(None);
    let x = f
        .iter()
        .find(|x| x.code == "git-system-config-missing")
        .unwrap();
    assert_eq!(x.fixes, [Fix::RepairGit]);
}

#[test]
fn yarn_findings_follow_the_state_of_bin_yarn() {
    use crate::testing::{fake_node_install, fake_yarn_install};
    let w = world("doc-yarn");
    let yarn = |f: &[Finding]| -> Vec<&'static str> {
        codes(f)
            .into_iter()
            .filter(|c| c.starts_with("yarn-") || c.contains("yarn") || c.contains("corepack"))
            .collect()
    };
    // Nothing installed: no finding.
    assert!(yarn(&run_with(&w, VC)).is_empty());
    assert_eq!(Check::of("yarn-launcher-other"), Check::Node);
    assert_eq!(Check::of("system-path-yarn"), Check::SystemPath);

    // A version without the junction nor the launchers: integrate makes them.
    let dir = fake_yarn_install(&w.l, "1.22.22");
    let f = run_with(&w, VC);
    let x = f
        .iter()
        .find(|x| x.code == "yarn-junction-missing")
        .unwrap();
    assert_eq!(x.fixes, [Fix::Integrate]);
    assert!(yarn(&f).contains(&"yarn-launcher-missing"), "{f:#?}");
    crate::platform::junction::switch(&Tool::Yarn.current_link(&w.l), &dir).unwrap();
    crate::tools::yarn::ensure_launchers(&w.l).unwrap();
    assert!(yarn(&run_with(&w, VC)).is_empty(), "healthy");

    // A launcher of someone else.
    fs::write(w.l.yarn_dir().join("yarn.cmd"), "@echo other").unwrap();
    assert_eq!(yarn(&run_with(&w, VC)), ["yarn-launcher-other"]);
    crate::tools::yarn::ensure_launchers(&w.l).unwrap();

    // The user PATH without data\yarn\bin, and with the Yarn of AppData.
    let ours: Vec<String> =
        w.l.integration_entries()
            .iter()
            .filter(|p| **p != w.l.yarn_global_bin())
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    w.k.set_user_path(
        &format!(r"{};%USERPROFILE%\AppData\Local\Yarn\bin", ours.join(";")),
        ValueKind::Sz,
    );
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "yarn-path-missing").unwrap();
    assert_eq!(
        x.subject.as_deref(),
        Some(&*w.l.yarn_global_bin().to_string_lossy())
    );
    let x = f
        .iter()
        .find(|x| x.code == "yarn-appdata-leftover")
        .unwrap();
    assert_eq!(x.severity, Severity::Info);

    // Our own data\yarn\bin (under %TEMP%\...\AppData in the tests, and
    // under any folder in real life) is not a leftover of the Yarn of AppData.
    let all: Vec<String> =
        w.l.integration_entries()
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    w.k.set_user_path(&all.join(";"), ValueKind::Sz);
    assert!(
        !run_with(&w, VC)
            .iter()
            .any(|x| x.code == "yarn-appdata-leftover")
    );
    w.k.set_user_path(
        &format!(r"{};%USERPROFILE%\AppData\Local\Yarn\bin", ours.join(";")),
        ValueKind::Sz,
    );

    // The Yarn MSI in the system PATH wins over ours.
    let sys = w.t.path.join(r"Program Files (x86)\Yarn\bin");
    fs::create_dir_all(&sys).unwrap();
    fs::write(sys.join("yarn.cmd"), b"").unwrap();
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{}\", sys.display()),
        ValueKind::Sz,
    );
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "system-path-yarn").unwrap();
    assert!(
        x.hint
            .as_deref()
            .unwrap()
            .contains("wb admin run yarn-system")
    );

    // The shims of corepack enable in a Node version: a note.
    let node = fake_node_install(&w.l, "24.22.3", &[]);
    fs::write(node.join("yarn.cmd"), b"").unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "node-corepack-shims").unwrap();
    assert_eq!(x.severity, Severity::Info);
}

#[test]
fn the_default_manager_that_went_away_is_a_hint() {
    let w = world("doc-manager");
    let has = |f: &[Finding]| f.iter().any(|x| x.code == "node-manager-missing");
    assert!(!has(&run_with(&w, VC)), "Automatic: nothing to say");
    crate::testing::fake_yarn_install(&w.l, "1.22.22");
    crate::projects::manager::set_default(&w.l, Some(crate::appsettings::PackageManager::Yarn))
        .unwrap();
    assert!(!has(&run_with(&w, VC)));
    fs::remove_dir_all(w.l.yarn_dir()).unwrap();
    let f = run_with(&w, VC);
    let x = f.iter().find(|x| x.code == "node-manager-missing").unwrap();
    assert_eq!(x.subject.as_deref(), Some("yarn"));
    assert!(x.fixes.is_empty(), "a hint, not a correction");
    assert_eq!(Check::of("node-manager-missing"), Check::Node);
}

#[test]
fn sqlite_checks_the_junction_the_paths_and_the_profile() {
    use crate::testing::{fake_sqlite_exe, fake_sqlite_install};
    let w = world("doc-sqlite");
    let ours = |f: &[Finding]| -> Vec<&'static str> {
        f.iter()
            .filter(|f| f.code.contains("sqlite"))
            .map(|f| f.code)
            .collect()
    };
    // Not installed: nothing, even with another sqlite3 in the system PATH.
    let android = w.t.path.join("platform-tools");
    fs::create_dir_all(&android).unwrap();
    fs::write(
        android.join("sqlite3.exe"),
        fake_sqlite_exe("3.50.6", 0x014c),
    )
    .unwrap();
    let system = format!(r"{};C:\Windows", android.display());
    w.k.set_system_path(&system, ValueKind::ExpandSz);
    assert!(ours(&run_with(&w, VC)).is_empty());

    fake_sqlite_install(&w.l, "3.55.0");
    // No junction yet; the user PATH has the entry (the world adds all).
    let f = run_with(&w, VC);
    assert_eq!(
        ours(&f),
        ["sqlite-junction-missing", "sqlite-system-shadowed"]
    );
    let note = f
        .iter()
        .find(|f| f.code == "sqlite-system-shadowed")
        .unwrap();
    assert_eq!(note.severity, Severity::Info);
    assert!(note.message.contains("(32-bit)"), "{}", note.message);
    assert!(note.fixes.is_empty());
    assert_eq!(Check::of(note.code), Check::Sqlite);

    let dir = w.l.root.join(r"bin\sqlite\sqlite-3.55.0-win-x64");
    crate::platform::junction::switch(&w.l.sqlite_current_link(), &dir).unwrap();
    w.k.set_user_path(&w.l.current_link().to_string_lossy(), ValueKind::Sz);
    w.k.set_system_path(r"C:\Windows", ValueKind::ExpandSz);
    assert_eq!(ours(&run_with(&w, VC)), ["sqlite-not-in-path"]);

    // An override of the version decides over the profile.
    let name = "php-8.3.36-1-nts-Win32-vs16-x64";
    let over = crate::php::overrides::path(&w.l, name);
    fs::create_dir_all(over.parent().unwrap()).unwrap();
    let write = |on: bool| {
        let mut o = crate::php::overrides::Override::new(name);
        o.extensions.insert("sqlite3".into(), on);
        fs::write(&over, serde_json::to_string(&o).unwrap()).unwrap();
    };
    write(false);
    let f = run_with(&w, VC);
    let off = f.iter().find(|f| f.code == "php-sqlite-off").unwrap();
    assert_eq!(
        off.hint.as_deref(),
        Some("run: wb php ext 8.3.36-1 on sqlite3 --apply")
    );
    // The profile without it, turned on by the override: nothing to report.
    let path = w.l.profile_path();
    let text = fs::read_to_string(&path).unwrap();
    let without = text.replace("\"sqlite3\",", "");
    assert_ne!(text, without, "the repository profile turns sqlite3 on");
    fs::write(&path, &without).unwrap();
    write(true);
    assert!(!ours(&run_with(&w, VC)).contains(&"php-sqlite-off"));
    fs::remove_file(&over).unwrap();
    fs::write(&path, &text).unwrap();

    // The profile without sqlite3, and a build without the pdo_sqlite DLL.
    let path = w.l.profile_path();
    let text = fs::read_to_string(&path).unwrap();
    let without = text.replace("\"sqlite3\",", "");
    assert_ne!(text, without, "the repository profile turns sqlite3 on");
    fs::write(&path, without).unwrap();
    let build = w.l.php_dir().join("php-8.3.36-1-nts-Win32-vs16-x64");
    fs::remove_file(build.join(r"ext\php_pdo_sqlite.dll")).unwrap();
    let f = run_with(&w, VC);
    let found = ours(&f);
    assert!(found.contains(&"php-sqlite-off"), "{found:?}");
    assert!(found.contains(&"php-sqlite-dll-missing"), "{found:?}");
    assert_eq!(Check::of("php-sqlite-off"), Check::Profile);
}

#[test]
fn only_the_areas_in_use_are_checked() {
    use crate::appsettings::features::{Area, Areas};
    let w = world("doc-areas");
    crate::testing::fake_bun_install(&w.l, "1.2.3");
    let env = DoctorEnv {
        layout: &w.l,
        user: w.k.user(),
        system: w.k.system(),
        vc: VC,
        probe: &Probe,
        git_global: None,
    };
    let host = conflicts::FileHost::default();
    let every = run_for(&env, &host, &Areas::all());
    assert!(
        every.iter().any(|f| f.code == "bun-junction-missing"),
        "{every:#?}"
    );

    let php = Areas::only(&[Area::Php]);
    let f = run_for(&env, &host, &php);
    for x in &f {
        assert!(
            Area::of_finding(x.code).is_none_or(|a| a == Area::Php),
            "{} is not of PHP",
            x.code
        );
    }
    assert!(f.iter().any(|x| x.code == "no-version-resource"), "{f:#?}");
    let groups: Vec<Check> = report_for(&env, &host, &php)
        .iter()
        .map(|s| s.check)
        .collect();
    assert!(groups.contains(&Check::Builds));
    for off in [
        Check::Node,
        Check::Python,
        Check::Services,
        Check::Web,
        Check::Git,
    ] {
        assert!(!groups.contains(&off), "{off:?}");
    }
    // The CLI and the old entry points still see everything.
    assert_eq!(report(&env).len(), Check::ALL.len());
}

/// The managed CLIs (phase 25), each only with it installed: the PATH entry,
/// the junction, the seal, and the other copies in the PATH (the one before
/// the entry of Workbench is the one a terminal runs).
#[test]
fn a_managed_cli_is_checked_and_its_other_copies_are_found() {
    let w = world("doc-cli");
    let find = |f: &[Finding], code: &str| f.iter().find(|x| x.code == code).cloned();
    let f = run_with(&w, VC);
    assert!(
        !f.iter().any(|x| x.code.starts_with("cli-")),
        "not installed"
    );

    let at = crate::testing::fake_cli_install(&w.l, "kubectl", "1.38.0");
    let f = run_with(&w, VC);
    let missing = find(&f, "cli-path-missing").expect("cli-path-missing");
    assert_eq!(missing.subject.as_deref(), Some("kubectl"));
    assert!(find(&f, "cli-shadowed").is_none(), "only with the entry");

    // In the PATH, with a copy in the system PATH (before) and one after.
    let before = w.t.path.join("system-tools");
    let after = w.t.path.join("desktop-tools");
    for d in [&before, &after] {
        fs::create_dir_all(d).unwrap();
        fs::write(d.join("kubectl.exe"), "another kubectl").unwrap();
    }
    let entry = crate::clis::path_entry(&w.l, crate::clis::find("kubectl").unwrap()).unwrap();
    let ours: Vec<String> =
        w.l.integration_entries()
            .iter()
            .chain([&entry])
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
    w.k.set_user_path(
        &format!("{};{}", ours.join(";"), after.display()),
        ValueKind::Sz,
    );
    w.k.set_system_path(
        &format!(r"C:\Windows\System32;{}", before.display()),
        ValueKind::ExpandSz,
    );
    let f = run_with(&w, VC);
    assert!(find(&f, "cli-path-missing").is_none());
    let shadowed = find(&f, "cli-shadowed").expect("cli-shadowed");
    assert_eq!(shadowed.severity, Severity::Warning);
    let copy = before.join("kubectl.exe").display().to_string();
    assert_eq!(shadowed.subject.as_deref(), Some(copy.as_str()));
    let other = find(&f, "cli-other-copy").expect("cli-other-copy");
    assert_eq!(other.severity, Severity::Info);
    let copy = after.join("kubectl.exe").display().to_string();
    assert_eq!(other.subject.as_deref(), Some(copy.as_str()));
    assert!(find(&f, "cli-modified").is_none() && find(&f, "cli-current-missing").is_none());

    // The program changed after the install (its own update): the seal.
    fs::write(at.join("kubectl.exe"), "kubectl, updated by itself").unwrap();
    assert!(find(&run_with(&w, VC), "cli-modified").is_some());
    // The junction gone.
    fs::remove_dir(crate::clis::install::current_link(&w.l, "kubectl")).unwrap();
    let f = run_with(&w, VC);
    assert!(find(&f, "cli-current-missing").is_some());
    assert!(
        find(&f, "cli-modified").is_none(),
        "no current version to check"
    );

    for code in [
        "cli-path-missing",
        "cli-current-missing",
        "cli-modified",
        "cli-shadowed",
        "cli-other-copy",
    ] {
        assert_eq!(Check::of(code), Check::UserPath, "{code}");
        assert_eq!(Area::of_finding(code), Some(Area::Clis), "{code}");
    }
    // The copies are conflicts too (the card of the dashboard).
    assert!(is_conflict("cli-shadowed") && is_conflict("cli-other-copy"));
    assert!(!is_conflict("cli-modified"));
}

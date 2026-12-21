use super::*;
use crate::appsettings::{load, save};
use crate::testing::{TestDir, fake_build, fake_bun_install};

#[test]
fn an_old_file_hides_nothing() {
    let s = AppSettings::default();
    let areas = Areas::from_settings(&s);
    assert!(Area::ALL.into_iter().all(|a| areas.is_on(a)));
    assert!(view(&s).values().all(|&on| on));
    assert_eq!(areas.categories(), Category::ALL.to_vec());
}

#[test]
fn settle_writes_what_is_installed_once() {
    let t = TestDir::new("features-settle");
    let l = t.layout();
    fake_build(&l, "php-8.4.1-nts-Win32-vs17-x64", None);
    fake_bun_install(&l, "1.2.3");
    let mut s = load(&l).unwrap();
    s.features.insert("future-area".into(), true);
    assert!(settle(&l, &mut s));
    assert_eq!(s.features.get("php"), Some(&true));
    assert_eq!(s.features.get("node"), Some(&true), "Bun is of Node");
    for off in [
        "python",
        "java",
        "mysql",
        "postgresql",
        "sqlite",
        "mailpit",
        "web",
        "share",
        "git",
    ] {
        assert_eq!(s.features.get(off), Some(&false), "{off}");
    }
    assert_eq!(s.features.get("future-area"), Some(&true), "kept");
    // Written once: a later install or removal does not move it.
    assert!(!settle(&l, &mut s));
}

#[test]
fn removing_the_last_version_keeps_the_area_on() {
    let t = TestDir::new("features-remove");
    let l = t.layout();
    let dir = fake_bun_install(&l, "1.2.3");
    let mut s = load(&l).unwrap();
    settle(&l, &mut s);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(!settle(&l, &mut s));
    assert!(Areas::from_settings(&s).is_on(Area::Node));
}

#[test]
fn installing_turns_an_area_on() {
    let t = TestDir::new("features-install");
    let l = t.layout();
    // No map yet: nothing is written (the app writes it from what is installed).
    assert!(!enable_on_install(&l, Area::Java).unwrap());
    assert!(!l.settings_path().exists());

    let mut s = load(&l).unwrap();
    s.features.insert("java".into(), false);
    s.features.insert("node".into(), false);
    save(&l, &s).unwrap();
    assert!(enable_on_install(&l, Area::Java).unwrap());
    let s = load(&l).unwrap();
    assert_eq!(s.features.get("java"), Some(&true));
    assert_eq!(
        s.features.get("node"),
        Some(&false),
        "only the area installed"
    );
    assert!(!enable_on_install(&l, Area::Java).unwrap(), "already on");
}

#[test]
fn turning_back_on_loses_nothing() {
    let mut s = AppSettings::default();
    s.features.insert("python".into(), false);
    s.services.mysql.autostart = true;
    let before = s.clone();
    s.features.insert("python".into(), true);
    s.features.insert("python".into(), false);
    assert_eq!(s, before);
    assert!(!Areas::from_settings(&s).is_on(Area::Python));
}

#[test]
fn only_php_on() {
    let a = Areas::only(&[Area::Php]);
    assert!(a.is_on(Area::Php));
    assert!(a.tool_on(Tool::Composer));
    for t in [
        Tool::Node,
        Tool::Python,
        Tool::Mysql,
        Tool::Nginx,
        Tool::Git,
        Tool::Cloudflared,
    ] {
        assert!(!a.tool_on(t), "{t:?}");
    }
    assert!(a.check_on(Check::Builds));
    assert!(a.check_on(Check::UserPath), "the root's groups stay");
    assert!(!a.check_on(Check::Services));
    assert!(!a.check_on(Check::Web));
    assert!(!a.check_on(Check::Node));
    let cats = a.categories();
    assert!(cats.contains(&Category::Composer));
    assert!(cats.contains(&Category::Deps), "the projects stay");
    assert!(!cats.contains(&Category::Npm));
    assert!(!cats.contains(&Category::Python));
}

#[test]
fn findings_belong_to_their_area() {
    let cases = [
        ("node-junction-missing", Some(Area::Node)),
        ("node-ca-env-missing", Some(Area::Web)),
        ("bun-modified", Some(Area::Node)),
        ("system-path-yarn", Some(Area::Node)),
        ("python-venv-broken", Some(Area::Python)),
        ("uv-junction-missing", Some(Area::Python)),
        ("android-sdk-missing", Some(Area::Java)),
        ("php-sqlite-off", Some(Area::Php)),
        ("sqlite-system-shadowed", Some(Area::Sqlite)),
        ("mysql-port-in-use", Some(Area::Mysql)),
        ("laragon-mysql-enabled", Some(Area::Mysql)),
        ("postgres-junction-missing", Some(Area::Postgresql)),
        ("php-smtp-not-mailpit", Some(Area::Mailpit)),
        ("share-exposed", Some(Area::Share)),
        ("dns-port-conflict", Some(Area::Web)),
        ("site-php-missing", Some(Area::Web)),
        ("git-missing", Some(Area::Git)),
        ("user-path-missing-git", Some(Area::Git)),
        ("composer-modified", Some(Area::Php)),
        ("junction-missing", Some(Area::Php)),
        ("profile-deviation", Some(Area::Php)),
        ("user-path-missing-current", Some(Area::Php)),
        ("user-path-missing-wb", None),
        ("root-moved", None),
        ("layout-old", None),
        ("conflict-windows-service", None),
        ("new-project-stopped", None),
    ];
    for (code, area) in cases {
        assert_eq!(Area::of_finding(code), area, "{code}");
    }
    // The groups of one area agree with the areas of their findings.
    for (code, area) in cases {
        if let (Some(a), Some(c)) = (area, Area::of_check(Check::of(code)))
            && Check::of(code) != Check::Web
        {
            assert_eq!(a, c, "{code}");
        }
    }
}

#[test]
fn services_belong_to_their_area() {
    assert_eq!(Area::of_service("mysql"), Some(Area::Mysql));
    assert_eq!(Area::of_service("nginx"), Some(Area::Web));
    assert_eq!(Area::of_service("php-8.4"), Some(Area::Php));
    assert_eq!(Area::of_service("share-blog"), Some(Area::Share));
    assert_eq!(Area::of_service("dns"), None);
    for a in Area::ALL {
        assert_eq!(Area::parse(a.key()), Some(a));
        for &t in a.tools() {
            assert_eq!(Area::of_tool(t), a);
        }
    }
}

#[test]
fn what_keeps_an_area_on() {
    let t = TestDir::new("features-blockers");
    let l = t.layout();
    let mut s = AppSettings::default();
    assert!(blockers(&l, &s, Area::Mysql, &[]).is_empty());

    let running = vec!["mysql".to_string(), "php-8.4".to_string()];
    assert_eq!(
        blockers(&l, &s, Area::Mysql, &running),
        [Blocker::Running {
            service: "mysql".into()
        }]
    );
    assert_eq!(
        blockers(&l, &s, Area::Php, &running),
        [Blocker::Running {
            service: "php-8.4".into()
        }]
    );

    s.services.nginx.autostart = true;
    assert_eq!(
        blockers(&l, &s, Area::Web, &[]),
        [Blocker::Autostart {
            service: "nginx".into()
        }]
    );

    std::fs::create_dir_all(l.www_dir().join(r"blog\public")).unwrap();
    let b = blockers(&l, &s, Area::Php, &[]);
    assert_eq!(b, [Blocker::Sites { count: 1 }], "{b:?}");
    assert!(blockers(&l, &s, Area::Java, &running).is_empty());
}

#[test]
fn a_map_written_before_the_clis_turns_them_on() {
    let t = TestDir::new("features-clis");
    let l = t.layout();
    let mut s = load(&l).unwrap();
    for a in Area::ALL.into_iter().filter(|&a| a != Area::Clis) {
        s.features.insert(a.key().to_string(), false);
    }
    assert!(settle(&l, &mut s));
    assert_eq!(s.features.get("clis"), Some(&true));
    assert!(Areas::from_settings(&s).is_on(Area::Clis));
    assert_eq!(Area::of_finding("cli-modified"), Some(Area::Clis));
}

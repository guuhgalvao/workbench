use super::*;
use crate::testing::TestDir;

fn php_of(line: &str, version: &str) -> SitePhp {
    let (a, b) = parse_line(line).unwrap();
    SitePhp {
        line: line.into(),
        major: a,
        minor: b,
        version: version.into(),
        name: format!("php-{version}-nts-Win32-vs17-x64"),
        dir: PathBuf::from(format!(r"C:\w\bin\php\php-{version}-nts-Win32-vs17-x64")),
    }
}

pub(crate) fn choices() -> PhpChoices {
    let mut lines = BTreeMap::new();
    lines.insert("8.4".to_string(), php_of("8.4", "8.4.28"));
    lines.insert("8.5".to_string(), php_of("8.5", "8.5.13"));
    PhpChoices {
        active: Some(php_of("8.4", "8.4.28")),
        lines,
    }
}

#[test]
fn base64_follows_the_rfc() {
    // The test vectors of RFC 4648, section 10.
    for (plain, coded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(base64(plain.as_bytes()), coded, "{plain}");
    }
    assert_eq!(base64(&[0xfb, 0xff, 0xbf]), "+/+/");
}

#[test]
fn the_favicon_is_the_first_real_file() {
    let t = TestDir::new("sites-favicon");
    let root = t.path.join("public");
    fs::create_dir_all(&root).unwrap();
    // None, then the empty favicon.ico of a new Laravel project.
    assert_eq!(favicon(&root), None);
    fs::write(root.join("favicon.ico"), b"").unwrap();
    assert_eq!(favicon(&root), None);
    // A real one, then a better one, then a folder with a favicon name.
    fs::write(root.join("favicon.ico"), b"ico").unwrap();
    assert_eq!(favicon(&root), Some(("image/x-icon", b"ico".to_vec())));
    fs::write(root.join("favicon-32x32.png"), b"png").unwrap();
    assert_eq!(favicon(&root), Some(("image/png", b"png".to_vec())));
    fs::create_dir_all(root.join("favicon.svg")).unwrap();
    assert_eq!(favicon(&root).unwrap().0, "image/png");
    // Too large: skipped.
    let big = vec![0u8; FAVICON_MAX as usize + 1];
    fs::write(root.join("favicon.png"), &big).unwrap();
    assert_eq!(favicon(&root).unwrap().1, b"png");
    assert_eq!(
        favicon_data_url(&root).as_deref(),
        Some("data:image/png;base64,cG5n")
    );
}

#[test]
fn folders_become_sites_and_entries_adjust_them() {
    let t = TestDir::new("sites-resolve");
    let www = t.path.join("www");
    let other = t.path.join("other");
    fs::create_dir_all(www.join(r"app\public")).unwrap();
    fs::write(
        www.join(r"app\composer.json"),
        r#"{"require":{"php":"^8.5","laravel/framework":"^13"}}"#,
    )
    .unwrap();
    fs::create_dir_all(www.join("Docs")).unwrap();
    fs::create_dir_all(www.join("bad name")).unwrap();
    fs::create_dir_all(www.join("gone")).unwrap();
    fs::create_dir_all(www.join(".git")).unwrap();
    fs::create_dir_all(other.join("app")).unwrap();
    let elsewhere = t.path.join("elsewhere");
    fs::write(www.join("index.php"), "<?php").unwrap();
    let mut f = SitesFile {
        roots: vec![slashes(&www), slashes(&other)],
        ..SitesFile::default()
    };
    f.hidden.push("gone".into());
    f.sites.insert(
        "app".into(),
        SiteEntry {
            php: Some("8.5".into()),
            listen: vec![Listen {
                address: "127.0.0.1:8000".into(),
                https: false,
                default: true,
            }],
            localhost: Some(true),
            ..SiteEntry::default()
        },
    );
    f.sites.insert(
        "manual".into(),
        SiteEntry {
            root: Some(slashes(&elsewhere.join(r"emu\public"))),
            domains: Some(vec!["emu.test".into(), "docs.test".into()]),
            php: Some("7.4".into()),
            https: Some(false),
            ..SiteEntry::default()
        },
    );
    f.sites.insert("missing".into(), SiteEntry::default());
    // The `.localhost` alias is on by default; `false` takes it out.
    f.sites.insert(
        "docs".into(),
        SiteEntry {
            localhost: Some(false),
            ..SiteEntry::default()
        },
    );
    validate(&f).unwrap();
    let sites = resolve(&f, &choices());
    let names: Vec<&str> = sites.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["app", "docs", "manual", "bad name"]);

    let app = &sites[0];
    assert_eq!(app.kind, Kind::Auto);
    assert_eq!(app.root, www.join(r"app\public"), "public\\ detected");
    assert_eq!(app.domains, ["app.test", "app.localhost"]);
    assert_eq!(app.php.as_ref().unwrap().version, "8.5.13");
    assert_eq!(app.composer_php.as_deref(), Some("^8.5"));
    assert_eq!(app.listen.len(), 1);
    assert!(app.problems.is_empty());
    assert_eq!(app.url(), "https://app.test/");

    let docs = &sites[1];
    assert_eq!(docs.domains, ["docs.test"], "alias turned off");
    assert_eq!(docs.root, www.join("Docs"), "no public\\: the folder");
    assert_eq!(docs.php.as_ref().unwrap().version, "8.4.28", "active");

    let manual = &sites[2];
    assert_eq!(manual.kind, Kind::Manual);
    assert_eq!(manual.folder, elsewhere.join("emu"));
    assert_eq!(
        manual.domains,
        ["emu.test", "manual.localhost"],
        "docs.test belongs to docs; the alias comes by default"
    );
    assert!(manual.problems.contains(&Problem::RootMissing));
    assert!(
        manual
            .problems
            .contains(&Problem::PhpMissing { php: "7.4".into() })
    );
    assert!(manual.problems.contains(&Problem::DomainDuplicate {
        domain: "docs.test".into(),
        other: "docs".into()
    }));
    assert!(!manual.servable());
    assert_eq!(manual.url(), "http://emu.test/");
    assert_eq!(sites[3].problems, [Problem::BadName]);

    let lines: Vec<String> = php_lines(&sites).into_iter().map(|p| p.line).collect();
    assert_eq!(lines, ["8.4", "8.5"]);
    assert_eq!(hosts_names(&sites), ["app.test", "docs.test"]);
}

#[test]
fn validation_refuses_what_would_break_the_config() {
    let ok = |e: SiteEntry| {
        let mut f = SitesFile::default();
        f.sites.insert("x".into(), e);
        validate(&f)
    };
    assert!(ok(SiteEntry::default()).is_ok());
    for bad in [
        SiteEntry {
            domains: Some(vec!["x.com".into()]),
            ..SiteEntry::default()
        },
        SiteEntry {
            domains: Some(vec![]),
            ..SiteEntry::default()
        },
        SiteEntry {
            root: Some("C:/a\";/b".into()),
            ..SiteEntry::default()
        },
        SiteEntry {
            root: Some("relative/dir".into()),
            ..SiteEntry::default()
        },
        SiteEntry {
            php: Some("8".into()),
            ..SiteEntry::default()
        },
        SiteEntry {
            client_max_body_size: Some("50 M;".into()),
            ..SiteEntry::default()
        },
        SiteEntry {
            listen: vec![Listen {
                address: "0.0.0.0:8000".into(),
                https: false,
                default: false,
            }],
            ..SiteEntry::default()
        },
    ] {
        assert!(ok(bad.clone()).is_err(), "{bad:?}");
    }
    let mut f = SitesFile::default();
    f.sites.insert("Bad".into(), SiteEntry::default());
    assert!(validate(&f).is_err());
    assert!(valid_domain("store_exporter.test"));
    assert!(valid_domain("a.b.test"));
    assert!(valid_domain("x.localhost"));
    assert!(!valid_domain(".test"));
    assert!(!valid_domain("x..test"));
    assert!(valid_size("2G") && valid_size("1024") && !valid_size("M") && !valid_size("5MM"));
}

#[test]
fn imports_the_sites_of_laragon() {
    let t = TestDir::new("sites-laragon");
    let lar = t.path.join("laragon");
    let www = lar.join("www");
    fs::create_dir_all(www.join(r"acme-shop\public")).unwrap();
    fs::write(
        www.join(r"acme-shop\composer.json"),
        r#"{"require":{"php":"^8.3"}}"#,
    )
    .unwrap();
    fs::create_dir_all(www.join(r"clinic\public")).unwrap();
    fs::write(
        www.join(r"clinic\composer.json"),
        r#"{"require":{"php":"^8.5"}}"#,
    )
    .unwrap();
    fs::create_dir_all(www.join("portfolio")).unwrap();
    let se = lar.join(r"etc\nginx\sites-enabled");
    fs::create_dir_all(&se).unwrap();
    let w = slashes(&www);
    let auto = |name: &str, root: &str| {
        format!(
            "server {{\n    listen 80;\n    listen 443 ssl;\n    server_name {name}.test *.{name}.test;\n    root \"{root}\";\n    index index.php;\n}}\n# This file is auto-generated.\n"
        )
    };
    fs::write(
        se.join("00-default.conf"),
        format!("server {{\n    listen 80 default_server;\n    server_name localhost;\n    root \"{}\";\n}}\n", www.display()),
    )
    .unwrap();
    fs::write(
        se.join("auto.acme-shop.test.conf"),
        auto("acme-shop", &format!("{w}/acme-shop/public")),
    )
    .unwrap();
    fs::write(
        se.join("auto.clinic.test.conf"),
        auto("clinic", &format!("{w}/clinic/public")),
    )
    .unwrap();
    fs::write(
        se.join("auto.portfolio.test.conf"),
        auto("portfolio", &format!("{w}/portfolio")),
    )
    .unwrap();
    fs::write(
        se.join("emulator.arm.conf"),
        format!("# bridge\nserver {{\n    listen 127.0.0.1:8000;\n    server_name _;\n    root \"{w}/acme-shop/public\";\n}}\n"),
    )
    .unwrap();
    fs::write(
        se.join("other.conf"),
        "server {\n    listen 0.0.0.0:9999;\n    root \"C:/elsewhere\";\n}\n",
    )
    .unwrap();

    let f = SitesFile::default();
    let i = import_laragon(&lar, &f, &tests::choices()).unwrap();
    assert_eq!(i.file.roots, std::slice::from_ref(&w));
    assert_eq!(i.found.len(), 3);
    let acme = &i.file.sites["acme-shop"];
    assert_eq!(
        acme.listen,
        [Listen {
            address: "127.0.0.1:8000".into(),
            https: false,
            default: true
        }]
    );
    assert_eq!(acme.php, None, "^8.3 fits the active 8.4");
    assert_eq!(i.file.sites["clinic"].php.as_deref(), Some("8.5"));
    assert!(!i.file.sites.contains_key("portfolio"));
    let notes = i.notes.join("\n");
    assert!(notes.contains("other.conf: root C:/elsewhere"), "{notes}");
    assert!(notes.contains("00-default.conf"), "{notes}");
    assert!(notes.contains("certificate of Laragon"), "{notes}");
    validate(&i.file).unwrap();
    // Importing again changes nothing.
    let again = import_laragon(&lar, &i.file, &tests::choices()).unwrap();
    assert_eq!(again.file, i.file);
}

#[test]
fn saves_with_a_backup_and_loads_the_default_root() {
    let t = TestDir::new("sites-save");
    let l = t.layout();
    let f = load(&l).unwrap();
    assert_eq!(f.roots, [slashes(&l.www_dir())]);
    assert!(!exists(&l));
    assert!(save(&l, &f).unwrap().is_none());
    let mut f2 = f.clone();
    f2.sites.insert(
        "a".into(),
        SiteEntry {
            php: Some("8.5".into()),
            ..SiteEntry::default()
        },
    );
    let b = save(&l, &f2).unwrap().unwrap();
    assert!(b.join("sites.json").is_file());
    assert_eq!(load(&l).unwrap(), f2);
    let text = fs::read_to_string(l.sites_path()).unwrap();
    assert!(text.contains("\"php\": \"8.5\""), "{text}");
    assert!(!text.contains("hidden"), "empty lists are not written");
}

#[test]
fn composer_constraints_become_ranges() {
    let v = |s| Version::parse(s).unwrap();
    let r = composer_range("^8.2").unwrap();
    assert!(r.test(&v("8.4.28")) && !r.test(&v("9.0.0")) && !r.test(&v("8.1.0")));
    let r = composer_range("^7.4|^8.0").unwrap();
    assert!(r.test(&v("7.4.33")) && r.test(&v("8.4.28")));
    let r = composer_range("^8.5").unwrap();
    assert!(!r.test(&v("8.4.28")) && r.test(&v("8.5.13")));
    let r = composer_range(">=8.1").unwrap();
    assert!(r.test(&v("8.5.13")));
    assert!(composer_range("8.2.*").unwrap().test(&v("8.2.36")));
}

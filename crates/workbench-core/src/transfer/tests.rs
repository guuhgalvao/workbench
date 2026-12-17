use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::*;
use crate::appsettings;
use crate::error::{Error, Result};
use crate::install::download::{DirFetcher, FolderTrash, Trash};
use crate::layout::Layout;
use crate::platform::env::ValueKind;
use crate::setup::Item;
use crate::testing::{CATALOG_FIXTURES, TestDir, TestKey, fake_build, install_profile};
use crate::web::sites::{self, SiteEntry};

const BUILD: &str = "php-8.3.36-1-nts-Win32-vs16-x64";

fn fetcher() -> DirFetcher {
    DirFetcher {
        dir: PathBuf::from(CATALOG_FIXTURES),
    }
}

/// Stands for the installs, which need the network and real executables.
struct Fake<'a> {
    layout: &'a Layout,
    trash: FolderTrash,
    done: RefCell<Vec<String>>,
    /// The install of this item fails (a download the network broke).
    fail: Option<Item>,
}

impl<'a> Fake<'a> {
    fn new(t: &TestDir, layout: &'a Layout) -> Self {
        Fake {
            layout,
            trash: FolderTrash {
                dir: t.path.join("trash"),
            },
            done: RefCell::default(),
            fail: None,
        }
    }
}

impl ImportHost for Fake<'_> {
    fn prepare(&self) -> Result<()> {
        crate::root::ensure_structure(self.layout)?;
        Ok(())
    }

    fn databases(&self, items: &[Item]) -> Result<()> {
        let keys: Vec<&str> = items.iter().map(|i| i.key()).collect();
        self.done
            .borrow_mut()
            .push(format!("databases {}", keys.join(",")));
        Ok(())
    }

    fn install(&self, item: Item, name: &str) -> Result<()> {
        if self.fail == Some(item) {
            return Err(Error::Network {
                url: "https://example.test".into(),
                message: "error sending request".into(),
            });
        }
        self.done
            .borrow_mut()
            .push(format!("install {} {name}", item.key()));
        if item == Item::Php {
            fake_build(self.layout, name, None);
        }
        Ok(())
    }

    fn activate(&self, item: Item, name: &str) -> Result<()> {
        self.done
            .borrow_mut()
            .push(format!("activate {} {name}", item.key()));
        Ok(())
    }

    fn integrate(&self) -> Result<()> {
        self.done.borrow_mut().push("integrate".into());
        Ok(())
    }

    fn autostart(&self) -> Result<()> {
        self.done.borrow_mut().push("autostart".into());
        Ok(())
    }

    fn trash(&self) -> &dyn Trash {
        &self.trash
    }
}

/// A configured root: a PHP, a changed profile, sites and settings.
fn source(t: &TestDir) -> Layout {
    let l = t.layout();
    install_profile(&l);
    fake_build(&l, BUILD, None);
    let mut s = appsettings::load(&l).unwrap();
    s.language = "en".into();
    s.services.mysql.port = 3307;
    s.cleanup.idle_days = 60;
    s.cleanup.roots = vec![l.root.join("apps").display().to_string()];
    appsettings::save(&l, &s).unwrap();
    let mut f = sites::load(&l).unwrap();
    f.sites.insert(
        "shop".into(),
        SiteEntry {
            root: Some(format!("{}/www/shop/public", sites::slashes(&l.root))),
            php: Some("8.3".into()),
            domains: Some(vec!["shop.test".into()]),
            ..SiteEntry::default()
        },
    );
    f.hidden.push("old".into());
    sites::save(&l, &f).unwrap();
    let o = crate::php::overrides::plan_change(&l, BUILD, |o| {
        o.settings.insert("memory_limit", "1G");
        o.extensions.insert("intl".into(), false);
    })
    .unwrap()
    .unwrap();
    crate::php::overrides::apply_change(
        &o,
        &FolderTrash {
            dir: t.path.join("x"),
        },
        &l.backup_dir(),
    )
    .unwrap();
    l
}

fn doc_of(l: &Layout) -> Document {
    export(l, Integration::default(), "0.0.0", "2026-12-11T10:00:00Z").unwrap()
}

fn all() -> Choices {
    Choices::default()
}

/// Every file of a folder and its bytes.
fn snapshot(l: &Layout) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push((p.clone(), fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&l.root, &mut out);
    out.sort();
    out
}

#[test]
fn the_shipped_profile_travels_whole() {
    let t = TestDir::new("transfer-shipped");
    let l = t.layout();
    install_profile(&l);
    let d = doc_of(&l);
    assert!(
        !d.left_out.iter().any(|x| x.kind == "profile-setting"),
        "{:?}",
        d.left_out
    );
    parse(to_text(&d).as_bytes()).unwrap();
}

#[test]
fn export_import_export_gives_the_same_file() {
    let a = TestDir::new("transfer-a");
    let from = source(&a);
    let first = doc_of(&from);
    let text = to_text(&first);
    assert!(text.contains("{root}/www/shop/public"), "{text}");
    assert!(!text.contains(&sites::slashes(&from.root)), "{text}");

    let b = TestDir::new("transfer-b");
    let to = b.layout();
    let (doc, notes) = parse(text.as_bytes()).unwrap();
    let plan = plan_import(&to, &doc, notes, &all(), &Here::default(), &fetcher()).unwrap();
    assert!(plan.fresh);
    assert!(plan.conflicts.is_empty(), "{:?}", plan.conflicts);
    assert_eq!(plan.tools.len(), 1);
    assert_eq!(plan.tools[0].name.as_deref(), Some(BUILD));
    assert!(plan.tools[0].activate == first.tools["php"].active.is_some());
    let host = Fake::new(&b, &to);
    let out = apply_import(&to, &plan, &host).unwrap();
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    assert!(plan.effects.web);
    assert_eq!(host.done.borrow()[0], format!("install php {BUILD}"));

    let mut second = doc_of(&to);
    second.exported_at = first.exported_at.clone();
    assert_eq!(to_text(&second), text);

    // Importing again changes nothing.
    let plan = plan_import(&to, &doc, Vec::new(), &all(), &Here::default(), &fetcher()).unwrap();
    assert!(plan.files.is_empty(), "{:?}", plan.files);
    assert!(plan.overrides.is_empty());
    assert!(plan.conflicts.is_empty(), "{:?}", plan.conflicts);
    assert!(plan.is_noop());
}

#[test]
fn a_configured_root_keeps_what_it_has_unless_asked() {
    let a = TestDir::new("transfer-keep-a");
    let doc = doc_of(&source(&a));

    let b = TestDir::new("transfer-keep-b");
    let to = b.layout();
    install_profile(&to);
    let mut s = appsettings::load(&to).unwrap();
    s.services.mysql.port = 3310;
    appsettings::save(&to, &s).unwrap();
    let mut f = sites::load(&to).unwrap();
    f.sites.insert(
        "shop".into(),
        SiteEntry {
            https: Some(false),
            ..SiteEntry::default()
        },
    );
    f.sites.insert("mine".into(), SiteEntry::default());
    sites::save(&to, &f).unwrap();

    let choices = Choices {
        parts: [Part::Sites, Part::App].into(),
        replace: BTreeSet::new(),
    };
    let plan = plan_import(
        &to,
        &doc,
        Vec::new(),
        &choices,
        &Here::default(),
        &fetcher(),
    )
    .unwrap();
    assert!(!plan.fresh);
    let ids: Vec<&str> = plan.conflicts.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["site:shop", "setting:services.mysql.port"]);
    assert!(plan.tools.is_empty());
    let out = apply_import(&to, &plan, &Fake::new(&b, &to)).unwrap();
    let after = sites::load(&to).unwrap();
    assert_eq!(after.sites["shop"].https, Some(false));
    assert!(after.sites.contains_key("mine"), "nothing is removed");
    assert_eq!(appsettings::load(&to).unwrap().services.mysql.port, 3310);
    assert_eq!(appsettings::load(&to).unwrap().language, "en");
    let backup = out.backup_dir.unwrap();
    assert!(backup.join("sites.json").is_file());
    assert!(backup.join("settings.json").is_file());

    let choices = Choices {
        parts: [Part::Sites, Part::App].into(),
        replace: ["site:shop".into(), "setting:services.mysql.port".into()].into(),
    };
    let plan = plan_import(
        &to,
        &doc,
        Vec::new(),
        &choices,
        &Here::default(),
        &fetcher(),
    )
    .unwrap();
    apply_import(&to, &plan, &Fake::new(&b, &to)).unwrap();
    assert_eq!(sites::load(&to).unwrap().sites["shop"].https, None);
    assert_eq!(appsettings::load(&to).unwrap().services.mysql.port, 3307);
}

#[test]
fn a_file_changed_since_the_plan_is_refused() {
    let a = TestDir::new("transfer-changed-a");
    let doc = doc_of(&source(&a));
    let b = TestDir::new("transfer-changed-b");
    let to = b.layout();
    install_profile(&to);
    let plan = plan_import(&to, &doc, Vec::new(), &all(), &Here::default(), &fetcher()).unwrap();
    let mut s = appsettings::load(&to).unwrap();
    s.language = "pt-BR".into();
    appsettings::save(&to, &s).unwrap();
    let before = snapshot(&to);
    let e = apply_import(&to, &plan, &Fake::new(&b, &to)).unwrap_err();
    assert!(matches!(e, Error::FileChanged { .. }), "{e}");
    assert_eq!(snapshot(&to), before);
}

fn base() -> Value {
    json!({ "format": "workbench-settings", "version": 1 })
}

fn with(part: &str, value: Value) -> Value {
    let mut v = base();
    v[part] = value;
    v
}

fn profile(settings: Value) -> Value {
    with("php", json!({ "profile": { "settings": settings } }))
}

fn site(name: &str, entry: Value) -> Value {
    with("sites", json!({ "sites": { name: entry } }))
}

fn code_of(v: &Value) -> Option<&'static str> {
    match parse(v.to_string().as_bytes()) {
        Err(Error::Import { code, .. }) => Some(code),
        Err(e) => panic!("{e}"),
        Ok(_) => None,
    }
}

#[test]
fn hostile_files_are_refused() {
    assert_eq!(code_of(&base()), None);
    let cases = [
        (json!([1]), "import-not-settings"),
        (
            json!({ "format": "other", "version": 1 }),
            "import-not-settings",
        ),
        (
            json!({ "format": "workbench-settings" }),
            "import-not-settings",
        ),
        (
            json!({ "format": "workbench-settings", "version": 2 }),
            "import-newer",
        ),
        (
            with("tools", json!({ "php": { "versions": ["..\\..\\x"] } })),
            "import-bad-value",
        ),
        (
            with("tools", json!({ "node": { "active": "22/../.." } })),
            "import-bad-value",
        ),
        (
            profile(json!({ "auto_prepend_file": "x.php" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "Auto_Append_File": "x.php" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "extension": "evil.dll" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "ffi.enable": "1" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "assert.callback": "evil" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "xdebug.client_host": "10.0.0.9" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "date.timezone": "\\\\host\\share" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "session.name": "C:\\Windows\\x" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "x.y": "{root}/../x" })),
            "import-profile-refused",
        ),
        (
            profile(json!({ "memory_limit": "1G\nauto_prepend_file=x" })),
            "import-profile-refused",
        ),
        (
            with("php", json!({ "profile": { "extensions": ["..\\evil"] } })),
            "import-profile-refused",
        ),
        (
            with(
                "php",
                json!({ "overrides": { "8.3": { "settings": { "sendmail_path": "x" } } } }),
            ),
            "import-profile-refused",
        ),
        (
            with("php", json!({ "overrides": { "..": { "settings": {} } } })),
            "import-bad-value",
        ),
        (
            site("a", json!({ "domains": ["bank.com"] })),
            "import-bad-value",
        ),
        (
            site("a", json!({ "listen": [{ "address": "0.0.0.0:80" }] })),
            "import-bad-value",
        ),
        (site("nul", json!({})), "import-bad-value"),
        (site("../a", json!({})), "import-bad-value"),
        (
            site("a", json!({ "clientMaxBodySize": "1M; root C:/" })),
            "import-bad-value",
        ),
        (
            with("app", json!({ "dns": { "address": "8.8.8.8" } })),
            "import-bad-value",
        ),
        (
            with("app", json!({ "services": { "mysql": { "port": 22 } } })),
            "import-bad-value",
        ),
        (
            with("app", json!({ "language": "x\";alert(1);//" })),
            "import-bad-value",
        ),
        (
            with("app", json!({ "web": { "phpChildren": 5000 } })),
            "import-bad-value",
        ),
    ];
    for (file, code) in cases {
        assert_eq!(code_of(&file), Some(code), "{file}");
    }
    let many: serde_json::Map<String, Value> = (0..=MAX_SITES)
        .map(|n| (format!("s{n}"), json!({})))
        .collect();
    assert_eq!(
        code_of(&with("sites", json!({ "sites": many }))),
        Some("import-too-large")
    );
    let big = vec![b' '; MAX_BYTES + 1];
    assert!(matches!(
        parse(&big),
        Err(Error::Import {
            code: "import-too-large",
            ..
        })
    ));
}

/// What only the root that imports can see: nothing is written.
#[test]
fn hostile_values_found_when_planning_write_nothing() {
    let t = TestDir::new("transfer-hostile-plan");
    let l = t.layout();
    install_profile(&l);
    let before = snapshot(&l);
    for file in [
        with(
            "php",
            json!({ "profile": { "pecl": [{ "name": "evil", "version": "1.0.0" }] } }),
        ),
        with("app", json!({ "services": { "mysql": { "port": 5432 } } })),
    ] {
        let (doc, notes) = parse(file.to_string().as_bytes()).unwrap();
        let choices = Choices {
            parts: BTreeSet::new(),
            replace: ["setting:services.mysql.port".into()].into(),
        };
        let e = plan_import(&l, &doc, notes, &choices, &Here::default(), &fetcher()).unwrap_err();
        assert!(matches!(e, Error::Import { .. }), "{e}");
    }
    assert_eq!(snapshot(&l), before);
}

#[test]
fn folders_outside_the_root_and_unknown_keys_are_left_out() {
    let t = TestDir::new("transfer-outside");
    let l = t.layout();
    install_profile(&l);
    let mut file = with(
        "sites",
        json!({
            "roots": ["C:/Windows", "{root}/../..", "{root}/www2"],
            "sites": {
                "a": { "root": "C:/Users" },
                "b": { "root": "{root}/www/b", "surprise": 1 }
            }
        }),
    );
    file["extra"] = json!(true);
    file["app"] = json!({ "cleanup": { "roots": ["C:/", "{root}/apps"] } });
    let (doc, notes) = parse(file.to_string().as_bytes()).unwrap();
    let plan = plan_import(&l, &doc, notes, &all(), &Here::default(), &fetcher()).unwrap();
    let codes: Vec<(&str, &str)> = plan
        .notes
        .iter()
        .map(|n| (n.code, n.subject.as_str()))
        .collect();
    assert!(
        codes.contains(&("import-unknown-key", "extra")),
        "{codes:?}"
    );
    assert!(codes.contains(&("import-unknown-key", "sites.surprise")));
    assert!(codes.contains(&("import-path-outside", "C:/Windows")));
    assert!(codes.contains(&("import-path-outside", "{root}/../..")));
    assert!(codes.contains(&("import-path-outside", "a")));
    assert!(codes.contains(&("import-path-outside", "C:/")));
    apply_import(&l, &plan, &Fake::new(&t, &l)).unwrap();
    let f = sites::load(&l).unwrap();
    assert!(!f.sites.contains_key("a"));
    assert!(f.sites.contains_key("b"));
    assert!(
        f.roots
            .iter()
            .all(|r| r.starts_with(&sites::slashes(&l.root)))
    );
    assert_eq!(appsettings::load(&l).unwrap().cleanup.roots.len(), 1);
}

#[test]
fn a_version_that_left_the_catalog_becomes_the_newest_of_its_line() {
    let t = TestDir::new("transfer-version");
    let l = t.layout();
    install_profile(&l);
    let file = with(
        "tools",
        json!({ "php": { "versions": ["8.3.1", "5.6.0"], "active": "8.3.1" } }),
    );
    let (doc, notes) = parse(file.to_string().as_bytes()).unwrap();
    let plan = plan_import(&l, &doc, notes, &all(), &Here::default(), &fetcher()).unwrap();
    let codes: Vec<&str> = plan.notes.iter().map(|n| n.code).collect();
    assert!(codes.contains(&"import-version-replaced"), "{codes:?}");
    assert!(codes.contains(&"import-version-missing"), "{codes:?}");
    let php = &plan.tools[0];
    assert_eq!(php.action, Action::Install);
    assert_eq!(php.name.as_deref(), Some(BUILD));
    assert!(php.activate);
}

#[test]
fn nothing_secret_or_personal_is_exported() {
    let t = TestDir::new("transfer-bait");
    let l = source(&t);
    let secrets = l.data_dir().join("secrets");
    fs::create_dir_all(&secrets).unwrap();
    fs::write(secrets.join("postgres.dpapi"), "BAIT-PASSWORD").unwrap();
    fs::create_dir_all(l.root.join(r"data\composer")).unwrap();
    fs::write(l.root.join(r"data\composer\auth.json"), "BAIT-TOKEN").unwrap();
    fs::create_dir_all(l.root.join(r"etc\nginx\extra")).unwrap();
    fs::write(l.root.join(r"etc\nginx\extra\shop.conf"), "# BAIT-CONF").unwrap();
    let p = l.profile_path();
    let mut profile = crate::php::profile::load(&p).unwrap();
    profile.settings.insert("sendmail_from", "bait@example.com");
    profile
        .settings
        .insert("error_log", r"C:\Users\bait-user\php.log");
    fs::write(&p, crate::php::profile::to_text(&profile)).unwrap();
    let mut f = sites::load(&l).unwrap();
    f.roots.push("C:/Users/bait-user/sites".into());
    f.sites.insert(
        "outside".into(),
        SiteEntry {
            root: Some("C:/Users/bait-user/x".into()),
            ..SiteEntry::default()
        },
    );
    sites::save(&l, &f).unwrap();

    let d = doc_of(&l);
    let text = to_text(&d);
    for bait in ["BAIT", "bait", "outside\":", "C:/", "C:\\"] {
        assert!(!text.contains(bait), "{bait}: {text}");
    }
    let count = |k: &str| d.left_out.iter().find(|x| x.kind == k).map(|x| x.count);
    assert_eq!(count("profile-setting"), Some(2));
    assert_eq!(count("site-outside"), Some(1));
    assert_eq!(count("path-outside"), Some(1));
    assert_eq!(count("nginx-extra"), Some(1));
    assert_eq!(count("secrets"), Some(0));
    parse(text.as_bytes()).unwrap();

    let file = t.path.join("out.json");
    write_new(&file, &d).unwrap();
    assert!(write_new(&file, &d).is_err(), "never overwritten");
}

#[test]
fn paths_of_the_root_become_a_token_only_at_a_boundary() {
    let l = Layout::new(r"C:\workbench");
    assert_eq!(to_token(&l, r"c:\Workbench\www"), Some("{root}/www".into()));
    assert_eq!(to_token(&l, "C:/workbench"), Some("{root}".into()));
    assert_eq!(to_token(&l, "C:/workbench2/www"), None);
    assert_eq!(to_token(&l, "D:/x"), None);
    assert_eq!(
        from_token(&l, "{root}/www/a"),
        Some("C:/workbench/www/a".into())
    );
    for bad in [
        "{root}2/www",
        "{root}/../x",
        "{root}/a/..",
        "{root}//a",
        "{root}/a. ",
        "{root}/a\\b",
        "{root}/c:",
        "C:/x",
    ] {
        assert_eq!(from_token(&l, bad), None, "{bad}");
    }
}

#[test]
fn the_folders_of_the_workbench_are_never_served_or_cleaned() {
    let t = TestDir::new("transfer-protected");
    let l = t.layout();
    install_profile(&l);
    for folder in [
        "{root}",
        "{root}/etc/ssl",
        "{root}/Data/backup",
        "{root}/bin",
        "{root}/tmp",
    ] {
        assert!(protected(folder), "{folder}");
        let mut file = with(
            "sites",
            json!({ "roots": [folder], "sites": { "keys": { "root": folder } } }),
        );
        file["app"] = json!({ "cleanup": { "roots": [folder] } });
        let (doc, notes) = parse(file.to_string().as_bytes()).unwrap();
        let plan = plan_import(&l, &doc, notes, &all(), &Here::default(), &fetcher()).unwrap();
        assert!(plan.files.is_empty(), "{folder}: {:?}", plan.files);
        assert!(plan.notes.iter().any(|n| n.code == "import-path-outside"));
    }
    assert!(!protected("{root}/www/data"));
}

#[test]
fn what_the_import_would_refuse_is_not_exported() {
    let t = TestDir::new("transfer-hand-edited");
    let l = t.layout();
    install_profile(&l);
    let mut s = appsettings::load(&l).unwrap();
    s.language = "fr".into();
    s.web.php_children = 64;
    s.web.http_port = 8080;
    appsettings::save(&l, &s).unwrap();
    let d = doc_of(&l);
    assert!(!d.app.contains_key("language"));
    assert!(d.app["web"].get("phpChildren").is_none());
    assert_eq!(d.app["web"]["httpPort"], 8080);
    let count = d.left_out.iter().find(|x| x.kind == "app-setting");
    assert_eq!(count.map(|x| x.count), Some(2));
    parse(to_text(&d).as_bytes()).unwrap();
}

#[test]
fn integration_is_offered_only_where_it_is_missing() {
    let t = TestDir::new("transfer-integration");
    let l = t.layout();
    install_profile(&l);
    let file = with(
        "integration",
        json!({ "userPath": true, "autostart": true }),
    );
    let (doc, _) = parse(file.to_string().as_bytes()).unwrap();
    let plan = |here: Here| plan_import(&l, &doc, Vec::new(), &all(), &here, &fetcher()).unwrap();
    assert!(plan(Here::default()).integration.user_path);
    let done = plan(Here {
        integration: Integration {
            user_path: true,
            autostart: true,
            shell_hook: Vec::new(),
        },
        other_root: false,
    });
    assert!(done.is_noop());
    let other = plan(Here {
        other_root: true,
        ..Here::default()
    });
    assert!(other.is_noop());
    assert!(other.notes.iter().any(|n| n.code == "import-other-root"));
}

#[test]
fn a_new_mysql_port_goes_to_my_ini_and_asks_for_a_restart() {
    let t = TestDir::new("transfer-myini");
    let l = t.layout();
    install_profile(&l);
    fs::create_dir_all(l.mysql_ini().parent().unwrap()).unwrap();
    fs::write(l.mysql_ini(), crate::tools::mysql::my_ini(&l, 3306)).unwrap();
    let mut file = with("app", json!({ "services": { "mysql": { "port": 3399 } } }));
    file["app"]["web"] = json!({ "httpPort": 8080 });
    let (doc, notes) = parse(file.to_string().as_bytes()).unwrap();
    let choices = Choices {
        parts: BTreeSet::new(),
        replace: [
            "setting:services.mysql.port".into(),
            "setting:web.httpPort".into(),
        ]
        .into(),
    };
    let plan = plan_import(&l, &doc, notes, &choices, &Here::default(), &fetcher()).unwrap();
    assert!(plan.effects.web);
    assert_eq!(plan.effects.restart, ["mysql"]);
    apply_import(&l, &plan, &Fake::new(&t, &l)).unwrap();
    let ini = fs::read_to_string(l.mysql_ini()).unwrap();
    assert_eq!(crate::db::mysql_data::ini_port(&ini), Some(3399));
}

#[test]
fn the_adjustments_take_the_checks_of_the_profile() {
    let t = TestDir::new("transfer-override-checks");
    let l = t.layout();
    install_profile(&l);
    fake_build(&l, BUILD, None);
    for (key, value) in [
        ("sys_temp_dir", "x"),
        ("upload_tmp_dir", "N;{root}/../x"),
        ("open_basedir", "a;{root}/b"),
        ("sqlite3.extension_dir", "ext"),
    ] {
        let file = with(
            "php",
            json!({ "overrides": { "8.3": { "settings": { key: value } } } }),
        );
        let planned = parse(file.to_string().as_bytes()).and_then(|(doc, notes)| {
            plan_import(&l, &doc, notes, &all(), &Here::default(), &fetcher())
        });
        assert!(
            matches!(
                planned,
                Err(Error::Import {
                    code: "import-profile-refused",
                    ..
                })
            ),
            "{key}={value}: {planned:?}"
        );
    }
}

#[test]
fn the_profile_prevails_over_an_adjustment_of_this_pc() {
    let t = TestDir::new("transfer-prevails");
    let l = t.layout();
    install_profile(&l);
    fake_build(&l, BUILD, None);
    let o = crate::php::overrides::plan_change(&l, BUILD, |o| {
        o.settings.insert("memory_limit", "1G");
        o.settings.insert("max_execution_time", "900");
    })
    .unwrap()
    .unwrap();
    let trash = FolderTrash {
        dir: t.path.join("x"),
    };
    crate::php::overrides::apply_change(&o, &trash, &l.backup_dir()).unwrap();
    let file = with(
        "php",
        json!({
            "profile": { "settings": { "memory_limit": "768M" } },
            "overrides": { "8.3": { "settings": { "post_max_size": "64M" } } },
        }),
    );
    let (doc, notes) = parse(file.to_string().as_bytes()).unwrap();
    let choices = Choices {
        parts: BTreeSet::new(),
        replace: ["setting:memory_limit".into()].into(),
    };
    let plan = plan_import(&l, &doc, notes, &choices, &Here::default(), &fetcher()).unwrap();
    assert!(plan.notes.iter().any(|n| n.code == "import-php-ini"));
    apply_import(&l, &plan, &Fake::new(&t, &l)).unwrap();
    let o = fs::read_to_string(crate::php::overrides::path(&l, BUILD)).unwrap();
    assert!(!o.contains("memory_limit"), "{o}");
    assert!(o.contains("max_execution_time"), "{o}");
    assert!(o.contains("post_max_size"), "{o}");
}

#[test]
fn another_root_in_the_path_is_seen_even_behind_this_one() {
    let t = TestDir::new("transfer-here");
    let key = TestKey::new("transfer-here");
    let (a, b) = (t.path.join("a"), t.path.join("b"));
    for root in [&a, &b] {
        fs::create_dir_all(root.join(r"bin\wb")).unwrap();
        fs::write(root.join(r"bin\wb\wb.exe"), b"MZ").unwrap();
    }
    let l = Layout::new(b.clone());
    let wb = |p: &std::path::Path| p.join(r"bin\wb").display().to_string();
    let here = |path: String| {
        key.set_user_path(&path, ValueKind::ExpandSz);
        read_here(&l, &key.user(), &key.user()).other_root
    };
    assert!(here(format!("{};{}", wb(&a), wb(&b))));
    assert!(!here(wb(&b)));
    // A `Run` value of a root that is gone is not another root.
    let run = |exe: PathBuf| {
        crate::platform::env::write(
            &key.system(),
            "Workbench",
            &crate::platform::env::EnvValue {
                kind: ValueKind::Sz,
                raw: format!("\"{}\" --tray", exe.display()),
            },
        )
        .unwrap();
        read_here(&l, &key.user(), &key.system()).other_root
    };
    key.set_user_path(&wb(&b), ValueKind::ExpandSz);
    assert!(!run(t.path.join("gone").join("Workbench.exe")));
    fs::write(a.join("Workbench.exe"), b"MZ").unwrap();
    assert!(run(a.join("Workbench.exe")));
}

/// A plan that installs MySQL 8.4.7 and PostgreSQL 18.1.
fn servers_plan(l: &Layout) -> ImportPlan {
    let step = |item: Item, version: &str| ToolStep {
        item,
        asked: version.into(),
        version: Some(version.into()),
        name: Some(format!("{}-{version}", item.key())),
        action: Action::Install,
        activate: true,
    };
    let tools = vec![step(Item::Mysql, "8.4.7"), step(Item::Postgresql, "18.1")];
    ImportPlan {
        fresh: false,
        parts: BTreeSet::new(),
        databases: tools
            .iter()
            .filter(|t| !has_data(l, t))
            .map(|t| t.item)
            .collect(),
        tools,
        files: Vec::new(),
        overrides: Vec::new(),
        conflicts: Vec::new(),
        notes: Vec::new(),
        integration: Integration::default(),
        effects: Effects::default(),
    }
}

#[test]
fn an_import_makes_the_databases_of_the_servers_it_installed() {
    let t = TestDir::new("transfer-databases");
    let l = t.layout();
    let plan = servers_plan(&l);
    assert_eq!(plan.databases, [Item::Mysql, Item::Postgresql]);
    assert!(plan.needs_password());

    let host = Fake::new(&t, &l);
    let out = apply_import(&l, &plan, &host).unwrap();
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    assert_eq!(
        host.done.borrow().last().map(String::as_str),
        Some("databases mysql,postgresql"),
        "after the installs"
    );

    // A server whose download failed has no data to make.
    let host = Fake {
        fail: Some(Item::Postgresql),
        ..Fake::new(&t, &l)
    };
    let out = apply_import(&l, &plan, &host).unwrap();
    assert_eq!(out.failed.len(), 1);
    assert_eq!(
        host.done.borrow().last().map(String::as_str),
        Some("databases mysql")
    );

    // A data folder that is there is kept: nothing is asked.
    fs::create_dir_all(l.mysql_data_dir(crate::tools::mysql::SERIES)).unwrap();
    fs::create_dir_all(l.postgres_data_dir(18)).unwrap();
    let plan = servers_plan(&l);
    assert!(plan.databases.is_empty() && !plan.needs_password());
}

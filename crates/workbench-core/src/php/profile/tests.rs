use super::*;
use crate::php::discovery;
use crate::testing::{FAKE_INI, REPO_PROFILE, TestDir, fake_build};

/// Builtins as `php -n -m` reports them, per minor.
pub struct FakeProbe;
impl ModuleProbe for FakeProbe {
    fn builtins(&self, install: &PhpInstall) -> Result<Vec<String>> {
        let mut m: Vec<String> = ["core", "date", "standard", "json"]
            .map(String::from)
            .to_vec();
        let v = install.build.version;
        if v.cmp_minor(8, 0).is_le() {
            m.push("zip".into());
        }
        if v.cmp_minor(8, 5).is_ge() {
            m.push("zend opcache".into());
        }
        Ok(m)
    }
}

fn profile() -> Profile {
    parse(REPO_PROFILE).unwrap()
}

fn ini_for(layout: &Layout, dir: &Path) -> String {
    FAKE_INI
        .replace("\r\n", "\n")
        .replace("{root}", &layout.root.to_string_lossy().replace('\\', "/"))
        .replace("{versionDir}", &dir.to_string_lossy().replace('\\', "/"))
}

fn install(layout: &Layout, name: &str, edit: impl Fn(String) -> String) -> PhpInstall {
    let dir = layout.php_dir().join(name);
    let ini = edit(ini_for(layout, &dir));
    fake_build(layout, name, Some(&ini));
    discovery::discover(layout)
        .unwrap()
        .installs
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

#[test]
fn saving_the_repo_profile_gives_the_same_text() {
    let p = profile();
    assert_eq!(to_text(&p), REPO_PROFILE.replace("\r\n", "\n"));
    let keys: Vec<&String> = p.settings.keys().collect();
    assert_eq!(keys[0], "memory_limit");
    assert_eq!(
        p.zend_extensions[0].note.as_deref().map(|n| n.len() > 10),
        Some(true)
    );
    assert_eq!(p.root.as_deref(), Some("C:/workbench"));
}

#[test]
fn repo_profile_parses() {
    let p = profile();
    assert_eq!(p.schema_version, 1);
    assert_eq!(p.extensions.len(), 16);
    assert_eq!(p.pecl[0].name, "msgpack");
    assert_eq!(p.zend_extensions[0].built_in_from.as_deref(), Some("8.5"));
    assert_eq!(p.comment_out, ["sendmail_path"]);
}

#[test]
fn version_rules() {
    let v = crate::php::version::parse_dir_name("php-7.4.33-nts-Win32-vc15-x64")
        .unwrap()
        .version;
    assert!(version_rule_matches(&v, "<8.0"));
    assert!(version_rule_matches(&v, "<=7.4"));
    assert!(version_rule_matches(&v, "7.4"));
    assert!(!version_rule_matches(&v, ">=8.5"));
    assert!(!version_rule_matches(&v, "<8"));
}

#[test]
fn expected_applies_the_rules() {
    let t = TestDir::new("prof-exp");
    let l = t.layout();
    let p = profile();
    let i74 = install(&l, "php-7.4.33-nts-Win32-vc15-x64", |s| s);
    let e = expected_for(&p, &l, &i74);
    assert!(e.extensions.contains(&("gd".into(), "gd2".into())));
    assert!(e.extensions.contains(&("msgpack".into(), "msgpack".into())));
    assert_eq!(e.extensions.len(), 17);
    assert_eq!(e.zend, ["opcache"]);
    let ext_dir = &e.values["extension_dir"];
    assert!(
        ext_dir.ends_with("/bin/php/php-7.4.33-nts-Win32-vc15-x64/ext"),
        "{ext_dir}"
    );
    assert!(!ext_dir.contains('\\'));

    let i85 = install(&l, "php-8.5.12-1-nts-Win32-vs17-x64", |s| s);
    let e = expected_for(&p, &l, &i85);
    assert!(e.zend.is_empty());
    assert_eq!(e.zend_built_in, ["opcache"]);
}

#[test]
fn profile_ini_has_no_deviations() {
    let t = TestDir::new("prof-ok");
    let l = t.layout();
    let p = profile();
    let i = install(&l, "php-8.3.36-1-nts-Win32-vs16-x64", |s| s);
    assert_eq!(check_install(&p, &l, &i, &FakeProbe).unwrap(), []);

    // 7.4: gd2 instead of gd, zip compiled in (no extension=zip line).
    let i = install(&l, "php-7.4.33-nts-Win32-vc15-x64", |s| {
        s.replace("extension=gd\n", "extension=gd2\n")
            .replace("extension=zip\n", "")
    });
    assert_eq!(check_install(&p, &l, &i, &FakeProbe).unwrap(), []);

    // 8.5: OPcache compiled in, no zend_extension line.
    let i = install(&l, "php-8.5.12-1-nts-Win32-vs17-x64", |s| {
        s.replace("zend_extension=opcache\n", "")
    });
    assert_eq!(check_install(&p, &l, &i, &FakeProbe).unwrap(), []);
}

fn state(r: &BuildReport, name: &str) -> ExtensionState {
    r.extensions
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("{name}: {r:#?}"))
        .state
}

#[test]
fn build_report_per_extension() {
    let t = TestDir::new("prof-report");
    let l = t.layout();
    let p = profile();
    let i = install(&l, "php-8.3.36-1-nts-Win32-vs16-x64", |s| s);
    let r = build_report(&p, &l, &i, &FakeProbe).unwrap();
    assert!(r.ini_exists);
    assert!(r.in_profile(), "{r:#?}");
    // 16 regular + msgpack + opcache.
    assert_eq!(r.extensions.len(), 18);
    let msgpack = r.extensions.iter().find(|e| e.name == "msgpack").unwrap();
    assert_eq!(msgpack.kind, ExtensionKind::Pecl);
    assert_eq!(state(&r, "opcache"), ExtensionState::Enabled);

    // 7.4: gd is gd2; zip compiled in.
    let i = install(&l, "php-7.4.33-nts-Win32-vc15-x64", |s| {
        s.replace("extension=gd\n", "extension=gd2\n")
            .replace("extension=zip\n", "")
    });
    let r = build_report(&p, &l, &i, &FakeProbe).unwrap();
    let gd = r.extensions.iter().find(|e| e.name == "gd").unwrap();
    assert_eq!(gd.file, "gd2");
    assert_eq!(gd.state, ExtensionState::Enabled);
    assert_eq!(state(&r, "zip"), ExtensionState::BuiltIn);
    assert!(r.in_profile(), "{r:#?}");

    // 8.5 with a zend_extension line for the built-in OPcache, intl off,
    // another memory_limit and an extra extension.
    let i = install(&l, "php-8.5.12-1-nts-Win32-vs17-x64", |s| {
        s.replace("extension=intl\n", ";extension=intl\n")
            .replace("memory_limit = 2048M", "memory_limit = 128M")
            .replace(";extension=sockets", "extension=sockets")
    });
    let r = build_report(&p, &l, &i, &FakeProbe).unwrap();
    assert_eq!(state(&r, "opcache"), ExtensionState::BuiltInWithLine);
    assert_eq!(state(&r, "intl"), ExtensionState::Missing);
    assert_eq!(r.extra, ["sockets"]);
    assert_eq!(
        r.deviations,
        [Deviation::ValueDiffers {
            key: "memory_limit".into(),
            expected: "2048M".into(),
            found: Some("128M".into())
        }]
    );
    assert!(!r.in_profile());

    // No php.ini.
    std::fs::remove_file(i.ini()).unwrap();
    let r = build_report(&p, &l, &i, &FakeProbe).unwrap();
    assert!(!r.ini_exists);
    assert_eq!(r.deviations, [Deviation::IniMissing]);
    assert_eq!(state(&r, "intl"), ExtensionState::Missing);
}

#[test]
fn deviations_are_reported() {
    let t = TestDir::new("prof-dev");
    let l = t.layout();
    let p = profile();
    let i = install(&l, "php-8.4.27-1-nts-Win32-vs17-x64", |s| {
        s.replace("memory_limit = 2048M", "memory_limit = 512M")
            .replace("extension=intl\n", ";extension=intl\n")
            .replace("zend_extension=opcache\n", "")
            .replace(
                ";sendmail_path =",
                "sendmail_path = C:/laragon/bin/mailpit.exe",
            )
            .replace("date.timezone = America/Sao_Paulo\n", "")
            .replace(";extension=sockets", "extension=sockets")
            .replace(
                r#"error_log = ""#,
                r#"error_log = "C:/laragon/tmp/php_errors.log" ;"#,
            )
    });
    let d = check_install(&p, &l, &i, &FakeProbe).unwrap();
    let text: Vec<String> = d.iter().map(ToString::to_string).collect();
    assert!(
        d.contains(&Deviation::MissingExtension {
            name: "intl".into()
        }),
        "{text:?}"
    );
    assert!(d.contains(&Deviation::MissingZendExtension {
        name: "opcache".into()
    }));
    assert!(d.contains(&Deviation::ValueDiffers {
        key: "memory_limit".into(),
        expected: "2048M".into(),
        found: Some("512M".into())
    }));
    assert!(d.contains(&Deviation::ValueDiffers {
        key: "date.timezone".into(),
        expected: "America/Sao_Paulo".into(),
        found: None
    }));
    assert!(
        d.iter()
            .any(|x| matches!(x, Deviation::ValueDiffers { key, .. } if key == "error_log"))
    );
    assert!(d.contains(&Deviation::ShouldBeCommented {
        key: "sendmail_path".into(),
        value: "C:/laragon/bin/mailpit.exe".into()
    }));
    let extra = Deviation::ExtraExtension {
        name: "sockets".into(),
    };
    assert!(d.contains(&extra) && extra.is_info());
    assert_eq!(d.len(), 7, "{text:?}");
}

#[test]
fn opcache_line_on_85_and_missing_ini() {
    let t = TestDir::new("prof-85");
    let l = t.layout();
    let p = profile();
    let i = install(&l, "php-8.5.12-1-nts-Win32-vs17-x64", |s| s);
    assert_eq!(
        check_install(&p, &l, &i, &FakeProbe).unwrap(),
        [Deviation::BuiltInZendExtension {
            name: "opcache".into()
        }]
    );
    std::fs::remove_file(i.ini()).unwrap();
    assert_eq!(
        check_install(&p, &l, &i, &FakeProbe).unwrap(),
        [Deviation::IniMissing]
    );
}

#[test]
fn value_normalization() {
    assert_eq!(normalize_value("On"), "1");
    assert_eq!(normalize_value("off"), "");
    assert_eq!(normalize_value(r#""C:\workbench\tmp""#), "c:/workbench/tmp");
    assert_eq!(normalize_value("E_ALL"), "e_all");
    assert_eq!(
        parse_modules("[PHP Modules]\nCore\nZend OPcache\n\n[Zend Modules]\nZend OPcache\n"),
        ["core", "zend opcache", "zend opcache"]
    );
}

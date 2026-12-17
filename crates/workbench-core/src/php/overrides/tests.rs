use super::*;
use crate::install::download::FolderTrash;
use crate::php::discovery;
use crate::php::inigen;
use crate::testing::{REPO_PROFILE, TestDir, builtins_for, fake_build, template_for};

struct Probe;
impl ModuleProbe for Probe {
    fn builtins(&self, i: &PhpInstall) -> Result<Vec<String>> {
        Ok(builtins_for(&i.name))
    }
}

fn base() -> Profile {
    profile::parse(REPO_PROFILE).unwrap()
}

fn v(name: &str) -> PhpVersion {
    parse_dir_name(name).unwrap().version
}

/// A build whose php.ini is generated from the effective profile.
fn build(l: &Layout, name: &str, o: Option<&Override>) -> PhpInstall {
    let p = effective(&base(), o, &v(name));
    let dir = l.php_dir().join(name);
    let g = inigen::generate(&inigen::Input {
        profile: &p,
        layout: l,
        version: &v(name),
        version_dir: &dir,
        builtins: &builtins_for(name),
        ext_dlls: None,
        template: &template_for(name),
        date: "x",
    });
    fake_build(l, name, Some(&g.text));
    discovery::discover(l)
        .unwrap()
        .installs
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

#[test]
fn effective_profile() {
    let n74 = "php-7.4.33-nts-Win32-vc15-x64";
    let mut o = Override::new(n74);
    o.settings.insert("memory_limit", "512M");
    o.settings.insert("short_open_tag", "On");
    o.extensions.insert("gd2".into(), false);
    o.extensions.insert("msgpack".into(), false);
    o.extensions.insert("sockets".into(), true);
    o.extensions.insert("xdebug".into(), true);
    o.extensions.insert("curl".into(), true);
    let e = effective(&base(), Some(&o), &v(n74));
    assert_eq!(e.settings.get("memory_limit"), Some("512M"));
    assert_eq!(e.settings.get("short_open_tag"), Some("On"));
    assert!(!e.extensions.contains(&"gd".to_string()));
    assert!(e.pecl.is_empty());
    assert_eq!(e.extensions.last().map(String::as_str), Some("sockets"));
    assert_eq!(e.extensions.iter().filter(|x| *x == "curl").count(), 1);
    assert!(e.zend_extensions.iter().any(|z| z.name == "xdebug"));
    assert_eq!(effective(&base(), None, &v(n74)), base());
}

#[test]
fn generated_ini_follows_the_override() {
    let t = TestDir::new("ovr-gen");
    let l = t.layout();
    let name = "php-8.3.36-1-nts-Win32-vs16-x64";
    let mut o = Override::new(name);
    o.settings.insert("memory_limit", "512M");
    o.extensions.insert("sockets".into(), true);
    o.extensions.insert("xsl".into(), false);
    let i = build(&l, name, Some(&o));
    let text = fs::read_to_string(i.ini()).unwrap();
    assert!(text.contains("\nmemory_limit = 512M\n"));
    assert!(text.contains("\nextension=sockets\n"));
    assert!(text.contains("\n;extension=xsl\n"));
    // Against the effective profile: in profile. Against the base: not.
    let eff = effective(&base(), Some(&o), &i.build.version);
    assert_eq!(profile::check_install(&eff, &l, &i, &Probe).unwrap(), []);
    assert!(
        !profile::check_install(&base(), &l, &i, &Probe)
            .unwrap()
            .is_empty()
    );
    let d = deviations(&base(), &o);
    assert_eq!(d.len(), 3);
    assert!(d.iter().all(Deviation::is_info));
}

#[test]
fn changes_backup_carry_and_trash() {
    let t = TestDir::new("ovr-change");
    let l = t.layout();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let backup = t.path.join("backup");
    let name = "php-8.3.36-1-nts-Win32-vs16-x64";

    let c = plan_change(&l, name, |o| {
        o.settings.insert("memory_limit", "512M");
    })
    .unwrap()
    .unwrap();
    assert!(c.before.is_none() && !c.trashed);
    apply_change(&c, &trash, &backup).unwrap();
    assert_eq!(
        load(&l, name)
            .unwrap()
            .unwrap()
            .settings
            .get("memory_limit"),
        Some("512M")
    );
    assert!(
        plan_change(&l, name, |o| {
            o.settings.insert("memory_limit", "512M");
        })
        .unwrap()
        .is_none()
    );

    // Changed in between: refused.
    let c = plan_change(&l, name, |o| {
        o.settings.remove("memory_limit");
    })
    .unwrap()
    .unwrap();
    assert!(c.trashed);
    fs::write(path(&l, name), to_text(&Override::new(name))).unwrap();
    assert!(matches!(
        apply_change(&c, &trash, &backup),
        Err(Error::FileChanged { .. })
    ));

    // Emptied: to the Recycle Bin, with a backup.
    let c = plan_change(&l, name, |o| {
        o.settings.insert("x", "1");
    })
    .unwrap()
    .unwrap();
    apply_change(&c, &trash, &backup).unwrap();
    let c = plan_change(&l, name, |o| *o = Override::new(name))
        .unwrap()
        .unwrap();
    apply_change(&c, &trash, &backup).unwrap();
    assert!(!path(&l, name).exists());
    assert!(trash.dir.join(format!("{name}.json")).is_file());
    assert!(backup.join(format!(r"overrides\{name}.json")).is_file());

    // Carry to a new patch; orphans; trash of a removed build.
    let mut o = Override::new(name);
    o.extensions.insert("sockets".into(), true);
    download::write_replace(&path(&l, name), to_text(&o).as_bytes()).unwrap();
    let new = "php-8.3.37-nts-Win32-vs16-x64";
    assert!(carry(&l, name, new).unwrap());
    assert_eq!(load(&l, new).unwrap().unwrap().build, new);
    fake_build(&l, new, Some(""));
    let found = discovery::discover(&l).unwrap();
    assert_eq!(orphans(&l, &found), [path(&l, name)]);
    assert!(trash_for(&l, name, &trash).unwrap());
    assert!(!trash_for(&l, name, &trash).unwrap());
}

#[test]
fn the_profile_wins_over_the_items_it_changes() {
    let t = TestDir::new("ovr-wins");
    let l = t.layout();
    let old = base();
    let mut new = base();
    new.settings.insert("memory_limit", "1024M");
    new.extensions.retain(|e| e != "gd");
    new.extensions.push("sockets".into());
    let items = changed_items(&old, &new);
    assert_eq!(
        items,
        [
            Item::Setting("memory_limit".into()),
            Item::Extension("gd".into()),
            Item::Extension("sockets".into())
        ]
    );

    let a = "php-7.4.33-nts-Win32-vc15-x64";
    let b = "php-8.4.27-1-nts-Win32-vs17-x64";
    let mut oa = Override::new(a);
    oa.settings.insert("memory_limit", "512M");
    oa.settings.insert("max_input_vars", "9000");
    oa.extensions.insert("gd2".into(), false);
    download::write_replace(&path(&l, a), to_text(&oa).as_bytes()).unwrap();
    let mut ob = Override::new(b);
    ob.settings.insert("max_input_vars", "100");
    download::write_replace(&path(&l, b), to_text(&ob).as_bytes()).unwrap();

    let (changes, replaced) = plan_drop(&l, &[a.to_string(), b.to_string()], &items, &new).unwrap();
    assert_eq!(changes.len(), 1, "only the 7.4 override changes");
    assert_eq!(
        replaced,
        [
            Replaced {
                build: a.into(),
                item: Item::Setting("memory_limit".into()),
                value: "512M".into()
            },
            Replaced {
                build: a.into(),
                item: Item::Extension("gd2".into()),
                value: "off".into()
            }
        ]
    );
    let left = after_change(&changes[0]).unwrap().unwrap();
    assert_eq!(left.settings.get("max_input_vars"), Some("9000"));
    assert!(left.extensions.is_empty());
}

#[test]
fn migration_turns_differences_into_overrides() {
    let t = TestDir::new("ovr-migrate");
    let l = t.layout();
    crate::testing::install_profile(&l);
    let name = "php-8.3.36-1-nts-Win32-vs16-x64";
    let i = build(&l, name, None);
    for e in ["sockets", "curl", "xsl"] {
        fs::write(i.dir.join(format!(r"ext\php_{e}.dll")), b"").unwrap();
    }
    let ini = fs::read_to_string(i.ini()).unwrap();
    fs::write(
        i.ini(),
        ini.replace("memory_limit = 2048M", "memory_limit = 256M")
            .replace(";extension=sockets", "extension=sockets")
            .replace("\nextension=xsl\n", "\n;extension=xsl\n")
            .replace("\nextension=intl\n", "\n;extension=intl\n")
            .replace("\ndate.timezone = America/Sao_Paulo\n", "\n"),
    )
    .unwrap();
    build(&l, "php-8.4.27-1-nts-Win32-vs17-x64", None);

    let plan = plan_migration(&l, &Probe).unwrap();
    assert_eq!(plan.len(), 1, "the 8.4 build is in profile");
    let m = &plan[0];
    assert_eq!(
        m.settings,
        [("memory_limit".to_string(), "256M".to_string())]
    );
    assert!(m.extensions.contains(&("xsl".to_string(), false)));
    assert!(m.extensions.contains(&("sockets".to_string(), true)));
    assert!(m.skipped.contains(&Deviation::MissingExtension {
        name: "intl".into()
    }));
    assert!(m.skipped.iter().any(
        |d| matches!(d, Deviation::ValueDiffers { key, found: None, .. } if key == "date.timezone")
    ));
    let before = fs::read_to_string(i.ini()).unwrap();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    apply_migration(&l, &trash, &plan).unwrap().unwrap();
    assert_eq!(
        fs::read_to_string(i.ini()).unwrap(),
        before,
        "php.ini untouched"
    );
    let o = load(&l, name).unwrap().unwrap();
    assert_eq!(o.settings.get("memory_limit"), Some("256M"));
    assert_eq!(o.extensions.get("sockets"), Some(&true));
    // Migrated: only what cannot be an override is left.
    let again = plan_migration(&l, &Probe).unwrap();
    assert_eq!(again.len(), 1);
    assert!(again[0].change.is_none());
    assert!(again[0].settings.is_empty() && again[0].extensions.is_empty());
}

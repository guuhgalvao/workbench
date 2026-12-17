use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::php::catalog::{self, Refresh};
use crate::php::install::{Installer, install, plan_install};
use crate::php::overrides::Override;
use crate::testing::{FakePhp, REPO_PROFILE, TestDir, fake_catalog, install_profile};

struct Env {
    t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
    php: FakePhp,
}

impl Env {
    fn tools(&self) -> Tools<'_> {
        Tools {
            fetcher: &self.fetcher,
            trash: &self.trash,
            progress: &NoProgress,
        }
    }
    fn profile(&self) -> Profile {
        profile::load(&self.l.profile_path()).unwrap()
    }
    fn ini(&self, name: &str) -> String {
        fs::read_to_string(self.l.php_dir().join(name).join("php.ini")).unwrap()
    }
    fn write_override(&self, o: &Override) {
        download::write_replace(
            &overrides::path(&self.l, &o.build),
            overrides::to_text(o).as_bytes(),
        )
        .unwrap();
    }
}

const A: &str = "php-8.3.36-1-nts-Win32-vs16-x64";
const B: &str = "php-7.4.33-nts-Win32-vc15-x64";

/// A root with two builds installed from the fake catalog.
fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    install_profile(&l);
    let srv = t.path.join("server");
    fake_catalog(&srv, &[A, B], &[], &["8.3", "7.4"]);
    let e = Env {
        fetcher: DirFetcher { dir: srv },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        php: FakePhp::default(),
        l,
        t,
    };
    let c = catalog::load(&e.l, &e.fetcher, Refresh::Always).unwrap();
    let ins = Installer {
        layout: &e.l,
        tools: e.tools(),
        php: &e.php,
    };
    for v in ["8.3", "7.4"] {
        install(&ins, &plan_install(&e.l, &c, v).unwrap()).unwrap();
    }
    e
}

#[test]
fn draft_round_trip_and_extensions() {
    let base = profile::parse(REPO_PROFILE).unwrap();
    let d = draft_of(&base);
    assert_eq!(apply_draft(&base, &d), base);
    assert_eq!(d.extensions.len(), 18);

    let mut d2 = d.clone();
    d2.extensions.retain(|n| n != "msgpack" && n != "exif");
    d2.extensions.push("sockets".into());
    d2.extensions.push("xdebug".into());
    let p = apply_draft(&base, &d2);
    assert!(p.pecl.is_empty());
    assert!(!p.extensions.contains(&"exif".to_string()));
    assert_eq!(p.extensions.last().map(String::as_str), Some("sockets"));
    assert!(p.zend_extensions.iter().any(|z| z.name == "xdebug"));
    // A PECL can be put back only while the base has it.
    let mut d3 = draft_of(&p);
    d3.extensions.push("msgpack".into());
    assert!(
        apply_draft(&p, &d3)
            .extensions
            .contains(&"msgpack".to_string())
    );
}

#[test]
fn promote_an_override_item() {
    let base = profile::parse(REPO_PROFILE).unwrap();
    let v74 = crate::php::version::parse_dir_name(B).unwrap().version;
    let mut o = Override::new(B);
    o.settings.insert("memory_limit", "512M");
    o.extensions.insert("gd2".into(), false);
    o.extensions.insert("sockets".into(), true);
    let p = promoted(&base, &o, &v74, &Item::Setting("memory_limit".into())).unwrap();
    assert_eq!(p.settings.get("memory_limit"), Some("512M"));
    let p = promoted(&base, &o, &v74, &Item::Extension("gd2".into())).unwrap();
    assert!(!p.extensions.contains(&"gd".to_string()));
    let p = promoted(&base, &o, &v74, &Item::Extension("sockets".into())).unwrap();
    assert!(p.extensions.contains(&"sockets".to_string()));
    assert!(promoted(&base, &o, &v74, &Item::Setting("x".into())).is_none());
    assert_eq!(
        overrides::changed_items(&base, &p),
        [Item::Extension("sockets".into())]
    );
}

#[test]
fn validation() {
    let mut p = profile::parse(REPO_PROFILE).unwrap();
    assert_eq!(validate(&p, &[]), []);
    p.settings.insert("memory_limit", "lots");
    p.settings.insert("bad key", "1");
    p.settings.insert("error_log", "x");
    p.settings.insert("display_errors", "maybe");
    p.settings.insert("x.y", "a\nb");
    p.settings.insert("upload_tmp_dir_2", r"C:\temp");
    p.settings.insert("post_max_size", "8M");
    p.settings.insert("upload_max_filesize", "64M");
    let codes: Vec<(String, String)> = validate(&p, &["memory_limit".to_string()])
        .into_iter()
        .map(|i| (i.key, i.code))
        .collect();
    for want in [
        ("memory_limit", "bad-value"),
        ("bad key", "bad-key"),
        ("error_log", "managed-path"),
        ("display_errors", "bad-value"),
        ("x.y", "newline"),
        ("upload_tmp_dir_2", "absolute-path"),
        ("upload_tmp_dir_2", "unknown-key"),
        ("post_max_size", "post-smaller-than-upload"),
    ] {
        assert!(
            codes.contains(&(want.0.to_string(), want.1.to_string())),
            "{want:?} in {codes:?}"
        );
    }
    assert_eq!(size_bytes("2G"), Some(2 * 1024 * 1024 * 1024));
    assert_eq!(size_bytes("-1"), None);
}

#[test]
fn save_keeps_the_order_backs_up_and_refuses_changes() {
    let e = env("pe-save");
    let mut p = e.profile();
    p.settings.insert("memory_limit", "1024M");
    p.settings.insert("short_open_tag", "Off");
    let plan = plan_save(&e.l, p).unwrap();
    assert!(!plan.has_errors(), "{:?}", plan.issues);
    let diff = textdiff::to_text(&plan.hunks);
    assert!(
        diff.contains("-    \"memory_limit\": \"2048M\",\n+    \"memory_limit\": \"1024M\",\n"),
        "{diff}"
    );
    assert!(
        diff.contains("+    \"short_open_tag\": \"Off\"\n"),
        "{diff}"
    );
    assert_eq!(plan.pending_builds.len(), 2);
    let out = apply_save(&e.l, &e.trash, &plan).unwrap();
    assert_eq!(
        fs::read_to_string(out.backup_dir.join("profile.json")).unwrap(),
        REPO_PROFILE
    );
    let saved = e.profile();
    assert_eq!(
        saved.settings.keys().next().map(String::as_str),
        Some("memory_limit")
    );
    assert_eq!(saved.settings.get("short_open_tag"), Some("Off"));

    // Nothing changed: no-op plan.
    let plan = plan_save(&e.l, e.profile()).unwrap();
    assert!(plan.is_noop() && plan.changed.is_empty());

    // Changed after the plan: refused.
    let mut p = e.profile();
    p.settings.insert("memory_limit", "512M");
    let plan = plan_save(&e.l, p).unwrap();
    fs::write(e.l.profile_path(), REPO_PROFILE).unwrap();
    assert!(matches!(
        apply_save(&e.l, &e.trash, &plan),
        Err(Error::FileChanged { .. })
    ));

    // Errors: refused.
    let mut p = e.profile();
    p.settings.insert("memory_limit", "lots");
    let plan = plan_save(&e.l, p).unwrap();
    assert!(plan.has_errors());
    assert!(matches!(
        apply_save(&e.l, &e.trash, &plan),
        Err(Error::BadData { .. })
    ));
}

/// The acceptance criterion of phase 6: two builds, each with its own
/// override; `memory_limit` changes in the profile and "Save and apply
/// to all" updates both. The build with an override of `memory_limit`
/// gets the profile value (the profile wins); the one with an override
/// of another key keeps it.
#[test]
fn save_and_apply_to_all() {
    let e = env("pe-all");
    let mut oa = Override::new(A);
    oa.settings.insert("memory_limit", "512M");
    e.write_override(&oa);
    let mut ob = Override::new(B);
    ob.settings.insert("max_input_vars", "9000");
    ob.extensions.insert("sockets".into(), true);
    e.write_override(&ob);
    // Bring the php.ini files to their overrides first.
    for n in [A, B] {
        let i = discovery::discover(&e.l)
            .unwrap()
            .installs
            .into_iter()
            .find(|i| i.name == n)
            .unwrap();
        let edit = extensions::plan_apply_profile(&e.l, &e.tools(), &e.php, &i, true).unwrap();
        extensions::apply_edit(&e.l, &e.tools(), &e.php, &i, &edit).unwrap();
    }
    assert!(e.ini(A).contains("\nmemory_limit = 512M\n"));
    assert!(e.ini(B).contains("\nmax_input_vars = 9000\n"));
    let before_a = e.ini(A);
    let before_b = e.ini(B);

    let mut p = e.profile();
    p.settings.insert("memory_limit", "1024M");
    let plan = plan_apply_all(&e.l, &e.tools(), &e.php, p, true).unwrap();
    assert_eq!(
        plan.save.replaced,
        [Replaced {
            build: A.into(),
            item: Item::Setting("memory_limit".into()),
            value: "512M".into()
        }]
    );
    assert_eq!(plan.builds.len(), 2);
    for b in &plan.builds {
        let d = textdiff::to_text(&b.hunks);
        assert!(d.contains("+memory_limit = 1024M\n"), "{}: {d}", b.build);
        // The planned change is not a personalization that goes away.
        assert!(b.dropped.is_empty(), "{}: {:?}", b.build, b.dropped);
    }
    let out = apply_apply_all(&e.l, &e.tools(), &e.php, &plan).unwrap();
    for r in &out.builds {
        assert_eq!(r.error, None, "{}", r.build);
        let o = r.outcome.as_ref().unwrap();
        assert!(o.warnings.is_empty(), "{}: {:?}", r.build, o.warnings);
        assert!(o.bak_file.as_ref().unwrap().is_file());
    }
    assert!(e.ini(A).contains("\nmemory_limit = 1024M\n"));
    assert!(e.ini(B).contains("\nmemory_limit = 1024M\n"));
    assert!(e.ini(B).contains("\nmax_input_vars = 9000\n"));
    assert!(e.ini(B).contains("\nextension=sockets\n"));
    // The override of A had only memory_limit: it went to the Recycle Bin.
    assert!(overrides::load(&e.l, A).unwrap().is_none());
    assert!(e.trash.dir.join(format!("{A}.json")).is_file());
    assert!(overrides::load(&e.l, B).unwrap().is_some());
    // One backup folder: profile, the override of A and both php.ini.
    let d = &out.backup_dir;
    assert!(
        d.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-apply-all")
    );
    assert_eq!(
        fs::read_to_string(d.join("profile.json")).unwrap(),
        REPO_PROFILE
    );
    assert!(d.join(format!(r"overrides\{A}.json")).is_file());
    assert_eq!(
        fs::read_to_string(d.join(A).join("php.ini")).unwrap(),
        before_a
    );
    assert_eq!(
        fs::read_to_string(d.join(B).join("php.ini")).unwrap(),
        before_b
    );

    // Applying again without changes: nothing to do, the override stays.
    let plan = plan_apply_all(&e.l, &e.tools(), &e.php, e.profile(), true).unwrap();
    assert!(plan.save.is_noop());
    assert!(plan.builds.iter().all(IniEdit::is_noop));
    let out = apply_apply_all(&e.l, &e.tools(), &e.php, &plan).unwrap();
    assert!(out.builds.iter().all(|r| r.unchanged && r.error.is_none()));
}

#[test]
fn adding_and_removing_an_extension() {
    let e = env("pe-ext");
    // ffi is in 8.3 and 7.4 of the fake zips; remove the DLL from 7.4.
    let b_ext = e.l.php_dir().join(B).join(r"ext\php_ffi.dll");
    fs::rename(&b_ext, e.t.path.join("ffi.dll")).unwrap();
    let found = discovery::discover(&e.l).unwrap();
    let av = available_extensions(&e.profile(), &found);
    let ffi = av.iter().find(|a| a.name == "ffi").unwrap();
    assert!(!ffi.in_profile);
    assert_eq!(ffi.builds, [A.to_string()]);
    let gd = av.iter().find(|a| a.name == "gd").unwrap();
    assert_eq!(gd.builds.len(), 2, "gd2 on 7.4 is gd");

    let mut d = draft_of(&e.profile());
    d.extensions.push("ffi".into());
    let plan = plan_apply_all(
        &e.l,
        &e.tools(),
        &e.php,
        apply_draft(&e.profile(), &d),
        true,
    )
    .unwrap();
    let b = plan.builds.iter().find(|x| x.build == B).unwrap();
    assert!(b.not_applied.iter().any(|n| n.item == "extension=ffi"));
    apply_apply_all(&e.l, &e.tools(), &e.php, &plan).unwrap();
    assert!(e.ini(A).contains("\nextension=ffi\n"));
    assert!(!e.ini(B).contains("\nextension=ffi\n"));

    let mut d = draft_of(&e.profile());
    d.extensions.retain(|n| n != "ffi" && n != "xsl");
    let plan = plan_apply_all(
        &e.l,
        &e.tools(),
        &e.php,
        apply_draft(&e.profile(), &d),
        true,
    )
    .unwrap();
    apply_apply_all(&e.l, &e.tools(), &e.php, &plan).unwrap();
    assert!(!e.ini(A).contains("\nextension=ffi\n"));
    assert!(!e.ini(A).contains("\nextension=xsl\n"));
    assert!(!e.ini(B).contains("\nextension=xsl\n"));
}

use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::php::catalog::Refresh;
use crate::testing::{FakePhp, TestDir, fake_build, fake_catalog, install_profile};

struct Env {
    t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    install_profile(&l);
    let srv = t.path.join("server");
    fake_catalog(
        &srv,
        &[
            "php-8.3.36-1-nts-Win32-vs16-x64",
            "php-7.4.33-nts-Win32-vc15-x64",
            "php-8.5.12-1-nts-Win32-vs17-x64",
        ],
        &["php-8.3.35-nts-Win32-vs16-x64"],
        &["8.3", "7.4"],
    );
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    Env {
        fetcher: DirFetcher { dir: srv },
        l,
        t,
        trash,
    }
}

impl Env {
    fn catalog(&self) -> Catalog {
        catalog::load(&self.l, &self.fetcher, Refresh::Always).unwrap()
    }
    fn installer<'a>(&'a self, php: &'a FakePhp) -> Installer<'a> {
        Installer {
            layout: &self.l,
            tools: Tools {
                fetcher: &self.fetcher,
                trash: &self.trash,
                progress: &NoProgress,
            },
            php,
        }
    }
}

fn php_dir_names(l: &Layout) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(l.php_dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn installs_in_profile() {
    let e = env("inst-ok");
    fs::create_dir_all(e.l.cacert_path().parent().unwrap()).unwrap();
    fs::write(e.l.cacert_path(), b"pem").unwrap();
    let c = e.catalog();
    let plan = plan_install(&e.l, &c, "8.3").unwrap();
    assert!(!plan.zip_ready);
    assert_eq!(plan.pecl[0].name, "msgpack");
    assert_eq!(
        crate::tools::packages::owner(&e.l, &plan.zip),
        Some(("php", "php-8.3.36-1-nts-Win32-vs16-x64".into()))
    );
    let php = FakePhp::default();
    let out = install(&e.installer(&php), &plan).unwrap();
    assert!(out.downloaded);
    assert_eq!(out.checksum_source, "releases.json");
    assert_eq!(out.not_applied, []);
    assert_eq!(out.final_problem, None);
    assert!(out.modules.contains(&"msgpack".to_string()));
    assert!(out.modules.contains(&"zend opcache".to_string()));
    let dir = e.l.php_dir().join("php-8.3.36-1-nts-Win32-vs16-x64");
    assert!(dir.join("ext").join("php_msgpack.dll").is_file());
    let i = discovery::discover(&e.l).unwrap().installs.remove(0);
    let p = profile::load(&e.l.profile_path()).unwrap();
    let r = profile::build_report(&p, &e.l, &i, &RunnerProbe(&php)).unwrap();
    assert!(r.in_profile(), "{r:#?}");
    // Nothing left in staging, nothing in the trash.
    assert_eq!(fs::read_dir(e.l.staging_dir()).unwrap().count(), 0);
    assert!(!e.trash.dir.exists());
    // Already installed.
    assert!(matches!(
        plan_install(&e.l, &c, "8.3.36-1"),
        Err(Error::AlreadyInstalled { .. })
    ));
    // Recorded in the manifest; the PECL hash too (first download).
    let m = Manifest::load(&e.l).unwrap();
    assert_eq!(m.files.len(), 2);
    // The build's package went; the PECL one is read again later.
    assert!(!plan.zip.exists());
    assert!(
        crate::tools::packages::list(&e.l, "php").is_empty()
            && fs::read_dir(e.l.downloads_dir().join("pecl")).is_ok()
    );
}

#[test]
fn archived_build_uses_spdx_and_74_rules() {
    let e = env("inst-spdx");
    let c = e.catalog();
    let php = FakePhp::default();
    let out = install(
        &e.installer(&php),
        &plan_install(&e.l, &c, "8.3.35").unwrap(),
    )
    .unwrap();
    assert_eq!(out.checksum_source, "spdx");
    // No cacert.pem in this root: reported, not fatal.
    assert!(matches!(
        out.not_applied[..],
        [NotApplied {
            reason: Reason::CacertMissing { .. },
            ..
        }]
    ));

    let out = install(&e.installer(&php), &plan_install(&e.l, &c, "7.4").unwrap()).unwrap();
    let ini = fs::read_to_string(out.dir.join("php.ini")).unwrap();
    assert!(ini.contains("\nextension=gd2\n"));
    assert!(!ini.contains("extension=zip"));
}

#[test]
fn missing_pecl_build_is_reported() {
    let e = env("inst-nopecl");
    let c = e.catalog();
    let php = FakePhp::default();
    let out = install(&e.installer(&php), &plan_install(&e.l, &c, "8.5").unwrap()).unwrap();
    assert!(out.not_applied.iter().any(
        |n| n.item == "extension=msgpack" && matches!(n.reason, Reason::PeclUnavailable { .. })
    ));
    assert!(!out.dir.join("ext").join("php_msgpack.dll").exists());
    let ini = fs::read_to_string(out.dir.join("php.ini")).unwrap();
    assert!(!ini.contains("extension=msgpack"));
    assert!(!ini.contains("zend_extension=opcache"), "8.5: compiled in");
    assert_eq!(out.final_problem, None);
}

#[test]
fn failures_leave_bin_php_untouched() {
    let e = env("inst-fail");
    let c = e.catalog();
    let before = php_dir_names(&e.l);

    // A build whose php -v is not NTS.
    let php = FakePhp {
        not_nts: true,
        ..FakePhp::default()
    };
    let plan = plan_install(&e.l, &c, "8.3").unwrap();
    assert!(matches!(
        install(&e.installer(&php), &plan),
        Err(Error::BuildCheck { .. })
    ));
    assert_eq!(php_dir_names(&e.l), before);
    // The staging folder went to the trash; the zip stays for the next try.
    assert!(e.trash.dir.join("php-8.3.36-1-nts-Win32-vs16-x64").is_dir());
    assert!(plan.zip.is_file());

    // php -m with a startup warning.
    let php = FakePhp {
        startup_warning: true,
        ..FakePhp::default()
    };
    let plan = plan_install(&e.l, &c, "8.3").unwrap();
    assert!(plan.zip_ready);
    match install(&e.installer(&php), &plan) {
        Err(Error::BuildCheck { message, .. }) => {
            assert!(message.contains("Warning"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(php_dir_names(&e.l), before);

    // Network down during the download: nothing in bin\php, .part kept.
    let offline = DirFetcher {
        dir: e.t.path.join("nothing"),
    };
    let ins = Installer {
        layout: &e.l,
        tools: Tools {
            fetcher: &offline,
            trash: &e.trash,
            progress: &NoProgress,
        },
        php: &php,
    };
    let plan = plan_install(&e.l, &c, "8.3.35").unwrap();
    assert!(install(&ins, &plan).is_err());
    assert_eq!(php_dir_names(&e.l), before);
}

#[test]
fn existing_destination_and_lock_are_refused() {
    let e = env("inst-lock");
    let c = e.catalog();
    let php = FakePhp::default();
    let plan = plan_install(&e.l, &c, "8.3").unwrap();
    let lock = download::try_lock(
        &e.l.staging_dir()
            .join("php-8.3.36-1-nts-Win32-vs16-x64.lock"),
        "x",
    )
    .unwrap();
    assert!(matches!(
        install(&e.installer(&php), &plan),
        Err(Error::Busy { .. })
    ));
    drop(lock);
    fake_build(&e.l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    assert!(matches!(
        install(&e.installer(&php), &plan),
        Err(Error::AlreadyInstalled { .. })
    ));
}

#[test]
fn update_keeps_the_old_build_and_switches() {
    let e = env("inst-update");
    let c = e.catalog();
    let php = FakePhp::default();
    install(
        &e.installer(&php),
        &plan_install(&e.l, &c, "8.3.35").unwrap(),
    )
    .unwrap();
    php::use_version(&e.l, "8.3.35").unwrap();
    // A DLL the new build will not have, and a personalization.
    let old = e.l.php_dir().join("php-8.3.35-nts-Win32-vs16-x64");
    fs::write(old.join(r"ext\php_xdebug.dll"), b"").unwrap();
    let ini = fs::read_to_string(old.join("php.ini")).unwrap();
    fs::write(
        old.join("php.ini"),
        ini.replace("memory_limit = 2048M", "memory_limit = 512M"),
    )
    .unwrap();

    let from = discovery::discover(&e.l).unwrap().installs.remove(0);
    let plan = plan_update(&e.l, &c, &from, &RunnerProbe(&php))
        .unwrap()
        .unwrap();
    assert!(plan.active);
    assert_eq!(plan.install.release.name, "php-8.3.36-1-nts-Win32-vs16-x64");
    assert!(
        plan.not_carried
            .iter()
            .any(|d| matches!(d, Deviation::ValueDiffers { key, .. } if key == "memory_limit"))
    );

    // Removing the old build while keeping it active is refused up front.
    assert!(matches!(
        apply_update(
            &e.installer(&php),
            &plan,
            UpdateOptions {
                use_new: false,
                remove_old: true
            }
        ),
        Err(Error::ActiveBuild { .. })
    ));
    assert!(
        !e.l.php_dir()
            .join("php-8.3.36-1-nts-Win32-vs16-x64")
            .exists()
    );
    let out = apply_update(
        &e.installer(&php),
        &plan,
        UpdateOptions {
            use_new: true,
            remove_old: false,
        },
    )
    .unwrap();
    assert!(!out.old_removed && out.remove_problem.is_none());
    assert!(out.switched);
    assert_eq!(out.missing_dlls, ["php_xdebug.dll"]);
    assert!(old.is_dir(), "the old build stays");
    let found = discovery::discover(&e.l).unwrap();
    match php::active(&e.l, &found).unwrap() {
        php::Active::Build { install } => {
            assert_eq!(install.name, "php-8.3.36-1-nts-Win32-vs16-x64")
        }
        other => panic!("{other:?}"),
    }
    // Up to date now (the newest patch is installed).
    let from = found.resolve("8.3.35").unwrap();
    assert!(
        plan_update(&e.l, &c, from, &RunnerProbe(&php))
            .unwrap()
            .is_none()
    );
}

#[test]
fn update_sends_the_old_build_to_the_trash_by_default() {
    let e = env("inst-update-rm");
    let c = e.catalog();
    let php = FakePhp::default();
    install(
        &e.installer(&php),
        &plan_install(&e.l, &c, "8.3.35").unwrap(),
    )
    .unwrap();
    php::use_version(&e.l, "8.3.35").unwrap();
    let from = discovery::discover(&e.l).unwrap().installs.remove(0);
    // An override of the old build: it goes to the new one.
    let mut o = overrides::Override::new(&from.name);
    o.settings.insert("memory_limit", "512M");
    o.extensions.insert("sockets".into(), true);
    download::write_replace(
        &overrides::path(&e.l, &from.name),
        overrides::to_text(&o).as_bytes(),
    )
    .unwrap();
    let plan = plan_update(&e.l, &c, &from, &RunnerProbe(&php))
        .unwrap()
        .unwrap();
    assert_eq!(plan.install.carry_from.as_deref(), Some(from.name.as_str()));
    assert!(plan.extra_extensions.is_empty(), "sockets is an override");
    let out = apply_update(
        &e.installer(&php),
        &plan,
        UpdateOptions {
            use_new: true,
            remove_old: true,
        },
    )
    .unwrap();
    assert!(out.switched && out.old_removed, "{out:?}");
    assert_eq!(out.remove_problem, None);
    assert_eq!(
        php_dir_names(&e.l),
        ["current", "php-8.3.36-1-nts-Win32-vs16-x64"]
    );
    assert!(
        e.trash
            .dir
            .join("php-8.3.35-nts-Win32-vs16-x64")
            .join("php.exe")
            .is_file()
    );
    let new = "php-8.3.36-1-nts-Win32-vs16-x64";
    let ini = fs::read_to_string(e.l.php_dir().join(new).join("php.ini")).unwrap();
    assert!(ini.contains("\nmemory_limit = 512M\n"));
    assert!(ini.contains("\nextension=sockets\n"));
    assert_eq!(overrides::load(&e.l, new).unwrap().unwrap().build, new);
    assert!(!overrides::path(&e.l, &from.name).exists());
    assert!(e.trash.dir.join(format!("{}.json", from.name)).is_file());
}

#[test]
fn a_failed_removal_of_the_old_build_keeps_the_update() {
    struct Refuse;
    impl crate::install::download::Trash for Refuse {
        fn trash(&self, path: &Path) -> Result<()> {
            Err(Error::Trash {
                path: path.to_path_buf(),
                message: "in use".into(),
            })
        }
    }
    let e = env("inst-update-rmfail");
    let c = e.catalog();
    let php = FakePhp::default();
    install(
        &e.installer(&php),
        &plan_install(&e.l, &c, "8.3.35").unwrap(),
    )
    .unwrap();
    let from = discovery::discover(&e.l).unwrap().installs.remove(0);
    let plan = plan_update(&e.l, &c, &from, &RunnerProbe(&php))
        .unwrap()
        .unwrap();
    let ins = Installer {
        layout: &e.l,
        tools: Tools {
            fetcher: &e.fetcher,
            trash: &Refuse,
            progress: &NoProgress,
        },
        php: &php,
    };
    let out = apply_update(
        &ins,
        &plan,
        UpdateOptions {
            use_new: false,
            remove_old: true,
        },
    )
    .unwrap();
    assert!(!out.old_removed);
    assert!(out.remove_problem.unwrap().contains("in use"));
    assert_eq!(
        php_dir_names(&e.l),
        [
            "php-8.3.35-nts-Win32-vs16-x64",
            "php-8.3.36-1-nts-Win32-vs16-x64"
        ]
    );
}

use super::*;
use crate::install::download::FolderTrash;
use crate::testing::{TestDir, fake_build};

#[test]
fn refuses_the_active_build_and_trashes_the_others() {
    let t = TestDir::new("remove");
    let l = t.layout();
    let a = fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", Some("x"));
    fake_build(&l, "php-8.3.35-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.4.27-1-nts-Win32-vs17-x64", None);
    fs::write(a.join(r"ext\php_curl.dll"), vec![0u8; 1000]).unwrap();
    php::use_version(&l, "8.4").unwrap();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };

    assert!(matches!(
        plan_remove(&l, "8.4"),
        Err(Error::ActiveBuild { .. })
    ));
    assert!(matches!(
        plan_remove(&l, "8.3"),
        Err(Error::AmbiguousVersion { .. })
    ));
    assert!(matches!(
        plan_remove(&l, "8.1"),
        Err(Error::VersionNotFound { .. })
    ));

    let plan = plan_remove(&l, "8.3.36-1").unwrap();
    assert_eq!(plan.name, "php-8.3.36-1-nts-Win32-vs16-x64");
    assert_eq!((plan.bytes, plan.files), (1001, 4));
    assert!(!plan.only_build);
    let ovr = crate::php::overrides::path(&l, &plan.name);
    fs::create_dir_all(ovr.parent().unwrap()).unwrap();
    fs::write(&ovr, "{}").unwrap();
    apply_remove(&l, &plan, &trash).unwrap();
    assert!(!a.exists());
    assert!(trash.dir.join("php-8.3.36-1-nts-Win32-vs16-x64").is_dir());
    assert!(!ovr.exists(), "the override goes with the build");
    assert!(
        trash
            .dir
            .join("php-8.3.36-1-nts-Win32-vs16-x64.json")
            .is_file()
    );

    // The build became the active one between the plan and the apply.
    let plan = plan_remove(&l, "8.3.35").unwrap();
    php::use_version(&l, "8.3.35").unwrap();
    assert!(matches!(
        apply_remove(&l, &plan, &trash),
        Err(Error::ActiveBuild { .. })
    ));
    assert!(l.php_dir().join("php-8.3.35-nts-Win32-vs16-x64").is_dir());
}

#[test]
fn the_only_build_goes_with_current() {
    let t = TestDir::new("remove-only");
    let l = t.layout();
    let dir = fake_build(&l, "php-8.4.27-1-nts-Win32-vs17-x64", None);
    php::use_version(&l, "8.4").unwrap();
    fs::create_dir_all(crate::tools::Tool::Composer.current_link(&l)).unwrap();
    fs::write(
        crate::tools::Tool::Composer
            .current_link(&l)
            .join("composer.phar"),
        "x",
    )
    .unwrap();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };

    let plan = plan_remove(&l, "8.4").unwrap();
    assert!(plan.only_build && plan.needed_by_composer);
    apply_remove(&l, &plan, &trash).unwrap();
    assert!(!dir.exists());
    assert!(!junction::is_reparse_point(&l.current_link()));
}

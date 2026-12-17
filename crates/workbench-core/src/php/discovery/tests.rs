use super::*;
use crate::testing::{TestDir, fake_build};

#[test]
fn finds_nts_builds_newest_first_and_ignores_the_rest() {
    let t = TestDir::new("discover");
    let l = t.layout();
    fake_build(&l, "php-7.4.33-nts-Win32-vc15-x64", None);
    fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.5.12-1-nts-Win32-vs17-x64", None);
    fake_build(&l, "php-8.3.36-Win32-vs16-x64", None); // TS by name
    let ts = fake_build(&l, "php-8.2.35-1-nts-Win32-vs16-x64", None);
    fs::write(ts.join("php8ts.dll"), b"").unwrap(); // TS by DLL
    fs::create_dir_all(l.php_dir().join("php-8.4.27-1-nts-Win32-vs17-x64")).unwrap(); // no php.exe
    fs::create_dir_all(l.php_dir().join("notes")).unwrap();
    fs::write(l.php_dir().join("readme.txt"), b"").unwrap();
    junction::create(
        l.php_dir().join("php-7.4.33-nts-Win32-vc15-x64"),
        l.current_link(),
    )
    .unwrap();

    let d = discover(&l).unwrap();
    let names: Vec<&str> = d.installs.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "php-8.5.12-1-nts-Win32-vs17-x64",
            "php-8.3.36-1-nts-Win32-vs16-x64",
            "php-7.4.33-nts-Win32-vc15-x64"
        ]
    );
    assert!(
        d.installs
            .iter()
            .all(|i| i.check == BuildCheck::NoVersionResource)
    );
    let ignored: Vec<&str> = d.ignored.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        ignored,
        [
            "notes",
            "php-8.2.35-1-nts-Win32-vs16-x64",
            "php-8.3.36-Win32-vs16-x64",
            "php-8.4.27-1-nts-Win32-vs17-x64"
        ]
    );
}

#[test]
fn version_resource_mismatch_is_reported() {
    let t = TestDir::new("discover-ver");
    let l = t.layout();
    let dir = fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    // A real executable whose version is not 8.3.36.
    fs::copy(r"C:\Windows\System32\where.exe", dir.join("php.exe")).unwrap();
    let d = discover(&l).unwrap();
    assert!(matches!(
        d.installs[0].check,
        BuildCheck::VersionMismatch { .. }
    ));
}

#[test]
fn missing_php_dir_is_empty() {
    let t = TestDir::new("discover-none");
    let d = discover(&Layout::new(t.path.join("nothing"))).unwrap();
    assert!(d.installs.is_empty() && d.ignored.is_empty());
}

#[test]
fn resolve_queries() {
    let t = TestDir::new("resolve");
    let l = t.layout();
    fake_build(&l, "php-8.3.36-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.4.27-1-nts-Win32-vs17-x64", None);
    let d = discover(&l).unwrap();
    assert_eq!(
        d.resolve("8.3").unwrap().name,
        "php-8.3.36-1-nts-Win32-vs16-x64"
    );
    assert_eq!(
        d.resolve("8").unwrap().name,
        "php-8.4.27-1-nts-Win32-vs17-x64"
    );
    assert_eq!(
        d.resolve("PHP-8.3.36-NTS-Win32-vs16-x64").unwrap().name,
        "php-8.3.36-nts-Win32-vs16-x64"
    );
    assert_eq!(
        d.resolve("8.3.36-0").unwrap().name,
        "php-8.3.36-nts-Win32-vs16-x64"
    );
    match d.resolve("8.1") {
        Err(Error::VersionNotFound { available, .. }) => assert_eq!(available.len(), 3),
        other => panic!("{other:?}"),
    }
    let dir = l.php_dir().join("PHP-8.4.27-1-nts-Win32-vs17-x64");
    assert!(d.find_by_dir(&dir).is_some());
}

use super::*;
use crate::platform::junction::LinkState;
use crate::testing::{TestDir, fake_build};

#[test]
fn use_and_read_back() {
    let t = TestDir::new("php-use");
    let l = t.layout();
    fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.4.27-1-nts-Win32-vs17-x64", None);

    let d = discovery::discover(&l).unwrap();
    assert!(matches!(
        active(&l, &d).unwrap(),
        Active::Unknown {
            link: LinkState::Missing
        }
    ));

    let u = use_version(&l, "8.4").unwrap();
    assert!(u.switch.created);
    let u = use_version(&l, "8.3").unwrap();
    assert_eq!(u.install.name, "php-8.3.36-1-nts-Win32-vs16-x64");
    assert!(!u.switch.created);
    match active(&l, &d).unwrap() {
        Active::Build { install } => assert_eq!(install.build.version.minor_str(), "8.3"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        use_version(&l, "7.4"),
        Err(Error::VersionNotFound { .. })
    ));
}

#[test]
fn junction_to_an_unknown_folder() {
    let t = TestDir::new("php-unknown");
    let l = t.layout();
    let other = t.path.join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    ::junction::create(&other, l.current_link()).unwrap();
    let d = discovery::discover(&l).unwrap();
    assert!(matches!(
        active(&l, &d).unwrap(),
        Active::Unknown {
            link: LinkState::Junction(_)
        }
    ));
}

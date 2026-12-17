use super::*;

fn v(name: &str) -> BuildName {
    parse_dir_name(name).unwrap_or_else(|| panic!("{name} should parse"))
}

#[test]
fn parses_every_target_build() {
    let b = v("php-8.5.12-1-nts-Win32-vs17-x64");
    assert_eq!(b.version.to_string(), "8.5.12-1");
    assert!(b.nts && b.is_supported());
    assert_eq!(b.compiler, Compiler::Vs17);

    let b = v("php-7.4.33-nts-Win32-vc15-x64");
    assert_eq!(b.version.to_string(), "7.4.33");
    assert_eq!(b.version.rebuild, None);
    assert_eq!(b.compiler, Compiler::Vc15);

    for n in [
        "php-8.4.27-1-nts-Win32-vs17-x64",
        "php-8.3.36-1-nts-Win32-vs16-x64",
        "php-8.2.35-1-nts-Win32-vs16-x64",
        "php-8.0.30-nts-Win32-vs16-x64",
    ] {
        assert!(v(n).is_supported(), "{n}");
    }
}

#[test]
fn ts_and_x86_are_parsed_but_not_supported() {
    let ts = v("php-8.3.36-Win32-vs16-x64");
    assert!(!ts.nts && !ts.is_supported());
    let x86 = v("php-8.3.36-nts-Win32-vs16-x86");
    assert!(x86.nts && !x86.is_supported());
}

#[test]
fn rejects_other_names() {
    for n in [
        "current",
        "current.new",
        "php-8.3-nts-Win32-vs16-x64",
        "php-8.3.36-nts-Win32-vs15-x64",
        "php-8.3.36-1-nts-Win32-vs16-arm64",
        "php-8.3.36-1-nts-Win32-vs16-x64.zip",
    ] {
        assert!(parse_dir_name(n).is_none(), "{n}");
    }
}

#[test]
fn query_matching() {
    let b = v("php-8.3.36-1-nts-Win32-vs16-x64").version;
    for q in ["8", "8.3", "8.3.36", "8.3.36-1"] {
        assert!(b.matches(q), "{q}");
    }
    for q in ["8.4", "8.3.3", "8.3.36-2", "8.3-1", "x", "", "8.3.36.0"] {
        assert!(!b.matches(q), "{q}");
    }
    let plain = v("php-8.0.30-nts-Win32-vs16-x64").version;
    assert!(plain.matches("8.0.30"));
    assert!(plain.matches("8.0.30-0"));
    assert!(!plain.matches("8.0.30-1"));
}

#[test]
fn ordering_counts_the_rebuild() {
    let a = v("php-8.3.36-nts-Win32-vs16-x64").version;
    let b = v("php-8.3.36-1-nts-Win32-vs16-x64").version;
    let c = v("php-8.3.37-nts-Win32-vs16-x64").version;
    assert!(a < b && b < c);
    assert_eq!(b.cmp_minor(8, 0), Ordering::Greater);
    assert_eq!(b.minor_str(), "8.3");
    assert_eq!(b.release_str(), "8.3.36");
}

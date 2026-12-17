use super::*;

fn sums() -> String {
    let h = |c: char| c.to_string().repeat(64);
    [
        format!("{}  cpython-3.13.18+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz", h('a')),
        format!("{}  cpython-3.13.18+20261201-x86_64-pc-windows-msvc-install_only.tar.gz", h('b')),
        format!("{}  cpython-3.13.18+20261201-x86_64-pc-windows-msvc-freethreaded-install_only_stripped.tar.gz", h('c')),
        format!("{}  cpython-3.12.16+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz", h('D')),
        format!("{}  cpython-3.16.0a2+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz", h('e')),
        format!("{}  cpython-3.9.25+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz", h('f')),
        format!("{}  cpython-3.14.10+20261201-x86_64-unknown-linux-gnu-install_only_stripped.tar.gz", h('1')),
        format!("{}  cpython-3.14.10+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz", h('2')),
    ]
    .join("\n")
}

#[test]
fn reads_the_windows_builds_of_a_release() {
    let r = parse_sums(&sums(), "20261201");
    crate::testing::assert_package_owner(&r);
    let v: Vec<String> = r.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(v, ["3.14.10", "3.13.18", "3.12.16"]);
    assert_eq!(r[1].name, "python-3.13.18-win-x64");
    assert_eq!(r[1].sha256.as_deref(), Some("a".repeat(64).as_str()));
    assert_eq!(r[2].sha256.as_deref(), Some("d".repeat(64).as_str()));
    assert_eq!(r[1].date, "2026-12-01");
    assert_eq!(
        r[1].url,
        "https://github.com/astral-sh/python-build-standalone/releases/download/20261201/cpython-3.13.18%2B20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
    );
    assert_eq!(
        r[1].file,
        "20261201/cpython-3.13.18+20261201-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
    );
    assert!(parse_sums(&sums(), "20261124").is_empty(), "another tag");
}

#[test]
fn tags_are_dates_newest_first() {
    let t = parse_tags(r#"[{"name":"20261124"},{"name":"latest-release"},{"name":"20261201"}]"#)
        .unwrap();
    assert_eq!(t, ["20261201", "20261124"]);
    assert!(parse_tags("[]").is_err());
}

#[test]
fn globals_leave_pip_out() {
    let t = crate::testing::TestDir::new("py-globals");
    let sp = t.path.join(r"Lib\site-packages");
    for d in [
        "pip-25.0.1.dist-info",
        "requests-2.32.0.dist-info",
        "wheel-0.45.dist-info",
    ] {
        fs::create_dir_all(sp.join(d)).unwrap();
    }
    assert_eq!(globals(&t.path), ["requests"]);
}

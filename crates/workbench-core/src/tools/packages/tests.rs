use std::fs;
use std::path::PathBuf;

use super::*;
use crate::testing::TestDir;

fn put(l: &Layout, rel: &str) -> PathBuf {
    let p = l.downloads_dir().join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, "package").unwrap();
    p
}

#[test]
fn each_file_names_the_version_it_installs() {
    let t = TestDir::new("pk-owner");
    let l = t.layout();
    for (rel, key, name) in [
        (
            r"php\php-8.4.27-nts-Win32-vs17-x64.zip",
            "php",
            "php-8.4.27-nts-Win32-vs17-x64",
        ),
        (
            r"node\node-v24.1.0-win-x64.zip",
            "node",
            "node-v24.1.0-win-x64",
        ),
        (r"nginx\nginx-1.30.1.zip", "nginx", "nginx-1.30.1"),
        (
            r"postgresql\postgresql-18.7-2-windows-x64-binaries.zip",
            "postgresql",
            "postgresql-18.7-windows-x64",
        ),
        (
            r"python\20250212\cpython-3.13.2+20250212-x86_64-pc-windows-msvc-install_only_stripped.tar.gz",
            "python",
            "python-3.13.2-win-x64",
        ),
        (
            r"pnpm\12.0.0\pnpm-win32-x64.zip",
            "pnpm",
            "pnpm-12.0.0-win-x64",
        ),
        (r"yarn\4.19.0\cli-dist-4.19.0.tgz", "yarn", "yarn-4.19.0"),
        (
            r"composer\2.11.0\composer.phar",
            "composer",
            "composer-2.11.0",
        ),
        (
            r"cloudflared\2026.11.0\cloudflared-windows-amd64.exe",
            "cloudflared",
            "cloudflared-2026.11.0-win-x64",
        ),
        (
            r"mysql\8.4.9\mysql-8.4.9-winx64.zip",
            "mysql",
            "mysql-8.4.9-winx64",
        ),
        (
            r"java\25.0.5.1\OpenJDK25U-jdk_x64_windows_hotspot.zip",
            "java",
            "jdk-25.0.5.1-win-x64",
        ),
        (
            r"git\2.56.1.2\PortableGit-2.56.1.2-64-bit.7z.exe",
            "git",
            "git-2.56.1.2-win-x64",
        ),
    ] {
        assert_eq!(
            owner(&l, &l.downloads_dir().join(rel)),
            Some((key, name.to_string())),
            "{rel}"
        );
    }
    // Read again later, or not a program: of no version.
    for rel in [
        r"manifest.json",
        r"pecl\redis\6.2.0\php_redis-6.2.0-8.4-nts-vs17-x64.zip",
        r"postgis\postgis-bundle-pg18-3.6.0x64.zip",
        r"wordpress\wordpress-6.8.zip",
        r"catalog\node\index.json",
        r"node\node-v24.1.0-win-x64.zip.part",
        r"node\node-v24.1.0-win-x64.zip.bad-20261209",
    ] {
        assert_eq!(owner(&l, &l.downloads_dir().join(rel)), None, "{rel}");
    }
}

#[test]
fn delete_takes_the_packages_of_that_version_only() {
    let t = TestDir::new("pk-delete");
    let l = t.layout();
    let old = put(&l, r"pnpm\11.0.0\pnpm-win32-x64.zip");
    let new = put(&l, r"pnpm\12.0.0\pnpm-win32-x64.zip");
    assert_eq!(size(&l, "pnpm", "pnpm-11.0.0-win-x64"), 7);
    let gone = delete(&l, "pnpm", "pnpm-11.0.0-win-x64");
    assert_eq!(gone.len(), 1);
    assert!(!old.exists() && !old.parent().unwrap().exists());
    assert!(new.is_file() && l.downloads_dir().join("pnpm").is_dir());
    assert!(delete(&l, "pnpm", "pnpm-11.0.0-win-x64").is_empty());
}

#[test]
fn a_query_names_the_version_with_a_package() {
    let t = TestDir::new("pk-find");
    let l = t.layout();
    put(&l, r"node\node-v24.1.0-win-x64.zip");
    put(&l, r"node\node-v24.2.0-win-x64.zip");
    put(&l, r"php\php-8.4.27-nts-Win32-vs17-x64.zip");
    assert_eq!(
        find_name(&l, "node", "24.1.0").unwrap(),
        "node-v24.1.0-win-x64"
    );
    assert_eq!(
        find_name(&l, "php", "8.4").unwrap(),
        "php-8.4.27-nts-Win32-vs17-x64"
    );
    assert!(matches!(
        find_name(&l, "node", "24"),
        Err(Error::AmbiguousVersion { .. })
    ));
    assert!(find_name(&l, "node", "22").is_err());
}

#[test]
fn nothing_outside_data_downloads_is_deleted() {
    let t = TestDir::new("pk-outside");
    let l = t.layout();
    let outside = t.path.join("kept.zip");
    fs::write(&outside, "x").unwrap();
    assert!(!delete_file(&l, &outside));
    assert!(outside.is_file());
}

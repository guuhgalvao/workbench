use super::*;
use crate::install::download::{DirFetcher, ManifestEntry, update_manifest};
use crate::php::discovery;
use crate::testing::{CATALOG_FIXTURES, TestDir, fake_build};

fn fixtures() -> DirFetcher {
    DirFetcher {
        dir: PathBuf::from(CATALOG_FIXTURES),
    }
}

fn catalog(l: &Layout) -> Catalog {
    load(l, &fixtures(), Refresh::Always).unwrap()
}

fn names(c: &Catalog) -> Vec<&str> {
    c.releases.iter().map(|r| r.name.as_str()).collect()
}

#[test]
fn sizes() {
    assert_eq!(parse_size("32.6MB"), Some(34_183_577));
    assert_eq!(parse_size(" 32M"), Some(32 << 20));
    assert_eq!(parse_size("900K"), Some(900 << 10));
    assert_eq!(parse_size("-"), None);
}

#[test]
fn merges_releases_and_archives() {
    let t = TestDir::new("cat-merge");
    let l = t.layout();
    let c = catalog(&l);
    assert_eq!(
        names(&c),
        [
            "php-8.5.12-1-nts-Win32-vs17-x64",
            "php-8.5.12-nts-Win32-vs17-x64",
            "php-8.5.11-nts-Win32-vs17-x64",
            "php-8.3.36-1-nts-Win32-vs16-x64",
            "php-8.3.36-nts-Win32-vs16-x64",
            "php-8.3.35-nts-Win32-vs16-x64",
            "php-8.3.33-nts-Win32-vs16-x64",
            "php-8.1.34-nts-Win32-vs16-x64",
            "php-8.1.33-nts-Win32-vs16-x64",
            "php-7.4.33-nts-Win32-vc15-x64",
        ]
    );
    let r = &c.releases[3];
    assert!(r.latest);
    assert_eq!(r.url, format!("{RELEASES_BASE}{}", r.zip));
    assert_eq!(
        r.checksum,
        Checksum::Published {
            sha256: "1a097d52b7a68622cdc723073b61cc70caf79c941218ff65b2d8441dbc6b10d4".into()
        }
    );
    let r = &c.releases[5];
    assert!(!r.latest);
    assert_eq!(r.date.as_deref(), Some("2026-10-21"));
    assert_eq!(r.size, Some(32 << 20));
    assert!(matches!(&r.checksum, Checksum::Spdx { url } if url.starts_with(ARCHIVES_URL)));
    // 8.1.33: only in the archives, without SPDX.
    assert_eq!(c.releases[8].checksum, Checksum::None);
    assert!(!c.releases[8].installable());
    // 8.1.34: in releases.json (published) although the archives have no SPDX.
    assert!(c.releases[7].installable());
    assert!(c.fetched_at.is_some());
}

#[test]
fn spdx_checksum_is_read_and_cached() {
    let t = TestDir::new("cat-spdx");
    let l = t.layout();
    let c = catalog(&l);
    let r = c.find("8.3.35").unwrap();
    let (sha, source) = resolve_sha256(&l, &fixtures(), r).unwrap();
    assert_eq!(
        sha,
        "25a8e2ac9ff30f1d768d1447c09a600617fa6e6082729f6e95f008b59c91fe45"
    );
    assert_eq!(source, "spdx");
    assert!(
        l.catalog_dir()
            .join(r"spdx\php-8.3.35-nts-Win32-vs16-x64.zip.spdx.json")
            .is_file()
    );
    // Cached: works without the fetcher's file.
    let empty = DirFetcher {
        dir: t.path.join("none"),
    };
    assert_eq!(resolve_sha256(&l, &empty, r).unwrap().0, sha);
    // 8.3.36 (archives) has SPDX, but its file is not in the fixtures.
    let r = c.find("php-8.3.36-nts-Win32-vs16-x64").unwrap();
    assert!(matches!(
        resolve_sha256(&l, &fixtures(), r),
        Err(Error::Http { status: 404, .. })
    ));
    let r = c.find("php-8.1.33-nts-Win32-vs16-x64").unwrap();
    assert!(matches!(
        resolve_sha256(&l, &fixtures(), r),
        Err(Error::NoChecksum { .. })
    ));
}

#[test]
fn find_and_latest_patch() {
    let t = TestDir::new("cat-find");
    let l = t.layout();
    let c = catalog(&l);
    assert_eq!(
        c.find("8.3").unwrap().name,
        "php-8.3.36-1-nts-Win32-vs16-x64"
    );
    assert_eq!(
        c.find("8.3.36").unwrap().name,
        "php-8.3.36-1-nts-Win32-vs16-x64"
    );
    assert_eq!(
        c.find("8.3.36-0").unwrap().name,
        "php-8.3.36-nts-Win32-vs16-x64"
    );
    assert!(matches!(c.find("8.1.33"), Err(Error::NoChecksum { .. })));
    assert!(matches!(c.find("8.2"), Err(Error::NotInCatalog { .. })));
    let v = parse_dir_name("php-8.3.35-nts-Win32-vs16-x64")
        .unwrap()
        .version;
    assert_eq!(
        c.latest_patch(&v, Compiler::Vs16).unwrap().name,
        "php-8.3.36-1-nts-Win32-vs16-x64"
    );
    let v = parse_dir_name("php-8.3.36-1-nts-Win32-vs16-x64")
        .unwrap()
        .version;
    assert!(c.latest_patch(&v, Compiler::Vs16).is_none());
    assert!(c.latest_patch(&v, Compiler::Vs17).is_none());
}

#[test]
fn cache_is_used_offline() {
    let t = TestDir::new("cat-cache");
    let l = t.layout();
    assert!(
        load(&l, &fixtures(), Refresh::Never)
            .unwrap()
            .releases
            .is_empty()
    );
    let offline = DirFetcher {
        dir: t.path.join("none"),
    };
    assert!(
        load(&l, &offline, Refresh::Always).is_err(),
        "no cache, no network"
    );
    let first = catalog(&l);
    let c = load(&l, &offline, Refresh::Always).unwrap();
    assert_eq!(c.releases, first.releases);
    assert!(c.refresh_error.is_some());
    let c = load(&l, &offline, Refresh::IfOlder(Duration::from_secs(3600))).unwrap();
    assert!(c.refresh_error.is_none(), "fresh cache: no request");
}

#[test]
fn entry_states() {
    let t = TestDir::new("cat-entries");
    let l = t.layout();
    let c = catalog(&l);
    fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    fake_build(&l, "php-8.5.12-1-nts-Win32-vs17-x64", None);
    let r = c.find("8.3.35").unwrap();
    let zip = r.zip_path(&l);
    fs::create_dir_all(zip.parent().unwrap()).unwrap();
    fs::write(&zip, b"zip").unwrap();
    update_manifest(&l, |m| {
        m.files.insert(
            Manifest::key(&l, &zip),
            ManifestEntry {
                url: r.url.clone(),
                sha256: "0".repeat(64),
                size: 3,
                source: "spdx".into(),
                recorded_at: "x".into(),
            },
        );
    })
    .unwrap();
    let found = discovery::discover(&l).unwrap();
    let e = entries(&c, &l, &found, Some("php-8.5.12-1-nts-Win32-vs17-x64")).unwrap();
    let state = |n: &str| {
        e.iter()
            .find(|x| x.release.name == n)
            .unwrap()
            .state
            .clone()
    };
    assert_eq!(
        state("php-8.5.12-1-nts-Win32-vs17-x64"),
        EntryState::Installed { active: true }
    );
    assert_eq!(
        state("php-8.3.36-1-nts-Win32-vs16-x64"),
        EntryState::Installed { active: false }
    );
    assert_eq!(
        state("php-8.3.35-nts-Win32-vs16-x64"),
        EntryState::Downloaded
    );
    assert_eq!(
        state("php-8.3.33-nts-Win32-vs16-x64"),
        EntryState::Available
    );
    // Without a published SHA-256: not listed.
    assert!(
        !e.iter()
            .any(|x| x.release.name == "php-8.1.33-nts-Win32-vs16-x64")
    );
    assert!(e.iter().all(|x| x.release.installable()));
    let json = serde_json::to_value(&e[0]).unwrap();
    assert_eq!(json["state"], "installed");
    assert_eq!(json["active"], true);
    assert_eq!(json["checksum"]["kind"], "published");
    assert_eq!(json["version"], "8.5.12-1");
}

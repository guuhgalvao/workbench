use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress, Tools};
use crate::testing::{FakeTool, TestDir, fake_sqlite_server};
use crate::tools::{discover, install, load_catalog, packages, plan_install};

#[test]
fn the_product_data_gives_the_tools_zip_and_its_sha3() {
    let sha3 = "A".repeat(64);
    let page = format!(
        "<!--\nPRODUCT,VERSION,RELATIVE-URL,SIZE-IN-BYTES,SHA3-HASH\n\
         PRODUCT,3.55.0,2026/sqlite-tools-win-x64-3550000.zip,4676892,{sha3}\r\n\
         PRODUCT,3.55.0,2026/sqlite-tools-win-x86-3550000.zip,1,{sha3}\n\
         PRODUCT,3.55.0,2026/sqlite-dll-win-x64-3550000.zip,1,{sha3}\n -->"
    );
    let r = parse_page(&page).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].version.to_string(), "3.55.0");
    assert_eq!(r[0].name, "sqlite-3.55.0-win-x64");
    assert_eq!(r[0].size, Some(4_676_892));
    assert_eq!(r[0].file, "3.55.0/sqlite-tools-win-x64-3550000.zip");
    assert_eq!(
        r[0].url,
        "https://www.sqlite.org/2026/sqlite-tools-win-x64-3550000.zip"
    );
    assert_eq!(
        r[0].integrity.as_deref(),
        Some(format!("sha3-256-{}", "a".repeat(64)).as_str())
    );
    assert!(parse_page("<html></html>").is_err());
    // A branch release has a fourth number.
    assert_eq!(decode_version("3510201").unwrap().to_string(), "3.51.2.1");
}

#[test]
fn only_the_tools_zips_of_a_year_folder_are_downloads() {
    assert!(is_zip_url(
        "https://www.sqlite.org/2026/sqlite-tools-win-x64-3550000.zip"
    ));
    for bad in [
        "https://www.sqlite.org/2026/sqlite-tools-win-x86-3550000.zip",
        "https://www.sqlite.org/2026/x/sqlite-tools-win-x64-3550000.zip",
        "https://www.sqlite.org/20/sqlite-tools-win-x64-3550000.zip",
        "https://www.sqlite.org/2026/sqlite-tools-win-x64-355.zip",
        "https://sqlite.org/2026/sqlite-tools-win-x64-3550000.zip",
    ] {
        assert!(!is_zip_url(bad), "{bad}");
    }
}

struct Env {
    _t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
}

fn env(tag: &str, machine: u16) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    let server = t.path.join("server");
    std::fs::create_dir_all(&server).unwrap();
    fake_sqlite_server(&server, "3550000", "3.55.0", machine);
    Env {
        fetcher: DirFetcher { dir: server },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        l,
        _t: t,
    }
}

impl Env {
    fn installer(&self) -> ToolInstaller<'_> {
        ToolInstaller {
            layout: &self.l,
            tools: Tools {
                fetcher: &self.fetcher,
                trash: &self.trash,
                progress: &NoProgress,
            },
            runner: &FakeTool,
        }
    }
}

#[test]
fn installs_checks_the_sha3_and_deletes_the_package() {
    let e = env("sqlite-install", 0x8664);
    let cat = load_catalog(&e.l, Tool::Sqlite, &e.fetcher, Refresh::Always).unwrap();
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    assert_eq!(plan.release.name, "sqlite-3.55.0-win-x64");
    let out = install(&e.installer(), &plan).unwrap();
    assert!(out.final_problem.is_none(), "{:?}", out.final_problem);
    assert_eq!(out.checksum_source, "www.sqlite.org");
    assert!(out.version_output.contains("(64-bit)"));
    assert!(out.dir.join("sqlite3.exe").is_file());
    assert!(!plan.zip.exists(), "the package is deleted once checked");
    assert_eq!(discover(&e.l, Tool::Sqlite).unwrap().installs.len(), 1);
    let owner = packages::owner(&e.l, &plan.zip).unwrap();
    assert_eq!(owner, ("sqlite", "sqlite-3.55.0-win-x64".to_string()));
    // Removed and gone from the page: installable again by the SHA-256 of
    // the manifest, and only that one.
    std::fs::remove_dir_all(&out.dir).unwrap();
    let page = e.fetcher.dir.join("download.html");
    let other = std::fs::read_to_string(&page)
        .unwrap()
        .replace("3550000", "3560000")
        .replace("3.55.0", "3.56.0");
    std::fs::write(&page, other).unwrap();
    let cat = load_catalog(&e.l, Tool::Sqlite, &e.fetcher, Refresh::Always).unwrap();
    let versions: Vec<String> = cat.releases.iter().map(|r| r.version.to_string()).collect();
    assert_eq!(versions, ["3.56.0", "3.55.0"]);
    // No published hash and never downloaded here: refused.
    assert!(matches!(
        plan_install(&e.l, &cat, "3.54.0"),
        Err(Error::NotInCatalog { .. })
    ));
    let old = plan_install(&e.l, &cat, "3.55.0").unwrap();
    let again = install(&e.installer(), &old).unwrap();
    assert_eq!(again.checksum_source, "manifest.json (first download)");
    assert_eq!(again.sha256, out.sha256);
}

#[test]
fn a_32_bit_sqlite3_or_a_wrong_checksum_is_refused() {
    let e = env("sqlite-32bit", 0x014c);
    let cat = load_catalog(&e.l, Tool::Sqlite, &e.fetcher, Refresh::Always).unwrap();
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(err.to_string().contains("64-bit"), "{err}");
    assert!(
        !Tool::Sqlite
            .dir(&e.l)
            .join("sqlite-3.55.0-win-x64")
            .exists()
    );

    // The page says another hash: nothing installed.
    let e = env("sqlite-badsum", 0x8664);
    let page = e.fetcher.dir.join("download.html");
    let text = std::fs::read_to_string(&page).unwrap();
    let hash = text
        .lines()
        .find(|l| l.starts_with("PRODUCT,3"))
        .and_then(|l| l.rsplit(',').next())
        .unwrap()
        .to_string();
    std::fs::write(&page, text.replace(&hash, &"0".repeat(64))).unwrap();
    let cat = load_catalog(&e.l, Tool::Sqlite, &e.fetcher, Refresh::Always).unwrap();
    let plan = plan_install(&e.l, &cat, "latest").unwrap();
    let err = install(&e.installer(), &plan).unwrap_err();
    assert!(matches!(err, Error::Sha3Mismatch { .. }), "{err}");
    assert!(!plan.dest.exists());
}

use super::*;
use crate::testing::TestDir;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const URL: &str = "https://downloads.php.net/~windows/releases/php-8.3.36-1-nts-Win32-vs16-x64.zip";

fn sha(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// Serves `data`; can fail after `fail_at` bytes and can ignore ranges.
struct Mem {
    data: Vec<u8>,
    fail_at: Mutex<Option<usize>>,
    honor_range: bool,
    requests: Mutex<Vec<u64>>,
}

impl Mem {
    fn new(data: Vec<u8>) -> Self {
        Mem {
            data,
            fail_at: Mutex::new(None),
            honor_range: true,
            requests: Mutex::new(Vec::new()),
        }
    }
}

struct Failing {
    data: io::Cursor<Vec<u8>>,
    fail: bool,
}
impl Read for Failing {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.data.read(buf)?;
        if n == 0 && self.fail {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "connection reset",
            ));
        }
        Ok(n)
    }
}

impl Fetcher for Mem {
    fn get(&self, url: &str, from: u64, _: Option<&str>) -> Result<Response> {
        check_url(url)?;
        self.requests.lock().unwrap().push(from);
        let start = if self.honor_range { from as usize } else { 0 };
        let fail = self.fail_at.lock().unwrap().take();
        let end = fail
            .map(|f| f.min(self.data.len()))
            .unwrap_or(self.data.len());
        Ok(Response {
            partial: self.honor_range && from > 0,
            total: Some(self.data.len() as u64),
            etag: Some("\"e1\"".into()),
            body: Box::new(Failing {
                data: io::Cursor::new(self.data[start.min(end)..end].to_vec()),
                fail: fail.is_some(),
            }),
        })
    }
}

struct Cancel(AtomicBool);
impl Progress for Cancel {
    fn report(&self, _: Stage) {}
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

fn setup(tag: &str) -> (TestDir, Layout, FolderTrash) {
    let t = TestDir::new(tag);
    let l = t.layout();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    (t, l, trash)
}

fn dest(l: &Layout) -> PathBuf {
    l.downloads_dir()
        .join(r"php\php-8.3.36-1-nts-Win32-vs16-x64.zip")
}

fn data() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 251) as u8).collect()
}

#[test]
fn urls_are_checked() {
    assert!(check_url(URL).is_ok());
    assert!(check_url("https://curl.se/ca/cacert.pem").is_ok());
    for bad in [
        "http://downloads.php.net/x.zip",
        "https://example.com/x.zip",
        "https://downloads.php.net.evil.com/x.zip",
        "https://user@downloads.php.net/x.zip",
        "file:///C:/x.zip",
    ] {
        assert!(check_url(bad).is_err(), "{bad}");
    }
    assert!(check_url("https://DOWNLOADS.PHP.NET:443/x.zip").is_ok());
}

#[test]
fn downloads_verifies_and_records() {
    let (_t, l, trash) = setup("dl-ok");
    let d = data();
    let mem = Mem::new(d.clone());
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: sha(&d).to_uppercase(),
        source: "releases.json".into(),
    };
    let f = fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert!(f.downloaded);
    assert_eq!(fs::read(dest(&l)).unwrap(), d);
    assert!(!with_suffix(&dest(&l), ".part").exists());
    assert!(!with_suffix(&dest(&l), ".part.json").exists());
    let m = Manifest::load(&l).unwrap();
    let e = &m.files["php/php-8.3.36-1-nts-Win32-vs16-x64.zip"];
    assert_eq!(e.sha256, sha(&d));
    assert_eq!(e.size, d.len() as u64);
    assert_eq!(e.source, "releases.json");

    // Second time: reused, no request.
    let f = fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert!(!f.downloaded);
    assert_eq!(mem.requests.lock().unwrap().len(), 1);
}

#[test]
fn bad_checksum_is_kept_as_bad() {
    let (_t, l, trash) = setup("dl-bad");
    let mem = Mem::new(data());
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: "0".repeat(64),
        source: "releases.json".into(),
    };
    match fetch_verified(&l, &tools, URL, &dest(&l), &expect) {
        Err(Error::ChecksumMismatch { kept, .. }) => {
            assert!(kept.is_file());
            assert!(kept.to_string_lossy().contains(".zip.bad-"));
        }
        other => panic!("{other:?}"),
    }
    assert!(!dest(&l).exists());
    assert!(Manifest::load(&l).unwrap().files.is_empty());
}

#[test]
fn interrupted_download_resumes() {
    let (_t, l, trash) = setup("dl-resume");
    let d = data();
    let mem = Mem::new(d.clone());
    *mem.fail_at.lock().unwrap() = Some(100_000);
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: sha(&d),
        source: "releases.json".into(),
    };
    // The connection breaks at 100 000 bytes: the next try resumes there.
    let f = fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert!(f.downloaded);
    assert_eq!(fs::read(dest(&l)).unwrap(), d);
    assert_eq!(*mem.requests.lock().unwrap(), [0, 100_000]);
    assert!(!trash.dir.exists(), "nothing went to the trash");
}

/// Never answers (the network is down), or answers `status`.
struct Down(Mutex<u32>, Option<u16>);
impl Fetcher for Down {
    fn get(&self, url: &str, _: u64, _: Option<&str>) -> Result<Response> {
        *self.0.lock().unwrap() += 1;
        Err(match self.1 {
            Some(status) => Error::Http {
                url: url.to_string(),
                status,
            },
            None => Error::Network {
                url: url.to_string(),
                message: "error sending request".into(),
            },
        })
    }
}

#[test]
fn a_network_error_is_tried_three_times_and_an_http_error_once() {
    let (_t, l, trash) = setup("dl-retry");
    let down = Down(Mutex::new(0), None);
    let tools = Tools {
        fetcher: &down,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: sha(&data()),
        source: "releases.json".into(),
    };
    assert!(matches!(
        fetch_verified(&l, &tools, URL, &dest(&l), &expect),
        Err(Error::Network { .. })
    ));
    assert_eq!(*down.0.lock().unwrap(), 3);

    let missing = Down(Mutex::new(0), Some(404));
    let tools = Tools {
        fetcher: &missing,
        trash: &trash,
        progress: &NoProgress,
    };
    assert!(matches!(
        fetch_verified(&l, &tools, URL, &dest(&l), &expect),
        Err(Error::Http { status: 404, .. })
    ));
    assert_eq!(*missing.0.lock().unwrap(), 1);
}

/// Answers 416 to a range at or after the end, as a real server does.
struct RangeEnd(Mem);
impl Fetcher for RangeEnd {
    fn get(&self, url: &str, from: u64, if_range: Option<&str>) -> Result<Response> {
        if from > 0 && from >= self.0.data.len() as u64 {
            self.0.requests.lock().unwrap().push(from);
            return Err(Error::Http {
                url: url.to_string(),
                status: 416,
            });
        }
        self.0.get(url, from, if_range)
    }
}

#[test]
fn a_complete_part_is_checked_instead_of_resumed() {
    let (_t, l, trash) = setup("dl-416");
    let d = data();
    let srv = RangeEnd(Mem::new(d.clone()));
    let tools = Tools {
        fetcher: &srv,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: sha(&d),
        source: "releases.json".into(),
    };
    // Interrupted after the last byte was written, before the rename.
    let part = with_suffix(&dest(&l), ".part");
    fs::create_dir_all(part.parent().unwrap()).unwrap();
    fs::write(&part, &d).unwrap();
    let info = PartInfo {
        url: URL.into(),
        sha256: Some(sha(&d)),
        etag: Some("\"e1\"".into()),
    };
    fs::write(
        with_suffix(&dest(&l), ".part.json"),
        serde_json::to_string(&info).unwrap(),
    )
    .unwrap();
    let f = fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert!(f.downloaded);
    assert_eq!(fs::read(dest(&l)).unwrap(), d);
    assert!(!part.exists());
    assert_eq!(*srv.0.requests.lock().unwrap(), [d.len() as u64]);

    // A full-size .part with other bytes: to the trash, downloaded again.
    fs::remove_file(dest(&l)).unwrap();
    fs::write(&part, vec![7u8; d.len()]).unwrap();
    fs::write(
        with_suffix(&dest(&l), ".part.json"),
        serde_json::to_string(&info).unwrap(),
    )
    .unwrap();
    fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert_eq!(fs::read(dest(&l)).unwrap(), d);
    assert!(
        trash
            .dir
            .join("php-8.3.36-1-nts-Win32-vs16-x64.zip.part")
            .is_file()
    );
}

#[test]
fn a_sha3_download_starts_over_when_the_range_is_ignored() {
    // sqlite.org sends no Accept-Ranges: a .part left behind meets a 200.
    let (_t, l, trash) = setup("dl-sha3-norange");
    let mut mem = Mem::new(b"abc".to_vec());
    mem.honor_range = false;
    *mem.fail_at.lock().unwrap() = Some(1);
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha3_256 {
        sha3: "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532".into(),
        size: Some(3),
        source: "www.sqlite.org".into(),
    };
    // The first try breaks after 1 byte; the next one meets a 200.
    fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert_eq!(fs::read(dest(&l)).unwrap(), b"abc");
    assert_eq!(*mem.requests.lock().unwrap(), [0, 1]);
}

#[test]
fn server_ignoring_the_range_starts_over() {
    let (_t, l, trash) = setup("dl-norange");
    let d = data();
    let mut mem = Mem::new(d.clone());
    mem.honor_range = false;
    *mem.fail_at.lock().unwrap() = Some(50_000);
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: sha(&d),
        source: "spdx".into(),
    };
    // The first try breaks; the next one meets a 200 and starts over.
    fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert_eq!(fs::read(dest(&l)).unwrap(), d);
    // The old .part went to the trash.
    assert!(
        trash
            .dir
            .join("php-8.3.36-1-nts-Win32-vs16-x64.zip.part")
            .is_file()
    );
}

#[test]
fn a_part_for_another_checksum_is_not_resumed() {
    let (_t, l, trash) = setup("dl-otherpart");
    let d = data();
    let mem = Mem::new(d.clone());
    let part = with_suffix(&dest(&l), ".part");
    fs::create_dir_all(part.parent().unwrap()).unwrap();
    fs::write(&part, b"junk").unwrap();
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Sha256 {
        sha256: sha(&d),
        source: "spdx".into(),
    };
    fetch_verified(&l, &tools, URL, &dest(&l), &expect).unwrap();
    assert_eq!(*mem.requests.lock().unwrap(), [0]);
    assert!(
        trash
            .dir
            .join("php-8.3.36-1-nts-Win32-vs16-x64.zip.part")
            .is_file()
    );
}

#[test]
fn cancel_keeps_the_part() {
    let (_t, l, trash) = setup("dl-cancel");
    let mem = Mem::new(data());
    let cancel = Cancel(AtomicBool::new(true));
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &cancel,
    };
    let r = fetch_verified(&l, &tools, URL, &dest(&l), &Expect::Tofu);
    assert!(matches!(r, Err(Error::Cancelled)));
    assert!(with_suffix(&dest(&l), ".part").exists());
    assert!(!dest(&l).exists());
}

#[test]
fn tofu_records_then_checks() {
    let (_t, l, trash) = setup("dl-tofu");
    let url = "https://downloads.php.net/~windows/pecl/releases/msgpack/3.0.1/php_msgpack-3.0.1-8.3-nts-vs16-x64.zip";
    let dest = l
        .downloads_dir()
        .join(r"pecl\msgpack\3.0.1\php_msgpack-3.0.1-8.3-nts-vs16-x64.zip");
    let d = data();
    let mem = Mem::new(d.clone());
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    fetch_verified(&l, &tools, url, &dest, &Expect::Tofu).unwrap();
    let m = Manifest::load(&l).unwrap();
    let e = m.get(&l, &dest).unwrap();
    assert_eq!(e.source, TOFU_SOURCE);
    assert_eq!(e.sha256, sha(&d));

    // The file changes on disk: refused against the recorded hash.
    fs::write(&dest, b"other").unwrap();
    assert!(matches!(
        fetch_verified(&l, &tools, url, &dest, &Expect::Tofu),
        Err(Error::ChecksumMismatch { .. })
    ));
}

#[test]
fn origins_are_checked_by_path() {
    for ok in [
        "https://api.github.com/repos/pnpm/pnpm/releases?per_page=100",
        "https://api.github.com/repos/axllent/mailpit/releases?per_page=100",
        "https://github.com/pnpm/pnpm/releases/download/v12.22.0/pnpm-win32-x64.zip",
        "https://github.com/axllent/mailpit/releases/download/v1.34.0/mailpit-windows-amd64.zip",
        "https://api.github.com/repos/mysql/mysql-server/git/matching-refs/tags/mysql-8.4",
        "https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip",
        "https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip.md5",
        "https://cdn.mysql.com/archives/mysql-8.4/mysql-8.4.3-winx64.zip",
        "https://nginx.org/download/",
        "https://nginx.org/download/nginx-1.30.8.zip",
    ] {
        assert!(check_url(ok).is_ok(), "{ok}");
    }
    for bad in [
        "https://github.com/other/repo/releases/download/v1/x.zip",
        "https://github.com/pnpm/pnpm/archive/main.zip",
        "https://api.github.com/repos/other/repo/releases",
        "https://github.com/pnpm/pnpm/releases/download/../../../other/x.zip",
        "https://github.com/pnpm/pnpm/releases/download/%2e%2e/x.zip",
        "https://dev.mysql.com/downloads/mysql/8.4.html",
        "https://dev.mysql.com/get/Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip",
        "https://downloads.mysql.com/archives/community/",
        "https://cdn.mysql.com/Downloads/MySQL-9.7/mysql-9.7.4-winx64.zip",
        "https://cdn.mysql.com/archives/mysql-8.0/mysql-8.0.40-winx64.zip",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1/2",
        "https://nginx.org/en/download.html",
        "https://nginx.org/keys/pluknet.key",
        "http://nginx.org/download/nginx-1.30.8.zip",
    ] {
        assert!(check_url(bad).is_err(), "{bad}");
    }
    // Redirect targets: any path on the allowed hosts.
    for ok in [
        "https://cdn.mysql.com//Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1/2?X-Amz-Credential=a%2F20261124",
        "https://nodejs.org/dist/v24.22.3/node-v24.22.3-win-x64.zip",
    ] {
        assert!(check_url_for(ok, Use::Redirect).is_ok(), "{ok}");
    }
    assert!(check_url_for("https://example.com/x", Use::Redirect).is_err());
    assert!(check_url_for("http://cdn.mysql.com/x", Use::Redirect).is_err());
}

fn md5_of(data: &[u8]) -> String {
    let mut m = winapi::Md5::new().unwrap();
    m.update(data).unwrap();
    m.finish().unwrap()
}

#[test]
fn md5_is_checked_and_the_sha256_recorded() {
    // RFC 1321 test vectors.
    assert_eq!(md5_of(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5_of(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    let (_t, l, trash) = setup("dl-md5");
    let url = "https://cdn.mysql.com/Downloads/MySQL-8.4/mysql-8.4.13.1-winx64.zip";
    let dest = l
        .downloads_dir()
        .join(r"mysql\8.4.13.1\mysql-8.4.13.1-winx64.zip");
    let d = data();
    let mem = Mem::new(d.clone());
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect = Expect::Md5 {
        md5: md5_of(&d).to_uppercase(),
        source: "MD5 from cdn.mysql.com".into(),
    };
    let f = fetch_verified(&l, &tools, url, &dest, &expect).unwrap();
    assert!(f.downloaded);
    let m = Manifest::load(&l).unwrap();
    let e = m.get(&l, &dest).unwrap();
    assert_eq!(e.sha256, sha(&d));
    assert!(
        e.source.starts_with("MD5 from cdn.mysql.com"),
        "{}",
        e.source
    );

    // Reused: both checked, no request.
    fetch_verified(&l, &tools, url, &dest, &expect).unwrap();
    assert_eq!(mem.requests.lock().unwrap().len(), 1);

    // A wrong MD5 is refused and the file kept as .bad.
    let bad = Expect::Md5 {
        md5: "0".repeat(32),
        source: "MD5 from cdn.mysql.com".into(),
    };
    match fetch_verified(&l, &tools, url, &dest, &bad) {
        Err(Error::Md5Mismatch { kept, .. }) => assert!(kept.is_file()),
        other => panic!("{other:?}"),
    }
    assert!(!dest.exists());

    // The published MD5 matches other bytes, but the recorded SHA-256
    // does not: refused.
    let other = vec![9u8; 1000];
    let mem2 = Mem::new(other.clone());
    let tools2 = Tools {
        fetcher: &mem2,
        trash: &trash,
        progress: &NoProgress,
    };
    let expect2 = Expect::Md5 {
        md5: md5_of(&other),
        source: "MD5 from cdn.mysql.com".into(),
    };
    assert!(matches!(
        fetch_verified(&l, &tools2, url, &dest, &expect2),
        Err(Error::ChecksumMismatch { .. })
    ));
}

#[test]
fn disallowed_hosts_are_refused() {
    let (_t, l, trash) = setup("dl-host");
    let mem = Mem::new(data());
    let tools = Tools {
        fetcher: &mem,
        trash: &trash,
        progress: &NoProgress,
    };
    let r = fetch_verified(
        &l,
        &tools,
        "https://example.com/php.zip",
        &dest(&l),
        &Expect::Tofu,
    );
    assert!(matches!(r, Err(Error::HostNotAllowed { .. })));
    assert!(mem.requests.lock().unwrap().is_empty());
}

#[test]
fn phase1_manifest_is_read() {
    let (_t, l, _trash) = setup("dl-manifest");
    fs::create_dir_all(l.downloads_dir()).unwrap();
    fs::write(
        l.manifest_path(),
        "\u{feff}{\n    \"schemaVersion\":  1,\n    \"files\":  {\n        \"php/a.zip\":  {\n            \"url\":  \"https://downloads.php.net/a.zip\",\n            \"sha256\":  \"aa\",\n            \"size\":  3,\n            \"source\":  \"releases.json\",\n            \"recordedAt\":  \"2026-10-29T15:56:21\"\n        }\n    }\n}",
    )
    .unwrap();
    let m = Manifest::load(&l).unwrap();
    assert_eq!(m.files["php/a.zip"].size, 3);
    update_manifest(&l, |m| {
        m.files.remove("nothing");
    })
    .unwrap();
    assert_eq!(Manifest::load(&l).unwrap(), m);
}

#[test]
fn locks_are_exclusive_and_removed() {
    let (t, _l, _trash) = setup("dl-lock");
    let p = t.path.join("x.lock");
    let a = try_lock(&p, "x").unwrap();
    assert!(matches!(try_lock(&p, "x"), Err(Error::Busy { .. })));
    drop(a);
    assert!(!p.exists());
    let _b = try_lock(&p, "x").unwrap();
}

#[test]
fn registry_and_bun_deno_origins_are_exact() {
    for ok in [
        "https://registry.npmjs.org/yarn",
        "https://registry.npmjs.org/@yarnpkg/cli-dist",
        "https://registry.npmjs.org/yarn/-/yarn-1.22.22.tgz",
        "https://registry.npmjs.org/@yarnpkg/cli-dist/-/cli-dist-4.19.0.tgz",
        "https://api.github.com/repos/oven-sh/bun/releases?per_page=100",
        "https://api.github.com/repos/denoland/deno/releases?per_page=100",
        "https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/bun-windows-x64.zip",
        "https://github.com/denoland/deno/releases/download/v2.9.8/deno-x86_64-pc-windows-msvc.zip",
    ] {
        assert!(check_url(ok).is_ok(), "{ok}");
    }
    for bad in [
        "https://registry.npmjs.org/yarnx",
        "https://registry.npmjs.org/yarn/other",
        "https://registry.npmjs.org/left-pad",
        "https://registry.npmjs.org/left-pad/-/left-pad-1.3.0.tgz",
        "https://registry.npmjs.org/@yarnpkg/cli-dist2",
        "https://registry.npmjs.org/@yarnpkg%2fcli-dist",
        "https://registry.npmjs.org/@yarnpkg/core/-/core-4.0.0.tgz",
        "https://github.com/oven-sh/bun/archive/main.zip",
    ] {
        assert!(check_url(bad).is_err(), "{bad}");
    }
}

#[test]
fn sha512_integrity_is_checked() {
    let t = TestDir::new("dl-sha512");
    let l = Layout::new(&t.path);
    let data = b"yarn package".to_vec();
    let sha512 = {
        use sha2::Digest as _;
        crate::util::base64(&sha2::Sha512::digest(&data))
    };
    let src = t.path.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("yarn-1.22.22.tgz"), &data).unwrap();
    let fetcher = DirFetcher { dir: src };
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let tools = Tools {
        fetcher: &fetcher,
        trash: &trash,
        progress: &NoProgress,
    };
    let url = "https://registry.npmjs.org/yarn/-/yarn-1.22.22.tgz";
    let dest = t.path.join(r"data\downloads\yarn\yarn-1.22.22.tgz");
    let bad = Expect::Sha512 {
        sha512: "AAAA".into(),
        source: "registry.npmjs.org".into(),
    };
    assert!(matches!(
        fetch_verified(&l, &tools, url, &dest, &bad),
        Err(Error::IntegrityMismatch { .. })
    ));
    let good = Expect::Sha512 {
        sha512,
        source: "registry.npmjs.org".into(),
    };
    let r = fetch_verified(&l, &tools, url, &dest, &good).unwrap();
    assert!(r.downloaded);
    assert_eq!(r.sha256, sha256_file(&dest).unwrap());
    // Already there: checked again, not downloaded.
    let again = fetch_verified(&l, &tools, url, &dest, &good).unwrap();
    assert!(!again.downloaded);
}

#[test]
fn dir_fetcher_reads_index_json_of_a_folder() {
    // The registry serves the metadata of `yarn` at `/yarn` and the
    // tarballs under `/yarn/-/`: a folder with an `index.json`.
    let t = TestDir::new("dl-dir-index");
    fs::create_dir_all(t.path.join(r"yarn\-")).unwrap();
    fs::write(t.path.join(r"yarn\index.json"), b"{}").unwrap();
    let f = DirFetcher {
        dir: t.path.clone(),
    };
    assert_eq!(f.text("https://registry.npmjs.org/yarn").unwrap(), "{}");
}

#[test]
fn dir_fetcher_maps_urls_and_ranges() {
    let t = TestDir::new("dl-dir");
    fs::write(t.path.join("archives.html"), b"listing").unwrap();
    fs::write(t.path.join("releases.json"), b"0123456789").unwrap();
    let f = DirFetcher {
        dir: t.path.clone(),
    };
    assert_eq!(
        f.text("https://downloads.php.net/~windows/releases/archives/")
            .unwrap(),
        "listing"
    );
    let mut r = f
        .get(
            "https://downloads.php.net/~windows/releases/releases.json",
            4,
            None,
        )
        .unwrap();
    let mut s = String::new();
    r.body.read_to_string(&mut s).unwrap();
    assert!(r.partial);
    assert_eq!(s, "456789");
    assert!(matches!(
        f.get("https://downloads.php.net/missing.zip", 0, None),
        Err(Error::Http { status: 404, .. })
    ));
}

#[test]
fn sha3_256_and_the_size_are_checked() {
    let t = TestDir::new("dl-sha3");
    let l = Layout::new(&t.path);
    let data = b"abc".to_vec();
    // SHA3-256("abc").
    let sha3 = "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532";
    let src = t.path.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("sqlite-tools-win-x64-3550000.zip"), &data).unwrap();
    let fetcher = DirFetcher { dir: src };
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    let tools = Tools {
        fetcher: &fetcher,
        trash: &trash,
        progress: &NoProgress,
    };
    let url = "https://www.sqlite.org/2026/sqlite-tools-win-x64-3550000.zip";
    let dest = t
        .path
        .join(r"data\downloads\sqlite\sqlite-tools-win-x64-3550000.zip");
    let expect = |sha3: &str, size: u64| Expect::Sha3_256 {
        sha3: sha3.into(),
        size: Some(size),
        source: "www.sqlite.org".into(),
    };
    assert!(matches!(
        fetch_verified(&l, &tools, url, &dest, &expect(&"0".repeat(64), 3)),
        Err(Error::Sha3Mismatch { .. })
    ));
    assert!(!dest.exists());
    assert!(matches!(
        fetch_verified(&l, &tools, url, &dest, &expect(sha3, 4)),
        Err(Error::SizeMismatch {
            expected: 4,
            found: 3,
            ..
        })
    ));
    assert!(!dest.exists());
    let r = fetch_verified(&l, &tools, url, &dest, &expect(sha3, 3)).unwrap();
    assert!(r.downloaded);
    assert_eq!(r.sha256, sha256_file(&dest).unwrap());
    // Already there: checked again, not downloaded.
    assert!(
        !fetch_verified(&l, &tools, url, &dest, &expect(sha3, 3))
            .unwrap()
            .downloaded
    );
}

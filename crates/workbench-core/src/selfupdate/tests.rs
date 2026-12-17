//! The update of Workbench against a folder in place of GitHub, with fake
//! executables: the versions, the releases and the checks. The swap is in
//! [`swapping`].

use std::fs;
use std::path::Path;
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use super::releases::{now, releases_at};
use super::stage::parse_sums;
use super::*;
use crate::appsettings::UpdateChannel;
use crate::error::{Error, Result};
use crate::install::download::{
    DirFetcher, Fetcher, FolderTrash, NoProgress, Response, Tools, check_url,
};
use crate::layout::Layout;
use crate::platform::exec::{Output, Runner};
use crate::testing::{TestDir, fake_workbench_exe, fake_workbench_releases, write_zip};

mod swapping;

fn v(s: &str) -> AppVersion {
    AppVersion::parse(s).unwrap()
}

fn sha(b: &[u8]) -> String {
    crate::util::hex(&Sha256::digest(b))
}

// ------------------------------------------------------------------ versions

#[test]
fn pre_releases_come_in_order() {
    let order = [
        "0.23.0",
        "0.24.0-alpha",
        "0.24.0-alpha.1",
        "0.24.0-rc.1",
        "0.24.0-rc.2",
        "0.24.0-rc.10",
        "0.24.0",
        "0.24.1-rc.1",
        "0.24.1",
        "1.0.0",
    ];
    for w in order.windows(2) {
        assert!(v(w[0]) < v(w[1]), "{} < {}", w[0], w[1]);
    }
    for s in order {
        assert_eq!(v(s).to_string(), s);
        assert_eq!(v(&format!("v{s}")).tag(), format!("v{s}"));
    }
    for bad in [
        "",
        "v",
        "1",
        "1.2",
        "1.2.3.4",
        "1.2.x",
        "01.2.3",
        "1.2.3-",
        "1.2.3-rc..1",
        "1.2.3-rc/1",
        "1.2.3-01",
        "1.2.3+b",
        "1.2.3-rc.1\\..",
    ] {
        assert!(AppVersion::parse(bad).is_none(), "{bad}");
    }
    assert_eq!(
        AppVersion::current().to_string().split('-').next().unwrap(),
        env!("CARGO_PKG_VERSION")
    );
}

// ------------------------------------------------------------------ releases

#[test]
fn only_the_releases_of_this_repository_are_allowed() {
    for ok in [
        RELEASES_URL,
        "https://github.com/guuhgalvao/workbench/releases/download/v0.24.0/SHA256SUMS",
    ] {
        check_url(ok).unwrap();
    }
    for bad in [
        "https://api.github.com/repos/guuhgalvao/workbench/releases/1",
        "https://api.github.com/repos/guuhgalvao/workbench",
        "https://api.github.com/repos/guuhgalvao/workbench-archive/releases",
        "https://api.github.com/repos/other/workbench/releases",
        "https://github.com/guuhgalvao/workbench/archive/main.zip",
        "https://github.com/guuhgalvao/workbench-archive/releases/download/v1/x",
        "https://github.com/guuhgalvao/workbench/releases/download/../../../x",
        "http://github.com/guuhgalvao/workbench/releases/download/v0.24.0/x",
    ] {
        assert!(check_url(bad).is_err(), "{bad}");
    }
}

/// GitHub as a folder: counts the questions, honors the `ETag`, and cuts a
/// download after some bytes.
struct Hub {
    dir: DirFetcher,
    asked: Mutex<Vec<String>>,
    cut: Mutex<Option<u64>>,
}

impl Hub {
    fn new(dir: &Path) -> Hub {
        Hub {
            dir: DirFetcher { dir: dir.into() },
            asked: Mutex::default(),
            cut: Mutex::default(),
        }
    }
}

impl Fetcher for Hub {
    fn get(&self, url: &str, from: u64, if_range: Option<&str>) -> Result<Response> {
        self.asked.lock().unwrap().push(format!("{from} {url}"));
        let mut r = self.dir.get(url, from, if_range)?;
        if url.ends_with(".zip")
            && let Some(n) = self.cut.lock().unwrap().take()
        {
            r.body = Box::new(std::io::Read::take(r.body, n));
        }
        Ok(r)
    }

    fn text_if_changed(
        &self,
        url: &str,
        etag: Option<&str>,
    ) -> Result<Option<(String, Option<String>)>> {
        let text = self.text(url)?;
        let now = format!("W/\"{}\"", &sha(text.as_bytes())[..8]);
        Ok((etag != Some(now.as_str())).then_some((text, Some(now))))
    }
}

#[test]
fn a_test_root_never_asks_github_and_a_real_one_never_reads_a_folder() {
    let t = TestDir::new("selfupdate-fetcher");
    let l = t.layout();
    assert!(!l.is_real());
    assert!(fetcher(&l, None).is_err());
    assert!(fetcher(&l, Some(&t.path)).is_ok());
    let real = crate::root::resolve(None, None).layout;
    assert!(real.is_real());
    assert!(fetcher(&real, Some(&t.path)).is_err());
}

#[test]
fn the_list_is_cached_and_filtered_by_channel() {
    let t = TestDir::new("selfupdate-list");
    let l = t.layout();
    let hub = t.path.join("hub");
    fake_workbench_releases(&hub, &["v0.24.0-rc.2", "v0.24.0-rc.10", "v0.23.1"]);
    let f = Hub::new(&hub);
    let asked = || f.asked.lock().unwrap().len();

    assert_eq!(releases_at(&l, &f, Ask::Never, 1000).unwrap(), None);
    assert_eq!(asked(), 0);
    let list = releases_at(&l, &f, Ask::Old, 1000).unwrap().unwrap();
    assert_eq!(asked(), 1);
    assert_eq!(list.releases.len(), 3);
    assert_eq!(list.releases[0].version, v("0.24.0-rc.10"));
    assert_eq!(
        list.releases[0].notes,
        "### Features\n- what is new in 0.24.0-rc.10"
    );

    let newer = |c, cur: &str| list.newer(c, &v(cur)).map(|r| r.version.to_string());
    assert_eq!(
        newer(UpdateChannel::Stable, "0.23.0").as_deref(),
        Some("0.23.1")
    );
    assert_eq!(newer(UpdateChannel::Stable, "0.23.1"), None);
    assert_eq!(
        newer(UpdateChannel::Pre, "0.24.0-rc.2").as_deref(),
        Some("0.24.0-rc.10")
    );
    // Never the same one, nor an older one.
    assert_eq!(newer(UpdateChannel::Pre, "0.24.0-rc.10"), None);
    assert_eq!(newer(UpdateChannel::Pre, "0.24.0"), None);

    // While it is fresh nobody asks; "now" asks once a minute.
    releases_at(&l, &f, Ask::Old, 1000 + CACHE_SECS - 1).unwrap();
    releases_at(&l, &f, Ask::Now, 1000 + ASK_SECS - 1).unwrap();
    assert_eq!(asked(), 1);
    // Not modified: the list stays, and it was checked now.
    let same = releases_at(&l, &f, Ask::Now, 2000).unwrap().unwrap();
    assert_eq!((asked(), same.checked), (2, 2000));
    assert_eq!(same.releases, list.releases);
    // A new release.
    fake_workbench_releases(&hub, &["v0.24.0"]);
    let new = releases_at(&l, &f, Ask::Now, 3000).unwrap().unwrap();
    assert_eq!(new.releases[0].version, v("0.24.0"));
    // A clock that went back asks again.
    releases_at(&l, &f, Ask::Old, 10).unwrap();
    assert_eq!(asked(), 4);
}

#[test]
fn drafts_odd_tags_and_incomplete_releases_are_left_out() {
    let t = TestDir::new("selfupdate-odd");
    let l = t.layout();
    let hub = t.path.join("hub");
    let api = hub.join(r"repos\guuhgalvao\workbench\releases");
    fs::create_dir_all(&api).unwrap();
    let assets = |v: &str| format!(r#"[{{"name":"workbench-{v}.zip"}},{{"name":"SHA256SUMS"}}]"#);
    fs::write(
        api.join("index.json"),
        format!(
            r#"[{{"tag_name":"v9.0.0","draft":true,"assets":{a9}}},
                {{"tag_name":"nightly","assets":{a9}}},
                {{"tag_name":"8.0.0","assets":{a8}}},
                {{"tag_name":"v7.0.0","assets":[{{"name":"workbench-7.0.0.zip"}}]}},
                {{"tag_name":"v6.0.0-rc.1","prerelease":false,"assets":{a6}}}]"#,
            a9 = assets("9.0.0"),
            a8 = assets("8.0.0"),
            a6 = assets("6.0.0-rc.1")
        ),
    )
    .unwrap();
    let list = releases_at(&l, &Hub::new(&hub), Ask::Now, 1)
        .unwrap()
        .unwrap();
    let got: Vec<_> = list
        .releases
        .iter()
        .map(|r| r.version.to_string())
        .collect();
    assert_eq!(got, ["6.0.0-rc.1"]);
    // Marked as a final one by mistake: the tag decides.
    assert!(list.releases[0].prerelease);
}

// ---------------------------------------------------------------- the checks

/// Reads what [`fake_workbench_exe`] wrote.
struct Reader;

impl Reader {
    fn part(exe: &Path, i: usize) -> Option<String> {
        let t = fs::read_to_string(exe).ok()?;
        let p = t.split('|').nth(i)?.to_string();
        (!p.is_empty()).then_some(p)
    }
}

impl Runner for Reader {
    fn run(&self, exe: &Path, _: &[String], _: &[(String, String)]) -> Result<Output> {
        panic!("a file that is being checked was run: {}", exe.display());
    }
    fn file_version(&self, exe: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(Self::part(exe, 1).map(|t| {
            let n: Vec<u16> = t.split('.').map(|x| x.parse().unwrap()).collect();
            (n[0], n[1], n[2], 0)
        }))
    }
    fn product_name(&self, exe: &Path) -> Result<Option<String>> {
        Ok(Self::part(exe, 0))
    }
    fn signer(&self, exe: &Path) -> Result<Option<String>> {
        Ok(Self::part(exe, 2))
    }
}

struct Case {
    t: TestDir,
    l: Layout,
    hub: Hub,
    trash: FolderTrash,
}

impl Case {
    fn new(tag: &str, tags: &[&str]) -> Case {
        let t = TestDir::new(tag);
        let l = t.layout();
        let dir = t.path.join("hub");
        fake_workbench_releases(&dir, tags);
        let trash = FolderTrash {
            dir: t.path.join("trash"),
        };
        Case {
            hub: Hub::new(&dir),
            l,
            trash,
            t,
        }
    }

    fn prepare(&self, version: &str, signer: Option<&str>) -> Result<Staged> {
        let list = releases_at(&self.l, &self.hub, Ask::Now, now())?.unwrap();
        let r = list.find(&v(version)).unwrap().clone();
        let tools = Tools {
            fetcher: &self.hub,
            trash: &self.trash,
            progress: &NoProgress,
        };
        prepare(&self.l, &tools, &Reader, &r, signer)
    }

    /// Writes the zip of `tag` again (and `SHA256SUMS`, with the hashes of
    /// `loose` for the executables).
    fn rewrite(&self, tag: &str, entries: &[(&str, Vec<u8>)], loose: &[(&str, Vec<u8>)]) {
        let out = self
            .t
            .path
            .join(r"hub\guuhgalvao\workbench\releases\download")
            .join(tag);
        let name = format!("workbench-{}.zip", &tag[1..]);
        let files: Vec<_> = entries
            .iter()
            .map(|(n, b)| (n.to_string(), b.clone()))
            .collect();
        write_zip(&out.join(&name), &files);
        let mut sums = format!("{}  {name}\n", sha(&fs::read(out.join(&name)).unwrap()));
        for (n, b) in loose {
            sums.push_str(&format!("{}  {n}\n", sha(b)));
        }
        fs::write(out.join("SHA256SUMS"), &sums).unwrap();
        // The digest GitHub would have recorded.
        let api = self
            .t
            .path
            .join(r"hub\repos\guuhgalvao\workbench\releases\index.json");
        let mut rows: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&api).unwrap()).unwrap();
        rows[0]["assets"][1]["digest"] = format!("sha256:{}", sha(sums.as_bytes())).into();
        fs::write(&api, rows.to_string()).unwrap();
    }
}

fn message(r: Result<Staged>) -> String {
    match r {
        Err(Error::SelfUpdate { message }) => message,
        other => panic!("not refused by the update: {other:?}"),
    }
}

#[test]
fn a_release_is_downloaded_and_checked() {
    let c = Case::new("selfupdate-ok", &["v0.24.0-rc.1"]);
    // The network drops half way: the download goes on from there.
    *c.hub.cut.lock().unwrap() = Some(100);
    let s = c.prepare("0.24.0-rc.1", None).unwrap();
    let zips: Vec<String> = c
        .hub
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter(|a| a.ends_with(".zip"))
        .map(|a| a.split(' ').next().unwrap().to_string())
        .collect();
    assert_eq!(zips, ["0", "100"]);
    let names: Vec<&str> = s.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(names, FILES);
    assert!(s.dir.join(CLI).is_file());
    // Checked again from the disk; a file that changed meanwhile is refused.
    check_staged(&c.l, &Reader, &s.version, None).unwrap();
    fs::write(s.dir.join(CLI), "x").unwrap();
    let m = message(check_staged(&c.l, &Reader, &s.version, None));
    assert!(m.contains("wb.exe of the zip is not"), "{m}");
    // Asked again: what was staged goes to the Recycle Bin, not away.
    c.prepare("0.24.0-rc.1", None).unwrap();
    assert_eq!(fs::read_dir(&c.trash.dir).unwrap().count(), 1);
}

#[test]
fn what_does_not_check_is_refused() {
    let app = |p: &str, n: &str, s: &str| fake_workbench_exe(p, n, s);
    let good = app("Workbench", "0.24.0", "");
    let wb = b"wb".to_vec();
    let case = |tag: &str, inside: &[(&str, Vec<u8>)], loose: &[(&str, Vec<u8>)], by| {
        let c = Case::new(tag, &["v0.24.0"]);
        c.rewrite("v0.24.0", inside, loose);
        message(c.prepare("0.24.0", by))
    };
    let both = |a: &Vec<u8>| vec![("Workbench.exe", a.clone()), ("wb.exe", wb.clone())];
    let zip = |a: &Vec<u8>| vec![("Workbench.exe", a.clone()), ("bin/wb/wb.exe", wb.clone())];

    let m = case(
        "su-inner",
        &zip(&good),
        &both(&app("Workbench", "0.24.0", "x")),
        None,
    );
    assert!(m.contains("of the zip is not the Workbench.exe"), "{m}");
    let m = case("su-missing", &zip(&good)[..1], &both(&good), None);
    assert!(m.contains("is not in the zip"), "{m}");
    let m = case("su-nosum", &zip(&good), &both(&good)[..1], None);
    assert!(m.contains("no checksum of wb.exe"), "{m}");
    let other = app("Other", "0.24.0", "");
    let m = case("su-product", &zip(&other), &both(&other), None);
    assert!(m.contains("is not a Workbench"), "{m}");
    let older = app("Workbench", "0.23.0", "");
    let m = case("su-version", &zip(&older), &both(&older), None);
    assert!(m.contains("says it is 0.23.0"), "{m}");
    let m = case("su-unsigned", &zip(&good), &both(&good), Some(PUBLISHER));
    assert!(m.contains("not signed"), "{m}");
    let stranger = app("Workbench", "0.24.0", "Somebody");
    let m = case("su-stranger", &zip(&stranger), &both(&stranger), None);
    assert!(m.contains("signed by Somebody"), "{m}");
}

#[test]
fn a_download_that_was_changed_is_never_used() {
    let c = Case::new("selfupdate-bad", &["v0.24.0"]);
    let out =
        c.t.path
            .join(r"hub\guuhgalvao\workbench\releases\download\v0.24.0");
    let zip = out.join("workbench-0.24.0.zip");
    let mut b = fs::read(&zip).unwrap();
    let n = b.len() / 2;
    b[n] ^= 1;
    fs::write(&zip, &b).unwrap();
    let e = c.prepare("0.24.0", None).unwrap_err();
    assert!(matches!(e, Error::ChecksumMismatch { .. }), "{e}");
    assert!(!staged_dir(&c.l, &v("0.24.0")).exists());
    // `SHA256SUMS` changed together with the zip: GitHub recorded another one.
    fs::write(
        out.join("SHA256SUMS"),
        format!("{}  workbench-0.24.0.zip\n", sha(&b)),
    )
    .unwrap();
    let m = message(c.prepare("0.24.0", None));
    assert!(m.contains("not the one GitHub recorded"), "{m}");
}

#[test]
fn checksums_and_publishers() {
    let h = "a".repeat(64);
    assert_eq!(
        parse_sums(&format!("{h}  a.zip\n{h}  *b.exe\n\n"))
            .unwrap()
            .len(),
        2
    );
    for bad in [
        format!("{h} a"),
        "zz  a".to_string(),
        format!("{h}  a\n{h}  a"),
    ] {
        assert!(parse_sums(&bad).is_err(), "{bad}");
    }
    let ok = |cur, new| check_publisher(cur, new, "x").is_ok();
    assert!(ok(None, None) && ok(None, Some(PUBLISHER)) && ok(Some(PUBLISHER), Some(PUBLISHER)));
    assert!(!ok(Some(PUBLISHER), None) && !ok(Some(PUBLISHER), Some("Other")));
    assert!(!ok(None, Some("Other")));
}

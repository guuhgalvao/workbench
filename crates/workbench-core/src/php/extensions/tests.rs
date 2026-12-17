use super::*;
use crate::install::download::{DirFetcher, FolderTrash, NoProgress};
use crate::php::catalog::{self, Refresh};
use crate::php::discovery;
use crate::php::install::{Installer, install, plan_install};
use crate::testing::{FakePhp, TestDir, fake_catalog, install_profile};

struct Env {
    _t: TestDir,
    l: Layout,
    fetcher: DirFetcher,
    trash: FolderTrash,
    php: FakePhp,
}

impl Env {
    fn tools(&self) -> Tools<'_> {
        Tools {
            fetcher: &self.fetcher,
            trash: &self.trash,
            progress: &NoProgress,
        }
    }
    fn build(&self) -> PhpInstall {
        discovery::discover(&self.l).unwrap().installs.remove(0)
    }
}

/// A root with 8.3.36-1 installed from the fake catalog.
fn env(tag: &str) -> Env {
    let t = TestDir::new(tag);
    let l = t.layout();
    install_profile(&l);
    let srv = t.path.join("server");
    fake_catalog(&srv, &["php-8.3.36-1-nts-Win32-vs16-x64"], &[], &["8.3"]);
    let e = Env {
        fetcher: DirFetcher { dir: srv },
        trash: FolderTrash {
            dir: t.path.join("trash"),
        },
        php: FakePhp::default(),
        l,
        _t: t,
    };
    let c = catalog::load(&e.l, &e.fetcher, Refresh::Always).unwrap();
    let ins = Installer {
        layout: &e.l,
        tools: e.tools(),
        php: &e.php,
    };
    install(&ins, &plan_install(&e.l, &c, "8.3").unwrap()).unwrap();
    e
}

fn state(list: &[ExtInfo], name: &str) -> ExtState {
    list.iter().find(|e| e.name == name).unwrap().state
}

#[test]
fn lists_profile_and_other_extensions() {
    let e = env("ext-list");
    let p = profile::load(&e.l.profile_path()).unwrap();
    let b = e.build();
    let l = list(Some(&p), None, &b, &crate::testing::builtins_for(&b.name)).unwrap();
    assert_eq!(l.iter().filter(|x| x.profile).count(), 18);
    assert_eq!(state(&l, "curl"), ExtState::Enabled);
    assert_eq!(state(&l, "msgpack"), ExtState::Enabled);
    assert_eq!(state(&l, "opcache"), ExtState::Enabled);
    assert!(l.iter().find(|x| x.name == "opcache").unwrap().zend);
    assert_eq!(state(&l, "sockets"), ExtState::Disabled);
    assert!(!l.iter().find(|x| x.name == "sockets").unwrap().profile);
}

#[test]
fn toggle_with_diff_and_backup() {
    let e = env("ext-toggle");
    let p = profile::load(&e.l.profile_path()).unwrap();
    let b = e.build();
    let builtins = crate::testing::builtins_for(&b.name);

    let edit = plan_toggle(&e.l, Some(&p), &b, &builtins, "sockets", true).unwrap();
    let diff = textdiff::to_text(&edit.hunks);
    assert!(
        diff.contains("-;extension=sockets\n+extension=sockets\n"),
        "{diff}"
    );
    let out = apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert!(out.bak_file.as_ref().unwrap().is_file());
    let saved = out.backup_dir.unwrap().join(&b.name).join("php.ini");
    assert_eq!(
        fs::read_to_string(saved).unwrap(),
        edit.current.clone().unwrap()
    );
    let l = list(Some(&p), None, &b, &builtins).unwrap();
    assert_eq!(state(&l, "sockets"), ExtState::Enabled);

    // Two changes in the same second keep both backups.
    let first_bak = out.bak_file.clone().unwrap();
    let edit2 = plan_toggle(&e.l, Some(&p), &b, &builtins, "ffi", true).unwrap();
    let out2 = apply_edit(&e.l, &e.tools(), &e.php, &b, &edit2).unwrap();
    let edit3 = plan_toggle(&e.l, Some(&p), &b, &builtins, "ffi", false).unwrap();
    let out3 = apply_edit(&e.l, &e.tools(), &e.php, &b, &edit3).unwrap();
    let baks = [first_bak, out2.bak_file.unwrap(), out3.bak_file.unwrap()];
    assert_ne!(baks[0], baks[1]);
    assert_ne!(baks[1], baks[2]);
    assert_eq!(
        fs::read_to_string(&baks[1]).unwrap(),
        edit2.current.unwrap()
    );
    assert_eq!(
        fs::read_to_string(&baks[2]).unwrap(),
        edit3.current.unwrap()
    );

    // The plan is refused if the file changed in between.
    let edit = plan_toggle(&e.l, Some(&p), &b, &builtins, "sockets", false).unwrap();
    fs::write(b.ini(), "changed").unwrap();
    assert!(matches!(
        apply_edit(&e.l, &e.tools(), &e.php, &b, &edit),
        Err(Error::FileChanged { .. })
    ));
    fs::write(b.ini(), edit.current.as_ref().unwrap()).unwrap();
    apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    assert!(
        fs::read_to_string(b.ini())
            .unwrap()
            .contains("\n;extension=sockets\n")
    );

    // Refusals.
    assert!(
        plan_toggle(&e.l, Some(&p), &b, &builtins, "xdebug", true).is_err(),
        "no DLL"
    );
    assert!(
        plan_toggle(&e.l, Some(&p), &b, &builtins, "curl", true).is_err(),
        "already on"
    );
    assert!(
        plan_toggle(&e.l, Some(&p), &b, &builtins, "ffi", false).is_err(),
        "not on"
    );
    assert!(
        plan_toggle(&e.l, Some(&p), &b, &builtins, "core", true).is_err(),
        "built in"
    );
}

#[test]
fn an_extension_turned_on_stays_on_after_apply_profile() {
    let e = env("ext-keep");
    let p = profile::load(&e.l.profile_path()).unwrap();
    let b = e.build();
    let builtins = crate::testing::builtins_for(&b.name);
    let edit = plan_toggle(&e.l, Some(&p), &b, &builtins, "sockets", true).unwrap();
    let c = edit.override_change.as_ref().unwrap();
    assert!(c.before.is_none() && !c.trashed);
    apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    let o = overrides::load(&e.l, &b.name).unwrap().unwrap();
    assert_eq!(o.extensions.get("sockets"), Some(&true));
    let l = list(Some(&p), Some(&o), &b, &builtins).unwrap();
    assert_eq!(
        l.iter().find(|x| x.name == "sockets").unwrap().over,
        Some(true)
    );

    // "Apply profile": nothing to do, sockets stays on.
    let edit = plan_apply_profile(&e.l, &e.tools(), &e.php, &b, true).unwrap();
    assert!(edit.is_noop(), "{}", textdiff::to_text(&edit.hunks));
    assert!(edit.dropped_extensions.is_empty());

    // Turning off a profile extension is recorded as off; on again
    // forgets it (back to the profile).
    let edit = plan_toggle(&e.l, Some(&p), &b, &builtins, "xsl", false).unwrap();
    apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    let o = overrides::load(&e.l, &b.name).unwrap().unwrap();
    assert_eq!(o.extensions.get("xsl"), Some(&false));
    let edit = plan_apply_profile(&e.l, &e.tools(), &e.php, &b, true).unwrap();
    assert!(edit.is_noop(), "{}", textdiff::to_text(&edit.hunks));
    let edit = plan_toggle(&e.l, Some(&p), &b, &builtins, "xsl", true).unwrap();
    let out = apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    let o = overrides::load(&e.l, &b.name).unwrap().unwrap();
    assert_eq!(o.extensions.get("xsl"), None);
    let saved = out.backup_dir.unwrap();
    assert!(saved.join(format!(r"overrides\{}.json", b.name)).is_file());
}

#[test]
fn apply_profile_reports_what_goes_and_what_cannot_be_applied() {
    let e = env("ext-profile");
    let b = e.build();
    // In profile: nothing to do.
    let edit = plan_apply_profile(&e.l, &e.tools(), &e.php, &b, true).unwrap();
    assert!(edit.is_noop(), "{:?}", edit.hunks);

    // A personalization, an extra extension, and msgpack gone with its PECL
    // zip missing from the server.
    let ini = fs::read_to_string(b.ini()).unwrap();
    fs::write(
        b.ini(),
        ini.replace("memory_limit = 2048M", "memory_limit = 512M")
            .replace(";extension=sockets", "extension=sockets"),
    )
    .unwrap();
    fs::rename(
        b.dir.join(r"ext\php_msgpack.dll"),
        e.trash.dir.with_extension("dll"),
    )
    .unwrap();
    let pecl_zip =
        e.l.downloads_dir()
            .join(r"pecl\msgpack\3.0.1\php_msgpack-3.0.1-8.3-nts-vs16-x64.zip");
    fs::rename(&pecl_zip, pecl_zip.with_extension("moved")).unwrap();
    fs::rename(
        e.fetcher.dir.join("php_msgpack-3.0.1-8.3-nts-vs16-x64.zip"),
        e.fetcher.dir.join("gone.zip"),
    )
    .unwrap();

    let edit = plan_apply_profile(&e.l, &e.tools(), &e.php, &b, true).unwrap();
    assert!(
        edit.dropped
            .iter()
            .any(|d| matches!(d, Deviation::ValueDiffers { key, .. } if key == "memory_limit"))
    );
    assert_eq!(edit.dropped_extensions, ["sockets"]);
    assert!(edit.not_applied.iter().any(
        |n| n.item == "extension=msgpack" && matches!(n.reason, Reason::PeclUnavailable { .. })
    ));
    let diff = textdiff::to_text(&edit.hunks);
    assert!(
        diff.contains("-memory_limit = 512M\n+memory_limit = 2048M\n"),
        "{diff}"
    );
    assert!(diff.contains("-extension=msgpack\n"), "{diff}");
    let out = apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);

    // The PECL zip comes back: applying the profile reinstalls the DLL.
    fs::rename(
        e.fetcher.dir.join("gone.zip"),
        e.fetcher.dir.join("php_msgpack-3.0.1-8.3-nts-vs16-x64.zip"),
    )
    .unwrap();
    let edit = plan_apply_profile(&e.l, &e.tools(), &e.php, &b, true).unwrap();
    assert_eq!(edit.pecl.len(), 1);
    assert!(edit.not_applied.is_empty());
    apply_edit(&e.l, &e.tools(), &e.php, &b, &edit).unwrap();
    assert!(b.dir.join(r"ext\php_msgpack.dll").is_file());
    assert!(
        fs::read_to_string(b.ini())
            .unwrap()
            .contains("\nextension=msgpack\n")
    );
}

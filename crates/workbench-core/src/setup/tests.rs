use std::cell::RefCell;
use std::fs;
use std::path::Path;

use super::*;
use crate::error::{Error, Result};
use crate::platform::env::ValueKind;
use crate::platform::exec::{Output, Runner};
use crate::testing::{TestDir, TestKey, fake_build};

fn pick(item: Item) -> Pick {
    Pick {
        item,
        version: None,
    }
}

#[test]
fn what_an_item_needs_is_marked_with_it() {
    let (all, added) = resolve(&[pick(Item::Postgis), pick(Item::Composer)]);
    let items: Vec<Item> = all.iter().map(|p| p.item).collect();
    assert_eq!(
        items,
        [Item::Php, Item::Composer, Item::Postgresql, Item::Postgis]
    );
    assert_eq!(added.len(), 2);
    assert!(added.contains(&Added {
        item: Item::Php,
        needed_by: Item::Composer
    }));
    // What is needed comes before what needs it.
    for i in Item::ALL {
        if let Some(need) = i.requires() {
            let at = |x: Item| Item::ALL.iter().position(|y| *y == x).unwrap();
            assert!(at(need) < at(i), "{i:?}");
        }
    }
}

#[test]
fn the_stack_text_is_read() {
    let got = parse_stack("php, node@22,mysql").unwrap();
    assert_eq!(got[1].item, Item::Node);
    assert_eq!(got[1].version.as_deref(), Some("22"));
    assert!(parse_stack("php,cobol").is_err());
}

struct FakeRunner;

impl Runner for FakeRunner {
    fn run(&self, exe: &Path, _: &[String], _: &[(String, String)]) -> Result<Output> {
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        let (stdout, stderr) = match name.as_str() {
            "node.exe" => ("v22.11.0\n".to_string(), String::new()),
            "java.exe" => (String::new(), "openjdk version \"1.8.0_402\"".to_string()),
            _ => (String::new(), String::new()),
        };
        Ok(Output {
            code: 0,
            stdout,
            stderr,
        })
    }
    fn file_version(&self, _: &Path) -> Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

#[test]
fn what_is_on_the_pc_is_found_and_suggested_in_its_line() {
    let t = TestDir::new("setup-detect");
    let l = t.layout();
    let k = TestKey::new("setup-detect");
    let sys = t.path.join("sys");
    let aliases = t.path.join(r"Microsoft\WindowsApps");
    let own = l.root.join("bin").join("x");
    for (dir, exe) in [
        (&sys, "node.exe"),
        (&sys, "java.exe"),
        (&sys, "composer.bat"),
        (&aliases, "python.exe"),
        (&own, "git.exe"),
    ] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(exe), "").unwrap();
    }
    k.set_system_path(&sys.display().to_string(), ValueKind::Sz);
    k.set_user_path(
        &format!("{};{}", aliases.display(), own.display()),
        ValueKind::Sz,
    );
    let found = detect(&l, &k.user(), &k.system(), &FakeRunner);
    let got: Vec<(Item, Option<&str>)> = found
        .iter()
        .map(|d| (d.item, d.version.as_deref()))
        .collect();
    // Not the Store alias, not what is inside the root; a .bat is not run.
    assert_eq!(
        got,
        [
            (Item::Composer, None),
            (Item::Node, Some("22.11.0")),
            (Item::Java, Some("1.8.0")),
        ]
    );
    let s = suggested(&found);
    let version = |i: Item| s.iter().find(|p| p.item == i).unwrap().version.clone();
    assert_eq!(version(Item::Node).as_deref(), Some("22"));
    assert_eq!(version(Item::Java).as_deref(), Some("8"));
    assert!(s.iter().any(|p| p.item == Item::Php), "Composer needs PHP");
    let none = suggested(&[]);
    assert_eq!(none.len(), Item::SUGGESTED.len());
}

#[test]
fn the_folders_of_laragon_give_the_versions() {
    let t = TestDir::new("setup-laragon");
    for d in [
        r"php\php-8.1.2-Win32-vs16-x64",
        r"php\php-8.3.10-nts-Win32-vs16-x64",
        r"mysql\mysql-8.0.30-winx64",
    ] {
        fs::create_dir_all(t.path.join(d)).unwrap();
    }
    let mut out = Vec::new();
    detect::laragon(&t.path, &mut out);
    assert_eq!(out[0].version.as_deref(), Some("8.3.10"));
    assert_eq!(line_of(out[0].item, "8.3.10"), "8.3");
    assert_eq!(out[1].item, Item::Mysql);
}

struct FakeHost {
    steps: RefCell<Vec<Step>>,
    fail_on: Option<Step>,
}

impl Host for FakeHost {
    fn step(&self, step: Step, _: &Request) -> Result<()> {
        if self.fail_on == Some(step) {
            return Err(Error::BadData {
                what: "fake".into(),
                message: "no network".into(),
            });
        }
        self.steps.borrow_mut().push(step);
        Ok(())
    }
}

fn request() -> Request {
    Request {
        picks: resolve(&[pick(Item::Composer), pick(Item::Mysql)]).0,
        integrate: true,
        autostart: false,
        dns: true,
        https: true,
    }
}

#[test]
fn a_test_root_never_has_the_admin_step() {
    let r = request();
    let test = r.steps(Facts {
        real: false,
        vcredist_missing: true,
    });
    assert!(!test.contains(&Step::Admin));
    let real = r.steps(Facts {
        real: true,
        vcredist_missing: true,
    });
    assert_eq!(real[..2], [Step::Prepare, Step::Admin]);
    assert_eq!(real[real.len() - 2..], [Step::Services, Step::MysqlRoot]);
}

#[test]
fn only_a_mysql_made_by_the_setup_gets_the_password() {
    // A data folder that was there (from Laragon, say) keeps its root.
    let r = request();
    assert!(r.needs_password());
    let t = TestDir::new("setup-root");
    let l = t.layout();
    fs::create_dir_all(l.mysql_data_dir("8.4")).unwrap();
    let host = FakeHost {
        steps: RefCell::new(Vec::new()),
        fail_on: None,
    };
    assert!(run(&l, &r, Facts::default(), &host).unwrap());
    assert!(!host.steps.borrow().contains(&Step::MysqlRoot));
    assert!(!journal(&l).unwrap().mysql_made);

    // A new one gets it; a failure there resumes on it, still known.
    let t = TestDir::new("setup-root-new");
    let l = t.layout();
    let failing = FakeHost {
        steps: RefCell::new(Vec::new()),
        fail_on: Some(Step::MysqlRoot),
    };
    assert!(run(&l, &r, Facts::default(), &failing).is_err());
    assert!(journal(&l).unwrap().mysql_made);
    // The data folder is there now: the resume still sets the password.
    fs::create_dir_all(l.mysql_data_dir("8.4")).unwrap();
    let again = FakeHost {
        steps: RefCell::new(Vec::new()),
        fail_on: None,
    };
    assert!(run(&l, &r, Facts::default(), &again).unwrap());
    assert_eq!(*again.steps.borrow(), [Step::MysqlRoot]);
}

#[test]
fn a_setup_without_databases_asks_no_password() {
    let r = Request {
        picks: resolve(&[pick(Item::Php), pick(Item::Node)]).0,
        ..request()
    };
    assert!(!r.needs_password());
    assert!(!r.steps(Facts::default()).contains(&Step::MysqlRoot));
}

#[test]
fn the_ca_is_made_before_the_integration() {
    // NODE_EXTRA_CA_CERTS only goes in with the CA there (other PC, 15/12).
    let steps = request().steps(Facts::default());
    let at = |s: Step| steps.iter().position(|x| *x == s).unwrap();
    assert!(at(Step::Https) < at(Step::Integrate), "{steps:?}");
}

#[test]
fn a_setup_that_failed_resumes_where_it_stopped() {
    let t = TestDir::new("setup-run");
    let l = t.layout();
    let r = request();
    assert!(needed(&l));
    let failing = FakeHost {
        steps: RefCell::new(Vec::new()),
        fail_on: Some(Step::Install { item: Item::Mysql }),
    };
    assert!(run(&l, &r, Facts::default(), &failing).is_err());
    let j = journal(&l).unwrap();
    assert!(!j.finished);
    assert_eq!(j.failed.unwrap().step, Step::Install { item: Item::Mysql });
    // Stopped: still a first run.
    assert!(needed(&l));
    let text = fs::read_to_string(journal_path(&l)).unwrap();
    assert!(!text.to_lowercase().contains("password"), "{text}");

    let again = FakeHost {
        steps: RefCell::new(Vec::new()),
        fail_on: None,
    };
    assert!(run(&l, &r, Facts::default(), &again).unwrap());
    let done = again.steps.borrow();
    assert!(!done.contains(&Step::Prepare), "done before: {done:?}");
    assert_eq!(done[0], Step::Install { item: Item::Mysql });
    assert!(journal(&l).unwrap().finished);
    assert!(!needed(&l));
}

#[test]
fn a_configured_root_without_versions_is_not_a_first_run() {
    let t = TestDir::new("setup-mark");
    let l = t.layout();
    finish(&l).unwrap();
    assert!(!needed(&l));
    let other = TestDir::new("setup-mark-2");
    let l = other.layout();
    fake_build(&l, "php-8.3.36-1-nts-Win32-vs16-x64", None);
    assert!(!needed(&l), "a root with versions from before");
    discard(&l).unwrap();
}

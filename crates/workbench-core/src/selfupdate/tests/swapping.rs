//! The swap and the guardian: with a fake machine, and at the end with real
//! processes (this test executable in the place of `Workbench.exe`).

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::super::guard::{Host, run};
use super::super::journal::{lock, read_journal, save_journal};
use super::super::swap::start_guard_with;
use super::super::*;
use super::{sha, v};
use crate::error::{Error, Result};
use crate::install::download::FolderTrash;
use crate::layout::Layout;
use crate::platform::winproc;
use crate::testing::TestDir;

/// A root with the old executables and the new ones staged.
struct Root {
    _t: TestDir,
    l: Layout,
}

const OLD: &str = "0.24.0-rc.1";
const NEW: &str = "0.24.0-rc.2";

impl Root {
    fn new(tag: &str) -> Root {
        let t = TestDir::new(tag);
        let l = t.layout();
        for (dir, what) in [(l.root.clone(), "old"), (staged_dir(&l, &v(NEW)), "new")] {
            fs::create_dir_all(dir.join(r"bin\wb")).unwrap();
            fs::write(dir.join(APP), format!("app {what}")).unwrap();
            fs::write(dir.join(CLI), format!("wb {what}")).unwrap();
        }
        // New in this version: the root has none.
        fs::write(
            staged_dir(&l, &v(NEW)).join(r"bin\wb\LICENSE.txt"),
            "license",
        )
        .unwrap();
        fs::create_dir_all(l.data_dir()).unwrap();
        fs::write(l.settings_path(), "{\"schemaVersion\":1}").unwrap();
        Root { _t: t, l }
    }

    fn swap(&self) -> Swap {
        let source = staged_dir(&self.l, &v(NEW));
        let files = [APP, CLI, r"bin\wb\LICENSE.txt"]
            .iter()
            .map(|f| (f.to_string(), sha(&fs::read(source.join(f)).unwrap())))
            .collect();
        Swap {
            kind: Kind::Update,
            from: v(OLD),
            to: v(NEW),
            source,
            files,
            services: vec!["mysql".into()],
            window: false,
            args: vec!["--root".into(), "x".into()],
            wait_for: Some(41),
            notes: "notes".into(),
        }
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.l.root.join(rel)).unwrap()
    }

    /// Both executables are the ones of `what` (`old`, `new`).
    fn has(&self, what: &str) -> bool {
        self.read(APP) == format!("app {what}") && self.read(CLI) == format!("wb {what}")
    }

    fn trash(&self) -> FolderTrash {
        FolderTrash {
            dir: self.l.root.join("trash"),
        }
    }

    /// Changes the journal on disk.
    fn edit(&self, f: impl Fn(&mut Journal)) {
        let mut j = read_journal(&self.l).unwrap();
        f(&mut j);
        save_journal(&self.l, &j).unwrap();
    }
}

/// The processes of a test. Pid 41 is the Workbench in use.
struct Fake<'a> {
    root: &'a Root,
    /// What the Workbench that opens answers.
    answer: Option<&'static str>,
    exits: bool,
    cut_at: Cell<Option<Phase>>,
    opened: RefCell<Vec<(String, Vec<String>)>>,
    killed: RefCell<Vec<u32>>,
}

impl<'a> Fake<'a> {
    fn new(root: &'a Root) -> Fake<'a> {
        Fake {
            root,
            answer: Some(NEW),
            exits: true,
            cut_at: Cell::new(None),
            opened: RefCell::default(),
            killed: RefCell::default(),
        }
    }
}

impl Host for Fake<'_> {
    fn wait_exit(&self, pid: u32, _: Duration) -> bool {
        // Nothing is swapped while the Workbench in use is there.
        if pid == 41 {
            assert!(self.root.has("old"));
            return self.exits;
        }
        false
    }
    fn open(&self, exe: &Path, args: &[String]) -> Result<u32> {
        let what = fs::read_to_string(exe).unwrap();
        self.opened.borrow_mut().push((what, args.to_vec()));
        Ok(100 + self.opened.borrow().len() as u32)
    }
    fn answers(&self, _: &Layout) -> Option<String> {
        self.answer.map(str::to_string)
    }
    fn kill(&self, pid: u32) {
        self.killed.borrow_mut().push(pid);
    }
    fn sleep(&self, _: Duration) {}
    fn step(&self, phase: Phase) -> Result<()> {
        assert!(
            self.root.l.workbench_exe().is_file(),
            "the root is without a Workbench.exe"
        );
        if self.cut_at.get() == Some(phase) {
            self.cut_at.set(None);
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}

#[test]
fn the_swap_goes_forward_and_back() {
    let r = Root::new("swap-ok");
    let j = begin(&r.l, r.swap()).unwrap();
    // Only copied so far, with the settings beside.
    assert!(r.has("old"));
    assert_eq!(fs::read_to_string(j.backup.join(CLI)).unwrap(), "wb old");
    assert!(j.backup.join("settings.json").is_file());
    let h = Fake::new(&r);
    assert_eq!(run(&r.l, &h).unwrap(), Outcome::Updated(v(NEW)));
    assert!(r.has("new"));
    assert_eq!(r.read(r"bin\wb\LICENSE.txt"), "license");
    let want = vec![(
        "app new".to_string(),
        vec!["--tray".to_string(), "--root".into(), "x".into()],
    )];
    assert_eq!(*h.opened.borrow(), want);
    assert!(h.killed.borrow().is_empty());

    // The new one puts it away: the journal to the backup, nothing lost.
    let Startup::Finished(done) = startup(&r.l, &v(NEW)) else {
        panic!("not finished");
    };
    assert_eq!(done.phase, Phase::Done);
    assert_eq!(done.services, ["mysql"]);
    finish(&r.l, &r.trash(), &done).unwrap();
    assert_eq!(startup(&r.l, &v(NEW)), Startup::Normal);
    assert_eq!(finished_journal(&j.backup).unwrap().phase, Phase::Done);
    assert!(!staged_dir(&r.l, &v(NEW)).exists());
    assert_eq!(fs::read_dir(r.trash().dir).unwrap().count(), 1);

    // And back, only to an older version than the one in use.
    let b = rollback_target(&r.l, &v(NEW)).unwrap();
    assert_eq!((&b.info.version, &b.dir), (&v(OLD), &j.backup));
    assert_eq!(rollback_target(&r.l, &v(OLD)), None);
    let s = Swap::rollback(v(NEW), &b);
    begin(&r.l, s).unwrap();
    let mut h = Fake::new(&r);
    h.answer = Some(OLD);
    assert_eq!(run(&r.l, &h).unwrap(), Outcome::Updated(v(OLD)));
    assert!(r.has("old"));
}

#[test]
fn a_new_one_that_does_not_answer_goes_back() {
    for (answer, why) in [(None, "did not answer"), (Some(OLD), "is 0.24.0-rc.1")] {
        let r = Root::new("swap-back");
        begin(&r.l, r.swap()).unwrap();
        let mut h = Fake::new(&r);
        h.answer = answer;
        let Outcome::Reverted { to, error } = run(&r.l, &h).unwrap() else {
            panic!("not reverted");
        };
        assert_eq!(to, v(NEW));
        assert!(error.contains(why), "{error}");
        assert!(r.has("old"));
        // The new one was ended, and the old one opened.
        assert_eq!(*h.killed.borrow(), [101]);
        let opened: Vec<String> = h.opened.borrow().iter().map(|o| o.0.clone()).collect();
        assert_eq!(opened, ["app new", "app old"]);
        assert!(
            matches!(startup(&r.l, &v(OLD)), Startup::Finished(j) if j.phase == Phase::Reverted)
        );
    }
}

#[test]
fn a_cut_at_any_step_is_taken_up_again() {
    for (cut, answer) in [
        (Phase::Prepared, Some(NEW)),
        (Phase::Swapping, Some(NEW)),
        (Phase::Swapped, Some(NEW)),
        (Phase::Reverting, None),
    ] {
        let r = Root::new("swap-cut");
        begin(&r.l, r.swap()).unwrap();
        let mut h = Fake::new(&r);
        h.answer = answer;
        h.cut_at.set(Some(cut));
        assert!(run(&r.l, &h).is_err(), "{cut:?}");
        assert_eq!(read_journal(&r.l).unwrap().phase, cut);
        let next = startup(&r.l, &v(OLD));
        if cut == Phase::Prepared {
            // No file was touched: given up.
            assert!(matches!(next, Startup::Finished(j) if j.phase == Phase::Abandoned));
            assert!(r.has("old"));
            continue;
        }
        assert_eq!(next, Startup::Resume, "{cut:?}");
        let out = run(&r.l, &h).unwrap();
        assert_eq!(matches!(out, Outcome::Updated(_)), answer.is_some());
        assert!(r.has(if answer.is_some() { "new" } else { "old" }));
    }
}

#[test]
fn one_file_swapped_and_the_other_not() {
    // The PC went off between the two files.
    let half = |tag: &str| {
        let r = Root::new(tag);
        begin(&r.l, r.swap()).unwrap();
        r.edit(|j| {
            j.phase = Phase::Swapping;
            j.wait_for = None;
        });
        fs::write(r.l.workbench_exe(), "app new").unwrap();
        r
    };
    let r = half("swap-half");
    assert_eq!(startup(&r.l, &v(NEW)), Startup::Resume);
    run(&r.l, &Fake::new(&r)).unwrap();
    assert!(r.has("new"));

    // The download is gone in the meantime: the old ones go back.
    let r = half("swap-half-back");
    fs::remove_file(staged_dir(&r.l, &v(NEW)).join(CLI)).unwrap();
    assert!(matches!(
        run(&r.l, &Fake::new(&r)).unwrap(),
        Outcome::Reverted { .. }
    ));
    assert!(r.has("old"));
}

#[test]
fn a_swap_that_keeps_failing_goes_back_and_then_rests() {
    let r = Root::new("swap-tries");
    begin(&r.l, r.swap()).unwrap();
    r.edit(|j| {
        j.phase = Phase::Swapping;
        j.attempts = MAX_ATTEMPTS;
    });
    assert!(matches!(
        run(&r.l, &Fake::new(&r)).unwrap(),
        Outcome::Reverted { .. }
    ));
    r.edit(|j| {
        j.phase = Phase::Swapping;
        j.attempts = 6;
    });
    assert_eq!(startup(&r.l, &v(OLD)), Startup::Normal);
}

#[test]
fn the_workbench_in_use_has_to_exit() {
    let r = Root::new("swap-stays");
    begin(&r.l, r.swap()).unwrap();
    let mut h = Fake::new(&r);
    h.exits = false;
    assert!(matches!(run(&r.l, &h).unwrap(), Outcome::Abandoned { .. }));
    assert!(r.has("old"));
    assert!(h.opened.borrow().is_empty());
}

#[test]
fn a_workbench_held_open_is_not_swapped() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = Root::new("swap-held");
    begin(&r.l, r.swap()).unwrap();
    // FILE_SHARE_READ: it can be read, and not replaced.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(r.l.workbench_exe())
        .unwrap();
    assert!(matches!(
        run(&r.l, &Fake::new(&r)).unwrap(),
        Outcome::Reverted { .. }
    ));
    drop(held);
    assert!(r.has("old"));
}

#[test]
fn the_lock_says_who_moves() {
    let r = Root::new("swap-lock");
    assert_eq!(startup(&r.l, &v(OLD)), Startup::Normal);
    begin(&r.l, r.swap()).unwrap();
    assert!(!guard_alive(&r.l));
    {
        let _guard = lock(&r.l, Duration::ZERO).unwrap();
        assert!(guard_alive(&r.l));
        assert_eq!(startup(&r.l, &v(OLD)), Startup::Busy);
        r.edit(|j| j.phase = Phase::Swapped);
        assert_eq!(startup(&r.l, &v(NEW)), Startup::Wait);
        assert_eq!(
            wait_finished(&r.l, &v(NEW), Duration::from_millis(300)),
            None
        );
        // A second update does not start over the first.
        assert!(begin(&r.l, r.swap()).is_err());
    }
    assert!(begin(&r.l, r.swap()).is_err());
    // The guardian died after the new one opened: the new one confirms itself.
    let j = wait_finished(&r.l, &v(NEW), Duration::from_secs(1)).unwrap();
    assert_eq!(j.phase, Phase::Done);
}

#[test]
fn a_journal_of_somewhere_else_is_refused() {
    let r = Root::new("swap-hostile");
    begin(&r.l, r.swap()).unwrap();
    let good = read_journal(&r.l).unwrap();
    let bad = |f: &dyn Fn(&mut Journal)| {
        let mut j = good.clone();
        f(&mut j);
        save_journal(&r.l, &j).unwrap();
        assert!(read_journal(&r.l).is_err());
        assert!(run(&r.l, &Fake::new(&r)).is_err());
        assert_eq!(startup(&r.l, &v(OLD)), Startup::Normal);
    };
    bad(&|j| j.root = r"C:\other".into());
    bad(&|j| j.files[0].path = r"..\x.exe".into());
    bad(&|j| j.files[1].path = r"etc\sites.json".into());
    bad(&|j| j.source = r"C:\Temp\self-update-x".into());
    bad(&|j| j.backup = r"C:\Temp\1-update".into());
    bad(&|j| j.source = j.root.join(r"tmp\staging\self-update-x\.."));
    assert!(r.has("old"));
    for args in [
        vec![],
        vec!["x".to_string()],
        vec![r"C:\a\b\c.json".to_string()],
    ] {
        assert!(guard_main(&args).is_err());
    }
}

#[test]
fn a_guardian_that_does_not_start_changes_nothing() {
    let r = Root::new("swap-noguard");
    let j = begin(&r.l, r.swap()).unwrap();
    assert!(start_guard_with(&r.l, &j, &|_, _| Err(Error::Cancelled)).is_err());
    let j = journal(&r.l).unwrap();
    assert_eq!(j.phase, Phase::Abandoned);
    assert!(j.error.is_some() && r.has("old"));

    // The copy in the backup folder was changed: it is not run.
    let r = Root::new("swap-badguard");
    let j = begin(&r.l, r.swap()).unwrap();
    fs::write(j.backup.join(APP), "x").unwrap();
    let run_it = |_: &Path, _: &[String]| -> Result<u32> { panic!("it was run") };
    assert!(start_guard_with(&r.l, &j, &run_it).is_err());
    assert_eq!(journal(&r.l).unwrap().phase, Phase::Abandoned);
}

// ------------------------------------------------------------ real processes

/// `Workbench.exe` in the test below: this executable, with its version after
/// its own bytes. It answers the pipe until the file `stop` is there.
#[test]
#[ignore]
fn fake_workbench() {
    let exe = std::env::current_exe().unwrap();
    if exe.file_name().is_none_or(|n| n != "Workbench.exe") {
        return;
    }
    let root = exe.parent().unwrap();
    let bytes = fs::read(&exe).unwrap();
    let tail = String::from_utf8_lossy(&bytes[bytes.len() - 32..]).into_owned();
    let version = tail.trim_start_matches('_').to_string();
    if version == "0.24.0-rc.3" {
        std::process::exit(7);
    }
    crate::services::ipc::serve(
        &crate::services::ipc::pipe_name(&Layout::new(root)),
        std::sync::Arc::new(move |_| crate::services::ipc::Response {
            ok: true,
            version: Some(version.clone()),
            ..Default::default()
        }),
    )
    .unwrap();
    let start = Instant::now();
    while !root.join("stop").exists() && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Ends the fake of `pid` by its `stop` file.
fn stop_fake(root: &Path, pid: u32) {
    let stop = root.join("stop");
    fs::write(&stop, "").unwrap();
    let ended =
        winproc::Process::open(pid).map_or(true, |p| p.wait(Duration::from_secs(15)).is_some());
    assert!(ended, "the fake Workbench did not end");
    fs::remove_file(&stop).unwrap();
}

/// The real guardian with real processes: a `Workbench.exe` that is running,
/// a `wb.exe` that is running, the swap, the answer by the pipe, and a version
/// that closes at once.
#[test]
fn real_processes_are_swapped_and_put_back() {
    let t = TestDir::new("swap-real");
    let l = t.layout();
    let me = fs::read(std::env::current_exe().unwrap()).unwrap();
    let build = |version: &str| [me.clone(), format!("{version:_>32}").into_bytes()].concat();
    let args: Vec<String> = [
        "selfupdate::tests::swapping::fake_workbench",
        "--exact",
        "--ignored",
        "--test-threads=1",
    ]
    .map(String::from)
    .to_vec();
    fs::create_dir_all(l.wb_dir()).unwrap();
    fs::write(l.workbench_exe(), build(OLD)).unwrap();
    // A `wb.exe` that stays open: ping, with no console.
    let wb = l.root.join(CLI);
    let windows = std::env::var_os("SystemRoot").unwrap();
    fs::copy(PathBuf::from(windows).join(r"System32\PING.EXE"), &wb).unwrap();
    let mut open_wb = std::process::Command::new(&wb)
        .args(["-n", "120", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();

    let update = |from: &str, to: &str, pid: Option<u32>| {
        let source = staged_dir(&l, &v(to));
        fs::create_dir_all(source.join(r"bin\wb")).unwrap();
        fs::write(source.join(APP), build(to)).unwrap();
        fs::write(source.join(CLI), format!("wb {to}")).unwrap();
        let files = [APP, CLI]
            .iter()
            .map(|f| (f.to_string(), sha(&fs::read(source.join(f)).unwrap())))
            .collect();
        let s = Swap {
            kind: Kind::Update,
            from: v(from),
            to: v(to),
            source,
            files,
            services: Vec::new(),
            // With the window: libtest does not know `--tray`.
            window: true,
            args: args.clone(),
            wait_for: pid,
            notes: String::new(),
        };
        begin(&l, s).unwrap()
    };
    let exe = l.workbench_exe();
    let running = || winproc::running_under(&l.root, &["Workbench.exe"]);

    // The old one runs and exits when asked; the guardian waits for it.
    let old = winproc::spawn_detached(&l.workbench_exe(), &args).unwrap();
    let j = update(OLD, NEW, Some(old));
    let path = journal_path(&l).to_string_lossy().into_owned();
    let guard = std::thread::spawn({
        let path = path.clone();
        move || guard_main(&[path]).unwrap()
    });
    let start = Instant::now();
    while !guard_alive(&l) && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(startup(&l, &v(OLD)), Startup::Busy);
    stop_fake(&l.root, old);
    assert_eq!(guard.join().unwrap(), Outcome::Updated(v(NEW)));
    assert_eq!(running().len(), 1);
    // The `wb.exe` that runs went to the backup folder, still running.
    assert_eq!(fs::read_to_string(&wb).unwrap(), format!("wb {NEW}"));
    assert!(j.backup.join(r"in-use\wb.exe").is_file());
    assert!(open_wb.try_wait().unwrap().is_none());
    let _ = open_wb.kill();
    let _ = open_wb.wait();
    let trash = FolderTrash {
        dir: t.path.join("trash"),
    };
    finish(&l, &trash, &journal(&l).unwrap()).unwrap();

    // The next one closes as soon as it opens: the one before comes back.
    stop_fake(&l.root, running()[0]);
    update(NEW, "0.24.0-rc.3", None);
    let Outcome::Reverted { error, .. } = guard_main(&[path]).unwrap() else {
        panic!("not reverted");
    };
    assert!(error.contains("closed as soon"), "{error}");
    assert!(fs::read(&exe).unwrap() == build(NEW));
    for pid in running() {
        stop_fake(&l.root, pid);
    }
    assert!(running().is_empty());
}

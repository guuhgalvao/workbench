use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::testing::{TestDir, fake_build, fake_java_install, fake_node_install};

struct World {
    t: TestDir,
    l: crate::layout::Layout,
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    World { t, l }
}

impl World {
    fn folder(&self, name: &str) -> PathBuf {
        let d = self.t.path.join(name);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn command(&self, dir: &Path, name: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), b"x").unwrap();
    }

    fn env(&self) -> ShellEnv {
        ShellEnv::with_home(&self.t.path.join("home")).unwrap()
    }
}

fn path_of(entries: &[&Path]) -> String {
    entries
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn versions_of_a_folder_and_the_notes() {
    let w = world("shell-env");
    fake_build(&w.l, "php-8.4.8-nts-Win32-vs17-x64", None);
    fake_node_install(&w.l, "22.14.0", &[]);
    fake_java_install(&w.l, "21.0.7");
    let d = w.folder("p");
    fs::write(d.join(".nvmrc"), "22\n").unwrap();
    fs::write(d.join(".java-version"), "21\n").unwrap();
    fs::write(d.join(".bun-version"), "9\u{1b}[31m\n").unwrap();
    let got = env_for(&w.l, &d, "").unwrap();
    let java = w.l.java_dir().join("jdk-21.0.7-win-x64");
    assert_eq!(
        got.paths,
        [
            w.l.node_dir().join("node-v22.14.0-win-x64"),
            java.join("bin"),
        ]
    );
    assert_eq!(got.java_home, Some(java));
    assert_eq!(got.base, None);
    assert_eq!(got.notes.len(), 1, "{:?}", got.notes);
    assert!(!got.notes[0].contains('\u{1b}'));

    // Nothing asked, and a network folder: nothing.
    let empty = env_for(&w.l, &w.folder("empty"), "").unwrap();
    assert!(empty.paths.is_empty() && empty.notes.is_empty());
    let share = env_for(&w.l, Path::new(r"\\server\share"), "").unwrap();
    assert!(share.paths.is_empty());

    // ASCII on the wire.
    let mut far = got;
    far.notes = vec!["não".into()];
    let json = far.to_json();
    assert!(json.is_ascii() && json.contains(r"n\u00e3o"), "{json}");
}

#[test]
fn hidden_entries_move_before_what_hides_them() {
    let w = world("shell-base");
    let other = w.folder("other");
    let sdk = w.folder("sdk");
    w.command(&sdk, "sqlite3.exe");
    let node = w.l.node_current_link();
    let pnpm = w.l.pnpm_current_link();
    let sqlite = w.l.sqlite_current_link();
    w.command(&node, "node.exe");
    w.command(&node, "pnpm.cmd");
    w.command(&pnpm, "pnpm.exe");
    w.command(&sqlite, "sqlite3.exe");
    // Nothing foreign hides anything.
    let clean = path_of(&[&other, &pnpm, &node, &sqlite]);
    assert_eq!(env_for(&w.l, &other, &clean).unwrap().base, None);

    let path = path_of(&[&other, &sdk, &pnpm, &node, &sqlite]);
    let base = env_for(&w.l, &other, &path).unwrap().base.unwrap();
    assert_eq!(base.entries, [sqlite.display().to_string()]);
    assert_eq!(base.before, sdk.display().to_string());

    // The node moves; the pnpm ahead of it, with a command of the same name,
    // goes with it so it stays ahead.
    w.command(&sdk, "node.exe");
    let base = env_for(&w.l, &other, &path).unwrap().base.unwrap();
    let want: Vec<String> = [&pnpm, &node, &sqlite]
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    assert_eq!(base.entries, want);

    // A version folder ahead (a terminal of the app) is not foreign.
    let build = w.l.node_dir().join("node-v1-win-x64");
    w.command(&build, "node.exe");
    let path = path_of(&[&build, &node]);
    assert_eq!(env_for(&w.l, &other, &path).unwrap().base, None);
}

const MINE: &str = "# my profile\r\n$token = 'secret'\r\nSet-Alias g git\r\n";

#[test]
fn the_block_goes_in_and_out_leaving_the_rest() {
    let w = world("shell-profile");
    let env = w.env();
    let path = env.profile(ShellHost::Powershell);
    let hosts = [ShellHost::Powershell];

    // A new profile: UTF-8 with BOM, CRLF.
    let plan = plan_install(&w.l, &env, &hosts).unwrap();
    assert!(plan.changed && plan.writes_script && !path.exists() && !plan.script.exists());
    let backup = apply_hook(&w.l, &env, &plan).unwrap().unwrap();
    let written = fs::read(&path).unwrap();
    assert!(written.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert_eq!(fs::read(&plan.script).unwrap(), hook_script(&w.l));
    let status = hook_status(&w.l, &env).unwrap();
    assert_eq!(status.script_state, "current");
    assert!(status.hosts[0].installed && status.hosts[0].current);
    assert!(!status.hosts[1].found);
    // Twice is nothing.
    assert!(!plan_install(&w.l, &env, &hosts).unwrap().changed);
    // Undo of a profile that did not exist leaves it empty.
    let undo = plan_undo(&w.l, &env, &backup).unwrap();
    apply_hook(&w.l, &env, &undo).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"");

    // A file of the user, without BOM and without a final line break, and one
    // in UTF-16 with LF.
    let utf16: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain("a\nb\n".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let ansi = b"# caf\xE9\r\n$x = 1".to_vec();
    for (original, after_remove) in [
        (MINE.as_bytes().to_vec(), MINE.as_bytes().to_vec()),
        (ansi.clone(), [&ansi[..], b"\r\n"].concat()),
        (utf16.clone(), utf16.clone()),
    ] {
        fs::write(&path, &original).unwrap();
        let plan = plan_install(&w.l, &env, &hosts).unwrap();
        // The diff has only the block.
        let shown = serde_json::to_string(&plan).unwrap();
        assert!(
            !shown.contains("secret") && !shown.contains("Set-Alias"),
            "{shown}"
        );
        apply_hook(&w.l, &env, &plan).unwrap();
        let now = fs::read(&path).unwrap();
        assert!(now.starts_with(&original), "the rest is untouched");
        let plan = plan_remove(&w.l, &env, &ShellHost::ALL).unwrap();
        apply_hook(&w.l, &env, &plan).unwrap();
        assert_eq!(fs::read(&path).unwrap(), after_remove);
    }
}

#[test]
fn what_is_refused() {
    let w = world("shell-refused");
    let env = w.env();
    let path = env.profile(ShellHost::Powershell);
    let hosts = [ShellHost::Powershell];
    assert!(plan_install(&w.l, &env, &[ShellHost::Pwsh]).is_err());
    fs::create_dir_all(path.parent().unwrap()).unwrap();

    // Changed after the plan.
    fs::write(&path, MINE).unwrap();
    let plan = plan_install(&w.l, &env, &hosts).unwrap();
    fs::write(&path, "other").unwrap();
    assert!(apply_hook(&w.l, &env, &plan).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other");

    // Undo after an edit.
    let plan = plan_install(&w.l, &env, &hosts).unwrap();
    let backup = apply_hook(&w.l, &env, &plan).unwrap().unwrap();
    let mut edited = fs::read(&path).unwrap();
    edited.extend_from_slice(b"# more\r\n");
    fs::write(&path, edited).unwrap();
    assert!(plan_undo(&w.l, &env, &backup).is_err());
    assert!(plan_undo(&w.l, &env, &w.t.path).is_err());

    // A block without its end.
    fs::write(&path, format!("{BEGIN}\r\n")).unwrap();
    assert!(plan_remove(&w.l, &env, &ShellHost::ALL).is_err());

    // A prompt set after the block loses the hook.
    fs::write(&path, "").unwrap();
    apply_hook(&w.l, &env, &plan_install(&w.l, &env, &hosts).unwrap()).unwrap();
    let mut text = fs::read(&path).unwrap();
    text.extend_from_slice(b"oh-my-posh init pwsh | iex\r\n");
    fs::write(&path, text).unwrap();
    assert!(hook_status(&w.l, &env).unwrap().hosts[0].prompt_after);

    // The real profiles, from a test.
    let real = std::env::var_os("USERPROFILE").unwrap();
    assert!(ShellEnv::with_home(Path::new(&real)).is_err());
}

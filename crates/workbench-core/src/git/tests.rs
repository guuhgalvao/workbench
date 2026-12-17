use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::platform::exec::{Output, RealRunner, Runner};
use crate::testing::TestDir;

const SECRETS: &str = "[user]\n\tname = Ada Lovelace\n\temail = ada@example.com\n\
[url \"https://oauth2:SECRET-IN-HEADER@github.com/\"]\n\tinsteadOf = https://github.com/\n\
[http \"https://git.example.com/\"]\n\textraHeader = AUTHORIZATION: bearer SECRET-HEADER\n\
[credential \"https://user@host\"]\n\thelper = store --file=/x/SECRET-FILE\n\
[remote \"origin\"]\n\turl = https://user:SECRET-PASSWORD@host/repo.git\n\
[http]\n\textraHeader = Authorization: \\\n\t  SECRET-CONTINUED\n\
[core]\n\teditor=code --wait\n\
# https://me:SECRET-COMMENT@host\n";

fn env_in(tag: &str) -> (TestDir, Layout, GitEnv) {
    let t = TestDir::new(tag);
    let l = t.layout();
    let home = t.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let env = GitEnv::with_home(&l, &home).unwrap();
    (t, l, env)
}

/// A `git.exe` for the tests that run Git itself: the one on the PATH or the
/// one of Git for Windows; the tests are skipped without one.
fn real_git() -> Option<PathBuf> {
    let candidates = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join("git.exe"))
        .chain(std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"Git\cmd\git.exe")));
    candidates.into_iter().find(|p| p.is_file())
}

#[test]
fn the_masking_hides_every_secret_and_keeps_the_rest() {
    let m = mask(SECRETS);
    assert!(!m.contains("SECRET"), "{m}");
    assert!(m.contains("name = Ada Lovelace"));
    assert!(m.contains("email = ada@example.com"));
    assert!(m.contains("[url \"***\"]"));
    assert!(m.contains("[credential \"***\"]"));
    assert!(m.contains("editor=code --wait"));
    // The same text masked twice is the same text.
    assert_eq!(mask(&m), m);
    // A message is cleaned too.
    assert!(
        !redact("fatal: bad https://u:SECRET-X@h/r and password = SECRET-Y").contains("SECRET")
    );
}

#[test]
fn entries_read_the_keys_of_a_file() {
    let e = entries("[user]\n\tname = Ada\n[core] autocrlf=input\n[remote \"o\"]\n\turl = x\n");
    let get = |s: &str, k: &str| {
        e.iter()
            .find(|x| x.section == s && x.key == k)
            .map(|x| x.value.clone())
    };
    assert_eq!(get("user", "name").as_deref(), Some("Ada"));
    assert_eq!(get("core", "autocrlf").as_deref(), Some("input"));
    assert_eq!(
        e.iter().find(|x| x.key == "url").unwrap().sub.as_deref(),
        Some("o")
    );
}

#[test]
fn the_real_profile_is_refused_in_an_isolated_environment() {
    let t = TestDir::new("git-guard");
    let l = t.layout();
    let real = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE"));
    assert!(GitEnv::with_home(&l, &real).is_err());
    let env = GitEnv::with_home(&l, &t.path.join("home")).unwrap();
    assert!(env.guard(&real.join(".gitconfig")).is_err());
    assert!(env.guard(&real.join(".ssh").join("id_ed25519")).is_err());
    assert!(
        env.guard(&real.join(".config").join("git").join("ignore"))
            .is_err()
    );
    assert!(env.guard(&env.global).is_ok());
    // Every git run gets the profile from the environment, and no system file.
    let vars = env.command_env();
    for k in [
        "GIT_CONFIG_GLOBAL",
        "HOME",
        "XDG_CONFIG_HOME",
        "GIT_CONFIG_NOSYSTEM",
    ] {
        assert!(vars.iter().any(|(n, _)| n == k), "{k}");
    }
}

#[test]
fn a_change_is_checked_before_anything_is_planned() {
    let c = |k: &str, v: Option<&str>| Change {
        key: k.into(),
        value: v.map(str::to_string),
    };
    assert_eq!(
        validate(&c("USER.NAME", Some(" Ada "))).unwrap(),
        c("user.name", Some("Ada"))
    );
    assert!(
        validate(&c("credential.helper", Some("store"))).is_err(),
        "not a known key"
    );
    assert!(validate(&c("user.name", Some("a\nb"))).is_err());
    assert!(validate(&c("user.name", Some("-x"))).is_err());
    assert!(validate(&c("user.name", Some("  "))).is_err());
    assert!(validate(&c("core.autocrlf", Some("maybe"))).is_err());
    assert!(validate(&c("core.autocrlf", Some("input"))).is_ok());
    assert!(validate(&c("user.name", None)).is_ok());
}

#[test]
fn the_list_of_git_becomes_the_view_of_the_keys() {
    let (_t, _l, env) = env_in("git-view");
    let ours = env.workbench.to_string_lossy().replace('\\', "/");
    let theirs = env.global.to_string_lossy().replace('\\', "/");
    let text = format!(
        "system\0file:C:/Git/etc/gitconfig\0core.autocrlf\ntrue\0\
         system\0file:{ours}\0credential.helper\n\0system\0file:{ours}\0credential.helper\nmanager\0\
         system\0file:{ours}\0http.sslbackend\nschannel\0\
         global\0file:{theirs}\0user.name\nAda\0\
         global\0file:{theirs}\0core.autocrlf\ninput\0\
         global\0file:{theirs}\0url.https://t:SECRET@h/.insteadof\nhttps://h/\0\
         local\0file:.git/config\0user.name\nSomebody\0\
         worktree\0file:.git/config.worktree\0credential.helper\nother\0"
    );
    let v = parse_list_for_tests(&text, &env);
    let autocrlf = v.get("core.autocrlf").unwrap();
    assert_eq!(autocrlf.effective.as_deref(), Some("input"));
    assert_eq!(autocrlf.origin, Some(Origin::Global));
    assert_eq!(autocrlf.global.as_deref(), Some("input"));
    assert_eq!(v.value("user.name"), Some("Ada"));
    assert_eq!(v.credential_helpers, ["manager"]);
    assert_eq!(v.ssl_backend.as_deref(), Some("schannel"));
    assert!(!serde_json::to_string(&v).unwrap().contains("SECRET"));
    assert!(!v.ssh_windows);
    assert!(is_windows_ssh("C:/Windows/System32/OpenSSH/ssh.exe"));
}

#[test]
fn the_global_ignore_file_is_edited_with_a_backup() {
    let (_t, l, env) = env_in("git-ignore");
    let path = ignore_path(&env, None);
    assert!(path.ends_with(r".config\git\ignore"));
    assert_eq!(ignore_path(&env, Some("~/ign")), env.home.join("ign"));

    let plan = plan_edit(&l, &env, &path, &[".idea/".into(), "*.log".into()], &[]).unwrap();
    assert!(plan.changed && !plan.exists);
    assert!(plan.apply(&env).unwrap().is_none(), "no file, no backup");
    assert_eq!(read_patterns(&path).unwrap(), [".idea/", "*.log"]);

    // Adding again changes nothing; removing takes it out.
    assert!(
        !plan_edit(&l, &env, &path, &[".idea/".into()], &[])
            .unwrap()
            .changed
    );
    let plan = plan_edit(&l, &env, &path, &[], &["*.log".into()]).unwrap();
    assert!(
        plan.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .any(|x| x.text == "*.log")
    );
    let stale = plan.clone();
    let backup = plan.apply(&env).unwrap().expect("the file existed");
    assert_eq!(fs::read_to_string(backup).unwrap(), ".idea/\n*.log\n");
    assert_eq!(read_patterns(&path).unwrap(), [".idea/"]);
    // A plan of a file that has changed since is refused.
    assert!(stale.apply(&env).is_err());
    assert!(plan_edit(&l, &env, &path, &["#no".into()], &[]).is_err());
}

struct Keygen;
impl Runner for Keygen {
    fn run(
        &self,
        _: &Path,
        args: &[String],
        _: &[(String, String)],
    ) -> crate::error::Result<Output> {
        assert_eq!(args[0], "-lf");
        assert!(
            args[1].ends_with(".pub"),
            "ssh-keygen is only given a public key"
        );
        Ok(Output {
            code: 0,
            stdout: "256 SHA256:abc123 ada@example.com (ED25519)\n".into(),
            stderr: String::new(),
        })
    }
    fn file_version(&self, _: &Path) -> crate::error::Result<Option<(u16, u16, u16, u16)>> {
        Ok(None)
    }
}

#[test]
fn the_keys_come_from_the_public_files_and_a_private_one_is_never_opened() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_t, _l, env) = env_in("git-ssh");
    let dir = env.ssh_dir();
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("id_ed25519.pub"),
        "ssh-ed25519 AAAAC3Nza ada@example.com\n",
    )
    .unwrap();
    fs::write(dir.join("id_ed25519"), "PRIVATE-KEY-MATERIAL").unwrap();
    fs::write(dir.join("known_hosts"), "github.com ssh-ed25519 AAAA").unwrap();
    fs::write(dir.join("junk.pub"), "not a key").unwrap();
    // A key with no private half, and a private file nobody should read: held
    // open with no sharing, any attempt to open it fails.
    fs::write(dir.join("only_pub.pub"), "ssh-rsa AAAAB3 work\n").unwrap();
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.join("id_ed25519"))
        .unwrap();

    let keys = list_keys(&Keygen, &env, Path::new("ssh-keygen")).unwrap();
    assert_eq!(keys.len(), 2, "{keys:#?}");
    let k = &keys[0];
    assert_eq!(
        (k.name.as_str(), k.kind.as_str(), k.comment.as_str()),
        ("id_ed25519", "ssh-ed25519", "ada@example.com")
    );
    assert_eq!(k.fingerprint.as_deref(), Some("SHA256:abc123"));
    assert!(k.private_exists);
    assert!(!keys[1].private_exists);
    assert!(
        !serde_json::to_string(&keys)
            .unwrap()
            .contains("PRIVATE-KEY")
    );

    // Copying is the public file, and only that.
    assert!(
        read_public(&env, "id_ed25519")
            .unwrap()
            .starts_with("ssh-ed25519 ")
    );
    assert!(read_public(&env, "known_hosts").is_err());
    assert!(read_public(&env, "..\\x").is_err());
}

#[test]
fn a_new_key_never_overwrites_one() {
    let (_t, _l, env) = env_in("git-newkey");
    let dir = env.ssh_dir();
    fs::create_dir_all(&dir).unwrap();
    let key = plan_new_key(&env, "work", "ada@example.com").unwrap();
    assert!(key.args.windows(2).any(|w| w == ["-t", "ed25519"]));
    assert!(
        !key.args.iter().any(|a| a == "-N"),
        "the passphrase is typed in ssh-keygen"
    );
    fs::write(dir.join("work.pub"), "x").unwrap();
    assert!(plan_new_key(&env, "work", "ada@example.com").is_err());
    fs::write(dir.join("other"), "x").unwrap();
    assert!(plan_new_key(&env, "other", "ada@example.com").is_err());
    // generate() checks again right before running anything.
    assert!(generate(&env, Path::new("does-not-exist.exe"), &key, false).is_err());
    for bad in ["", "a/b", "a\\b", "..", "x.pub", ".hidden", "a b"] {
        assert!(valid_key_name(bad).is_err(), "{bad}");
    }
    assert!(plan_new_key(&env, "ok", "-oProxyCommand=calc").is_err());
}

#[test]
fn a_config_change_is_planned_on_a_copy_and_applied_with_a_backup() {
    let Some(git) = real_git() else {
        eprintln!("skipped: no git.exe found");
        return;
    };
    let (_t, l, mut env) = env_in("git-config");
    env.exe = git;
    fs::write(&env.global, SECRETS).unwrap();
    let before = fs::read(&env.global).unwrap();

    let set = |k: &str, v: &str| Change {
        key: k.into(),
        value: Some(v.into()),
    };
    let plan = plan_changes(
        &l,
        &RealRunner,
        &env,
        Scope::Global,
        &[
            set("user.name", "Grace Hopper"),
            set("core.autocrlf", "input"),
        ],
    )
    .unwrap();
    assert!(plan.changed && plan.exists);
    assert_eq!(
        fs::read(&env.global).unwrap(),
        before,
        "planning writes nothing"
    );
    let shown = serde_json::to_string(&plan).unwrap();
    assert!(
        !shown.contains("SECRET"),
        "only the masked diff leaves: {shown}"
    );
    assert!(shown.contains("Grace Hopper"));
    assert!(
        !l.tmp_dir().join("git").read_dir().unwrap().any(|_| true),
        "the copy is gone"
    );

    let backup = plan.apply(&env).unwrap().unwrap();
    assert_eq!(fs::read(backup).unwrap(), before);
    let now = fs::read_to_string(&env.global).unwrap();
    assert!(
        now.contains("name = Grace Hopper") && now.contains("SECRET-IN-HEADER"),
        "the rest is kept as it was"
    );
    let view = read_view(&RealRunner, &env).unwrap();
    assert_eq!(view.value("user.name"), Some("Grace Hopper"));
    assert_eq!(
        view.get("core.autocrlf").unwrap().origin,
        Some(Origin::Global)
    );
    assert!(!serde_json::to_string(&view).unwrap().contains("SECRET"));

    // Taking a value out, and one that is not there.
    let unset = |k: &str| Change {
        key: k.into(),
        value: None,
    };
    let plan = plan_changes(
        &l,
        &RealRunner,
        &env,
        Scope::Global,
        &[unset("core.autocrlf"), unset("user.signingKey")],
    )
    .unwrap();
    plan.apply(&env).unwrap();
    assert!(
        read_view(&RealRunner, &env)
            .unwrap()
            .get("core.autocrlf")
            .unwrap()
            .global
            .is_none()
    );
}

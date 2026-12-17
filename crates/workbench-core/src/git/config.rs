//! The keys of the Git config the Git page edits, read with `git config
//! --list` and changed on a copy of the file with `git config --file`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;

use super::{FilePlan, GitEnv, redact};
use crate::error::{Error, Result};
use crate::layout::Layout;
use crate::platform::exec::Runner;

/// How a key's value is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Any text of one line.
    Text,
    /// One of these.
    Choice(&'static [&'static str]),
}

/// A key the screen and `wb git config` can set.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    pub key: &'static str,
    pub kind: Kind,
}

/// The keys, in the order of the screen.
pub const KNOWN: [Known; 10] = [
    Known {
        key: "user.name",
        kind: Kind::Text,
    },
    Known {
        key: "user.email",
        kind: Kind::Text,
    },
    Known {
        key: "init.defaultBranch",
        kind: Kind::Text,
    },
    Known {
        key: "core.autocrlf",
        kind: Kind::Choice(&["true", "input", "false"]),
    },
    Known {
        key: "core.editor",
        kind: Kind::Text,
    },
    Known {
        key: "pull.rebase",
        kind: Kind::Choice(&["true", "false"]),
    },
    Known {
        key: "core.sshCommand",
        kind: Kind::Text,
    },
    Known {
        key: "gpg.format",
        kind: Kind::Choice(&["ssh"]),
    },
    Known {
        key: "user.signingKey",
        kind: Kind::Text,
    },
    Known {
        key: "commit.gpgSign",
        kind: Kind::Choice(&["true", "false"]),
    },
];

/// Every key, in the order of the screen.
pub fn all_known() -> impl Iterator<Item = Known> {
    KNOWN.into_iter()
}

/// The known key written as `key` in any case.
pub fn known(key: &str) -> Option<Known> {
    all_known().find(|k| k.key.eq_ignore_ascii_case(key))
}

/// Where a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    /// The `.gitconfig` of the user.
    Global,
    /// `etc\git\gitconfig`, included by every Git of Workbench.
    Workbench,
}

impl Scope {
    pub fn file(self, env: &GitEnv) -> PathBuf {
        match self {
            Scope::Global => env.global.clone(),
            Scope::Workbench => env.workbench.clone(),
        }
    }
}

/// A change to make: set a value, or take it out (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub value: Option<String>,
}

fn bad(what: &str, message: impl Into<String>) -> Error {
    Error::BadData {
        what: what.to_string(),
        message: message.into(),
    }
}

/// Checks a change and gives it with the key in its canonical case.
pub fn validate(change: &Change) -> Result<Change> {
    let k = known(&change.key).ok_or_else(|| {
        bad(
            &change.key,
            format!(
                "not a key Workbench changes (it changes: {})",
                all_known().map(|k| k.key).collect::<Vec<_>>().join(", ")
            ),
        )
    })?;
    let Some(value) = &change.value else {
        return Ok(Change {
            key: k.key.to_string(),
            value: None,
        });
    };
    let v = value.trim();
    if v.is_empty() {
        return Err(bad(k.key, "the value is empty (use unset to take it out)"));
    }
    if v.len() > 1024 || v.chars().any(|c| c.is_control()) {
        return Err(bad(k.key, "the value must be one line of plain text"));
    }
    if v.starts_with('-') {
        return Err(bad(k.key, "the value cannot start with -"));
    }
    if let Kind::Choice(options) = k.kind
        && !options.contains(&v)
    {
        return Err(bad(
            k.key,
            format!("must be one of: {}", options.join(", ")),
        ));
    }
    Ok(Change {
        key: k.key.to_string(),
        value: Some(v.to_string()),
    })
}

static COPY_SEQ: AtomicU32 = AtomicU32::new(0);

fn run_git(
    runner: &dyn Runner,
    env: &GitEnv,
    args: &[&str],
    ok_codes: &[i32],
) -> Result<crate::platform::exec::Output> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let out = runner.run(&env.exe, &args, &env.command_env())?;
    if out.code != 0 && !ok_codes.contains(&out.code) {
        return Err(bad(
            "git config",
            format!(
                "git exited with {}: {}",
                out.code,
                redact(out.stderr.trim())
            ),
        ));
    }
    Ok(out)
}

/// Plans `changes` in the file of `scope`: they are made on a copy in
/// `tmp\git` with `git config --file`, and the plan has the masked diff.
/// Nothing is written to the file.
pub fn plan_changes(
    layout: &Layout,
    runner: &dyn Runner,
    env: &GitEnv,
    scope: Scope,
    changes: &[Change],
) -> Result<FilePlan> {
    let changes = changes.iter().map(validate).collect::<Result<Vec<_>>>()?;
    let path = scope.file(env);
    env.guard(&path)?;
    let current = match fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::io(&path, e)),
    };
    let dir = layout.tmp_dir().join("git");
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let copy = dir.join(format!(
        "{}-{}-{}.gitconfig",
        crate::platform::winapi::local_timestamp(),
        std::process::id(),
        COPY_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&copy, current.as_deref().unwrap_or("")).map_err(|e| Error::io(&copy, e))?;
    let result = (|| {
        let file = copy.to_string_lossy().into_owned();
        for c in &changes {
            match &c.value {
                // Exit code 5: the key was not there, which is what was asked.
                None => run_git(
                    runner,
                    env,
                    &["config", "--file", &file, "--unset-all", &c.key],
                    &[5],
                )?,
                Some(v) => run_git(runner, env, &["config", "--file", &file, &c.key, v], &[])?,
            };
        }
        fs::read_to_string(&copy).map_err(|e| Error::io(&copy, e))
    })();
    let _ = fs::remove_file(&copy);
    let new = result?;
    let what = match scope {
        Scope::Global => "gitconfig",
        Scope::Workbench => "git-config",
    };
    Ok(FilePlan::build(layout, &path, current, new, what, true))
}

/// Where a value of the view comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    Global,
    Workbench,
    /// The system file of the Git, a repository or the command line.
    Other,
}

/// One key of the screen: what Git uses and what each file says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyState {
    pub key: String,
    pub effective: Option<String>,
    pub origin: Option<Origin>,
    pub global: Option<String>,
    pub workbench: Option<String>,
    /// The values are one of these.
    pub choices: Option<Vec<String>>,
}

/// What `git config --list` says about the keys of the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    pub keys: Vec<KeyState>,
    /// The credential helpers in effect (a later empty value clears the
    /// ones before it). Their names only.
    pub credential_helpers: Vec<String>,
    pub ssl_backend: Option<String>,
    pub excludes_file: Option<String>,
    pub global_path: PathBuf,
    pub workbench_path: PathBuf,
    /// `core.sshCommand` is the OpenSSH of Windows.
    pub ssh_windows: bool,
}

impl ConfigView {
    pub fn get(&self, key: &str) -> Option<&KeyState> {
        self.keys.iter().find(|k| k.key.eq_ignore_ascii_case(key))
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|k| k.effective.as_deref())
    }
}

fn norm(path: &str) -> String {
    path.to_lowercase().replace('/', "\\")
}

/// `core.sshCommand` points at the OpenSSH that comes with Windows.
pub fn is_windows_ssh(command: &str) -> bool {
    norm(command).contains("system32\\openssh")
}

/// Parses the output of `git config --list --show-scope --show-origin -z`:
/// `scope NUL origin NUL key NL value NUL` for each entry.
fn parse_list(text: &str, env: &GitEnv) -> ConfigView {
    let fields: Vec<&str> = text.split('\0').collect();
    let workbench = norm(&env.workbench.to_string_lossy());
    let mut seen: Vec<(String, String, Origin)> = Vec::new();
    let mut helpers: Vec<String> = Vec::new();
    for e in fields.chunks(3).filter(|c| c.len() == 3) {
        let (scope, origin, kv) = (e[0], norm(e[1].trim_start_matches("file:")), e[2]);
        // The settings of the repository `wb` runs in are not the user's.
        if matches!(scope, "local" | "worktree") {
            continue;
        }
        let (key, value) = kv.split_once('\n').unwrap_or((kv, ""));
        let key = key.to_string();
        let from = if origin == workbench || origin.ends_with("etc\\git\\gitconfig") {
            Origin::Workbench
        } else if scope == "global" {
            Origin::Global
        } else {
            Origin::Other
        };
        if key.eq_ignore_ascii_case("credential.helper") {
            if value.is_empty() {
                helpers.clear();
            } else {
                helpers.push(value.to_string());
            }
        }
        seen.push((key, value.to_string(), from));
    }
    let last = |key: &str, only: Option<Origin>| {
        seen.iter()
            .rev()
            .find(|(k, _, o)| k.eq_ignore_ascii_case(key) && only.is_none_or(|w| w == *o))
            .map(|(_, v, o)| (v.clone(), *o))
    };
    let keys: Vec<KeyState> = all_known()
        .map(|k| {
            let eff = last(k.key, None);
            KeyState {
                key: k.key.to_string(),
                origin: eff.as_ref().map(|(_, o)| *o),
                effective: eff.map(|(v, _)| v),
                global: last(k.key, Some(Origin::Global)).map(|(v, _)| v),
                workbench: last(k.key, Some(Origin::Workbench)).map(|(v, _)| v),
                choices: match k.kind {
                    Kind::Choice(c) => Some(c.iter().map(|s| s.to_string()).collect()),
                    Kind::Text => None,
                },
            }
        })
        .collect();
    let ssh_windows = keys
        .iter()
        .find(|k| k.key == "core.sshCommand")
        .and_then(|k| k.effective.as_deref())
        .is_some_and(is_windows_ssh);
    ConfigView {
        keys,
        credential_helpers: helpers,
        ssl_backend: last("http.sslBackend", None).map(|(v, _)| v),
        excludes_file: last("core.excludesFile", None).map(|(v, _)| v),
        global_path: env.global.clone(),
        workbench_path: env.workbench.clone(),
        ssh_windows,
    }
}

/// Reads the config Git sees (system, Workbench, global), keeping only what
/// the screen shows. The rest of it (URLs with logins, tokens) is dropped
/// here, not masked.
pub fn read_view(runner: &dyn Runner, env: &GitEnv) -> Result<ConfigView> {
    let out = run_git(
        runner,
        env,
        &["config", "--list", "--show-scope", "--show-origin", "-z"],
        &[],
    )?;
    Ok(parse_list(&out.stdout, env))
}

#[cfg(test)]
pub(super) fn parse_list_for_tests(text: &str, env: &GitEnv) -> ConfigView {
    parse_list(text, env)
}

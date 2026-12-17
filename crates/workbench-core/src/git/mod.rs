//! The user's Git (phase 18): the global `.gitconfig`, the settings of
//! Workbench, the global ignore file and the SSH keys.
//!
//! This is the only code of Workbench that writes into `%USERPROFILE%`, and
//! only in three places (rule 8): the global `.gitconfig`, the global ignore
//! file, and new keys in `.ssh` (by `ssh-keygen`, never over an existing
//! file). Every write is a [`FilePlan`]: the diff first (secrets masked), a
//! dated backup in `data\backup`, the hash of the original checked, then the
//! replacement. A private key is never opened, shown, copied or logged, and a
//! passphrase never passes through Workbench.
//!
//! Every path comes from a [`GitEnv`], and every `git` run gets
//! `GIT_CONFIG_GLOBAL`, `HOME` and (when set) `XDG_CONFIG_HOME` from it, so a
//! test (or `wb --home`) points them all at a temporary folder.

mod config;
mod fileplan;
mod ignore;
mod ssh;
mod text;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::layout::Layout;

pub use config::*;
pub use fileplan::FilePlan;
pub use ignore::*;
pub use ssh::*;
pub use text::{Entry, entries, mask, redact};

/// Where the user's Git files are and how to run `git` against them.
#[derive(Debug, Clone)]
pub struct GitEnv {
    /// `git.exe` (`bin\git\current\cmd`).
    pub exe: PathBuf,
    /// The home of the user (`%USERPROFILE%`, or a test folder).
    pub home: PathBuf,
    /// The global config file.
    pub global: PathBuf,
    /// `XDG_CONFIG_HOME`, when it is set (always, in a test).
    pub xdg: Option<PathBuf>,
    /// `etc\git\gitconfig`.
    pub workbench: PathBuf,
    /// A test: the system config is left out and the real profile is
    /// refused.
    pub isolated: bool,
}

impl GitEnv {
    /// The profile of this PC, resolved as Git for Windows does: the global
    /// file is `GIT_CONFIG_GLOBAL`, else `<home>\.gitconfig`, and the home is
    /// `HOME`, else `HOMEDRIVE`+`HOMEPATH`, else `USERPROFILE`.
    pub fn real(layout: &Layout) -> Result<Self> {
        let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty());
        let home = var("HOME")
            .map(PathBuf::from)
            .or_else(|| match (var("HOMEDRIVE"), var("HOMEPATH")) {
                (Some(d), Some(p)) => {
                    let mut s = d;
                    s.push(p);
                    Some(PathBuf::from(s))
                }
                _ => None,
            })
            .or_else(|| var("USERPROFILE").map(PathBuf::from))
            .ok_or_else(|| Error::BadData {
                what: "the home folder".into(),
                message: "neither HOME nor USERPROFILE is set".into(),
            })?;
        let global = var("GIT_CONFIG_GLOBAL")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".gitconfig"));
        Ok(Self {
            exe: layout.git_cmd_dir().join("git.exe"),
            global,
            xdg: var("XDG_CONFIG_HOME").map(PathBuf::from),
            home,
            workbench: layout.git_config(),
            isolated: false,
        })
    }

    /// The profile a run uses: `home` (the hidden `--home`) when given, the
    /// real one for the real root, and, for any other root (a fake root of a
    /// test), a `tmp\home` of that root: a fake root never reaches the real
    /// `%USERPROFILE%`.
    pub fn for_layout(layout: &Layout, home: Option<&Path>) -> Result<Self> {
        match home {
            Some(h) => Self::with_home(layout, h),
            None if !layout.is_real() => Self::with_home(layout, &layout.tmp_dir().join("home")),
            None => Self::real(layout),
        }
    }

    /// A profile in a folder of its own (a test, or `wb --home` next to
    /// `--root`): refused when it is the real one.
    pub fn with_home(layout: &Layout, home: &Path) -> Result<Self> {
        let env = Self {
            exe: layout.git_cmd_dir().join("git.exe"),
            home: home.to_path_buf(),
            global: home.join(".gitconfig"),
            xdg: Some(home.join(".config")),
            workbench: layout.git_config(),
            isolated: true,
        };
        env.guard(home)?;
        env.guard(&env.global)?;
        Ok(env)
    }

    /// `<home>\.ssh`.
    pub fn ssh_dir(&self) -> PathBuf {
        self.home.join(".ssh")
    }

    /// `XDG_CONFIG_HOME`, or `<home>\.config`.
    pub fn xdg_dir(&self) -> PathBuf {
        self.xdg
            .clone()
            .unwrap_or_else(|| self.home.join(".config"))
    }

    /// The global ignore file when `core.excludesFile` is not set.
    pub fn default_ignore(&self) -> PathBuf {
        self.xdg_dir().join("git").join("ignore")
    }

    /// The environment of every `git` run.
    pub fn command_env(&self) -> Vec<(String, String)> {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let mut v = vec![
            ("GIT_CONFIG_GLOBAL".to_string(), s(&self.global)),
            ("HOME".to_string(), s(&self.home)),
            ("GIT_TERMINAL_PROMPT".to_string(), "0".to_string()),
            ("GIT_OPTIONAL_LOCKS".to_string(), "0".to_string()),
        ];
        if let Some(x) = &self.xdg {
            v.push(("XDG_CONFIG_HOME".to_string(), s(x)));
        }
        if self.isolated {
            v.push(("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()));
        }
        v
    }

    /// In an isolated environment, refuses a path that is one of the three
    /// places of the real profile Workbench writes to (the guard of the
    /// tests: nothing in them may touch the real `%USERPROFILE%`).
    pub(crate) fn guard(&self, path: &Path) -> Result<()> {
        if !self.isolated {
            return Ok(());
        }
        let Some(real) = std::env::var_os("USERPROFILE") else {
            return Ok(());
        };
        let norm = |p: &Path| {
            p.to_string_lossy()
                .to_lowercase()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_string()
        };
        let (p, r) = (norm(path), norm(Path::new(&real)));
        let inside = |dir: String| p == dir || p.starts_with(&format!("{dir}\\"));
        if p == r
            || p == format!("{r}\\.gitconfig")
            || inside(format!("{r}\\.ssh"))
            || inside(format!("{r}\\.config\\git"))
        {
            return Err(Error::BadData {
                what: path.display().to_string(),
                message: "refused: this is the real user profile and the environment is isolated"
                    .into(),
            });
        }
        Ok(())
    }
}

/// The first `git.exe` the PATH finds (what a terminal would run), and
/// whether it is the Git of Workbench.
pub fn path_git(layout: &Layout) -> Option<(PathBuf, bool)> {
    let path = std::env::var_os("PATH")?;
    let ours = layout.git_cmd_dir();
    std::env::split_paths(&path)
        .map(|d| d.join("git.exe"))
        .find(|p| p.is_file())
        .map(|p| {
            let is_ours = p.parent().is_some_and(|d| {
                d.to_string_lossy()
                    .eq_ignore_ascii_case(&ours.to_string_lossy())
            });
            (p, is_ours)
        })
}

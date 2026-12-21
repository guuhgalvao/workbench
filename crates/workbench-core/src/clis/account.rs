//! The account connected to a CLI: only the identity (a login, an e-mail, an
//! ARN), taken from the output by the rule of the manifest. The rest of the
//! output is never kept, logged or put in an error; a value that looks like a
//! secret is dropped.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use super::manifest::{Cli, Parse};
use crate::platform::exec::Runner;

/// What was found.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub state: AccountState,
    /// The identity; only with [`AccountState::SignedIn`].
    pub identity: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AccountState {
    SignedIn,
    /// It answered without an identity (not signed in).
    SignedOut,
    /// It asks a server: not run without the person asking.
    NotAsked,
    /// The CLI has no account, or it is not there.
    None,
    /// It did not answer, or not in the expected way.
    Failed,
}

/// The time an account command may take (a network one included).
pub const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(20);

const MAX: usize = 200;

/// Known token prefixes (GitHub, Slack, OpenAI-style, a JWT).
const TOKEN_PREFIXES: &[&str] = &[
    "gho_",
    "ghp_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "xox",
    "sk-",
    "eyJ",
    "FlyV1",
    "fo1_",
];

/// True for a value that could be a secret: a known token prefix, or a long
/// run of letters and digits without spaces, `@`, `:` or `/` (an identity has
/// one of those, or is short).
pub fn looks_secret(v: &str) -> bool {
    if TOKEN_PREFIXES.iter().any(|p| v.starts_with(p)) {
        return true;
    }
    let plain = !v.contains([' ', '@', ':', '/', '\\']);
    plain && v.len() >= 32
}

fn clean(v: &str) -> Option<String> {
    let v = v.trim().trim_matches('"').trim();
    if v.is_empty() || v.len() > MAX || v.chars().any(char::is_control) || looks_secret(v) {
        return None;
    }
    Some(v.to_string())
}

/// The identity in `stdout`, by `parse`.
pub fn parse(stdout: &str, parse: &Parse) -> Option<String> {
    match parse {
        Parse::Line => stdout
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .and_then(clean),
        Parse::After { prefix } => stdout
            .lines()
            .map(str::trim)
            .find_map(|l| l.strip_prefix(prefix.as_str()))
            .and_then(clean),
        Parse::Json { pointer } => {
            let v: serde_json::Value = serde_json::from_str(stdout).ok()?;
            v.pointer(pointer)?.as_str().and_then(clean)
        }
    }
}

/// Asks `exe` (a copy of `cli`) for the account. A network command runs only
/// with `network`.
pub fn account(runner: &dyn Runner, cli: &Cli, exe: Option<&Path>, network: bool) -> AccountView {
    let view = |state, identity| AccountView {
        id: cli.id.clone(),
        state,
        identity,
    };
    let (Some(a), Some(exe)) = (&cli.account, exe) else {
        return view(AccountState::None, None);
    };
    if a.network && !network {
        return view(AccountState::NotAsked, None);
    }
    match runner.run_timeout(exe, &a.args, cli.run_env(), ACCOUNT_TIMEOUT) {
        Ok(out) => match parse(&out.stdout, &a.parse) {
            Some(id) if out.code == 0 => view(AccountState::SignedIn, Some(id)),
            _ if out.code == 0 => view(AccountState::SignedOut, None),
            // A CLI that is not signed in often ends with an error code.
            _ => view(AccountState::SignedOut, None),
        },
        Err(_) => view(AccountState::Failed, None),
    }
}

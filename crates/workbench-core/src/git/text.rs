//! Reading and masking the text of a Git config file (`.gitconfig`, the
//! settings of Workbench) without running Git.
//!
//! The masking is what keeps a secret out of the diffs, the screens, the
//! logs and the errors: Git config files can hold tokens in the value of a
//! key (`extraheader`), in a URL (`https://user:TOKEN@host`) and even in the
//! name of a section (`[url "https://oauth2:TOKEN@github.com/"]`). Both texts
//! of a diff are masked before it is made; the text that is written is never
//! the masked one.

use std::sync::LazyLock;

use regex::Regex;

/// One `key = value` of a config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Lowercase, as Git compares it.
    pub section: String,
    /// The subsection, as written (`[remote "origin"]` has `origin`).
    pub sub: Option<String>,
    /// Lowercase.
    pub key: String,
    pub value: String,
}

/// A `[section]`, `[section "sub"]` or `[section.sub]` line: the section, the
/// subsection and what follows the `]` on the same line.
fn header(line: &str) -> Option<(String, Option<String>, &str)> {
    let t = line.trim_start();
    let body = t.strip_prefix('[')?;
    let name_end = body
        .find(|c: char| c.is_whitespace() || c == '"' || c == '.' || c == ']')
        .unwrap_or(body.len());
    let name = body[..name_end].to_ascii_lowercase();
    let rest = &body[name_end..];
    if let Some(r) = rest.strip_prefix(']') {
        return Some((name, None, r));
    }
    if let Some(r) = rest.strip_prefix('.') {
        let end = r.find(']')?;
        return Some((name, Some(r[..end].to_string()), &r[end + 1..]));
    }
    let r = rest.trim_start().strip_prefix('"')?;
    let mut sub = String::new();
    let mut chars = r.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                if let Some((_, n)) = chars.next() {
                    sub.push(n);
                }
            }
            '"' => {
                let after = r[i + 1..].trim_start().strip_prefix(']')?;
                return Some((name, Some(sub), after));
            }
            c => sub.push(c),
        }
    }
    None
}

/// `key`, `key = value` or `key=value`: the key (lowercase) and the value
/// (trimmed, a bare `key` has an empty one).
fn key_value(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
        return None;
    }
    let end = t
        .find(|c: char| c == '=' || c.is_whitespace())
        .unwrap_or(t.len());
    let key = &t[..end];
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let rest = t[end..].trim_start();
    let value = rest.strip_prefix('=').map(str::trim).unwrap_or("");
    Some((key.to_ascii_lowercase(), value.to_string()))
}

/// The value ends in an odd number of backslashes: the next line continues it.
fn continues(line: &str) -> bool {
    line.trim_end()
        .chars()
        .rev()
        .take_while(|c| *c == '\\')
        .count()
        % 2
        == 1
}

/// Every `key = value` of `text` (a value continued on the next lines and
/// inline comments are not followed: this is for keys that are single lines).
pub fn entries(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut cur: (String, Option<String>) = (String::new(), None);
    let mut skipping = false;
    for line in text.lines() {
        if skipping {
            skipping = continues(line);
            continue;
        }
        let mut body = line;
        if let Some((sec, sub, rest)) = header(line) {
            cur = (sec, sub);
            body = rest;
        }
        if let Some((key, value)) = key_value(body) {
            skipping = continues(body);
            out.push(Entry {
                section: cur.0.clone(),
                sub: cur.1.clone(),
                key,
                value,
            });
        }
    }
    out
}

static USERINFO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"://[^/\s@"']+@"#).expect("userinfo pattern"));
static SECRET_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)((?:extraheader|password|passwd|token|secret)\S*\s*[=:]\s*).*")
        .expect("secret pattern")
});

/// Sections whose subsection name can carry a secret (`url`, `credential`,
/// `http` hold URLs with a login).
const SECRET_SUB: [&str; 3] = ["url", "credential", "http"];

/// A key whose value is never shown.
fn sensitive(section: &str, key: &str, value: &str) -> bool {
    section == "credential"
        || (section == "url" && (key == "insteadof" || key == "pushinsteadof"))
        || key.ends_with("extraheader")
        || matches!(key, "password" | "token" | "proxy" | "sslkey")
        || USERINFO.is_match(value)
}

/// `text` with the secrets hidden: the values of the sensitive keys (and the
/// lines that continue them), the subsection names of `url`, `credential`
/// and `http`, and any `user:password@` of a URL anywhere.
pub fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut section = String::new();
    let mut skipping = false;
    for line in text.split_inclusive('\n') {
        let (body, eol) = match line.strip_suffix("\r\n") {
            Some(b) => (b, "\r\n"),
            None => match line.strip_suffix('\n') {
                Some(b) => (b, "\n"),
                None => (line, ""),
            },
        };
        if skipping {
            skipping = continues(body);
            continue;
        }
        let mut shown = String::new();
        let mut rest = body;
        if let Some((sec, sub, after)) = header(body) {
            section = sec.clone();
            shown.push('[');
            shown.push_str(&sec);
            if sub.is_some() {
                if SECRET_SUB.contains(&sec.as_str()) {
                    shown.push_str(" \"***\"");
                } else if let Some(s) = &sub {
                    shown.push_str(&format!(
                        " \"{}\"",
                        s.replace('\\', "\\\\").replace('"', "\\\"")
                    ));
                }
            }
            shown.push(']');
            rest = after;
            if rest.trim().is_empty() {
                out.push_str(&redact_urls(&shown));
                out.push_str(eol);
                continue;
            }
            shown.push(' ');
        }
        match key_value(rest) {
            Some((key, value)) if sensitive(&section, &key, &value) => {
                shown.push_str(&format!("\t{key} = ***"));
                skipping = continues(rest);
            }
            _ => shown.push_str(rest),
        }
        out.push_str(&redact_urls(&shown));
        out.push_str(eol);
    }
    out
}

fn redact_urls(s: &str) -> String {
    USERINFO.replace_all(s, "://***@").into_owned()
}

/// A message (the error output of Git, an error of a file) with the secrets
/// hidden, for a screen or a log.
pub fn redact(message: &str) -> String {
    let m = redact_urls(message);
    SECRET_WORD.replace_all(&m, "${1}***").into_owned()
}

//! What may travel in the file, both ways: the export leaves out what the
//! import would refuse.

use std::sync::LazyLock;

use regex::Regex;

use crate::layout::Layout;
use crate::web::sites;

pub const ROOT_TOKEN: &str = "{root}";
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_TEXT: usize = 256;
pub const MAX_SITES: usize = 500;
pub const MAX_LIST: usize = 200;

/// php.ini keys that load code, send data elsewhere, name a file or a folder
/// of the machine, or are personal.
const DENIED: [&str; 36] = [
    "allow_url_include",
    "assert.callback",
    "sqlite3.extension_dir",
    "auto_append_file",
    "auto_prepend_file",
    "browscap",
    "curl.cainfo",
    "docref_root",
    "error_append_string",
    "error_log",
    "error_prepend_string",
    "extension",
    "extension_dir",
    "include_path",
    "mail.log",
    "opcache.blacklist_filename",
    "opcache.error_log",
    "opcache.file_cache",
    "opcache.lockfile_path",
    "opcache.preload",
    "opcache.preload_user",
    "openssl.cafile",
    "openssl.capath",
    "output_handler",
    "sendmail_from",
    "sendmail_path",
    "session.entropy_file",
    "session.save_handler",
    "soap.wsdl_cache_dir",
    "sys_temp_dir",
    "unserialize_callback_func",
    "upload_tmp_dir",
    "user_ini.filename",
    "xsl.security_prefs",
    "zend_extension",
    "zlib.output_handler",
];

/// Xdebug sends the running program to a debugger: the address and the files
/// stay with each PC.
const DENIED_XDEBUG: [&str; 5] = [
    "xdebug.client_host",
    "xdebug.cloud_id",
    "xdebug.discover_client_host",
    "xdebug.log",
    "xdebug.output_dir",
];

static KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_.]{0,79}$").expect("regex"));
static EXTENSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_]{1,40}$").expect("regex"));
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{1,5}(\.[0-9]{1,5}){0,3}([-+](rc|RC|alpha|beta)?[0-9]{1,5})?$")
        .expect("regex")
});
static PECL_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{1,5}(\.[0-9]{1,5}){0,3}([A-Za-z]{1,8}[0-9]{0,3})?$").expect("regex")
});

pub fn valid_key(k: &str) -> bool {
    KEY.is_match(k)
}

/// An extension name: no path, drive or extension of file.
pub fn valid_extension(e: &str) -> bool {
    EXTENSION.is_match(e)
}

pub fn valid_version(v: &str) -> bool {
    VERSION.is_match(v)
}

pub fn valid_pecl_version(v: &str) -> bool {
    PECL_VERSION.is_match(v)
}

/// A php.ini setting that may come from a file.
pub fn safe_setting(key: &str, value: &str) -> bool {
    let k = key.to_ascii_lowercase();
    if !valid_key(key)
        || DENIED.contains(&k.as_str())
        || DENIED_XDEBUG.contains(&k.as_str())
        || k.starts_with("ffi.")
        || value.len() > MAX_TEXT
        || value.chars().any(char::is_control)
    {
        return false;
    }
    let v = value.trim().trim_matches(['"', '\'']).trim();
    if k == "smtp" && !matches!(v, "localhost" | "127.0.0.1") {
        return false;
    }
    // No way up in any part of the value, and `{root}` only as its start.
    if v.split(['/', '\\', ';']).any(|p| p.trim() == "..") {
        return false;
    }
    if let Some(rest) = v.strip_prefix(ROOT_TOKEN) {
        return !rest.contains(ROOT_TOKEN);
    }
    if v.contains(ROOT_TOKEN) {
        return false;
    }
    let drive = v.len() > 1 && v.as_bytes()[0].is_ascii_alphabetic() && v.as_bytes()[1] == b':';
    !(drive || v.starts_with(['/', '\\']) || v.contains("://") || v.contains(r"\\"))
}

/// A site name of the file: the rule of the sites, without the names Windows
/// reserves.
pub fn safe_site_name(n: &str) -> bool {
    let reserved = matches!(n, "con" | "prn" | "aux" | "nul")
        || (n.len() == 4
            && (n.starts_with("com") || n.starts_with("lpt"))
            && n.ends_with(|c: char| c.is_ascii_digit()));
    sites::valid_name(n) && !reserved
}

fn root_slashes(layout: &Layout) -> String {
    sites::slashes(&layout.root)
        .trim_end_matches('/')
        .to_string()
}

/// `C:\workbench\www` → `{root}/www`; `None` outside the root.
pub fn to_token(layout: &Layout, path: &str) -> Option<String> {
    let p = path.replace('\\', "/");
    let root = root_slashes(layout);
    let head = p.get(..root.len())?;
    if !head.eq_ignore_ascii_case(&root) {
        return None;
    }
    let rest = &p[root.len()..];
    (rest.is_empty() || rest.starts_with('/'))
        .then(|| format!("{ROOT_TOKEN}{}", rest.trim_end_matches('/')))
}

/// The root itself and the folders of the Workbench (keys, secrets, backups):
/// never a root of sites or of the Cleanup taken from a file.
pub fn protected(token: &str) -> bool {
    let rest = token.strip_prefix(ROOT_TOKEN).unwrap_or(token);
    let first = rest
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or_default();
    first.is_empty()
        || ["bin", "etc", "data", "tmp", "_archive"]
            .iter()
            .any(|f| first.eq_ignore_ascii_case(f))
}

/// `{root}/www` → the folder in this root; `None` for anything else, `..`
/// included.
pub fn from_token(layout: &Layout, text: &str) -> Option<String> {
    let rest = text.strip_prefix(ROOT_TOKEN)?;
    let root = root_slashes(layout);
    if rest.is_empty() {
        return Some(root);
    }
    let rest = rest.strip_prefix('/')?;
    let fine = text.len() <= MAX_TEXT
        && rest.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.ends_with(['.', ' '])
                && !part
                    .chars()
                    .any(|c| c.is_control() || "\\:*?\"<>|$;{}'".contains(c))
        });
    fine.then(|| format!("{root}/{rest}"))
}

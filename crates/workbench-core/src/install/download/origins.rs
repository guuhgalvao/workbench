//! The download origins (rule 5 of the project): hosts and paths allowed, and
//! the check of a URL against them.

use super::*;

/// Where a URL may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// The URL a download or a catalog starts from.
    Start,
    /// A host a download is redirected to.
    Redirect,
}

/// An allowed origin: `https` on `host`, with the paths a download may
/// start from (`None`: any path), or only as a redirect target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub host: &'static str,
    /// Path prefixes for [`Use::Start`]; `None` allows any path; an empty
    /// list allows the host only as a redirect target. A path that starts
    /// with `=` is exact (`=/yarn` allows `/yarn`, not `/yarn-x`).
    pub start: Option<&'static [&'static str]>,
}

const fn any(host: &'static str) -> Origin {
    Origin { host, start: None }
}

const fn paths(host: &'static str, prefixes: &'static [&'static str]) -> Origin {
    Origin {
        host,
        start: Some(prefixes),
    }
}

const fn redirect_only(host: &'static str) -> Origin {
    Origin {
        host,
        start: Some(&[]),
    }
}

/// The download origins allowed by the project rules (rule 5 of CLAUDE.md).
/// PHP: the first four. Node: `nodejs.org`. GitHub only for the releases of
/// pnpm and Mailpit (by path), plus the hosts its downloads redirect to.
/// MySQL: the versions from the tags of `mysql/mysql-server` (GitHub API),
/// the zips and their `.md5` from the official CDN `cdn.mysql.com`, only on
/// the 8.4 paths. The pages of `dev.mysql.com` and `downloads.mysql.com`
/// refuse automatic clients (HTTP 403, seen on 2026-11-24) and are not used.
/// Nginx (phase 9): `nginx.org` only in `/download/` (the listing and the
/// zips; the `.asc` signatures are not used). PostgreSQL (phase 12): the
/// binaries page of EDB (the versions and the `.sha256` links) and the
/// zips with their `.sha256` on `get.enterprisedb.com`; PostGIS (approved on
/// 2026-11-30): the bundles for PostgreSQL 18 on `download.osgeo.org`.
/// cloudflared (phase 13, approved on 2026-12-01): the releases of
/// `cloudflare/cloudflared` on GitHub, like pnpm and Mailpit. WordPress
/// (phase 13, approved on 2026-12-01): the newest version from
/// `api.wordpress.org`, the zips and their `.md5` from `wordpress.org`
/// (en_US) and `br.wordpress.org` (pt_BR). Python and uv (phase 14,
/// approved on 2026-12-02): the releases of
/// `astral-sh/python-build-standalone` (the tags and the `SHA256SUMS`) and of
/// `astral-sh/uv` on GitHub. Composer (phase 18, approved on 2026-12-08):
/// `getcomposer.org` only for `/versions` (the channels) and `/download/`
/// (the phar and its `.sha256sum`). Git (phase 18, approved on 2026-12-08):
/// the releases of `git-for-windows/git` on GitHub (the API listing, and the
/// download of the `PortableGit-<v>-64-bit.7z.exe` asset). Yarn (phase 19,
/// approved on 2026-12-08): `registry.npmjs.org`, only the metadata of
/// `yarn` and `@yarnpkg/cli-dist` (exact paths) and their tarballs. Bun and
/// Deno (phase 19): the releases of `oven-sh/bun` and `denoland/deno` on
/// GitHub. Java (phase 20, approved on 2026-12-09): `api.adoptium.net`, only
/// the queries of the release lines and of the newest build of a line, and
/// the zips of the `adoptium/temurin<N>-binaries` releases on GitHub.
/// SQLite (phase 21, approved on 2026-12-10): `www.sqlite.org`, only the
/// download page (the product data and its SHA3-256) and the
/// `sqlite-tools-win-x64` zips in the year folders. Workbench itself (phase
/// 24, approved on 2026-12-16): the releases of `guuhgalvao/workbench`, the
/// listing (exact path) and their files. The managed CLIs (phase 25,
/// approved on 2026-12-21): the releases of `cli/cli` (GitHub CLI) and of
/// `superfly/flyctl` on GitHub, and `dl.k8s.io` only under `/release/` (the
/// `stable*.txt`, `kubectl.exe` and its `.sha256`). The newest version of
/// the CLIs only detected (phase 25, approved on 2026-12-21: the official
/// source of each vendor), only read on request: the tags of `aws/aws-cli`
/// and the latest release of `Azure/azure-cli` on GitHub (exact paths), the
/// components file of the Google Cloud CLI on `dl.google.com` and the
/// `latest` of `eas-cli`, `vercel`, `netlify-cli`, `firebase-tools` and
/// `wrangler` on `registry.npmjs.org` (exact paths).
pub const ORIGINS: &[Origin] = &[
    any("downloads.php.net"),
    any("windows.php.net"),
    any("pecl.php.net"),
    any("curl.se"),
    any("nodejs.org"),
    paths(
        "api.github.com",
        &[
            "/repos/pnpm/pnpm/",
            "/repos/axllent/mailpit/",
            "/repos/mysql/mysql-server/",
            "/repos/cloudflare/cloudflared/",
            "/repos/astral-sh/python-build-standalone/",
            "/repos/astral-sh/uv/",
            "/repos/git-for-windows/git/",
            "/repos/oven-sh/bun/",
            "/repos/denoland/deno/",
            "/repos/cli/cli/",
            "/repos/superfly/flyctl/",
            "=/repos/aws/aws-cli/tags",
            "=/repos/Azure/azure-cli/releases/latest",
            "=/repos/guuhgalvao/workbench/releases",
        ],
    ),
    paths(
        "github.com",
        &[
            "/pnpm/pnpm/releases/download/",
            "/axllent/mailpit/releases/download/",
            "/cloudflare/cloudflared/releases/download/",
            "/astral-sh/python-build-standalone/releases/download/",
            "/astral-sh/uv/releases/download/",
            "/git-for-windows/git/releases/download/",
            "/oven-sh/bun/releases/download/",
            "/denoland/deno/releases/download/",
            "/cli/cli/releases/download/",
            "/superfly/flyctl/releases/download/",
            "/guuhgalvao/workbench/releases/download/",
            // `temurin<N>-binaries`: the format is checked by `tools::java`.
            "/adoptium/temurin",
        ],
    ),
    paths(
        "registry.npmjs.org",
        &[
            "=/yarn",
            "=/@yarnpkg/cli-dist",
            "/yarn/-/yarn-",
            "/@yarnpkg/cli-dist/-/cli-dist-",
            "=/eas-cli/latest",
            "=/vercel/latest",
            "=/netlify-cli/latest",
            "=/firebase-tools/latest",
            "=/wrangler/latest",
        ],
    ),
    paths(
        "dl.google.com",
        &["=/dl/cloudsdk/channels/rapid/components-2.json"],
    ),
    paths("getcomposer.org", &["/versions", "/download/"]),
    paths(
        "api.adoptium.net",
        &["=/v3/info/available_releases", "/v3/assets/latest/"],
    ),
    paths("api.wordpress.org", &["/core/version-check/1.7/"]),
    paths("wordpress.org", &["/wordpress-"]),
    paths("br.wordpress.org", &["/wordpress-"]),
    redirect_only("release-assets.githubusercontent.com"),
    redirect_only("objects.githubusercontent.com"),
    paths(
        "cdn.mysql.com",
        &["/Downloads/MySQL-8.4/", "/archives/mysql-8.4/"],
    ),
    paths(
        "aka.ms",
        &[
            "=/vc14/vc_redist.x64.exe",
            "=/vs/18/release/vc_redist.x64.exe",
        ],
    ),
    redirect_only("download.visualstudio.microsoft.com"),
    paths("nginx.org", &["/download/"]),
    paths("www.enterprisedb.com", &["/download-postgresql-binaries"]),
    paths("get.enterprisedb.com", &["/postgresql/"]),
    paths("download.osgeo.org", &["/postgis/windows/pg18/"]),
    // The year folder changes: `tools::sqlite` checks the exact zip path.
    paths("www.sqlite.org", &["=/download.html", "/20"]),
    paths("dl.k8s.io", &["/release/"]),
];

/// The hosts whose redirects are limited to some paths.
const REDIRECT_PATHS: &[(&str, &[&str])] = &[
    ("download.visualstudio.microsoft.com", &["/download/pr/"]),
    (
        "aka.ms",
        &[
            "/vc14/vc_redist.x64.exe",
            "/vs/18/release/vc_redist.x64.exe",
        ],
    ),
];

/// The allowed hosts, for messages.
pub fn allowed_hosts() -> Vec<&'static str> {
    ORIGINS.iter().map(|o| o.host).collect()
}

/// Host and path of an `https://` URL: the host lowercase, the path with
/// repeated slashes joined (`cdn.mysql.com//Downloads`). `None` for anything
/// else, for user info, and for a path with `..` or an encoded dot.
fn https_parts(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains('@') {
        return None;
    }
    let host = authority.split(':').next()?;
    if host.is_empty() {
        return None;
    }
    let after = &rest[end..];
    let raw = after.split(['?', '#']).next().unwrap_or("");
    let lower = raw.to_ascii_lowercase();
    if lower.contains("%2e") || lower.contains("%2f") || lower.contains('\\') {
        return None;
    }
    let mut path = String::from("/");
    for seg in raw.split('/').filter(|s| !s.is_empty()) {
        if seg == ".." || seg == "." {
            return None;
        }
        if path.len() > 1 {
            path.push('/');
        }
        path.push_str(seg);
    }
    if raw.ends_with('/') && path.len() > 1 {
        path.push('/');
    }
    Some((host.to_ascii_lowercase(), path))
}

/// Refuses anything but `https` on [`ORIGINS`], for `usage`.
pub fn check_url_for(url: &str, usage: Use) -> Result<()> {
    let refuse = || {
        Err(Error::HostNotAllowed {
            url: url.to_string(),
        })
    };
    let Some((host, path)) = https_parts(url) else {
        return refuse();
    };
    let Some(o) = ORIGINS.iter().find(|o| o.host == host) else {
        return refuse();
    };
    // Redirects limited to some paths (rule 5): the VC++ installer.
    if usage == Use::Redirect
        && let Some((_, prefixes)) = REDIRECT_PATHS.iter().find(|(h, _)| *h == host)
        && !prefixes.iter().any(|p| path.starts_with(p))
    {
        return refuse();
    }
    let ok = match (usage, o.start) {
        (Use::Redirect, _) | (Use::Start, None) => true,
        (Use::Start, Some(prefixes)) => prefixes.iter().any(|p| match p.strip_prefix('=') {
            Some(exact) => path == exact,
            None => path.starts_with(p),
        }),
    };
    if ok { Ok(()) } else { refuse() }
}

/// Refuses anything but `https` on [`ORIGINS`] as a starting URL.
pub fn check_url(url: &str) -> Result<()> {
    check_url_for(url, Use::Start)
}

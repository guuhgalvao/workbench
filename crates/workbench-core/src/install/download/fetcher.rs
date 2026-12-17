//! The fetchers: HTTPS with resume ([`HttpFetcher`]) and a local folder in
//! place of the network, for the tests ([`DirFetcher`]).

use super::*;

// ------------------------------------------------------------------ fetchers

/// A response body, from offset `from` of the file.
pub struct Response {
    /// True for `206 Partial Content`: the body starts at the requested offset.
    pub partial: bool,
    /// Size of the whole file, when known.
    pub total: Option<u64>,
    pub etag: Option<String>,
    pub body: Box<dyn Read + Send>,
}

/// Gets URLs. [`HttpFetcher`] in production, [`DirFetcher`] for local files.
pub trait Fetcher: Send + Sync {
    /// GET `url` from byte `from` (`If-Range: if_range` when given).
    fn get(&self, url: &str, from: u64, if_range: Option<&str>) -> Result<Response>;

    /// A small text file (catalog, SPDX).
    fn text(&self, url: &str) -> Result<String> {
        check_url(url)?;
        let mut r = self.get(url, 0, None)?;
        let mut s = String::new();
        r.body.read_to_string(&mut s).map_err(|e| Error::Network {
            url: url.to_string(),
            message: e.to_string(),
        })?;
        Ok(s)
    }

    /// [`Fetcher::text`] with the `ETag` of the answer; `None` when the file
    /// still is the one of `etag` (HTTP 304, which GitHub does not count in its
    /// limit of requests).
    fn text_if_changed(
        &self,
        url: &str,
        _etag: Option<&str>,
    ) -> Result<Option<(String, Option<String>)>> {
        read_text(url, self.get(url, 0, None)?).map(Some)
    }
}

/// The whole body as text, and its `ETag`.
fn read_text(url: &str, mut r: Response) -> Result<(String, Option<String>)> {
    let mut s = String::new();
    r.body.read_to_string(&mut s).map_err(|e| Error::Network {
        url: url.to_string(),
        message: e.to_string(),
    })?;
    Ok((s, r.etag))
}

/// HTTPS with `reqwest` (rustls, Windows certificate store).
pub struct HttpFetcher {
    client: reqwest::blocking::Client,
}

impl HttpFetcher {
    pub fn new() -> Result<Self> {
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                attempt.error("too many redirects")
            } else if check_url_for(attempt.url().as_str(), Use::Redirect).is_ok() {
                attempt.follow()
            } else {
                let msg = format!("redirect to a host not allowed: {}", attempt.url());
                attempt.error(msg)
            }
        });
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("Workbench/", env!("CARGO_PKG_VERSION")))
            .redirect(policy)
            .connect_timeout(Duration::from_secs(15))
            // The blocking client applies this to the request and to each
            // read of the body: a stalled connection fails after 30 s, a
            // slow but moving download does not.
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| Error::Network {
                url: String::new(),
                message: e.to_string(),
            })?;
        Ok(HttpFetcher { client })
    }
}

/// `bytes 100-199/1000` -> 1000.
fn content_range_total(v: &str) -> Option<u64> {
    v.rsplit('/').next()?.trim().parse().ok()
}

impl Fetcher for HttpFetcher {
    fn get(&self, url: &str, from: u64, if_range: Option<&str>) -> Result<Response> {
        check_url(url)?;
        let mut req = self.client.get(url);
        if from > 0 {
            req = req.header(reqwest::header::RANGE, format!("bytes={from}-"));
            if let Some(tag) = if_range {
                req = req.header(reqwest::header::IF_RANGE, tag);
            }
        }
        let resp = req.send().map_err(|e| Error::Network {
            url: url.to_string(),
            message: e.to_string(),
        })?;
        let status = resp.status().as_u16();
        let header = |name: reqwest::header::HeaderName| {
            resp.headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let etag = header(reqwest::header::ETAG);
        let (partial, total) = match status {
            200 => (false, resp.content_length()),
            206 => (
                true,
                header(reqwest::header::CONTENT_RANGE).and_then(|v| content_range_total(&v)),
            ),
            _ => {
                return Err(Error::Http {
                    url: url.to_string(),
                    status,
                });
            }
        };
        Ok(Response {
            partial,
            total,
            etag,
            body: Box::new(resp),
        })
    }

    fn text_if_changed(
        &self,
        url: &str,
        etag: Option<&str>,
    ) -> Result<Option<(String, Option<String>)>> {
        let Some(etag) = etag else {
            return read_text(url, self.get(url, 0, None)?).map(Some);
        };
        check_url(url)?;
        let network = |e: reqwest::Error| Error::Network {
            url: url.to_string(),
            message: e.to_string(),
        };
        let resp = self
            .client
            .get(url)
            .header(reqwest::header::IF_NONE_MATCH, etag)
            .send()
            .map_err(network)?;
        match resp.status().as_u16() {
            304 => Ok(None),
            200 => {
                let etag = resp
                    .headers()
                    .get(reqwest::header::ETAG)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                Ok(Some((resp.text().map_err(network)?, etag)))
            }
            status => Err(Error::Http {
                url: url.to_string(),
                status,
            }),
        }
    }
}

/// Serves URLs from a local folder. The file is `<dir>\<URL path>` when it
/// exists (`https://nodejs.org/dist/v1.2.3/SHASUMS256.txt` ->
/// `<dir>\dist1.2.3\SHASUMS256.txt`), else the last segment of the URL
/// (a URL ending in `/archives/` is `archives.html`). For tests and the
/// hidden `--catalog-dir` flag of `wb`. The URL is still checked by
/// [`check_url`].
pub struct DirFetcher {
    pub dir: PathBuf,
}

impl DirFetcher {
    pub fn file_for(&self, url: &str) -> PathBuf {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        // `…/community/?tpl=platform&version=8.4.3` ->
        // `<dir>\archives\community\tpl_platform_version_8_4_3.html`;
        // `…/community/` -> `<dir>\archives\community\index.html`.
        if let Some(rel) = path
            .strip_prefix("https://")
            .and_then(|r| r.split_once('/'))
            .map(|(_, p)| p)
            .filter(|p| !p.split('/').any(|s| s == ".."))
        {
            let folder = self.dir.join(rel.trim_end_matches('/').replace('/', "\\"));
            let query = url
                .split_once('?')
                .map(|(_, q)| q.split('#').next().unwrap_or(q));
            let candidate = match query {
                Some(q) => Some(folder.join(format!(
                    "{}.html",
                    q.chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                        .collect::<String>()
                ))),
                None if rel.ends_with('/') && !rel.ends_with("/archives/") => {
                    Some(folder.join("index.html"))
                }
                None => None,
            };
            if let Some(c) = candidate
                && c.is_file()
            {
                return c;
            }
        }
        let rel = path
            .strip_prefix("https://")
            .and_then(|r| r.split_once('/'))
            .map(|(_, p)| p)
            .unwrap_or("");
        if !rel.is_empty() && !rel.ends_with('/') && !rel.split('/').any(|s| s == "..") {
            let nested = self.dir.join(rel.replace('/', "\\"));
            if nested.is_file() {
                return nested;
            }
            // A path that is also a folder (the npm registry: `/yarn` and
            // `/yarn/-/yarn-<v>.tgz`): its `index.json`.
            if nested.join("index.json").is_file() {
                return nested.join("index.json");
            }
        }
        let name = match path.rsplit('/').next() {
            Some("") | None if path.ends_with("/archives/") => "archives.html",
            Some("") | None => "index.html",
            Some(n) => n,
        };
        self.dir.join(name)
    }
}

impl Fetcher for DirFetcher {
    fn get(&self, url: &str, from: u64, if_range: Option<&str>) -> Result<Response> {
        check_url(url)?;
        let path = self.file_for(url);
        let mut f = File::open(&path).map_err(|_| Error::Http {
            url: url.to_string(),
            status: 404,
        })?;
        let len = f.metadata().map_err(|e| Error::io(&path, e))?.len();
        let etag = format!("\"len-{len}\"");
        let partial = from > 0 && from <= len && if_range.is_none_or(|t| t == etag);
        if partial {
            io::Seek::seek(&mut f, io::SeekFrom::Start(from)).map_err(|e| Error::io(&path, e))?;
        }
        Ok(Response {
            partial,
            total: Some(len),
            etag: Some(etag),
            body: Box::new(f),
        })
    }
}

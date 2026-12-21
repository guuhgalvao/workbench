use std::sync::Mutex;

use super::*;
use crate::clis::{all, find};
use crate::error::Result;
use crate::install::download::{Response, check_url};
use crate::testing::TestDir;

fn latest(id: &str) -> &'static Latest {
    find(id).unwrap().latest.as_ref().unwrap()
}

#[test]
fn each_source_gives_the_newest_version() {
    // The tags of the AWS CLI hold the 1.x line too, out of order.
    let tags = r#"[{"name":"1.40.9"},{"name":"2.44.6"},{"name":"2.9.30"},{"name":"2.44.10"},{"name":"nightly"}]"#;
    assert_eq!(parse(latest("aws"), tags).unwrap().to_string(), "2.44.10");
    assert!(parse(latest("aws"), r#"[{"name":"1.40.9"}]"#).is_err());
    let release = r#"{"tag_name":"azure-cli-2.94.1","published_at":"2026-12-07T22:59:46Z"}"#;
    assert_eq!(parse(latest("az"), release).unwrap().to_string(), "2.94.1");
    assert!(parse(latest("az"), r#"{"tag_name":"2.94.1"}"#).is_err());
    let components = r#"{"components":[],"revision":20261217203511,"version":"596.0.1"}"#;
    assert_eq!(
        parse(latest("gcloud"), components).unwrap().to_string(),
        "596.0.1"
    );
    for id in ["eas", "vercel", "netlify", "firebase", "wrangler"] {
        let pkg = r#"{"name":"x","version":"22.23.5","dist":{}}"#;
        assert_eq!(
            parse(latest(id), pkg).unwrap().to_string(),
            "22.23.5",
            "{id}"
        );
        assert!(parse(latest(id), "<html>").is_err(), "{id}");
    }
}

/// Every detected CLI but Docker (Docker Desktop updates itself) has a source
/// of its newest version, at an approved origin (rule 5); a managed one has
/// its catalog instead.
#[test]
fn the_sources_are_approved_origins() {
    for c in all() {
        match (&c.managed, &c.latest) {
            (Some(_), l) => assert!(l.is_none(), "{}", c.id),
            (None, None) => assert_eq!(c.id, "docker"),
            (None, Some(l)) => assert!(check_url(&url(l)).is_ok(), "{}: {}", c.id, url(l)),
        }
    }
    assert!(check_url("https://registry.npmjs.org/eas-cli").is_err());
    assert!(check_url("https://registry.npmjs.org/left-pad/latest").is_err());
    assert!(check_url("https://api.github.com/repos/aws/aws-cli/releases").is_err());
    assert!(check_url("https://dl.google.com/dl/cloudsdk/channels/rapid/other.json").is_err());
}

/// Answers `text`, and counts the requests.
struct Answers {
    text: Option<String>,
    asked: Mutex<u32>,
}

impl Fetcher for Answers {
    fn get(&self, url: &str, _: u64, _: Option<&str>) -> Result<Response> {
        Err(Error::Network {
            url: url.into(),
            message: "not used".into(),
        })
    }

    fn text(&self, url: &str) -> Result<String> {
        check_url(url)?;
        *self.asked.lock().unwrap() += 1;
        self.text.clone().ok_or_else(|| Error::Network {
            url: url.into(),
            message: "offline".into(),
        })
    }
}

fn answers(text: Option<&str>) -> Answers {
    Answers {
        text: text.map(str::to_string),
        asked: Mutex::new(0),
    }
}

/// Opening the screen reads only the cache: nothing goes to the network
/// before the person asks, and a failed check keeps the last answer.
#[test]
fn only_a_request_goes_to_the_network() {
    let t = TestDir::new("clis-latest");
    let l = t.layout();
    let c = find("wrangler").unwrap();
    let none = answers(None);
    let v = load(&l, c, &none, Refresh::Never).unwrap();
    assert_eq!((v.version, v.fetched_at), (None, None));
    assert_eq!(*none.asked.lock().unwrap(), 0);

    let online = answers(Some(r#"{"version":"4.176.2"}"#));
    let v = load(&l, c, &online, Refresh::Always).unwrap();
    assert_eq!(v.version.as_deref(), Some("4.176.2"));
    assert!(v.fetched_at.is_some() && v.refresh_error.is_none());
    let cached = load(&l, c, &none, Refresh::Never).unwrap();
    assert_eq!(cached.version.as_deref(), Some("4.176.2"));
    assert_eq!(*none.asked.lock().unwrap(), 0);

    let v = load(&l, c, &none, Refresh::Always).unwrap();
    assert_eq!(v.version.as_deref(), Some("4.176.2"), "the cache stays");
    assert!(v.refresh_error.is_some());
    // An answer that is not a version never replaces the cache.
    let wrong = answers(Some("<html>"));
    let v = load(&l, c, &wrong, Refresh::Always).unwrap();
    assert_eq!(v.version.as_deref(), Some("4.176.2"));
    assert!(v.refresh_error.is_some());
    // A managed CLI has a catalog, not this.
    assert!(load(&l, find("gh").unwrap(), &none, Refresh::Never).is_err());
}

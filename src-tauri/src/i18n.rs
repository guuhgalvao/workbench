//! The languages of the app (phase 17): the texts of the tray, of the task
//! dialogs, of the window title and of the errors the app itself writes.
//!
//! The catalogs are the same files as the front's (`src/locales/<tag>/
//! app.json`, the "i18next JSON v4" format: `{{name}}` for the values,
//! `_one`/`_other`/... suffixes for the plurals), embedded in the binary.
//! A language that misses some texts falls back to English; pt-BR and en are
//! complete (a test checks both, and the field types check every use).
//!
//! The language is the one of `data\settings.json` (`language`), or the one
//! of Windows (`GetUserDefaultUILanguage`) when it says "system".

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::{Mutex, OnceLock, RwLock};

use serde::Deserialize;
use serde_json::{Map, Value};

mod texts;

pub use texts::Texts;

/// The catalogs of the app: a language is a folder of `src/locales`.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("pt-BR", include_str!("../../src/locales/pt-BR/app.json")),
    ("en", include_str!("../../src/locales/en/app.json")),
];

/// The language of the missing texts, and of a Windows in a language the
/// app does not have.
pub const FALLBACK: &str = "en";

/// A text with plural forms (CLDR categories). `other` is always there.
/// No text of the app has one yet: the generator makes the field a
/// `Plural` as soon as a key has the `_one`/`_other` suffixes.
#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct Plural {
    #[serde(default)]
    zero: Option<String>,
    #[serde(default)]
    one: Option<String>,
    #[serde(default)]
    two: Option<String>,
    #[serde(default)]
    few: Option<String>,
    #[serde(default)]
    many: Option<String>,
    other: String,
}

#[allow(dead_code)]
impl Plural {
    /// The form for `n` in the current language. An explicit `zero` form
    /// wins for 0 (as in i18next), so pt-BR keeps "0 erros".
    pub fn get(&self, n: u64) -> &str {
        if n == 0
            && let Some(z) = &self.zero
        {
            return z;
        }
        let form = match category(current(), n) {
            "one" => &self.one,
            "two" => &self.two,
            "few" => &self.few,
            "many" => &self.many,
            _ => &None,
        };
        form.as_deref().unwrap_or(&self.other)
    }
}

/// The CLDR plural category of an integer. Each language added to
/// [`LANGUAGES`] adds its rule here (the default is the English one).
#[allow(dead_code)]
fn category(lang: &str, n: u64) -> &'static str {
    match primary(lang) {
        // pt (Brazil) and fr: 0 and 1 are "one".
        "pt" | "fr" => {
            if n <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "ja" | "zh" | "ko" => "other",
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

fn primary(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

/// Replaces `{{name}}` by the values (the format of the catalogs).
pub fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let name = after[..end].trim();
                match args.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(&v.to_string()),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// `tr!(t().tray.php_active, version = v)`: a text with its values.
#[macro_export]
macro_rules! tr {
    ($text:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::fill(&$text, &[$((stringify!($name), &$value as &dyn std::fmt::Display)),*])
    };
}

/// Turns the `x_one`/`x_other` siblings of the format into `{x: {one,
/// other}}`, the shape of [`Plural`].
fn group_plurals(v: Value) -> Value {
    const FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];
    match v {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let v = group_plurals(v);
                let split = FORMS.iter().find_map(|f| {
                    k.strip_suffix(&format!("_{f}"))
                        .map(|base| (base.to_string(), *f))
                });
                match split {
                    Some((base, form)) => {
                        let entry = out.entry(base).or_insert_with(|| Value::Object(Map::new()));
                        if let Value::Object(m) = entry {
                            m.insert(form.to_string(), v);
                        }
                    }
                    None => {
                        out.insert(k, v);
                    }
                }
            }
            Value::Object(out)
        }
        other => other,
    }
}

/// `base` with the texts of `over` on top (a partial language).
fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (slot, v) => *slot = v,
    }
}

fn raw(tag: &str) -> Option<Value> {
    LANGUAGES
        .iter()
        .find(|(t, _)| *t == tag)
        .map(|(_, text)| serde_json::from_str(text).expect("a catalog of the app is not JSON"))
}

/// The texts of a language, with English under the missing ones.
fn build(tag: &str) -> Result<Texts, serde_json::Error> {
    let mut value = raw(FALLBACK).expect("the fallback catalog");
    if tag != FALLBACK
        && let Some(v) = raw(tag)
    {
        merge(&mut value, v);
    }
    serde_json::from_value(group_plurals(value))
}

fn cache() -> &'static Mutex<HashMap<&'static str, &'static Texts>> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static Texts>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn texts_of(tag: &'static str) -> &'static Texts {
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    c.entry(tag).or_insert_with(|| {
        // Leaked once per language (two today): the texts live as long as
        // the app, and every caller gets a plain reference.
        Box::leak(Box::new(
            build(tag).unwrap_or_else(|e| panic!("catalog {tag}: {e}")),
        ))
    })
}

static CURRENT: RwLock<Option<&'static str>> = RwLock::new(None);

/// The tag of the language in use (`pt-BR`, `en`).
pub fn current() -> &'static str {
    let c = *CURRENT.read().unwrap_or_else(|e| e.into_inner());
    c.unwrap_or_else(system)
}

/// The texts of the language in use.
pub fn t() -> &'static Texts {
    texts_of(current())
}

/// Switches the language of the app (`setting`: "system" or a tag).
pub fn set(setting: &str) -> &'static str {
    let tag = resolve(setting);
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(tag);
    tag
}

/// The language a setting stands for: a language of the app, or the one of
/// Windows ("system", or a language this version does not have).
pub fn resolve(setting: &str) -> &'static str {
    LANGUAGES
        .iter()
        .map(|(t, _)| *t)
        .find(|t| *t == setting)
        .unwrap_or_else(system)
}

/// The language of the Windows interface, mapped to the closest catalog:
/// the same tag, else the same language (`pt-PT` → `pt-BR`), else English.
pub fn system() -> &'static str {
    static SYSTEM: OnceLock<&'static str> = OnceLock::new();
    SYSTEM.get_or_init(|| closest(&windows_ui_language()))
}

fn closest(tag: &str) -> &'static str {
    let tags = LANGUAGES.iter().map(|(t, _)| *t);
    tags.clone()
        .find(|t| t.eq_ignore_ascii_case(tag))
        .or_else(|| {
            tags.clone()
                .find(|t| primary(t).eq_ignore_ascii_case(primary(tag)))
        })
        .unwrap_or(FALLBACK)
}

fn windows_ui_language() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    // LOCALE_NAME_MAX_LENGTH
    let mut buf = [0u16; 85];
    // SAFETY: plain calls; the buffer is a valid local of the given length.
    let len = unsafe {
        let lang = GetUserDefaultUILanguage();
        LCIDToLocaleName(u32::from(lang), Some(&mut buf), 0)
    };
    if len <= 1 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(len as usize - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_catalogs_have_every_text() {
        // pt-BR and en must deserialize alone, without the fallback.
        for tag in ["pt-BR", "en"] {
            let v = group_plurals(raw(tag).unwrap());
            if let Err(e) = serde_json::from_value::<Texts>(v) {
                panic!("{tag}: {e}");
            }
        }
        for (tag, _) in LANGUAGES {
            build(tag).unwrap();
        }
    }

    #[test]
    fn fill_and_plurals() {
        assert_eq!(
            fill("PHP {{v}} · {{x}}", &[("v", &"8.4"), ("x", &1)]),
            "PHP 8.4 · 1"
        );
        assert_eq!(fill("{{missing}} ok", &[]), "{{missing}} ok");
        assert_eq!(category("pt-BR", 0), "one");
        assert_eq!(category("pt-BR", 2), "other");
        assert_eq!(category("en", 0), "other");
        assert_eq!(category("en", 1), "one");
        let v = group_plurals(serde_json::json!({ "n_zero": "z", "n_one": "o", "n_other": "x" }));
        assert_eq!(v["n"]["zero"], "z");
        assert_eq!(v["n"]["other"], "x");
    }

    #[test]
    fn closest_language() {
        assert_eq!(closest("pt-BR"), "pt-BR");
        assert_eq!(closest("pt-PT"), "pt-BR");
        assert_eq!(closest("en-GB"), "en");
        assert_eq!(closest("de-DE"), "en");
        assert_eq!(closest(""), "en");
        assert_eq!(resolve("en"), "en");
    }
}

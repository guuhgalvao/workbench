use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::testing::{
    TestDir, fake_build, fake_bun_install, fake_deno_install, fake_java_install, fake_node_install,
    fake_python_install,
};

const PHP83: &str = "php-8.3.36-1-nts-Win32-vs16-x64";
const PHP84: &str = "php-8.4.8-nts-Win32-vs17-x64";

struct World {
    _t: TestDir,
    l: Layout,
}

fn world(tag: &str) -> World {
    let t = TestDir::new(tag);
    let l = t.layout();
    fake_build(&l, PHP83, None);
    fake_build(&l, PHP84, None);
    crate::platform::junction::switch(&l.current_link(), &l.php_dir().join(PHP83)).unwrap();
    for v in ["20.11.1", "22.14.0"] {
        fake_node_install(&l, v, &[]);
    }
    for v in ["3.12.10", "3.13.3"] {
        fake_python_install(&l, v);
    }
    fake_java_install(&l, "17.0.15");
    fake_java_install(&l, "21.0.7");
    fake_bun_install(&l, "1.2.19");
    fake_deno_install(&l, "2.4.1");
    World { _t: t, l }
}

impl World {
    fn dir(&self, rel: &str) -> PathBuf {
        let d = self.l.root.join(rel);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn ask(&self, dir: &Path) -> Versions {
        resolve(&self.l, dir).unwrap()
    }
}

fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}

/// `version source` of one runtime.
fn got(v: &Versions, r: Runtime) -> (Option<&str>, &str) {
    let e = v.entry(r).unwrap_or_else(|| panic!("{r:?}: {v:#?}"));
    (e.version.as_deref(), e.source)
}

fn codes(v: &Versions) -> Vec<&'static str> {
    v.notes.iter().map(|n| n.code).collect()
}

#[test]
fn nothing_asked() {
    let w = world("ver-none");
    let d = w.dir(r"apps\empty");
    let v = w.ask(&d);
    assert!(v.entries.is_empty() && v.notes.is_empty(), "{v:#?}");
    assert_eq!(v.site, None);
}

#[test]
fn node_precedence_and_closest_folder() {
    let w = world("ver-node");
    let d = w.dir(r"apps\shop");
    write(&d, "package.json", r#"{"engines":{"node":">=20"}}"#);
    assert_eq!(got(&w.ask(&d), Runtime::Node), (Some("22.14.0"), "engines"));
    write(&d, ".node-version", "20\n");
    assert_eq!(
        got(&w.ask(&d), Runtime::Node),
        (Some("20.11.1"), "node-version")
    );
    write(&d, ".nvmrc", "v22\n");
    assert_eq!(got(&w.ask(&d), Runtime::Node), (Some("22.14.0"), "nvmrc"));
    write(&d, PIN_FILE, r#"{"node":"20.11"}"#);
    assert_eq!(
        got(&w.ask(&d), Runtime::Node),
        (Some("20.11.1"), "workbench")
    );
    // A closer folder wins over the file of a parent.
    let sub = w.dir(r"apps\shop\web");
    write(&sub, ".nvmrc", "22\n");
    assert_eq!(got(&w.ask(&sub), Runtime::Node), (Some("22.14.0"), "nvmrc"));
}

#[test]
fn php_outside_a_site() {
    let w = world("ver-php");
    let d = w.dir(r"apps\api");
    write(&d, "composer.json", r#"{"require":{"php":"^8.3"}}"#);
    assert_eq!(
        got(&w.ask(&d), Runtime::Php),
        (Some("8.4.8"), "require-php")
    );
    write(&d, ".php-version", "8.3\n");
    assert_eq!(
        got(&w.ask(&d), Runtime::Php),
        (Some("8.3.36"), "php-version")
    );
    write(&d, PIN_FILE, r#"{"php":"8.4"}"#);
    assert_eq!(got(&w.ask(&d), Runtime::Php), (Some("8.4.8"), "workbench"));
    write(&d, PIN_FILE, r#"{"php":"7.4"}"#);
    let v = w.ask(&d);
    assert!(v.entry(Runtime::Php).unwrap().missing(), "{v:#?}");
    assert_eq!(codes(&v), ["php-missing"]);
}

#[test]
fn php_of_a_site_is_only_the_sites_file() {
    let w = world("ver-site");
    let d = w.dir(r"www\shop");
    write(&d, "composer.json", r#"{"require":{"php":"^8.4"}}"#);
    write(&d, PIN_FILE, r#"{"php":"8.4"}"#);
    let sub = w.dir(r"www\shop\app");
    let v = w.ask(&sub);
    assert_eq!(v.site.as_deref(), Some("shop"));
    // The active one, which is what the browser uses.
    assert_eq!(got(&v, Runtime::Php), (Some("8.3.36"), "site"));
    assert_eq!(codes(&v), ["site-php-workbench-json"]);
}

#[test]
fn python_java_bun_and_deno() {
    let w = world("ver-rest");
    let d = w.dir(r"apps\tools");
    write(
        &d,
        "pyproject.toml",
        "[project]\nrequires-python = \">=3.12\"\n",
    );
    write(&d, ".java-version", "17\n");
    write(
        &d,
        "package.json",
        r#"{"packageManager":"bun@1.2+sha1.abc"}"#,
    );
    write(&d, ".dvmrc", "v2.4.1\n");
    let v = w.ask(&d);
    assert_eq!(
        got(&v, Runtime::Python),
        (Some("3.13.3"), "requires-python")
    );
    assert_eq!(got(&v, Runtime::Java), (Some("17.0.15"), "java-version"));
    assert_eq!(got(&v, Runtime::Bun), (Some("1.2.19"), "package-manager"));
    assert_eq!(got(&v, Runtime::Deno), (Some("2.4.1"), "dvmrc"));

    write(&d, ".bun-version", "1.1\n");
    write(&d, PIN_FILE, r#"{"python":"3.12","java":"21","deno":"2"}"#);
    let v = w.ask(&d);
    assert_eq!(got(&v, Runtime::Python), (Some("3.12.10"), "workbench"));
    assert_eq!(got(&v, Runtime::Java), (Some("21.0.7"), "workbench"));
    assert_eq!(got(&v, Runtime::Deno), (Some("2.4.1"), "workbench"));
    assert_eq!(got(&v, Runtime::Bun), (None, "bun-version"));
    // 21 is not what .java-version says; 3.12 stays inside requires-python.
    assert_eq!(
        codes(&v),
        ["workbench-json-differs", "bun-version-missing"],
        "{v:#?}"
    );
}

#[test]
fn a_choice_outside_the_declared_range() {
    let w = world("ver-range");
    let d = w.dir(r"apps\old");
    write(&d, "package.json", r#"{"engines":{"node":">=22"}}"#);
    write(&d, PIN_FILE, r#"{"node":"20"}"#);
    let v = w.ask(&d);
    assert_eq!(codes(&v), ["workbench-json-outside-range"], "{v:#?}");
    assert_eq!(v.notes[0].detail, "Node|20.11.1|>=22|package.json");
}

#[test]
fn a_bad_pin_file_changes_nothing() {
    let w = world("ver-bad");
    let d = w.dir(r"apps\bad");
    write(&d, ".nvmrc", "22\n");
    for text in ["{ not json", "[1]", r#"{"node":20}"#] {
        write(&d, PIN_FILE, text);
        let v = w.ask(&d);
        assert_eq!(got(&v, Runtime::Node), (Some("22.14.0"), "nvmrc"), "{text}");
        assert_eq!(codes(&v), ["workbench-json-invalid"], "{text}");
    }
    write(
        &d,
        PIN_FILE,
        &format!(r#"{{"x":"{}"}}"#, "a".repeat(PIN_LIMIT as usize)),
    );
    assert_eq!(codes(&w.ask(&d)), ["workbench-json-invalid"]);
    // A path is not a version.
    write(&d, PIN_FILE, r#"{"node":"..\\..\\evil","bun":"C:\\x"}"#);
    let v = w.ask(&d);
    assert!(v.entries.iter().all(|e| e.dir.is_none()), "{v:#?}");
    assert!(!v.entry(Runtime::Node).unwrap().understood);
    assert!(!v.entry(Runtime::Bun).unwrap().understood);
}

#[test]
fn pins_are_written_with_a_diff_and_a_backup() {
    let w = world("ver-pin");
    let d = w.dir(r"apps\pin");
    let change = |items: &[(Runtime, Option<&str>)]| -> BTreeMap<Runtime, Option<String>> {
        items
            .iter()
            .map(|(r, v)| (*r, v.map(str::to_string)))
            .collect()
    };
    let new = plan_pin(&w.l, &d, &change(&[(Runtime::Node, Some("22"))])).unwrap();
    assert!(!new.exists && !new.noop && !new.diff.is_empty());
    assert_eq!(new.after, "{\n  \"node\": \"22\"\n}\n");
    assert!(!new.file.exists(), "a plan writes nothing");
    assert_eq!(apply_pin(&w.l, &new).unwrap(), None);

    // What is there keeps its place, unknown keys included.
    write(
        &d,
        PIN_FILE,
        "{\n  \"zeta\": true,\n  \"node\": \"22\",\n  \"alpha\": \"x\"\n}\n",
    );
    let plan = plan_pin(
        &w.l,
        &d,
        &change(&[(Runtime::Node, Some("20")), (Runtime::Php, Some("8.4"))]),
    )
    .unwrap();
    assert_eq!(
        plan.after,
        "{\n  \"zeta\": true,\n  \"node\": \"20\",\n  \"alpha\": \"x\",\n  \"php\": \"8.4\"\n}\n"
    );
    let backup = apply_pin(&w.l, &plan).unwrap().expect("backup");
    assert!(backup.join(PIN_FILE).is_file() && backup.join("info.json").is_file());
    assert_eq!(fs::read_to_string(&plan.file).unwrap(), plan.after);

    // Freeing keeps the file; the same twice is nothing to do.
    let free = plan_pin(&w.l, &d, &change(&[(Runtime::Php, None)])).unwrap();
    assert!(!free.noop && !free.after.contains("php"));
    let same = plan_pin(&w.l, &d, &change(&[(Runtime::Node, Some("20"))])).unwrap();
    assert!(same.noop && same.diff.is_empty());

    // Someone changed the file after the plan.
    write(&d, PIN_FILE, r#"{"node":"22"}"#);
    assert!(apply_pin(&w.l, &free).is_err());
}

#[test]
fn pins_that_are_refused() {
    let w = world("ver-refuse");
    let d = w.dir(r"apps\no");
    let one = |r: Runtime, v: &str| BTreeMap::from([(r, Some(v.to_string()))]);
    let err = |m: &BTreeMap<Runtime, Option<String>>, dir: &Path| {
        plan_pin(&w.l, dir, m).unwrap_err().to_string()
    };
    assert!(err(&one(Runtime::Node, "18"), &d).contains("wb node install 18 --apply"));
    assert!(err(&one(Runtime::Node, "lts/*"), &d).contains("not a Node version"));
    assert!(err(&one(Runtime::Php, "8.2"), &d).contains("not installed"));
    let site = w.dir(r"www\blog");
    assert!(err(&one(Runtime::Php, "8.4"), &site).contains("wb site set blog --php"));
    write(&d, PIN_FILE, "{ broken");
    assert!(err(&one(Runtime::Node, "22"), &d).contains("fix it by hand"));
}

/// What the window sends to `plan_project_pin`: a JSON object, tool by tool.
#[test]
fn changes_from_the_window() {
    let got: BTreeMap<Runtime, Option<String>> =
        serde_json::from_str(r#"{"node":"22","bun":null}"#).unwrap();
    assert_eq!(
        got,
        BTreeMap::from([(Runtime::Node, Some("22".into())), (Runtime::Bun, None)])
    );
    assert!(serde_json::from_str::<BTreeMap<Runtime, Option<String>>>(r#"{"ruby":"3"}"#).is_err());
}

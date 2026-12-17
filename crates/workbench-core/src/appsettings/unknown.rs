//! The keys of `data\settings.json` this version does not know (phase 24). A
//! newer Workbench may have written them: they stay in the file when this one
//! saves, so going back and forth between versions loses nothing.

use std::fmt;

use serde::de::{DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// JSON that keeps the order of the keys (`serde_json::Value` sorts them).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Node {
    Scalar(Value),
    Array(Vec<Node>),
    Object(Vec<(String, Node)>),
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Node::Scalar(v) => v.serialize(s),
            Node::Array(a) => {
                let mut seq = s.serialize_seq(Some(a.len()))?;
                for n in a {
                    seq.serialize_element(n)?;
                }
                seq.end()
            }
            Node::Object(o) => {
                let mut map = s.serialize_map(Some(o.len()))?;
                for (k, v) in o {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Node;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Node, E> {
                Ok(Node::Scalar(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Node, E> {
                Ok(Node::Scalar(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Node, E> {
                Ok(Node::Scalar(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Node, E> {
                Ok(Node::Scalar(v.into()))
            }
            fn visit_str<E>(self, v: &str) -> Result<Node, E> {
                Ok(Node::Scalar(v.into()))
            }
            fn visit_unit<E>(self) -> Result<Node, E> {
                Ok(Node::Scalar(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Node, A::Error> {
                let mut out = Vec::new();
                while let Some(n) = a.next_element()? {
                    out.push(n);
                }
                Ok(Node::Array(out))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Node, A::Error> {
                let mut out = Vec::new();
                while let Some(e) = a.next_entry()? {
                    out.push(e);
                }
                Ok(Node::Object(out))
            }
        }
        d.deserialize_any(V)
    }
}

impl Node {
    fn set(&mut self, path: &[&str], to: &Node) {
        let Some((first, rest)) = path.split_first() else {
            *self = to.clone();
            return;
        };
        if let Node::Object(o) = self
            && let Some((_, n)) = o.iter_mut().find(|(k, _)| k == first)
        {
            n.set(rest, to);
        }
    }
}

/// True when `T` does not know the key at `path` of `doc`: it reads the file
/// the same with a value there that no key could take. No type takes both
/// `true` and an object.
fn is_unknown<T: DeserializeOwned>(doc: &Node, path: &[&str]) -> bool {
    let reads = |poison: Node| {
        let mut d = doc.clone();
        d.set(path, &poison);
        serde_json::to_string(&d).is_ok_and(|t| serde_json::from_str::<T>(&t).is_ok())
    };
    reads(Node::Scalar(Value::Bool(true)))
        && reads(Node::Object(vec![("?".into(), Node::Array(Vec::new()))]))
}

fn keep<'a, T: DeserializeOwned>(
    doc: &'a Node,
    path: &mut Vec<&'a str>,
    old: &'a [(String, Node)],
    new: &mut Vec<(String, Node)>,
) {
    for (k, v) in old {
        path.push(k);
        match (new.iter_mut().find(|(n, _)| n == k), v) {
            (Some((_, Node::Object(n))), Node::Object(o)) => keep::<T>(doc, path, o, n),
            (Some(_), _) => {}
            (None, _) if is_unknown::<T>(doc, path) => new.push((k.clone(), v.clone())),
            // A section that is not written now (it has the defaults), with
            // something unknown inside.
            (None, Node::Object(o)) => {
                let mut inside = Vec::new();
                keep::<T>(doc, path, o, &mut inside);
                if !inside.is_empty() {
                    new.push((k.clone(), Node::Object(inside)));
                }
            }
            (None, _) => {}
        }
        path.pop();
    }
}

/// `new` with the keys of the file `old` that `T` does not know. `None`: there
/// is none (or `old` does not read), and `new` is written as it is.
pub(super) fn with_unknown<T: Serialize + DeserializeOwned>(old: &str, new: &T) -> Option<Node> {
    let doc: Node = serde_json::from_str(old).ok()?;
    serde_json::from_str::<T>(old).ok()?;
    let mut merged: Node = serde_json::from_str(&serde_json::to_string(new).ok()?).ok()?;
    let before = merged.clone();
    if let (Node::Object(o), Node::Object(n)) = (&doc, &mut merged) {
        keep::<T>(&doc, &mut Vec::new(), o, n);
    }
    (merged != before).then_some(merged)
}

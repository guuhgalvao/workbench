//! JSON text in the style of `docs/spec/profile.json`, keeping the order of
//! the keys as serde writes them:
//!
//! - 2-space indentation, LF, a final newline;
//! - arrays one element per line;
//! - an object that is not a direct value of the top-level object, holds
//!   only scalars and has no string longer than [`INLINE_MAX`] stays on one
//!   line (`{ "<8.0": "gd2" }`).
//!
//! The text comes from `serde_json::to_string` (compact, in field order) and
//! is re-indented here; strings and numbers are copied as serde wrote them.

use serde::Serialize;

/// Longest string (with quotes) an inline object may hold.
const INLINE_MAX: usize = 100;

enum Node<'a> {
    Scalar(&'a str),
    Array(Vec<Node<'a>>),
    Object(Vec<(&'a str, Node<'a>)>),
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> u8 {
        self.s.as_bytes()[self.i]
    }

    fn string(&mut self) -> &'a str {
        let start = self.i;
        self.i += 1;
        let b = self.s.as_bytes();
        while b[self.i] != b'"' {
            if b[self.i] == b'\\' {
                self.i += 1;
            }
            self.i += 1;
        }
        self.i += 1;
        &self.s[start..self.i]
    }

    fn value(&mut self) -> Node<'a> {
        match self.peek() {
            b'{' => {
                self.i += 1;
                let mut members = Vec::new();
                while self.peek() != b'}' {
                    if self.peek() == b',' {
                        self.i += 1;
                    }
                    let k = self.string();
                    self.i += 1; // ':'
                    members.push((k, self.value()));
                }
                self.i += 1;
                Node::Object(members)
            }
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                while self.peek() != b']' {
                    if self.peek() == b',' {
                        self.i += 1;
                    }
                    items.push(self.value());
                }
                self.i += 1;
                Node::Array(items)
            }
            b'"' => Node::Scalar(self.string()),
            _ => {
                let start = self.i;
                let b = self.s.as_bytes();
                while self.i < b.len() && !b",]}".contains(&b[self.i]) {
                    self.i += 1;
                }
                Node::Scalar(&self.s[start..self.i])
            }
        }
    }
}

fn inline(n: &Node<'_>) -> Option<String> {
    let Node::Object(m) = n else { return None };
    if m.is_empty() {
        return Some("{}".into());
    }
    let mut parts = Vec::new();
    for (k, v) in m {
        let Node::Scalar(s) = v else { return None };
        if s.len() > INLINE_MAX {
            return None;
        }
        parts.push(format!("{k}: {s}"));
    }
    Some(format!("{{ {} }}", parts.join(", ")))
}

fn write(n: &Node<'_>, depth: usize, top_member: bool, out: &mut String) {
    let pad = "  ".repeat(depth + 1);
    let end = "  ".repeat(depth);
    match n {
        Node::Scalar(s) => out.push_str(s),
        Node::Array(items) if items.is_empty() => out.push_str("[]"),
        Node::Array(items) => {
            out.push_str("[\n");
            for (i, it) in items.iter().enumerate() {
                out.push_str(&pad);
                write(it, depth + 1, false, out);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            out.push_str(&end);
            out.push(']');
        }
        Node::Object(m) => {
            if depth > 0
                && !top_member
                && let Some(s) = inline(n)
            {
                out.push_str(&s);
                return;
            }
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, v)) in m.iter().enumerate() {
                out.push_str(&pad);
                out.push_str(k);
                out.push_str(": ");
                write(v, depth + 1, depth == 0, out);
                out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
            }
            out.push_str(&end);
            out.push('}');
        }
    }
}

/// `value` as JSON text in the profile style (see the module docs).
pub fn to_text<T: Serialize>(value: &T) -> serde_json::Result<String> {
    let compact = serde_json::to_string(value)?;
    let mut p = Parser { s: &compact, i: 0 };
    let tree = p.value();
    let mut out = String::new();
    write(&tree, 0, false, &mut out);
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_scalars_inline_and_arrays_one_per_line() {
        let v = serde_json::json!({
            "a": { "x": 1 },
            "b": [ "s", { "n": "o", "q": true } ],
            "c": { "g": { "<8.0": "gd2" } },
            "d": [],
            "e": "\"quoted\" \\ é"
        });
        assert_eq!(
            to_text(&v).unwrap(),
            "{\n  \"a\": {\n    \"x\": 1\n  },\n  \"b\": [\n    \"s\",\n    { \"n\": \"o\", \"q\": true }\n  ],\n  \"c\": {\n    \"g\": { \"<8.0\": \"gd2\" }\n  },\n  \"d\": [],\n  \"e\": \"\\\"quoted\\\" \\\\ é\"\n}\n"
        );
    }

    #[test]
    fn long_strings_break_the_object() {
        let long = "x".repeat(120);
        let v = serde_json::json!({ "p": [ { "name": "m", "url": long } ] });
        let t = to_text(&v).unwrap();
        assert!(t.contains("    {\n      \"name\": \"m\",\n"), "{t}");
    }
}

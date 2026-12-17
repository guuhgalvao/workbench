//! The reading of a `.sql` before it is imported: a dot command, `ATTACH`
//! and `VACUUM INTO` are refused. `-safe` is what stops them; this refuses
//! the script before anything runs and says the line.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use crate::error::{Error, Result};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Sql,
    /// Inside `'…'`, `"…"` or `` `…` ``.
    Quoted(u8),
    Bracket,
    Comment,
}

/// What is wrong with a line, never with its text.
#[derive(Debug, PartialEq, Eq)]
pub struct Refused {
    pub line: usize,
    pub what: &'static str,
}

struct Scanner {
    state: State,
    /// Something of a statement since the last `;`.
    pending: bool,
    first: Vec<u8>,
    into: bool,
}

impl Scanner {
    fn word(&mut self, word: &[u8]) -> Option<&'static str> {
        let word = word.to_ascii_lowercase();
        if self.first.is_empty() {
            self.first = word.clone();
        }
        self.into |= word == b"into";
        if self.first == b"attach" {
            return Some("ATTACH");
        }
        (self.first == b"vacuum" && self.into).then_some("VACUUM INTO")
    }

    fn line(&mut self, line: &[u8]) -> Option<&'static str> {
        if self.state == State::Sql {
            let start = line.iter().find(|b| !b.is_ascii_whitespace());
            if start == Some(&b'.') {
                return Some("a dot command");
            }
            // The shell skips such a line between statements.
            if !self.pending && line.first() == Some(&b'#') {
                return None;
            }
        }
        let mut i = 0;
        while i < line.len() {
            let c = line[i];
            let next = line.get(i + 1).copied();
            match self.state {
                State::Comment => {
                    if c == b'*' && next == Some(b'/') {
                        self.state = State::Sql;
                        i += 1;
                    }
                }
                State::Bracket => {
                    if c == b']' {
                        self.state = State::Sql;
                    }
                }
                State::Quoted(q) => {
                    if c == q {
                        // Doubled: part of the text.
                        if next == Some(q) {
                            i += 1;
                        } else {
                            self.state = State::Sql;
                        }
                    }
                }
                State::Sql => match c {
                    b'-' if next == Some(b'-') => return None,
                    b'/' if next == Some(b'*') => {
                        self.state = State::Comment;
                        i += 1;
                    }
                    b'\'' | b'"' | b'`' => {
                        self.state = State::Quoted(c);
                        self.pending = true;
                    }
                    b'[' => {
                        self.state = State::Bracket;
                        self.pending = true;
                    }
                    b';' => {
                        self.pending = false;
                        self.first.clear();
                        self.into = false;
                    }
                    c if c.is_ascii_alphanumeric() || c == b'_' => {
                        let end = line[i..]
                            .iter()
                            .position(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                            .map_or(line.len(), |n| i + n);
                        self.pending = true;
                        if let Some(what) = self.word(&line[i..end]) {
                            return Some(what);
                        }
                        i = end - 1;
                    }
                    c if !c.is_ascii_whitespace() => self.pending = true,
                    _ => {}
                },
            }
            i += 1;
        }
        None
    }
}

/// The first thing of the script that is refused.
pub fn scan_script(mut input: impl BufRead) -> std::io::Result<Option<Refused>> {
    let mut scanner = Scanner {
        state: State::Sql,
        pending: false,
        first: Vec::new(),
        into: false,
    };
    let mut line = Vec::new();
    let mut number = 0;
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        number += 1;
        let mut text = line.as_slice();
        if number == 1 {
            text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
        }
        let refused = if text.contains(&0) {
            Some("a binary file or UTF-16 (save it as UTF-8)")
        } else if text.contains(&0x1a) {
            // sqlite3 on Windows stops reading there, and says nothing.
            Some("a file with a Ctrl-Z byte")
        } else {
            scanner.line(text)
        };
        if let Some(what) = refused {
            return Ok(Some(Refused { line: number, what }));
        }
    }
}

/// Refuses the `.sql` of an import before anything runs.
pub fn check_script(path: &Path) -> Result<()> {
    let file = File::open(path).map_err(|e| Error::io(path, e))?;
    match scan_script(BufReader::new(file)).map_err(|e| Error::io(path, e))? {
        None => Ok(()),
        Some(r) => Err(Error::Sqlite {
            name: path.display().to_string(),
            message: format!("line {}: {} is not imported", r.line, r.what),
        }),
    }
}

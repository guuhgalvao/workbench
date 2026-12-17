//! Rewriting the old root in a text: with `\`, `/` or the `\\` of JSON, in any
//! case, keeping the separator the text used.

use std::path::{Path, PathBuf};

fn parts(p: &Path) -> Vec<String> {
    p.to_string_lossy()
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    let (a, b) = (parts(a), parts(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// What may follow a folder name for the match to be that folder.
fn ends_here(rest: &str) -> bool {
    !rest
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The length of `old` at the start of `text`, and the separator it used.
fn matches_at<'a>(text: &'a str, old: &[String]) -> Option<(usize, &'a str)> {
    let mut at = 0;
    let mut used = "";
    for (n, part) in old.iter().enumerate() {
        if n > 0 {
            let rest = &text[at..];
            let sep = [r"\\", "\\", "/"]
                .into_iter()
                .find(|s| rest.starts_with(s))?;
            used = &rest[..sep.len()];
            at += sep.len();
        }
        let next = text.get(at..at + part.len())?;
        if !next.eq_ignore_ascii_case(part) {
            return None;
        }
        at += part.len();
    }
    ends_here(&text[at..]).then_some((at, used))
}

/// `text` with every path under `old` moved to `new`; `None` when there is
/// none. `old` needs two parts at least (a drive is never replaced).
pub fn rebase_text(text: &str, old: &Path, new: &Path) -> Option<String> {
    let (old, new) = (parts(old), parts(new));
    if old.len() < 2 || new.len() < 2 {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut found) = (0, false);
    let mut skip = 0;
    for (i, c) in text.char_indices() {
        if i < skip || !old[0].starts_with(|f: char| f.eq_ignore_ascii_case(&c)) {
            continue;
        }
        let glued = text[..i]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        if glued {
            continue;
        }
        if let Some((len, sep)) = matches_at(&text[i..], &old) {
            out.push_str(&text[copied..i]);
            out.push_str(&new.join(sep));
            copied = i + len;
            skip = copied;
            found = true;
        }
    }
    out.push_str(&text[copied..]);
    found.then_some(out)
}

/// `p` moved from `old` to `new`, when it is `old` or inside it.
pub fn rebase_path(p: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let (p, old) = (parts(p), parts(old));
    if old.len() < 2 || p.len() < old.len() {
        return None;
    }
    let under = old.iter().zip(&p).all(|(a, b)| a.eq_ignore_ascii_case(b));
    under.then(|| {
        p[old.len()..]
            .iter()
            .fold(new.to_path_buf(), |d, s| d.join(s))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(text: &str) -> Option<String> {
        rebase_text(text, Path::new(r"C:\workbench"), Path::new(r"D:\dev\wb"))
    }

    #[test]
    fn every_way_of_writing_the_path_keeps_its_separator() {
        assert_eq!(
            moved(r#"a="C:/workbench/tmp" b=c:\Workbench\bin "C:\\workbench\\www""#).unwrap(),
            r#"a="D:/dev/wb/tmp" b=D:\dev\wb\bin "D:\\dev\\wb\\www""#
        );
        assert_eq!(moved(r"C:\workbench;x").unwrap(), r"D:\dev\wb;x");
    }

    #[test]
    fn only_the_folder_itself() {
        for t in [
            r"C:\workbench2\bin",
            r"C:\workbench-old",
            r"C:\workbench.bak",
            r"xC:\workbench",
            r"D:\workbench",
            "çãé C:",
        ] {
            assert_eq!(moved(t), None, "{t}");
        }
        assert_eq!(
            rebase_path(
                Path::new(r"c:\WORKBENCH\bin\php"),
                Path::new(r"C:\workbench"),
                Path::new(r"D:\wb")
            ),
            Some(PathBuf::from(r"D:\wb\bin\php"))
        );
    }
}

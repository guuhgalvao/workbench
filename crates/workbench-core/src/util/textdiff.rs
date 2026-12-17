//! Line diff of two texts, in unified-diff hunks (shown before a php.ini is
//! written). Longest common subsequence after trimming the common start and
//! end, which is plenty for php.ini files (about 2000 lines, few changes).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineKind {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

/// A group of changes with up to `context` unchanged lines around them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hunk {
    /// 1-based first line in the old text.
    pub old_start: usize,
    /// 1-based first line in the new text.
    pub new_start: usize,
    pub lines: Vec<DiffLine>,
}

fn split(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// Every line of `old` and `new`, marked same/added/removed.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let (a, b) = (split(old), split(new));
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }
    let (ma, mb) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    // LCS table over the middle.
    let w = mb.len() + 1;
    let mut t = vec![0u32; (ma.len() + 1) * w];
    for i in (0..ma.len()).rev() {
        for j in (0..mb.len()).rev() {
            t[i * w + j] = if ma[i] == mb[j] {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let line = |kind, text: &str| DiffLine {
        kind,
        text: text.to_string(),
    };
    let mut out: Vec<DiffLine> = a[..pre].iter().map(|l| line(LineKind::Same, l)).collect();
    let (mut i, mut j) = (0, 0);
    while i < ma.len() || j < mb.len() {
        if i < ma.len() && j < mb.len() && ma[i] == mb[j] {
            out.push(line(LineKind::Same, ma[i]));
            i += 1;
            j += 1;
        } else if i < ma.len() && (j == mb.len() || t[(i + 1) * w + j] >= t[i * w + j + 1]) {
            out.push(line(LineKind::Removed, ma[i]));
            i += 1;
        } else {
            out.push(line(LineKind::Added, mb[j]));
            j += 1;
        }
    }
    out.extend(a[a.len() - suf..].iter().map(|l| line(LineKind::Same, l)));
    out
}

/// The changes of `old` -> `new` as hunks with `context` lines around them.
/// Empty when the texts are equal (line endings aside).
pub fn hunks(old: &str, new: &str, context: usize) -> Vec<Hunk> {
    let all = diff_lines(old, new);
    let changed: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != LineKind::Same)
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(context);
        let mut end = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= end + 2 * context + 1 {
            k += 1;
            end = changed[k];
        }
        let end = (end + context).min(all.len() - 1);
        // Line numbers of the first line of the hunk.
        let (mut old_no, mut new_no) = (1, 1);
        for l in &all[..start] {
            match l.kind {
                LineKind::Same => {
                    old_no += 1;
                    new_no += 1;
                }
                LineKind::Added => new_no += 1,
                LineKind::Removed => old_no += 1,
            }
        }
        out.push(Hunk {
            old_start: old_no,
            new_start: new_no,
            lines: all[start..=end].to_vec(),
        });
        k += 1;
    }
    out
}

/// Unified-diff text of the hunks (for the CLI).
pub fn to_text(hunks: &[Hunk]) -> String {
    let mut s = String::new();
    for h in hunks {
        let old_len = h.lines.iter().filter(|l| l.kind != LineKind::Added).count();
        let new_len = h
            .lines
            .iter()
            .filter(|l| l.kind != LineKind::Removed)
            .count();
        s.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            h.old_start, old_len, h.new_start, new_len
        ));
        for l in &h.lines {
            let mark = match l.kind {
                LineKind::Same => ' ',
                LineKind::Added => '+',
                LineKind::Removed => '-',
            };
            s.push(mark);
            s.push_str(&l.text);
            s.push('\n');
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_texts_have_no_hunks() {
        assert!(hunks("a\nb\n", "a\r\nb\r\n", 3).is_empty());
    }

    #[test]
    fn changes_are_grouped_with_context() {
        let old: String = (1..=40).map(|i| format!("l{i}\n")).collect();
        let new = old
            .replace("l5\n", "l5 changed\n")
            .replace("l7\n", "")
            .replace("l30\n", "l30\nnew\n");
        let h = hunks(&old, &new, 2);
        assert_eq!(h.len(), 2);
        assert_eq!((h[0].old_start, h[0].new_start), (3, 3));
        let text = to_text(&h);
        assert!(
            text.starts_with("@@ -3,7 +3,6 @@\n l3\n l4\n-l5\n+l5 changed\n l6\n-l7\n l8\n l9\n"),
            "{text}"
        );
        assert!(
            text.contains("@@ -29,4 +28,5 @@\n l29\n l30\n+new\n l31\n l32\n"),
            "{text}"
        );
    }

    #[test]
    fn diff_lines_rebuild_both_texts() {
        let old = "a\nb\nc\nd\ne\n";
        let new = "a\nx\nc\ne\nf\n";
        let d = diff_lines(old, new);
        let back_old: Vec<&str> = d
            .iter()
            .filter(|l| l.kind != LineKind::Added)
            .map(|l| l.text.as_str())
            .collect();
        let back_new: Vec<&str> = d
            .iter()
            .filter(|l| l.kind != LineKind::Removed)
            .map(|l| l.text.as_str())
            .collect();
        assert_eq!(back_old.join("\n"), old);
        assert_eq!(back_new.join("\n"), new);
    }
}

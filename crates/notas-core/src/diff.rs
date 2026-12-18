//! Line diff for the note history (old version → current text). Small and dependency-free:
//! common prefix/suffix are trimmed, the middle is an LCS table (falls back to "all removed,
//! all added" when the middle is too large to compare line by line).

use serde::{Deserialize, Serialize};

/// Kind of a diff line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffKind {
    /// In both versions.
    Same,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    /// What happened to the line.
    pub kind: DiffKind,
    /// The line without its line break.
    pub text: String,
}

/// Largest LCS table (cells) computed; beyond it the changed middle is shown as replaced.
const MAX_CELLS: usize = 4_000_000;

fn lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// Line diff from `old` to `new` (CRLF and LF compare equal).
pub fn line_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let a = lines(old);
    let b = lines(new);
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..]
        .iter()
        .rev()
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let line = |kind, t: &str| DiffLine {
        kind,
        text: t.to_string(),
    };
    let mut out: Vec<DiffLine> = a[..pre].iter().map(|t| line(DiffKind::Same, t)).collect();
    let (n, m) = (am.len(), bm.len());
    if n.saturating_mul(m) > MAX_CELLS {
        out.extend(am.iter().map(|t| line(DiffKind::Removed, t)));
        out.extend(bm.iter().map(|t| line(DiffKind::Added, t)));
    } else {
        // lcs[i][j] = LCS length of am[i..] and bm[j..]
        let w = m + 1;
        let mut lcs = vec![0u32; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                lcs[i * w + j] = if am[i] == bm[j] {
                    lcs[(i + 1) * w + j + 1] + 1
                } else {
                    lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && am[i] == bm[j] {
                out.push(line(DiffKind::Same, am[i]));
                i += 1;
                j += 1;
            } else if i < n && (j == m || lcs[(i + 1) * w + j] >= lcs[i * w + j + 1]) {
                out.push(line(DiffKind::Removed, am[i]));
                i += 1;
            } else {
                out.push(line(DiffKind::Added, bm[j]));
                j += 1;
            }
        }
    }
    out.extend(a[a.len() - suf..].iter().map(|t| line(DiffKind::Same, t)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(d: &[DiffLine]) -> String {
        d.iter()
            .map(|l| {
                let c = match l.kind {
                    DiffKind::Same => ' ',
                    DiffKind::Added => '+',
                    DiffKind::Removed => '-',
                };
                format!("{c}{}", l.text)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn basic() {
        assert_eq!(render(&line_diff("a\nb\nc", "a\nB\nc")), " a\n-b\n+B\n c");
        assert_eq!(render(&line_diff("", "x")), "+x");
        assert_eq!(render(&line_diff("x", "")), "-x");
        assert_eq!(render(&line_diff("a\r\nb", "a\nb")), " a\n b");
        assert_eq!(
            render(&line_diff("a\nb\nc\nd", "a\nc\nd\ne")),
            " a\n-b\n c\n d\n+e"
        );
        assert!(line_diff("same", "same")
            .iter()
            .all(|l| l.kind == DiffKind::Same));
    }

    #[test]
    fn large_inputs_stay_fast() {
        let old: String = (0..3000).map(|i| format!("o{i}\n")).collect();
        let new: String = (0..3000).map(|i| format!("n{i}\n")).collect();
        let d = line_diff(&old, &new);
        assert_eq!(
            d.iter().filter(|l| l.kind == DiffKind::Removed).count(),
            3000
        );
        assert_eq!(d.iter().filter(|l| l.kind == DiffKind::Added).count(), 3000);
    }
}

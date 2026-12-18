//! Case- and accent-insensitive search over notes, titles first.

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::model::NoteMeta;

/// Lowercase without diacritics (`"Canción"` → `"cancion"`), for comparisons.
pub fn fold(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn starts_word(hay: &str, term: &str) -> bool {
    hay.match_indices(term).any(|(i, _)| {
        hay[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Indices of the notes matching every word of `query`, most relevant first.
///
/// A word matches in the title (scores highest, more at a word start), the tags, the path,
/// the preview or the body (`bodies(path)`, read lazily only when needed). Ties keep the
/// input order, so pass notes newest first. An empty query returns every index in order.
pub fn search(
    notes: &[NoteMeta],
    bodies: &dyn Fn(&str) -> Option<String>,
    query: &str,
) -> Vec<usize> {
    let terms: Vec<String> = fold(query).split_whitespace().map(str::to_string).collect();
    if terms.is_empty() {
        return (0..notes.len()).collect();
    }
    let full = terms.join(" ");
    let mut scored: Vec<(u32, usize)> = Vec::new();
    for (idx, note) in notes.iter().enumerate() {
        let title = fold(&note.title);
        let tags = fold(&note.tags.join(" "));
        let path = fold(&note.path);
        let preview = fold(&note.preview);
        let mut body: Option<String> = None;
        let mut score = 0u32;
        let mut all = true;
        for term in &terms {
            let s = if title.contains(term.as_str()) {
                100 + if starts_word(&title, term) { 20 } else { 0 }
            } else if tags.contains(term.as_str()) {
                40
            } else if path.contains(term.as_str()) {
                20
            } else {
                let b = body.get_or_insert_with(|| {
                    bodies(&note.path)
                        .map(|b| fold(&b))
                        .unwrap_or_else(|| preview.clone())
                });
                match b.matches(term.as_str()).count() {
                    0 => 0,
                    n => 5 + n.min(5) as u32,
                }
            };
            if s == 0 {
                all = false;
                break;
            }
            score += s;
        }
        if all {
            if title == full {
                score += 200;
            } else if title.starts_with(&full) {
                score += 50;
            }
            scored.push((score, idx));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| i).collect()
}

/// A line of a note that matches a full-text query (see [`find_in_text`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextHit {
    /// 0-based line number in the searched text.
    pub line: usize,
    /// The line, trimmed and cut around the first match (`…` marks cuts).
    pub snippet: String,
    /// Matched ranges in `snippet`, as `(start, end)` character indices, ascending.
    pub ranges: Vec<(usize, usize)>,
}

/// Lines of `text` containing every word of `query` (case- and accent-insensitive), in
/// order, at most `max`. Each snippet keeps about 30 characters before the first match and
/// is at most ~110 characters long.
pub fn find_in_text(text: &str, query: &str, max: usize) -> Vec<TextHit> {
    let terms: Vec<Vec<char>> = query
        .split_whitespace()
        .map(|w| crate::fuzzy::fold_indexed(w).0)
        .filter(|t| !t.is_empty())
        .collect();
    let mut out = Vec::new();
    if terms.is_empty() {
        return out;
    }
    for (n, line) in text.lines().enumerate() {
        if out.len() >= max {
            break;
        }
        let (h, map) = crate::fuzzy::fold_indexed(line);
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        let mut all = true;
        for t in &terms {
            let mut found = false;
            let mut i = 0;
            while i + t.len() <= h.len() {
                if h[i..i + t.len()] == **t {
                    ranges.push((map[i], map[i + t.len() - 1] + 1));
                    found = true;
                    i += t.len();
                } else {
                    i += 1;
                }
            }
            if !found {
                all = false;
                break;
            }
        }
        if !all {
            continue;
        }
        ranges.sort_unstable();
        let chars: Vec<char> = line.chars().collect();
        let lead = chars.iter().take_while(|c| c.is_whitespace()).count();
        let first = ranges[0].0;
        let start = if first > lead + 30 { first - 30 } else { lead };
        let end = (start + 110).min(chars.len());
        let end = end.max(ranges[0].1.min(chars.len()));
        let mut snippet = String::new();
        let shift = if start > lead {
            snippet.push('…');
            1
        } else {
            0
        };
        snippet.extend(&chars[start..end]);
        let snippet_trim = snippet.trim_end().len();
        snippet.truncate(snippet_trim);
        let len = snippet.chars().count();
        if end < chars.len() {
            snippet.push('…');
        }
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for (a, b) in ranges {
            if b <= start || a >= end {
                continue;
            }
            let (a, b) = (
                a.max(start) - start + shift,
                (b.min(end) - start + shift).min(len),
            );
            if a >= b {
                continue;
            }
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        out.push(TextHit {
            line: n,
            snippet,
            ranges: merged,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str, title: &str, tags: &[&str]) -> NoteMeta {
        NoteMeta {
            path: path.into(),
            title: title.into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            ..NoteMeta::default()
        }
    }

    fn body(path: &str) -> Option<String> {
        Some(match path {
            "a.md" => "Hablamos de la CANCIÓN del verano y de redes".into(),
            "b.md" => "nada".into(),
            "c.md" => "canción canción canción".into(),
            _ => return None,
        })
    }

    #[test]
    fn folding() {
        assert_eq!(fold("Árbol Ñandú ÉXITO"), "arbol nandu exito");
    }

    #[test]
    fn title_ranks_above_body() {
        let notes = vec![
            note("a.md", "Reunión", &[]),
            note("b.md", "Canciones favoritas", &[]),
            note("c.md", "Otra", &[]),
        ];
        assert_eq!(search(&notes, &body, "cancion"), vec![1, 2, 0]);
    }

    #[test]
    fn multi_word_and() {
        let notes = vec![note("a.md", "Reunión", &[]), note("c.md", "Otra", &[])];
        assert_eq!(search(&notes, &body, "canción redes"), vec![0]);
        assert_eq!(search(&notes, &body, "cancion  zzz"), Vec::<usize>::new());
    }

    #[test]
    fn tags_and_path_and_preview() {
        let mut p = note("Clase/x.md", "x", &[]);
        p.preview = "texto de vista previa".into();
        let notes = vec![
            note("z.md", "z", &["Redes"]),
            note("Redes/y.md", "y", &[]),
            p,
        ];
        assert_eq!(search(&notes, &|_| None, "redes"), vec![0, 1]);
        assert_eq!(search(&notes, &|_| None, "PREVIA"), vec![2]);
    }

    #[test]
    fn exact_title_first_and_ties_keep_order() {
        let notes = vec![
            note("1.md", "Plan de estudio", &[]),
            note("2.md", "Plan", &[]),
            note("3.md", "Mi plan", &[]),
        ];
        assert_eq!(search(&notes, &|_| None, "plan"), vec![1, 0, 2]);
        assert_eq!(search(&notes, &|_| None, "  "), vec![0, 1, 2]);
    }

    #[test]
    fn body_is_read_lazily() {
        use std::cell::Cell;
        let calls = Cell::new(0);
        let notes = vec![note("a.md", "Canción", &[])];
        let reader = |p: &str| {
            calls.set(calls.get() + 1);
            body(p)
        };
        assert_eq!(search(&notes, &reader, "cancion"), vec![0]);
        assert_eq!(calls.get(), 0);
    }
    #[test]
    fn text_hits() {
        let text =
            "# Título\n\nHablamos de la CANCIÓN y de redes\nnada\n   canción sin redes canción";
        let hits = find_in_text(text, "cancion redes", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line, 2);
        assert_eq!(hits[0].snippet, "Hablamos de la CANCIÓN y de redes");
        assert_eq!(hits[0].ranges, [(15, 22), (28, 33)]);
        assert_eq!(hits[1].line, 4);
        assert_eq!(hits[1].snippet, "canción sin redes canción");
        assert_eq!(hits[1].ranges, [(0, 7), (12, 17), (18, 25)]);
        assert!(find_in_text(text, "zzz", 10).is_empty());
        assert!(find_in_text(text, "  ", 10).is_empty());
        assert_eq!(find_in_text(text, "canción", 1).len(), 1);
    }

    #[test]
    fn text_hit_snippet_is_cut() {
        let line = format!("{} objetivo {}", "a".repeat(80), "b".repeat(200));
        let h = &find_in_text(&line, "objetivo", 5)[0];
        assert!(h.snippet.starts_with('…') && h.snippet.ends_with('…'));
        let chars: Vec<char> = h.snippet.chars().collect();
        let (a, b) = h.ranges[0];
        assert_eq!(chars[a..b].iter().collect::<String>(), "objetivo");
        assert!(chars.len() <= 113);
    }
}

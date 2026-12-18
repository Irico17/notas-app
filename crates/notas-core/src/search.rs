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
}

//! Fuzzy matching for the quick switcher and the command palette (pure, wasm-compatible).
//!
//! Case- and accent-insensitive. A query word matches a text in one of four tiers, best first:
//! **prefix** of the text, start of a **word**, plain **substring**, and in-order
//! **subsequence** (`"pln"` → `"Plan"`). Inside a tier earlier and tighter matches win.

use crate::search::fold;

const PREFIX: i32 = 4000;
const WORD: i32 = 3000;
const SUBSTR: i32 = 2000;
const SUBSEQ: i32 = 1000;
// Inside a tier the position and the extra length subtract at most 500, so tiers never mix.

/// A successful match: its score (higher is better) and the matched character positions
/// (indices into `text.chars()`, ascending, for highlighting).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FuzzyMatch {
    /// Higher is better.
    pub score: i32,
    /// Matched character indices of the text, ascending and unique.
    pub positions: Vec<usize>,
}

/// One note found by [`rank_paths`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathHit {
    /// Index into the input slice.
    pub index: usize,
    /// Higher is better.
    pub score: i32,
    /// Matched character indices of the whole path (title and folder), ascending.
    pub positions: Vec<usize>,
}

/// Folds `s` keeping, for every folded char, the index of the original char it came from.
pub(crate) fn fold_indexed(s: &str) -> (Vec<char>, Vec<usize>) {
    let mut chars = Vec::with_capacity(s.len());
    let mut map = Vec::with_capacity(s.len());
    let mut buf = [0u8; 4];
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii() {
            chars.push(c.to_ascii_lowercase());
            map.push(i);
        } else {
            for f in fold(c.encode_utf8(&mut buf)).chars() {
                chars.push(f);
                map.push(i);
            }
        }
    }
    (chars, map)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn word_start(h: &[char], i: usize) -> bool {
    i == 0 || !is_word_char(h[i - 1])
}

fn starts_at(h: &[char], t: &[char], i: usize) -> bool {
    h.len() >= i + t.len() && h[i..i + t.len()] == *t
}

/// Matches one folded term against folded text; positions are folded indices.
fn match_folded(t: &[char], h: &[char]) -> Option<(i32, Vec<usize>)> {
    if t.is_empty() {
        return Some((0, Vec::new()));
    }
    if t.len() > h.len() {
        return None;
    }
    // Shorter texts rank higher inside a tier (an exact match beats a longer one).
    let extra = ((h.len() - t.len()) as i32).min(200);
    let span = |i: usize| (i..i + t.len()).collect::<Vec<_>>();
    if starts_at(h, t, 0) {
        return Some((PREFIX - extra, span(0)));
    }
    let mut substring = None;
    for i in 1..=h.len() - t.len() {
        if starts_at(h, t, i) {
            if word_start(h, i) {
                return Some((WORD - (i as i32).min(300) - extra, span(i)));
            }
            substring.get_or_insert(i);
        }
    }
    if let Some(i) = substring {
        return Some((SUBSTR - (i as i32).min(300) - extra, span(i)));
    }
    // Subsequence: each char goes to the next word start that has it when the rest of the
    // term still fits after it, else to its next occurrence.
    let fits = |rest: &[char], mut from: usize| {
        rest.iter()
            .all(|&c| match (from..h.len()).find(|&i| h[i] == c) {
                Some(i) => {
                    from = i + 1;
                    true
                }
                None => false,
            })
    };
    let mut pos = Vec::with_capacity(t.len());
    let mut from = 0;
    for (k, &c) in t.iter().enumerate() {
        let next = (from..h.len()).find(|&i| h[i] == c)?;
        let ws = (next..h.len()).find(|&i| h[i] == c && word_start(h, i));
        let pick = match ws {
            Some(w) if w > next && fits(&t[k + 1..], w + 1) => w,
            _ => next,
        };
        pos.push(pick);
        from = pick + 1;
    }
    let mut bonus = 0i32;
    let mut gaps = 0i32;
    for (k, &p) in pos.iter().enumerate() {
        if word_start(h, p) {
            bonus += 30;
        }
        if k > 0 {
            let prev = pos[k - 1];
            if p == prev + 1 {
                bonus += 20;
            } else {
                gaps += (p - prev - 1) as i32;
            }
        }
    }
    let raw = 300 + bonus - gaps * 3 - (pos[0] as i32) * 2 - extra;
    Some((SUBSEQ + raw.clamp(0, 499), pos))
}

/// Fuzzy-matches a single query word (spaces are matched as they are) against `text`.
pub fn fuzzy_match(query: &str, text: &str) -> Option<FuzzyMatch> {
    let (t, _) = fold_indexed(query.trim());
    let (h, map) = fold_indexed(text);
    let (score, pos) = match_folded(&t, &h)?;
    let mut positions: Vec<usize> = pos.into_iter().map(|i| map[i]).collect();
    positions.dedup();
    Some(FuzzyMatch { score, positions })
}

/// Matches every word of `query` against `text` (all must match). Positions are merged.
pub fn fuzzy_match_words(query: &str, text: &str) -> Option<FuzzyMatch> {
    let (h, map) = fold_indexed(text);
    let mut score = 0;
    let mut positions = Vec::new();
    let mut any = false;
    for word in query.split_whitespace() {
        any = true;
        let (t, _) = fold_indexed(word);
        let (s, pos) = match_folded(&t, &h)?;
        score += s;
        positions.extend(pos.into_iter().map(|i| map[i]));
    }
    if !any {
        return Some(FuzzyMatch::default());
    }
    positions.sort_unstable();
    positions.dedup();
    Some(FuzzyMatch { score, positions })
}

/// Ranks plain labels (commands, templates...) for `query`: indices with their match, best
/// first, ties in input order. An empty query returns everything in order.
pub fn rank_labels(labels: &[&str], query: &str) -> Vec<(usize, FuzzyMatch)> {
    let mut out: Vec<(usize, FuzzyMatch)> = labels
        .iter()
        .enumerate()
        .filter_map(|(i, l)| fuzzy_match_words(query, l).map(|m| (i, m)))
        .collect();
    out.sort_by(|a, b| b.1.score.cmp(&a.1.score).then(a.0.cmp(&b.0)));
    out
}

/// Ranks note paths for the quick switcher.
///
/// Each word of `query` must match the note's title (file name without `.md`) or, worth
/// less, its whole path (so `"clase/redes"` or a folder name also find notes). `recent`
/// lists recently opened paths, most recent first; they get a boost that reorders matches
/// of similar quality but never lifts a weak match above a much better one. Ties keep the
/// input order (pass the notes newest first). An empty query lists the recent notes first,
/// then the rest in input order.
pub fn rank_paths(paths: &[String], query: &str, recent: &[String]) -> Vec<PathHit> {
    let boost = |p: &str| -> i32 {
        recent
            .iter()
            .position(|r| r == p)
            .map_or(0, |r| (800 - 100 * r as i32).max(100))
    };
    let words: Vec<(Vec<char>, String)> = query
        .split_whitespace()
        .map(|w| (fold_indexed(w).0, w.to_string()))
        .collect();
    let mut hits: Vec<PathHit> = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        if words.is_empty() {
            hits.push(PathHit {
                index,
                score: boost(path),
                positions: Vec::new(),
            });
            continue;
        }
        let no_ext = path
            .strip_suffix(".md")
            .or_else(|| path.strip_suffix(".MD"))
            .unwrap_or(path);
        let (h_path, map_path) = fold_indexed(no_ext);
        let title_start_char = no_ext
            .rfind('/')
            .map_or(0, |i| no_ext[..=i].chars().count());
        let title_start = map_path
            .iter()
            .position(|&c| c >= title_start_char)
            .unwrap_or(h_path.len());
        let h_title = &h_path[title_start..];
        let mut score = 0;
        let mut positions = Vec::new();
        let mut ok = true;
        for (t, _) in &words {
            if let Some((s, pos)) = match_folded(t, h_title) {
                score += s;
                positions.extend(pos.into_iter().map(|i| map_path[i + title_start]));
            } else if let Some((s, pos)) = match_folded(t, &h_path) {
                score += s / 2;
                positions.extend(pos.into_iter().map(|i| map_path[i]));
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        let full: Vec<char> = fold_indexed(query.trim()).0;
        if h_title == full.as_slice() {
            score += 5000;
        }
        positions.sort_unstable();
        positions.dedup();
        hits.push(PathHit {
            index,
            score: score + boost(path),
            positions,
        });
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(paths: &[&str], q: &str, recent: &[&str]) -> Vec<String> {
        let p: Vec<String> = paths.iter().map(|s| s.to_string()).collect();
        let r: Vec<String> = recent.iter().map(|s| s.to_string()).collect();
        rank_paths(&p, q, &r)
            .into_iter()
            .map(|h| p[h.index].clone())
            .collect()
    }

    #[test]
    fn tiers() {
        let pre = fuzzy_match("pla", "Plan de estudio").unwrap();
        let word = fuzzy_match("pla", "Mi plan").unwrap();
        let sub = fuzzy_match("pla", "Explanada").unwrap();
        let seq = fuzzy_match("pla", "Papel lápiz").unwrap();
        assert!(pre.score > word.score && word.score > sub.score && sub.score > seq.score);
        assert_eq!(pre.positions, [0, 1, 2]);
        assert_eq!(word.positions, [3, 4, 5]);
        assert_eq!(sub.positions, [2, 3, 4]);
        assert!(fuzzy_match("xyz", "Plan").is_none());
        assert!(fuzzy_match("planes", "Plan").is_none());
    }

    #[test]
    fn accents_and_case() {
        let m = fuzzy_match("cancion", "La CANCIÓN").unwrap();
        assert_eq!(m.positions, [3, 4, 5, 6, 7, 8, 9]);
        let m = fuzzy_match("Ñan", "ñandú").unwrap();
        assert_eq!(m.positions, [0, 1, 2]);
    }

    #[test]
    fn subsequence_prefers_word_starts() {
        // "rd" → R(edes) + D(iseño): word starts, not the 'd' inside "Redes".
        let m = fuzzy_match("rdi", "Redes Diseño").unwrap();
        assert_eq!(m.positions, [0, 6, 7]);
        let tight = fuzzy_match("abc", "a_b_c").unwrap();
        let loose = fuzzy_match("abc", "a______b______c").unwrap();
        assert!(tight.score > loose.score);
    }

    #[test]
    fn shorter_wins_inside_a_tier() {
        assert!(
            fuzzy_match("plan", "Plan").unwrap().score
                > fuzzy_match("plan", "Planes").unwrap().score
        );
    }

    #[test]
    fn paths_rank_title_over_folder() {
        let paths = [
            "Redes/Apuntes.md",
            "Clase de redes.md",
            "Redes.md",
            "Otra/cosa.md",
        ];
        assert_eq!(
            order(&paths, "redes", &[]),
            ["Redes.md", "Clase de redes.md", "Redes/Apuntes.md"]
        );
        // Words can mix folder and title.
        assert_eq!(order(&paths, "redes apu", &[]), ["Redes/Apuntes.md"]);
        assert_eq!(order(&paths, "otra/co", &[]), ["Otra/cosa.md"]);
    }

    #[test]
    fn positions_are_path_indices() {
        let p = vec!["Clase/Redes.md".to_string()];
        let h = &rank_paths(&p, "red", &[])[0];
        assert_eq!(h.positions, [6, 7, 8]);
        let h = &rank_paths(&p, "clase", &[])[0];
        assert_eq!(h.positions, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn recent_boost_and_empty_query() {
        let paths = ["a/plan uno.md", "plan dos.md", "zeta.md", "x/explanar.md"];
        assert_eq!(
            order(&paths, "plan", &[]),
            ["a/plan uno.md", "plan dos.md", "x/explanar.md"]
        );
        assert_eq!(
            order(&paths, "plan", &["plan dos.md"]),
            ["plan dos.md", "a/plan uno.md", "x/explanar.md"]
        );
        // A recent weak match does not beat a strong one.
        assert_eq!(
            order(&paths, "plan", &["x/explanar.md"])[2],
            "x/explanar.md"
        );
        assert_eq!(
            order(&paths, "", &["zeta.md"]),
            ["zeta.md", "a/plan uno.md", "plan dos.md", "x/explanar.md"]
        );
    }

    #[test]
    fn exact_title_first() {
        let paths = ["Planificación.md", "x/Plan.md"];
        assert_eq!(order(&paths, "plan", &[])[0], "x/Plan.md");
    }

    #[test]
    fn labels() {
        let l = ["Nueva nota", "Cambiar tema", "Insertar tabla", "Dictar"];
        let r: Vec<usize> = rank_labels(&l, "ta").into_iter().map(|x| x.0).collect();
        // Word start ("tabla"), then substrings ("Dictar", "nota"), then "t…a" in "tema".
        assert_eq!(r, [2, 3, 0, 1]);
        assert_eq!(rank_labels(&l, "").len(), 4);
        assert_eq!(rank_labels(&l, "nue no")[0].0, 0);
    }
}

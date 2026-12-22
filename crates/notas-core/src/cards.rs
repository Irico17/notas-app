//! Study helpers over plain Markdown: `Term::meaning` cards (the syntax of Obsidian's spaced
//! repetition plugins), their review schedule, and the glossary note's "to learn" list.

use serde::{Deserialize, Serialize};

use crate::model::Lang;

/// A `front::back` line of a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The term or question.
    pub front: String,
    /// Its meaning or answer.
    pub back: String,
}

/// Placeholders of the templates, not real cards.
const PLACEHOLDERS: [(&str, &str); 4] = [
    ("Pregunta", "Respuesta"),
    ("Término", "significado"),
    ("Question", "Answer"),
    ("Term", "meaning"),
];

/// The `::` at `at` belongs to an address like `fe80::1` or `2001:db8::/32`.
fn is_ipv6(line: &str, at: usize) -> bool {
    let left = line[..at].rsplit(char::is_whitespace).next().unwrap_or("");
    let right = line[at + 2..]
        .split(char::is_whitespace)
        .next()
        .unwrap_or("");
    let hex = |s: &str| {
        s.chars()
            .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '/' | '.' | '%' | ',' | ')' | '('))
    };
    let digit = |s: &str| s.chars().any(|c| c.is_ascii_digit());
    hex(left) && hex(right) && (digit(left) || digit(right))
}

/// Cards of a note, in order. Frontmatter, code blocks, inline code, IPv6 addresses and the
/// template placeholders are skipped.
pub fn cards(text: &str) -> Vec<Card> {
    let (_, body) = crate::split_front_block(text);
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for raw in body.lines() {
        let line = raw.trim();
        let mark = ["```", "~~~"].into_iter().find(|m| line.starts_with(m));
        match (fence, mark) {
            (Some(open), Some(m)) if open == m => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            (None, Some(m)) => {
                fence = Some(m);
                continue;
            }
            _ => {}
        }
        let line = line.trim_start_matches(['>', ' ']);
        let line = ["- [ ] ", "- [x] ", "- ", "* ", "+ "]
            .iter()
            .find_map(|p| line.strip_prefix(p))
            .unwrap_or(line);
        let found = line.match_indices("::").map(|(i, _)| i).find(|&i| {
            let in_code = line[..i].matches('`').count() % 2 == 1;
            let longer = line[i + 2..].starts_with(':') || line[..i].ends_with(':');
            !in_code && !longer && !is_ipv6(line, i)
        });
        let Some(i) = found else { continue };
        let (front, back) = (line[..i].trim(), line[i + 2..].trim());
        if front.is_empty() || back.is_empty() || PLACEHOLDERS.contains(&(front, back)) {
            continue;
        }
        out.push(Card {
            front: front.to_string(),
            back: back.to_string(),
        });
    }
    out
}

/// Days until the next review for each box (Leitner): every success moves a card one box up.
const BOX_DAYS: [i64; 7] = [0, 1, 2, 4, 8, 16, 32];

/// Review state of one card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Progress {
    /// 0 = never known, up to 6.
    pub level: u8,
    /// Day (days since the Unix epoch) it is due.
    pub due: i64,
}

impl Progress {
    /// Next state after an answer given on `today`.
    pub fn answer(self, knew: bool, today: i64) -> Progress {
        let level = if knew {
            (self.level + 1).min(BOX_DAYS.len() as u8 - 1)
        } else {
            0
        };
        Progress {
            level,
            due: today + BOX_DAYS[level as usize],
        }
    }
}

/// Heading of the "to learn" list.
fn learn_heading(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Por aprender",
        Lang::En => "To learn",
    }
}

/// Default glossary file name (no extension).
pub fn glossary_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Glosario",
        Lang::En => "Glossary",
    }
}

/// Finds the glossary among the vault's notes, whatever the language.
pub fn find_glossary(paths: &[String]) -> Option<&String> {
    paths.iter().find(|p| {
        let stem = p
            .rsplit('/')
            .next()
            .unwrap_or(p)
            .trim_end_matches(".md")
            .to_lowercase();
        stem == "glosario" || stem == "glossary"
    })
}

/// A new, empty glossary note.
pub fn new_glossary(lang: Lang) -> String {
    let (tag, done, tip) = match lang {
        Lang::Es => (
            "glosario",
            "Definidas",
            "Cuando sepas qué significa, escríbela en **Definidas** como `Término::significado`.",
        ),
        Lang::En => (
            "glossary",
            "Defined",
            "Once you know what it means, write it under **Defined** as `Term::meaning`.",
        ),
    };
    format!(
        "---\ntags:\n  - {tag}\n---\n# {}\n\n> [!tip] {tip}\n\n## {}\n\n## {done}\n\n",
        glossary_name(lang),
        learn_heading(lang),
    )
}

/// Adds `word` to the "to learn" list of the glossary `text`. `None` when the word is already
/// there (listed or defined) or there is nothing to add.
pub fn add_to_glossary(text: &str, word: &str, lang: Lang) -> Option<String> {
    let word = word.split_whitespace().collect::<Vec<_>>().join(" ");
    let word = word.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '"' | '«' | '»' | '¿' | '?' | '!')
    });
    if word.is_empty() {
        return None;
    }
    let lower = word.to_lowercase();
    let item = |l: &str| -> Option<String> {
        let l = l.trim();
        ["- [ ]", "- [x]", "- [X]", "-", "*"]
            .iter()
            .find_map(|p| l.strip_prefix(p))
            .map(|s| s.trim().to_lowercase())
    };
    let defined = cards(text).iter().any(|c| c.front.to_lowercase() == lower);
    if defined || text.lines().any(|l| item(l).is_some_and(|i| i == lower)) {
        return None;
    }
    let new = format!("- [ ] {word}");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let is_learn = |l: &str| {
        let h = l.trim_start_matches('#').trim().to_lowercase();
        l.starts_with('#') && (h == "por aprender" || h == "to learn")
    };
    match lines.iter().position(|l| is_learn(l)) {
        Some(h) => {
            let end = lines[h + 1..]
                .iter()
                .position(|l| l.starts_with('#'))
                .map_or(lines.len(), |i| h + 1 + i);
            // An empty checkbox is the place to write; else after the last item.
            let blank = (h + 1..end).find(|&i| item(&lines[i]).is_some_and(|t| t.is_empty()));
            match blank {
                Some(i) => lines[i] = new,
                None => {
                    let last = (h + 1..end).rev().find(|&i| !lines[i].trim().is_empty());
                    lines.insert(last.map_or(h + 1, |i| i + 1), new);
                }
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("## {}", learn_heading(lang)));
            lines.push(new);
        }
    }
    Some(lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_found_and_noise_is_not() {
        let t = "---\na:: b\n---\n# T\nPhishing::correo que suplanta a alguien\n- **IDS** :: detecta intrusos\n\
                 Pregunta::Respuesta\nfe80::1 es local\n2001:db8::/32 documentación\n`std::vec` nada\n\
                 ```\nx::y\n```\nsolo:: \n:::nota\n";
        let c = cards(t);
        let fronts: Vec<&str> = c.iter().map(|c| c.front.as_str()).collect();
        assert_eq!(fronts, ["Phishing", "**IDS**"]);
        assert_eq!(c[0].back, "correo que suplanta a alguien");
    }

    #[test]
    fn schedule_grows_and_resets() {
        let p = Progress::default().answer(true, 100);
        assert_eq!((p.level, p.due), (1, 101));
        let p = p.answer(true, 101).answer(true, 103);
        assert_eq!((p.level, p.due), (3, 107));
        assert_eq!(p.answer(false, 107), Progress { level: 0, due: 107 });
        let top = (0..20).fold(Progress::default(), |p, _| p.answer(true, 0));
        assert_eq!((top.level, top.due), (6, 32));
    }

    #[test]
    fn glossary_words_go_to_the_list_once() {
        let g = "# Glosario\n\n## Por aprender\n- [ ] \n\n## Definidas\nIDS::detecta intrusos\n";
        let a = add_to_glossary(g, " payload. ", Lang::Es).unwrap();
        assert!(a.contains("## Por aprender\n- [ ] payload\n\n## Definidas"));
        let b = add_to_glossary(&a, "lateral\nmovement", Lang::Es).unwrap();
        assert!(b.contains("- [ ] payload\n- [ ] lateral movement\n\n## Definidas"));
        assert_eq!(add_to_glossary(&b, "Payload", Lang::Es), None);
        assert_eq!(add_to_glossary(&b, "ids", Lang::Es), None);
        assert_eq!(add_to_glossary(&b, " ", Lang::Es), None);
        let n = add_to_glossary(&new_glossary(Lang::En), "pivot", Lang::En).unwrap();
        assert!(n.contains("## To learn\n- [ ] pivot\n"));
        assert!(add_to_glossary("texto", "x1", Lang::Es)
            .unwrap()
            .ends_with("texto\n\n## Por aprender\n- [ ] x1\n"));
        let paths = vec!["a/Otra.md".to_string(), "b/Glosario.md".to_string()];
        assert_eq!(find_glossary(&paths), Some(&paths[1]));
    }
}

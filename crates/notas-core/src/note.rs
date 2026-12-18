//! Editing helpers for whole notes: the frontmatter block (split / join / tags), the
//! `created` property and the times of appended blocks (`## HH:mm`).
//!
//! Unlike [`split_frontmatter`](crate::split_frontmatter), these work on the raw file text
//! (BOM and `\r\n` allowed) and are lossless: `join_front_block(split_front_block(x)) == x`.

use chrono::NaiveDateTime;

use crate::compose::normalize_tags;

/// Splits a note into its raw frontmatter block and the body.
///
/// The block includes the opening and closing `---` lines and the blank lines right after
/// them, so the body starts at the first line with text. Without a (closed) frontmatter the
/// block is `""` and the body is the whole text. Lossless: see [`join_front_block`].
pub fn split_front_block(content: &str) -> (&str, &str) {
    let start = if content.starts_with('\u{feff}') {
        3
    } else {
        0
    };
    let rest = &content[start..];
    let mut lines = rest.split_inclusive('\n');
    match lines.next() {
        Some(first) if first.trim_end() == "---" && first.ends_with('\n') => {}
        _ => return ("", content),
    }
    let mut pos = start + rest.split_inclusive('\n').next().map_or(0, str::len);
    let mut closed = false;
    for line in lines {
        pos += line.len();
        let l = line.trim_end();
        if l == "---" || l == "..." {
            closed = true;
            break;
        }
    }
    if !closed {
        return ("", content);
    }
    // Blank lines after the closing line belong to the block.
    for line in content[pos..].split_inclusive('\n') {
        if line.trim().is_empty() && line.ends_with('\n') {
            pos += line.len();
        } else {
            break;
        }
    }
    (&content[..pos], &content[pos..])
}

/// Puts a block from [`split_front_block`] back in front of a body.
pub fn join_front_block(front: &str, body: &str) -> String {
    if front.is_empty() {
        body.to_string()
    } else if front.ends_with('\n') {
        format!("{front}{body}")
    } else {
        format!("{front}\n{body}")
    }
}

fn is_tags_key(line: &str) -> bool {
    !line.starts_with([' ', '\t'])
        && line
            .split_once(':')
            .is_some_and(|(k, _)| matches!(k.trim(), "tags" | "tag"))
}

fn tag_item(t: &str) -> String {
    if t.chars().all(|c| c.is_ascii_digit()) {
        format!("  - \"{t}\"")
    } else {
        format!("  - {t}")
    }
}

/// Replaces the `tags:` property of a note (its frontmatter) with `tags`, keeping every other
/// property and the body byte for byte. Tags are normalized like captures (no `#`,
/// no duplicates). An empty list removes the property, and the whole frontmatter when
/// nothing else is left. A note without frontmatter gets one only when `tags` is not empty.
pub fn set_frontmatter_tags(content: &str, tags: &[String]) -> String {
    let tags = normalize_tags(tags);
    let (front, body) = split_front_block(content);
    if front.is_empty() {
        if tags.is_empty() {
            return content.to_string();
        }
        let nl = if content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut out = format!("---{nl}tags:{nl}");
        for t in &tags {
            out.push_str(&tag_item(t));
            out.push_str(nl);
        }
        out.push_str("---");
        out.push_str(nl);
        if !body.is_empty() {
            out.push_str(nl);
            out.push_str(body.strip_prefix('\u{feff}').unwrap_or(body));
        }
        return out;
    }
    let nl = if front.contains("\r\n") { "\r\n" } else { "\n" };
    let bom = if front.starts_with('\u{feff}') {
        "\u{feff}"
    } else {
        ""
    };
    let lines: Vec<&str> = front[bom.len()..].split_inclusive('\n').collect();
    // lines[0] = "---", then yaml, then the closing line, then blank lines.
    let close = lines
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, l)| matches!(l.trim_end(), "---" | "..."))
        .map_or(lines.len() - 1, |(i, _)| i);
    let yaml = &lines[1..close];
    let mut kept: Vec<String> = Vec::new();
    let mut insert_at = None;
    let mut i = 0;
    while i < yaml.len() {
        let line = yaml[i].trim_end_matches(['\r', '\n']);
        if is_tags_key(line) {
            insert_at.get_or_insert(kept.len());
            i += 1;
            // Its list items: indented lines or top-level "- " lines.
            while i < yaml.len() {
                let l = yaml[i].trim_end_matches(['\r', '\n']);
                if l.starts_with([' ', '\t']) || l.starts_with('-') {
                    i += 1;
                } else {
                    break;
                }
            }
            continue;
        }
        kept.push(line.to_string());
        i += 1;
    }
    let mut block: Vec<String> = Vec::new();
    if !tags.is_empty() {
        block.push("tags:".to_string());
        block.extend(tags.iter().map(|t| tag_item(t)));
    }
    let at = insert_at.unwrap_or(kept.len());
    let mut new_yaml = kept[..at].to_vec();
    new_yaml.extend(block);
    new_yaml.extend_from_slice(&kept[at..]);
    if new_yaml.iter().all(|l| l.trim().is_empty()) {
        return format!("{bom}{body}");
    }
    let mut out = String::from(bom);
    out.push_str(lines[0]);
    for l in &new_yaml {
        out.push_str(l);
        out.push_str(nl);
    }
    for l in &lines[close..] {
        out.push_str(l);
    }
    out.push_str(body);
    out
}

/// The tags of the frontmatter only (not inline `#tags`), as written.
pub fn frontmatter_tags(content: &str) -> Vec<String> {
    let (front, _) = split_front_block(content);
    if front.is_empty() {
        return Vec::new();
    }
    let normalized = front.replace("\r\n", "\n");
    match crate::split_frontmatter(&normalized) {
        (Some(yaml), _) => crate::parse_frontmatter(yaml).tags,
        _ => Vec::new(),
    }
}

/// The `created:` property (`2026-12-17T10:30`, with seconds, a space instead of `T`, or a
/// bare date) of a note's frontmatter.
pub fn frontmatter_created(content: &str) -> Option<NaiveDateTime> {
    let (front, _) = split_front_block(content);
    let line = front.lines().find(|l| {
        !l.starts_with([' ', '\t'])
            && l.split_once(':')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("created"))
    })?;
    let v = line.split_once(':')?.1.trim().trim_matches(['"', '\'']);
    let v = v.get(..19.min(v.len())).unwrap_or(v);
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(v, fmt) {
            return Some(dt);
        }
    }
    chrono::NaiveDate::parse_from_str(v.get(..10)?, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
}

/// Time (`HH:mm`) of a heading written by an append: `## 10:30`, `## 2026-12-17 10:30`,
/// optionally followed by ` · title` or more text.
fn heading_time(line: &str) -> Option<String> {
    let t = line.trim_start();
    let hashes = t.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) || !t[hashes..].starts_with(' ') {
        return None;
    }
    let mut rest = t[hashes..].trim_start();
    // Optional date first.
    if rest.len() >= 11
        && rest.is_char_boundary(10)
        && chrono::NaiveDate::parse_from_str(&rest[..10], "%Y-%m-%d").is_ok()
        && rest[10..].starts_with(' ')
    {
        rest = rest[11..].trim_start();
    }
    let digits_h = rest.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&digits_h) || rest.as_bytes().get(digits_h) != Some(&b':') {
        return None;
    }
    let mm = rest.get(digits_h + 1..digits_h + 3)?;
    if !mm.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let after = &rest[digits_h + 3..];
    if !(after.is_empty() || after.starts_with([' ', '\t'])) {
        return None;
    }
    let (h, m): (u32, u32) = (rest[..digits_h].parse().ok()?, mm.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// Lines (0-based, of `body`) that start an appended block with a time, and that time
/// (`HH:mm`). Headings inside fenced code are ignored.
pub fn block_times(body: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for (i, line) in body.lines().enumerate() {
        let t = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| t.starts_with(m));
        match (fence, marker) {
            (None, Some(m)) => {
                fence = Some(m);
                continue;
            }
            (Some(f), Some(m)) if f == m => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            _ => {}
        }
        if let Some(time) = heading_time(line) {
            out.push((i, time));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_join_are_lossless() {
        for s in [
            "",
            "sin frontmatter\n",
            "---\ntags: [a]\n---\n\ncuerpo\n",
            "---\r\ncreated: x\r\n---\r\ncuerpo",
            "\u{feff}---\ntitle: t\n---\n\n\n# H\n",
            "---\nnot closed\n",
            "---\n---\n",
        ] {
            let (f, b) = split_front_block(s);
            assert_eq!(join_front_block(f, b), s, "{s:?}");
        }
        assert_eq!(
            split_front_block("---\na: 1\n---\n\ncuerpo"),
            ("---\na: 1\n---\n\n", "cuerpo")
        );
        assert_eq!(split_front_block("---\na: 1\n"), ("", "---\na: 1\n"));
        assert_eq!(join_front_block("---\na: 1\n---", "x"), "---\na: 1\n---\nx");
    }

    #[test]
    fn tags_are_rewritten_in_place() {
        let note = "---\ntitle: \"T\"\ntags:\n  - viejo\n  - otro\ncreated: 2026-12-17T10:30\n---\n\nCuerpo #inline\n";
        assert_eq!(frontmatter_tags(note), ["viejo", "otro"]);
        let out = set_frontmatter_tags(note, &["#nuevo".into(), "2026".into(), "Nuevo".into()]);
        assert_eq!(
            out,
            "---\ntitle: \"T\"\ntags:\n  - nuevo\n  - \"2026\"\ncreated: 2026-12-17T10:30\n---\n\nCuerpo #inline\n"
        );
        // Inline list and top-level dashes are replaced too.
        assert_eq!(
            set_frontmatter_tags("---\ntags: [a, b]\nx: 1\n---\nB", &["c".into()]),
            "---\ntags:\n  - c\nx: 1\n---\nB"
        );
        assert_eq!(
            set_frontmatter_tags("---\ntags:\n- a\n- b\nx: 1\n---\nB", &[]),
            "---\nx: 1\n---\nB"
        );
        // Removing the last property removes the frontmatter.
        assert_eq!(set_frontmatter_tags("---\ntags: a\n---\n\nB\n", &[]), "B\n");
        // CRLF kept.
        assert_eq!(
            set_frontmatter_tags("---\r\nx: 1\r\n---\r\nB", &["t".into()]),
            "---\r\nx: 1\r\ntags:\r\n  - t\r\n---\r\nB"
        );
    }

    #[test]
    fn tags_added_to_plain_notes() {
        assert_eq!(set_frontmatter_tags("Hola\n", &[]), "Hola\n");
        assert_eq!(
            set_frontmatter_tags("Hola\n", &["a b".into()]),
            "---\ntags:\n  - a-b\n---\n\nHola\n"
        );
        assert_eq!(
            set_frontmatter_tags("", &["a".into()]),
            "---\ntags:\n  - a\n---\n"
        );
        assert!(frontmatter_tags("Hola #x").is_empty());
    }

    #[test]
    fn created_property() {
        let d = |s: &str| frontmatter_created(s).map(|d| d.format("%Y-%m-%d %H:%M").to_string());
        assert_eq!(
            d("---\ncreated: 2026-12-17T10:30\n---\n").as_deref(),
            Some("2026-12-17 10:30")
        );
        assert_eq!(
            d("---\ncreated: \"2026-12-17 08:05:59\"\n---\n").as_deref(),
            Some("2026-12-17 08:05")
        );
        assert_eq!(
            d("---\nCreated: 2026-12-17\n---\n").as_deref(),
            Some("2026-12-17 00:00")
        );
        assert_eq!(d("---\ncreated: ayer\n---\n"), None);
        assert_eq!(d("created: 2026-12-17T10:30\n"), None);
    }

    #[test]
    fn appended_block_times() {
        let body = "Intro\n\n## 09:05\n\nuno\n\n## 2026-12-17 9:06 · T\n\ndos\n```\n## 10:00\n```\n### 23:59 nota\n## 24:00\n## 10:3\n## 10:30x\n#10:30\n";
        assert_eq!(
            block_times(body),
            [
                (2, "09:05".to_string()),
                (6, "09:06".to_string()),
                (12, "23:59".to_string())
            ]
        );
    }
}

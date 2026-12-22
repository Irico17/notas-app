//! Reads a Markdown note into [`NoteMeta`]: title, preview, tags, tasks and embeds.

use crate::model::NoteMeta;

/// Image extensions recognised in embeds.
pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "avif"];
/// Audio extensions recognised in embeds.
pub const AUDIO_EXT: &[&str] = &["webm", "mp3", "m4a", "wav", "ogg", "oga", "flac", "3gp"];

const PREVIEW_CHARS: usize = 140;

/// The parts of a frontmatter block that Notas understands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontmatter {
    /// `title:` property.
    pub title: Option<String>,
    /// `tags:` / `tag:` property (list, inline list or comma/space separated).
    pub tags: Vec<String>,
}

/// Splits `---` frontmatter from the body. Expects `\n` line endings (a BOM is skipped).
/// Returns `(Some(yaml), body)` or `(None, content)`.
pub fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    let c = content.strip_prefix('\u{feff}').unwrap_or(content);
    let Some(rest) = c.strip_prefix("---\n") else {
        return (None, content);
    };
    let mut pos = 0;
    for line in rest.split_inclusive('\n') {
        let l = line.trim_end();
        if l == "---" || l == "..." {
            return (Some(&rest[..pos]), &rest[pos + line.len()..]);
        }
        pos += line.len();
    }
    (None, content)
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            return &s[1..s.len() - 1];
        }
    }
    s
}

fn clean_tag(t: &str) -> Option<String> {
    let t = unquote(t).trim().trim_start_matches('#').trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Parses the (minimal YAML) frontmatter properties Notas cares about.
pub fn parse_frontmatter(yaml: &str) -> Frontmatter {
    let mut fm = Frontmatter::default();
    let mut in_tags = false;
    for line in yaml.lines() {
        let indented = line.starts_with([' ', '\t']);
        if in_tags {
            if let Some(item) = line
                .trim_start()
                .strip_prefix('-')
                .filter(|_| indented || line.starts_with('-'))
            {
                fm.tags.extend(clean_tag(item));
                continue;
            }
            if indented || line.trim().is_empty() {
                continue;
            }
            in_tags = false;
        }
        if indented {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "title" if !value.is_empty() => fm.title = Some(unquote(value).to_string()),
            "tags" | "tag" => {
                if value.is_empty() {
                    in_tags = true;
                } else {
                    match value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                        Some(list) => fm.tags.extend(list.split(',').filter_map(clean_tag)),
                        None => fm
                            .tags
                            .extend(value.split([',', ' ']).filter_map(clean_tag)),
                    }
                }
            }
            _ => {}
        }
    }
    fm
}

/// A body line with its role, skipping fenced code markers.
pub(crate) struct Line<'a> {
    pub text: &'a str,
    pub code: bool,
}

/// Iterates body lines, flagging those inside ``` / ~~~ fences (fence lines are dropped).
pub(crate) fn lines(body: &str) -> impl Iterator<Item = Line<'_>> {
    let mut fence: Option<&str> = None;
    body.lines().filter_map(move |text| {
        let t = text.trim_start();
        let marker = if t.starts_with("```") {
            Some("```")
        } else if t.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        match (fence, marker) {
            (None, Some(m)) => {
                fence = Some(m);
                None
            }
            (Some(f), Some(m))
                if f == m
                    && t.trim_end()
                        .trim_start_matches(m.chars().next().unwrap())
                        .is_empty() =>
            {
                fence = None;
                None
            }
            (f, _) => Some(Line {
                text,
                code: f.is_some(),
            }),
        }
    })
}

/// Heading level (1-6) if the line is an ATX heading.
pub(crate) fn heading_level(line: &str) -> Option<usize> {
    let t = line.trim_start();
    let n = t.bytes().take_while(|&b| b == b'#').count();
    ((1..=6).contains(&n) && (t.len() == n || t.as_bytes()[n] == b' ')).then_some(n)
}

fn strip_list_marker(s: &str) -> &str {
    let t = s.trim_start();
    if let Some(r) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        return r;
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        if let Some(r) = t[digits..]
            .strip_prefix(". ")
            .or_else(|| t[digits..].strip_prefix(") "))
        {
            return r;
        }
    }
    s
}

/// Task state of a line: `Some(false)` open, `Some(true)` done, `None` not a task.
fn task_state(line: &str) -> Option<bool> {
    let rest = strip_list_marker(line);
    if std::ptr::eq(rest, line) {
        return None;
    }
    let b = rest.as_bytes();
    if b.len() < 3 || b[0] != b'[' || b[2] != b']' || (b.len() > 3 && b[3] != b' ') {
        return None;
    }
    match b[1] {
        b' ' => Some(false),
        b'x' | b'X' => Some(true),
        _ => None,
    }
}

fn remove_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let is_tag = after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match after.find('>') {
            Some(j) if is_tag => rest = &after[j + 1..],
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Replaces `[[a|b]]` / `[[a]]` with their text, removes `![[...]]` and `![..](..)`,
/// and turns `[text](url)` into `text`.
fn strip_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let embed = rest.starts_with('!');
        let r = if embed { &rest[1..] } else { rest };
        if let Some(inner) = r.strip_prefix("[[") {
            if let Some(end) = inner.find("]]") {
                if !embed {
                    let link = &inner[..end];
                    let shown = link.split_once('|').map_or_else(
                        || {
                            link.split('#')
                                .next()
                                .unwrap_or(link)
                                .rsplit('/')
                                .next()
                                .unwrap_or(link)
                        },
                        |(_, alias)| alias,
                    );
                    out.push_str(shown);
                }
                i += (rest.len() - inner.len()) + end + 2;
                continue;
            }
        }
        if let Some(inner) = r.strip_prefix('[') {
            if let Some(close) = inner.find("](") {
                if let Some(paren) = inner[close + 2..].find(')') {
                    if !embed {
                        out.push_str(&inner[..close]);
                    }
                    i += (rest.len() - inner.len()) + close + 2 + paren + 1;
                    continue;
                }
            }
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Plain text of one Markdown line: no heading/list/quote/task/callout markers, links,
/// embeds, emphasis, inline code ticks or HTML tags; whitespace collapsed.
pub fn clean_inline(line: &str) -> String {
    let mut s = line.trim();
    if heading_level(s).is_some() {
        s = s.trim_start_matches('#').trim_start();
    }
    while let Some(r) = s.strip_prefix('>') {
        s = r.trim_start();
    }
    if let Some(r) = s.strip_prefix("[!") {
        if let Some(end) = r.find(']') {
            s = r[end + 1..].trim_start_matches(['-', '+']).trim_start();
        }
    }
    let had_marker = !std::ptr::eq(strip_list_marker(s), s);
    s = strip_list_marker(s);
    if had_marker && task_state(&format!("- {s}")).is_some() {
        s = s[3..].trim_start();
    }
    let text = remove_html_tags(&strip_links(s));
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next = chars.get(i + 1).copied();
        let drop = match c {
            '*' | '`' => true,
            '~' | '=' => prev == Some(c) || next == Some(c),
            // `_` only as emphasis (next to a non-word char), so snake_case survives.
            '_' => {
                !prev.is_some_and(char::is_alphanumeric) || !next.is_some_and(char::is_alphanumeric)
            }
            _ => false,
        };
        if !drop {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Truncates to `max` characters (adding `…`), preferring a word boundary.
pub(crate) fn truncate_chars(s: &str, max: usize, ellipsis: bool) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max).collect();
    let cut = match cut.rfind(' ') {
        Some(i) if cut[..i].chars().count() > max / 2 => cut[..i].to_string(),
        _ => cut,
    };
    let cut = cut.trim_end_matches([' ', ',', '.', ';', ':', '-']);
    if ellipsis {
        format!("{cut}…")
    } else {
        cut.to_string()
    }
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

/// Inline `#tags` of one (non-code, non-heading) line, ignoring `` `inline code` ``.
fn inline_tags(line: &str, out: &mut Vec<String>) {
    let mut prev = ' ';
    let mut in_code = false;
    for (i, c) in line.char_indices() {
        if c == '`' {
            in_code = !in_code;
        } else if c == '#' && !in_code && (prev.is_whitespace() || prev == '(' || prev == ',') {
            let tag: String = line[i + 1..]
                .chars()
                .take_while(|&c| is_tag_char(c))
                .collect();
            let tag = tag.trim_end_matches('/');
            if !tag.is_empty() && !tag.chars().all(|c| c.is_ascii_digit()) {
                out.push(tag.to_string());
            }
        }
        prev = c;
    }
}

fn extension(name: &str) -> String {
    let name = name.split(['|', '#']).next().unwrap_or(name).trim();
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Targets of `![[...]]` and `![...](...)` embeds in one line.
pub fn embeds(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find('!') {
        let r = &rest[i + 1..];
        if let Some(inner) = r.strip_prefix("[[") {
            if let Some(end) = inner.find("]]") {
                out.push(
                    inner[..end]
                        .split(['|', '#'])
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_string(),
                );
                rest = &inner[end + 2..];
                continue;
            }
        } else if let Some(inner) = r.strip_prefix('[') {
            if let Some(close) = inner.find("](") {
                if let Some(paren) = inner[close + 2..].find(')') {
                    let target = &inner[close + 2..close + 2 + paren];
                    out.push(
                        target
                            .split_whitespace()
                            .next()
                            .unwrap_or_default()
                            .trim_matches(['<', '>'])
                            .to_string(),
                    );
                    rest = &inner[close + 2 + paren + 1..];
                    continue;
                }
            }
        }
        rest = r;
    }
    out
}

/// Targets of every link in one line, embedded or not: `[[...]]` and `[...](...)`, without
/// `|label` or `#place`. Markdown targets keep their `%20`.
pub fn link_targets(line: &str) -> Vec<String> {
    let clean = |t: &str| t.split(['|', '#']).next().unwrap_or("").trim().to_string();
    let mut out: Vec<String> = line
        .split("[[")
        .skip(1)
        .filter_map(|r| r.split_once("]]"))
        .map(|(inner, _)| clean(inner))
        .collect();
    out.extend(line.split("](").skip(1).filter_map(|r| {
        let r = r.trim_start();
        match r.strip_prefix('<') {
            Some(r) => r.split_once('>').map(|(t, _)| clean(t)),
            None => r
                .split_once(')')
                .and_then(|(t, _)| t.split_whitespace().next().map(clean)),
        }
    }));
    out.retain(|t| !t.is_empty());
    out
}

/// Last path segment without `.md`.
pub fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.len().checked_sub(3) {
        Some(i) if name.is_char_boundary(i) && name[i..].eq_ignore_ascii_case(".md") => &name[..i],
        _ => name,
    }
}

/// Builds the metadata of a note from its text. `pinned` is always `false` here.
pub fn note_meta(path: &str, content: &str, modified_ms: i64) -> NoteMeta {
    let normalized;
    let content = if content.contains('\r') {
        normalized = content.replace("\r\n", "\n");
        &normalized
    } else {
        content
    };
    let (yaml, body) = split_frontmatter(content);
    let fm = yaml.map(parse_frontmatter).unwrap_or_default();

    let mut meta = NoteMeta {
        path: path.to_string(),
        modified_ms,
        ..NoteMeta::default()
    };
    let mut tags = fm.tags.clone();
    let mut h1: Option<String> = None;
    let mut preview = String::new();
    let mut preview_lines: Vec<(Option<usize>, String)> = Vec::new();

    for line in lines(body) {
        let level = if line.code {
            None
        } else {
            heading_level(line.text)
        };
        if !line.code {
            if let Some(done) = task_state(line.text) {
                if done {
                    meta.tasks_done += 1
                } else {
                    meta.tasks_open += 1
                }
            }
            for e in embeds(line.text) {
                let ext = extension(&e);
                meta.has_image |= IMAGE_EXT.contains(&ext.as_str());
                meta.has_audio |= AUDIO_EXT.contains(&ext.as_str());
            }
            if level.is_none() {
                inline_tags(line.text, &mut tags);
            }
            if level == Some(1) && h1.is_none() {
                h1 = Some(clean_inline(line.text));
            }
        }
        let t = line.text.trim();
        let is_rule = t.len() >= 3
            && (t.chars().all(|c| c == '-' || c == ' ')
                || t.chars().all(|c| c == '*' || c == ' ')
                || t.chars().all(|c| c == '_' || c == ' '));
        let is_table_sep = t.starts_with('|') && t.chars().all(|c| "|-: ".contains(c));
        if preview.chars().count() < PREVIEW_CHARS && !is_rule && !is_table_sep {
            let text = if line.code {
                t.to_string()
            } else {
                clean_inline(line.text)
            };
            if !text.is_empty() {
                preview_lines.push((level, text.clone()));
                preview.push_str(&text);
                preview.push(' ');
            }
        }
    }

    meta.title = fm
        .title
        .filter(|t| !t.trim().is_empty())
        .or_else(|| h1.clone().filter(|t| !t.is_empty()))
        .unwrap_or_else(|| file_stem(path).to_string());
    // The line that already shows as the title is not repeated in the preview.
    if let Some(pos) = preview_lines
        .iter()
        .position(|(lvl, t)| *lvl == Some(1) && *t == meta.title)
    {
        if pos == 0 {
            preview_lines.remove(0);
        }
    }
    let joined = preview_lines
        .into_iter()
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(" ");
    meta.preview = truncate_chars(&joined, PREVIEW_CHARS, true);

    let mut seen = std::collections::HashSet::new();
    meta.tags = tags
        .into_iter()
        .filter(|t| seen.insert(t.to_lowercase()))
        .collect();
    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_split() {
        let (y, b) = split_frontmatter("---\ntitle: X\n---\nbody\n");
        assert_eq!(y, Some("title: X\n"));
        assert_eq!(b, "body\n");
        assert_eq!(
            split_frontmatter("---\nunclosed\n"),
            (None, "---\nunclosed\n")
        );
        assert_eq!(split_frontmatter("no fm"), (None, "no fm"));
        let (y, b) = split_frontmatter("\u{feff}---\na: 1\n---");
        assert_eq!((y, b), (Some("a: 1\n"), ""));
    }

    #[test]
    fn frontmatter_tags_variants() {
        let fm = parse_frontmatter("title: \"Mi nota\"\ntags:\n  - uno\n  - '#dos'\nother: 1\n");
        assert_eq!(fm.title.as_deref(), Some("Mi nota"));
        assert_eq!(fm.tags, ["uno", "dos"]);
        assert_eq!(
            parse_frontmatter("tags: [a, \"b c\", #d]").tags,
            ["a", "b c", "d"]
        );
        assert_eq!(parse_frontmatter("tags: a, b").tags, ["a", "b"]);
        assert_eq!(parse_frontmatter("tag: solo").tags, ["solo"]);
        assert_eq!(
            parse_frontmatter("tags:\n- x\n- y\ntitle: T").tags,
            ["x", "y"]
        );
        assert_eq!(
            parse_frontmatter("tags:\n- x\n- y\ntitle: T")
                .title
                .as_deref(),
            Some("T")
        );
        assert!(parse_frontmatter("tags:\n").tags.is_empty());
    }

    #[test]
    fn title_sources() {
        assert_eq!(
            note_meta("a/Mi archivo.md", "---\ntitle: Desde fm\n---\n# H1\n", 0).title,
            "Desde fm"
        );
        assert_eq!(
            note_meta("a/Mi archivo.md", "intro\n# El **H1**\n", 0).title,
            "El H1"
        );
        assert_eq!(
            note_meta("a/Mi archivo.md", "## H2 only\ntext", 0).title,
            "Mi archivo"
        );
        assert_eq!(
            note_meta("x.MD", "```\n# not a heading\n```\n", 0).title,
            "x"
        );
    }

    #[test]
    fn preview_strips_markdown() {
        let md = "---\ntags: [a]\n---\n# Título\n\n> [!note] Ojo\n- [ ] **comprar** [[Pan|pan integral]] y [leche](http://x)\n![[foto.png]]\n---\n`code` <b>bold</b> snake_case _em_ ~~tachado~~ ==mark==\n";
        let m = note_meta("n.md", md, 5);
        assert_eq!(m.title, "Título");
        assert_eq!(
            m.preview,
            "Ojo comprar pan integral y leche code bold snake_case em tachado mark"
        );
        assert_eq!(m.modified_ms, 5);
        assert!(m.has_image && !m.has_audio);
    }

    #[test]
    fn preview_truncates() {
        let long = "palabra ".repeat(60);
        let m = note_meta("n.md", &long, 0);
        assert!(m.preview.chars().count() <= 141);
        assert!(m.preview.ends_with("palabra…"));
        assert_eq!(note_meta("n.md", "", 0).preview, "");
        assert_eq!(note_meta("n.md", "![[a.webm]]\n", 0).preview, "");
    }

    #[test]
    fn preview_keeps_code_text() {
        let m = note_meta("n.md", "```bash\nnmap -sV 10.10.10.5\n```\n", 0);
        assert_eq!(m.preview, "nmap -sV 10.10.10.5");
    }

    #[test]
    fn tags_inline_and_fm() {
        let md = "---\ntags:\n  - Proyecto\n---\n# Título #nope\nTexto #idea y #proyecto/sub, #123 no.\n`#codigo` url http://x.com/#frag\n```\n#tampoco\n```\n(#paren) #año\n";
        let m = note_meta("n.md", md, 0);
        assert_eq!(m.tags, ["Proyecto", "idea", "proyecto/sub", "paren", "año"]);
    }

    #[test]
    fn media_and_tasks() {
        let md = "- [ ] a\n- [x] b\n* [X] c\n1. [ ] d\n- [-] cancel\n-[ ] no\n  - [ ] nested\n```\n- [ ] in code\n![[x.mp3]]\n```\n![[voz 1.webm|200]]\n![alt](img/a.JPG)\n";
        let m = note_meta("n.md", md, 0);
        assert_eq!((m.tasks_open, m.tasks_done), (3, 2));
        assert!(m.has_audio && m.has_image);
        let m = note_meta("n.md", "![[doc.pdf]] [[a.png]]", 0);
        assert!(!m.has_audio && !m.has_image);
    }

    #[test]
    fn crlf_content() {
        let m = note_meta("n.md", "---\r\ntitle: T\r\n---\r\nhola #x\r\n", 0);
        assert_eq!((m.title.as_str(), m.preview.as_str()), ("T", "hola #x"));
        assert_eq!(m.tags, ["x"]);
    }

    #[test]
    fn clean_inline_cases() {
        assert_eq!(clean_inline("## 10:30 · Idea"), "10:30 · Idea");
        assert_eq!(clean_inline("> > cita"), "cita");
        assert_eq!(clean_inline("3. [x] hecho"), "hecho");
        assert_eq!(clean_inline("[[carpeta/Nota#Sección]]"), "Nota");
        assert_eq!(clean_inline("a < b"), "a < b");
        assert_eq!(clean_inline("#etiqueta suelta"), "#etiqueta suelta");
    }

    #[test]
    fn link_targets_of_a_line() {
        assert_eq!(
            link_targets("![[a.pdf#page=2|x]] [y](<b c.pdf>) [z](d%20e.pdf \"t\") [[N]] [[ ]]"),
            ["a.pdf", "N", "b c.pdf", "d%20e.pdf"]
        );
        assert!(link_targets("nada [x] (y) [[sin cerrar").is_empty());
    }
}

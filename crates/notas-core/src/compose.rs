//! Turns a [`Capture`] into a [`WritePlan`]: file name, frontmatter and appended blocks.
//!
//! # Formats
//!
//! **New note** (`Destination::NewNote`) → `<notes_folder>/<name>.md`, created:
//!
//! ```text
//! ---
//! created: 2026-12-17T10:30
//! tags:
//!   - idea
//! ---
//!
//! <body>
//! ```
//!
//! `<name>` is the sanitized title, else the first line with text (a heading whole, plain
//! text ≤ 60 chars cut at a word), else `Nota 2026-12-17 1030`. A taken name gets ` 2`, ` 3`...
//! A `title:` property is added only when the file name could not keep the exact title.
//!
//! **Daily / Inbox / Append** add a block at the end of the note (creating it if missing):
//!
//! ```text
//! ## 10:30 · Optional title
//!
//! <body>
//!
//! #tag1 #tag2
//! ```
//!
//! Daily notes use `HH:mm` (the date is the note); the inbox and other notes use
//! `YYYY-MM-DD HH:mm`. When appending, put [`append_separator`] before the block (or use
//! [`apply_append`]) so there is exactly one blank line between old text and the new block.

use chrono::NaiveDateTime;

use crate::meta::{clean_inline, heading_level, split_frontmatter, truncate_chars};
use crate::model::{Capture, Destination, Lang, VaultLayout, WriteMode, WritePlan};
use crate::paths::{
    daily_note_path_lang, format_moment_lang, join_rel, normalize_rel, sanitize_filename, with_md,
};

const NAME_FROM_LINE_CHARS: usize = 60;

/// Normalizes line endings and trims trailing whitespace and leading blank lines.
fn normalize_body(body: &str) -> String {
    let b = body.replace("\r\n", "\n").replace('\r', "\n");
    let b = b.trim_end();
    let start = b
        .find(|c: char| c != '\n' && c != ' ' && c != '\t')
        .map_or(b.len(), |i| b[..i].rfind('\n').map_or(0, |n| n + 1));
    b[start..].to_string()
}

/// Cleans tags: strips `#`, turns spaces and invalid characters into `-`, drops empties and
/// duplicates (case-insensitive). Allowed: letters, digits, `_`, `-`, `/`.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t: String = t
            .trim()
            .trim_start_matches('#')
            .trim()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '_' | '-' | '/') {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let t = t.trim_matches(['-', '/']).to_string();
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out
}

fn yaml_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Text to put between the current content of a note and an appended block so that there is
/// exactly one blank line between them (`""` for an empty note).
pub fn append_separator(existing: &str) -> &'static str {
    if existing.trim().is_empty() || existing.ends_with("\n\n") || existing.ends_with("\r\n\r\n") {
        ""
    } else if existing.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}

/// `existing + separator + block`: the whole new text of a note after an append.
/// The existing text is kept byte for byte.
pub fn apply_append(existing: &str, block: &str) -> String {
    format!("{existing}{}{block}", append_separator(existing))
}

/// The block appended to daily / inbox / other notes (see the module docs).
pub fn append_block(cap: &Capture, stamp_fmt: &str, lang: Lang) -> String {
    let mut header = format!("## {}", format_moment_lang(stamp_fmt, cap.at, lang));
    if let Some(title) = cap
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        header.push_str(" · ");
        header.push_str(&title.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    let mut parts = vec![header];
    let body = normalize_body(&cap.body);
    if !body.is_empty() {
        parts.push(body);
    }
    let tags = normalize_tags(&cap.tags);
    if !tags.is_empty() {
        parts.push(
            tags.iter()
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    parts.join("\n\n") + "\n"
}

/// Frontmatter of a new note (always has `created`).
fn frontmatter(at: NaiveDateTime, title: Option<&str>, tags: &[String]) -> String {
    let mut fm = String::from("---\n");
    if let Some(t) = title {
        fm.push_str(&format!("title: {}\n", yaml_quote(t)));
    }
    fm.push_str(&format!("created: {}\n", at.format("%Y-%m-%dT%H:%M")));
    if !tags.is_empty() {
        fm.push_str("tags:\n");
        for t in tags {
            if t.chars().all(|c| c.is_ascii_digit()) {
                fm.push_str(&format!("  - {}\n", yaml_quote(t)));
            } else {
                fm.push_str(&format!("  - {t}\n"));
            }
        }
    }
    fm.push_str("---\n");
    fm
}

/// File name (without `.md`) for a new note, and whether the title had to be altered.
fn new_note_name(cap: &Capture, body: &str, lang: Lang) -> (String, Option<String>) {
    if let Some(title) = cap
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let name = sanitize_filename(title);
        if !name.is_empty() {
            let altered = (name != title).then(|| title.to_string());
            return (name, altered);
        }
    }
    // First line with text: a heading is used whole (up to 120 chars), plain text is cut.
    let from_text = body
        .lines()
        .map(|l| {
            let text = clean_inline(l);
            if heading_level(l).is_some() {
                sanitize_filename(&text)
            } else {
                sanitize_filename(&truncate_chars(&text, NAME_FROM_LINE_CHARS, false))
            }
        })
        .find(|l| !l.is_empty());
    let name = from_text
        .unwrap_or_else(|| format!("{} {}", lang.note_word(), cap.at.format("%Y-%m-%d %H%M")));
    (name, None)
}

/// First free `folder/name.md`, `folder/name 2.md`, ...
fn unique_path(folder: &str, name: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let first = join_rel(folder, &format!("{name}.md"));
    if !exists(&first) {
        return first;
    }
    (2..)
        .map(|n| join_rel(folder, &format!("{name} {n}.md")))
        .find(|p| !exists(p))
        .unwrap_or(first)
}

/// Decides where and how a capture is written. Pure: `exists(path)` tells whether a
/// vault-relative path already exists (should be case-insensitive on case-insensitive disks).
///
/// See the [module docs](self) for the exact formats.
pub fn plan_capture(
    layout: &VaultLayout,
    dest: &Destination,
    cap: &Capture,
    lang: Lang,
    exists: &dyn Fn(&str) -> bool,
) -> WritePlan {
    match dest {
        Destination::NewNote => {
            let body = normalize_body(&cap.body);
            let tags = normalize_tags(&cap.tags);
            let (user_fm, text) = split_frontmatter(&body);
            let (name, altered_title) = new_note_name(cap, text, lang);
            let path = unique_path(&layout.notes_folder, &name, exists);
            if user_fm.is_some() {
                // The body brings its own properties: keep them as typed, tags go inline.
                let mut content = format!("{body}\n");
                if !tags.is_empty() {
                    let line = tags
                        .iter()
                        .map(|t| format!("#{t}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    content = apply_append(&content, &format!("{line}\n"));
                }
                return WritePlan {
                    path,
                    mode: WriteMode::Create,
                    content,
                };
            }
            let mut content = frontmatter(cap.at, altered_title.as_deref(), &tags);
            if !body.is_empty() {
                content.push('\n');
                content.push_str(&body);
                content.push('\n');
            }
            WritePlan {
                path,
                mode: WriteMode::Create,
                content,
            }
        }
        Destination::Daily => {
            let path = daily_note_path_lang(layout, cap.at.date(), lang);
            append_plan(path, append_block(cap, "HH:mm", lang), exists)
        }
        Destination::Inbox => {
            let inbox = normalize_rel(&layout.inbox_file);
            let inbox = if inbox.is_empty() {
                lang.inbox_file().to_string()
            } else {
                with_md(&inbox)
            };
            append_plan(inbox, append_block(cap, "YYYY-MM-DD HH:mm", lang), exists)
        }
        Destination::Append { path } => {
            let rel = normalize_rel(path);
            let rel = if rel.is_empty() {
                lang.inbox_file().to_string()
            } else {
                with_md(&rel)
            };
            append_plan(rel, append_block(cap, "YYYY-MM-DD HH:mm", lang), exists)
        }
    }
}

fn append_plan(path: String, block: String, exists: &dyn Fn(&str) -> bool) -> WritePlan {
    let mode = if exists(&path) {
        WriteMode::Append
    } else {
        WriteMode::Create
    };
    WritePlan {
        path,
        mode,
        content: block,
    }
}

/// Fills an Obsidian daily-note template: `{{date}}`, `{{time}}`, `{{title}}`,
/// `{{date:FORMAT}}` and `{{time:FORMAT}}` (spaces inside braces allowed).
pub fn render_template(template: &str, title: &str, at: NaiveDateTime, lang: Lang) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[i..]);
            return out;
        };
        let inner = after[..end].trim();
        let (key, fmt) = match inner.split_once(':') {
            Some((k, f)) => (k.trim(), Some(f.trim())),
            None => (inner, None),
        };
        match (key, fmt) {
            ("date", f) => out.push_str(&format_moment_lang(f.unwrap_or("YYYY-MM-DD"), at, lang)),
            ("time", f) => out.push_str(&format_moment_lang(f.unwrap_or("HH:mm"), at, lang)),
            ("title", None) => out.push_str(title),
            _ => out.push_str(&rest[i..i + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 17)
            .unwrap()
            .and_hms_opt(10, 30, 15)
            .unwrap()
    }
    fn cap(title: Option<&str>, body: &str, tags: &[&str]) -> Capture {
        Capture {
            title: title.map(str::to_string),
            body: body.into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            at: at(),
        }
    }
    fn none(_: &str) -> bool {
        false
    }
    fn plan(dest: &Destination, c: &Capture) -> WritePlan {
        plan_capture(&VaultLayout::default(), dest, c, Lang::Es, &none)
    }

    #[test]
    fn new_note_with_title_and_tags() {
        let p = plan(
            &Destination::NewNote,
            &cap(
                Some("Ideas de tesis"),
                "Uno\r\ndos\n\n",
                &["#tesis", "u ni", "Tesis"],
            ),
        );
        assert_eq!(p.path, "Ideas de tesis.md");
        assert_eq!(p.mode, WriteMode::Create);
        assert_eq!(
            p.content,
            "---\ncreated: 2026-12-17T10:30\ntags:\n  - tesis\n  - u-ni\n---\n\nUno\ndos\n"
        );
    }

    #[test]
    fn new_note_title_altered_goes_to_frontmatter() {
        let p = plan(
            &Destination::NewNote,
            &cap(Some("¿Qué es \"XSS\"?"), "x", &[]),
        );
        assert_eq!(p.path, "¿Qué es XSS.md");
        assert!(p
            .content
            .starts_with("---\ntitle: \"¿Qué es \\\"XSS\\\"?\"\ncreated: "));
    }

    #[test]
    fn new_note_name_from_h1_or_first_line() {
        let p = plan(
            &Destination::NewNote,
            &cap(None, "\n\n# Reunión: lunes\ntexto", &[]),
        );
        assert_eq!(p.path, "Reunión lunes.md");
        assert!(p.content.ends_with("\n# Reunión: lunes\ntexto\n"));
        let p = plan(&Destination::NewNote, &cap(Some("   "), "- [ ] **llamar** a [[Ana]] mañana temprano para revisar el informe final del proyecto", &[]));
        assert_eq!(
            p.path,
            "llamar a Ana mañana temprano para revisar el informe final.md"
        );
    }

    #[test]
    fn new_note_fallback_name_and_empty_body() {
        let p = plan(&Destination::NewNote, &cap(None, "![[foto.png]]", &[]));
        assert_eq!(p.path, "Nota 2026-12-17 1030.md");
        let p = plan_capture(
            &VaultLayout::for_lang(Lang::En),
            &Destination::NewNote,
            &cap(None, "  ", &[]),
            Lang::En,
            &none,
        );
        assert_eq!(p.path, "Note 2026-12-17 1030.md");
        assert_eq!(p.content, "---\ncreated: 2026-12-17T10:30\n---\n");
    }

    #[test]
    fn new_note_unique_suffix_and_folder() {
        let mut l = VaultLayout::default();
        l.notes_folder = "Notas/".into();
        let taken = |p: &str| p == "Notas/Hola.md" || p == "Notas/Hola 2.md";
        let p = plan_capture(
            &l,
            &Destination::NewNote,
            &cap(Some("Hola"), "b", &[]),
            Lang::Es,
            &taken,
        );
        assert_eq!(p.path, "Notas/Hola 3.md");
    }

    #[test]
    fn new_note_keeps_user_frontmatter() {
        let p = plan(
            &Destination::NewNote,
            &cap(None, "---\naliases: [x]\n---\nPrimera línea", &["t"]),
        );
        assert_eq!(p.path, "Primera línea.md");
        assert_eq!(p.content, "---\naliases: [x]\n---\nPrimera línea\n\n#t\n");
    }

    #[test]
    fn numeric_tag_quoted() {
        let p = plan(&Destination::NewNote, &cap(Some("t"), "", &["2026"]));
        assert!(p.content.contains("  - \"2026\"\n"));
    }

    #[test]
    fn daily_create_and_append() {
        let mut l = VaultLayout::default();
        l.daily_folder = "Diario".into();
        l.daily_format = "YYYY-MM-DD dddd".into();
        let c = cap(None, "Comprar pan", &[]);
        let p = plan_capture(&l, &Destination::Daily, &c, Lang::Es, &none);
        assert_eq!(p.path, "Diario/2026-12-17 jueves.md");
        assert_eq!(p.mode, WriteMode::Create);
        assert_eq!(p.content, "## 10:30\n\nComprar pan\n");
        let p = plan_capture(&l, &Destination::Daily, &c, Lang::Es, &|_| true);
        assert_eq!(p.mode, WriteMode::Append);
    }

    #[test]
    fn inbox_block_with_title_and_tags() {
        let p = plan(
            &Destination::Inbox,
            &cap(
                Some(" Idea\n rápida "),
                "línea 1\n\n\nlínea 2  \n",
                &["x", "#y"],
            ),
        );
        assert_eq!(p.path, "Bandeja.md");
        assert_eq!(
            p.content,
            "## 2026-12-17 10:30 · Idea rápida\n\nlínea 1\n\n\nlínea 2\n\n#x #y\n"
        );
        let p = plan(&Destination::Inbox, &cap(None, "", &[]));
        assert_eq!(p.content, "## 2026-12-17 10:30\n");
    }

    #[test]
    fn inbox_custom_and_empty() {
        let mut l = VaultLayout::default();
        l.inbox_file = "Inbox/Entrada".into();
        let p = plan_capture(
            &l,
            &Destination::Inbox,
            &cap(None, "a", &[]),
            Lang::Es,
            &none,
        );
        assert_eq!(p.path, "Inbox/Entrada.md");
        l.inbox_file = String::new();
        let p = plan_capture(
            &l,
            &Destination::Inbox,
            &cap(None, "a", &[]),
            Lang::En,
            &none,
        );
        assert_eq!(p.path, "Inbox.md");
    }

    #[test]
    fn append_to_note_paths_are_safe() {
        let d = Destination::Append {
            path: "../../etc/Proyecto".into(),
        };
        let p = plan_capture(
            &VaultLayout::default(),
            &d,
            &cap(None, "x", &[]),
            Lang::Es,
            &|p| p == "etc/Proyecto.md",
        );
        assert_eq!(p.path, "etc/Proyecto.md");
        assert_eq!(p.mode, WriteMode::Append);
        let d = Destination::Append {
            path: "\\Clase\\Redes.md".into(),
        };
        assert_eq!(plan(&d, &cap(None, "x", &[])).path, "Clase/Redes.md");
    }

    #[test]
    fn separators() {
        assert_eq!(append_separator(""), "");
        assert_eq!(append_separator("  \n"), "");
        assert_eq!(append_separator("a"), "\n\n");
        assert_eq!(append_separator("a\n"), "\n");
        assert_eq!(append_separator("a\n\n"), "");
        assert_eq!(
            apply_append("# T\ntexto", "## 10:30\n\nb\n"),
            "# T\ntexto\n\n## 10:30\n\nb\n"
        );
    }

    #[test]
    fn templates() {
        let t = "# {{title}}\n{{date}} {{ time }} {{date:dddd D [de] MMMM}} {{time:HH[h]}} {{other}} {{oops";
        assert_eq!(
            render_template(t, "2026-12-17", at(), Lang::Es),
            "# 2026-12-17\n2026-12-17 10:30 jueves 17 de diciembre 10h {{other}} {{oops"
        );
    }

    #[test]
    fn tag_normalization() {
        let t: Vec<String> = ["#a b", "c.d", " ", "#", "x/", "A-B"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(normalize_tags(&t), ["a-b", "c-d", "x"]);
    }
}

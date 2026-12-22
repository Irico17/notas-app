//! Attachments (pasted / dropped images): file names, the link written into the note and
//! how an embed (`![[x.png]]`, `![](img/x.png)`) finds its file, the way Obsidian does.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::model::Lang;
use crate::paths::{normalize_rel, parent_rel as parent};

/// How new links are written (`.obsidian/app.json` → `newLinkFormat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkFormat {
    /// Just the file name when it is unique in the vault, else the vault path (Obsidian's default).
    #[default]
    Shortest,
    /// Path relative to the note's folder.
    Relative,
    /// Vault-relative path.
    Absolute,
}

/// Link style of a vault (`useMarkdownLinks` + `newLinkFormat` from `.obsidian/app.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LinkStyle {
    /// `![](path)` instead of `![[name]]`.
    pub markdown: bool,
    /// Which path goes into the link.
    pub format: LinkFormat,
}

/// Reads the link style from the contents of `.obsidian/app.json` (defaults when absent/invalid).
pub fn link_style_from_obsidian(app_json: Option<&str>) -> LinkStyle {
    let v: serde_json::Value = app_json
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(serde_json::Value::Null);
    LinkStyle {
        markdown: v
            .get("useMarkdownLinks")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        format: match v.get("newLinkFormat").and_then(serde_json::Value::as_str) {
            Some("relative") => LinkFormat::Relative,
            Some("absolute") => LinkFormat::Absolute,
            _ => LinkFormat::Shortest,
        },
    }
}

/// Name for a pasted image: `Pegado 20261218143005.png` / `Pasted image 20261218143005.png`.
/// `ext` without the dot; empty or odd extensions become `png`.
pub fn pasted_image_name(lang: Lang, at: NaiveDateTime, ext: &str) -> String {
    let ext: String = ext
        .trim_start_matches('.')
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let ext = match ext.as_str() {
        "" => "png".to_string(),
        "jpeg" => "jpg".to_string(),
        "svgxml" => "svg".to_string(),
        e if e.len() > 5 => "png".to_string(),
        e => e.to_string(),
    };
    let prefix = match lang {
        Lang::Es => "Pegado",
        Lang::En => "Pasted image",
    };
    format!("{prefix} {}.{ext}", at.format("%Y%m%d%H%M%S"))
}

/// Joins `rel` (may hold `.` / `..`) onto the vault folder `base`; `None` when it would leave
/// the vault, is absolute or names a drive.
pub fn join_within(base: &str, rel: &str) -> Option<String> {
    let rel = rel.replace('\\', "/");
    if rel.starts_with('/') || rel.contains(':') {
        return None;
    }
    let mut out: Vec<String> = normalize_rel(base)
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for seg in rel.split('/') {
        match seg.trim() {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            s => out.push(s.to_string()),
        }
    }
    let joined = out.join("/");
    (!joined.is_empty()).then_some(joined)
}

/// Decodes `%XX` escapes (Markdown links encode spaces as `%20`); invalid escapes stay as-is.
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = &b[i + 1..i + 3];
            if let Some(v) = std::str::from_utf8(hex)
                .ok()
                .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Encodes a path for a Markdown link (spaces and the characters that would end the link).
pub fn encode_link_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '^' => out.push_str("%5E"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    out
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// Path of `target` relative to the folder `from_dir` (both vault-relative).
fn relative_path(from_dir: &str, target: &str) -> String {
    let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = target.split('/').filter(|s| !s.is_empty()).collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<&str> = vec![".."; a.len() - common];
    parts.extend_from_slice(&b[common..]);
    parts.join("/")
}

/// The embed to insert into `note_rel` for the attachment at vault path `att_rel`.
/// `name_unique`: no other file in the vault has the same name (for [`LinkFormat::Shortest`]).
pub fn embed_link(style: LinkStyle, note_rel: &str, att_rel: &str, name_unique: bool) -> String {
    let path = link_path(style, note_rel, att_rel, name_unique);
    if style.markdown {
        format!("![]({})", encode_link_path(&path))
    } else {
        format!("![[{path}]]")
    }
}

/// A link (not an embed) from `note_rel` to a page of the document `att_rel`.
pub fn document_link(
    style: LinkStyle,
    note_rel: &str,
    att_rel: &str,
    name_unique: bool,
    page: Option<u32>,
    label: &str,
) -> String {
    let path = link_path(style, note_rel, att_rel, name_unique);
    let page = page.map(|n| format!("#page={n}")).unwrap_or_default();
    // Characters that would end the link early.
    let label: String = label
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | '|' | '\n' | '\r'))
        .collect();
    if style.markdown {
        format!("[{label}]({}{page})", encode_link_path(&path))
    } else {
        format!("[[{path}{page}|{label}]]")
    }
}

/// How `note_rel` names the file `att_rel` in the vault's link format.
fn link_path(style: LinkStyle, note_rel: &str, att_rel: &str, name_unique: bool) -> String {
    let att_rel = normalize_rel(att_rel);
    let note_rel = normalize_rel(note_rel);
    match style.format {
        LinkFormat::Shortest if name_unique => file_name(&att_rel).to_string(),
        LinkFormat::Shortest | LinkFormat::Absolute => att_rel.clone(),
        LinkFormat::Relative => relative_path(parent(&note_rel), &att_rel),
    }
}

/// Finds which vault file an embed points to, like Obsidian: `link` is the link path without
/// `|size` / `#heading` (`foto.png`, `img/foto.png`, `../adj/foto.png`), `note_rel` the note
/// holding it and `files` every file of the vault (vault-relative, `/`).
///
/// Order: path relative to the note (`./`, `../` or a file next to it), vault path, then the
/// files whose path ends with the link: one in the note's folder first, else the shortest path.
/// Case-insensitive.
pub fn resolve_link<'a>(files: &'a [String], link: &str, note_rel: &str) -> Option<&'a str> {
    let link = link.split(['|', '#']).next().unwrap_or_default().trim();
    let link = link.replace('\\', "/");
    if link.is_empty() || link.contains(':') || link.starts_with('/') {
        return None;
    }
    let note_dir = parent(&normalize_rel(note_rel)).to_string();
    let find = |rel: &str| {
        let rel = rel.to_lowercase();
        files
            .iter()
            .find(|f| f.to_lowercase() == rel)
            .map(String::as_str)
    };
    let explicit_relative = link.starts_with("./") || link.starts_with("../");
    if let Some(p) = join_within(&note_dir, &link).and_then(|r| find(&r)) {
        return Some(p);
    }
    if explicit_relative {
        return None;
    }
    let clean = normalize_rel(&link);
    if let Some(p) = find(&clean) {
        return Some(p);
    }
    let want = clean.to_lowercase();
    let suffix = format!("/{want}");
    let mut best: Option<&str> = None;
    for f in files {
        let fl = f.to_lowercase();
        if fl != want && !fl.ends_with(&suffix) {
            continue;
        }
        if parent(f).eq_ignore_ascii_case(&note_dir) {
            return Some(f);
        }
        best = match best {
            Some(b) if (b.len(), b) <= (f.len(), f.as_str()) => Some(b),
            _ => Some(f),
        };
    }
    best
}

/// A note going from one vault path to another, to keep the links around it working.
pub struct NoteMove<'a> {
    /// Path before the move.
    pub from: &'a str,
    /// Path after the move.
    pub to: &'a str,
    /// Every file of the vault before the move.
    pub before: &'a [String],
    /// Every file of the vault after the move.
    pub after: &'a [String],
}

impl NoteMove<'_> {
    /// The new path for a link of `note_rel` (its path after the move) that the move would
    /// break or lead to another file: the moved note's own links to files, and Markdown links
    /// to it. Wikilinks to the note are the job of [`crate::links::rename_wikilinks`].
    pub fn new_link(&self, note_rel: &str, link: &str, wiki: bool) -> Option<String> {
        let own = note_rel == self.to;
        let stem = |p: &str| {
            let name = file_name(p).to_lowercase();
            name.strip_suffix(".md").map(str::to_string).unwrap_or(name)
        };
        if !own && (wiki || stem(link) != stem(self.from)) {
            return None;
        }
        let find = |files: &[String], note: &str| -> Option<String> {
            resolve_link(files, link, note)
                .or_else(|| resolve_link(files, &format!("{link}.md"), note))
                .map(str::to_string)
        };
        let note_before = if own { self.from } else { note_rel };
        let old = find(self.before, note_before)?;
        if wiki && old == self.from {
            return None;
        }
        let want = if old == self.from { self.to } else { &old };
        // A Markdown link relative to its note must stay so: other programs don't search the
        // vault for the file.
        let relative = |note: &str, file: &str| {
            join_within(parent(note), link)
                .is_some_and(|p| p.eq_ignore_ascii_case(file) || format!("{p}.md") == file)
        };
        let strict = !wiki && relative(note_before, &old);
        let works = if strict {
            relative(note_rel, want)
        } else {
            find(self.after, note_rel).as_deref() == Some(want)
        };
        if works {
            return None;
        }
        let new = if strict {
            relative_path(parent(note_rel), want)
        } else {
            want.to_string()
        };
        Some(if link.to_lowercase().ends_with(".md") {
            new
        } else {
            new.strip_suffix(".md").map(str::to_string).unwrap_or(new)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 18)
            .unwrap()
            .and_hms_opt(14, 30, 5)
            .unwrap()
    }

    #[test]
    fn pasted_names() {
        assert_eq!(
            pasted_image_name(Lang::Es, at(), "png"),
            "Pegado 20261218143005.png"
        );
        assert_eq!(
            pasted_image_name(Lang::En, at(), ".JPEG"),
            "Pasted image 20261218143005.jpg"
        );
        assert_eq!(
            pasted_image_name(Lang::Es, at(), ""),
            "Pegado 20261218143005.png"
        );
        assert_eq!(
            pasted_image_name(Lang::Es, at(), "../x"),
            "Pegado 20261218143005.x"
        );
    }

    #[test]
    fn style_from_app_json() {
        assert_eq!(link_style_from_obsidian(None), LinkStyle::default());
        let s = link_style_from_obsidian(Some(
            r#"{"useMarkdownLinks":true,"newLinkFormat":"relative"}"#,
        ));
        assert!(s.markdown);
        assert_eq!(s.format, LinkFormat::Relative);
        assert_eq!(
            link_style_from_obsidian(Some("not json")),
            LinkStyle::default()
        );
    }

    #[test]
    fn links() {
        let wiki = LinkStyle::default();
        assert_eq!(
            embed_link(wiki, "Notas/a.md", "Adjuntos/Pegado 1.png", true),
            "![[Pegado 1.png]]"
        );
        assert_eq!(
            embed_link(wiki, "Notas/a.md", "Adjuntos/Pegado 1.png", false),
            "![[Adjuntos/Pegado 1.png]]"
        );
        let md = LinkStyle {
            markdown: true,
            format: LinkFormat::Relative,
        };
        assert_eq!(
            embed_link(md, "Notas/sub/a.md", "Adjuntos/x (1).png", true),
            "![](../../Adjuntos/x%20%281%29.png)"
        );
        assert_eq!(
            embed_link(md, "Notas/a.md", "Notas/img/x.png", true),
            "![](img/x.png)"
        );
        let abs = LinkStyle {
            markdown: true,
            format: LinkFormat::Absolute,
        };
        assert_eq!(
            embed_link(abs, "a.md", "Adjuntos/x.png", true),
            "![](Adjuntos/x.png)"
        );
    }

    #[test]
    fn joins_and_decoding() {
        assert_eq!(join_within("a/b", "../c.png").as_deref(), Some("a/c.png"));
        assert_eq!(
            join_within("a", "./x/./y.png").as_deref(),
            Some("a/x/y.png")
        );
        assert_eq!(join_within("a", "../../x.png"), None);
        assert_eq!(join_within("", "C:/x.png"), None);
        assert_eq!(join_within("", "/etc/x"), None);
        assert_eq!(percent_decode("Pegado%20x%281%29.png"), "Pegado x(1).png");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
        assert_eq!(percent_decode("%C3%B1"), "ñ");
    }

    #[test]
    fn resolution_like_obsidian() {
        let files: Vec<String> = [
            "Adjuntos/foto.png",
            "Proyectos/deep/foto.png",
            "Proyectos/img/foto.png",
            "Proyectos/nota.md",
            "img/otra.png",
            "z/a/b/otra.png",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        // Same folder as the note wins.
        assert_eq!(
            resolve_link(&files, "foto.png", "Proyectos/deep/n.md"),
            Some("Proyectos/deep/foto.png")
        );
        // Else the shortest path.
        assert_eq!(
            resolve_link(&files, "FOTO.png|300", "Otra/n.md"),
            Some("Adjuntos/foto.png")
        );
        // Relative to the note.
        assert_eq!(
            resolve_link(&files, "img/foto.png", "Proyectos/nota.md"),
            Some("Proyectos/img/foto.png")
        );
        assert_eq!(
            resolve_link(&files, "../Adjuntos/foto.png", "Proyectos/nota.md"),
            Some("Adjuntos/foto.png")
        );
        // Vault path.
        assert_eq!(
            resolve_link(&files, "img/otra.png", "x.md"),
            Some("img/otra.png")
        );
        // Path suffix.
        assert_eq!(
            resolve_link(&files, "b/otra.png", "x.md"),
            Some("z/a/b/otra.png")
        );
        // Never outside the vault.
        assert_eq!(resolve_link(&files, "../../x.png", "a.md"), None);
        assert_eq!(resolve_link(&files, "C:/x.png", "a.md"), None);
        assert_eq!(resolve_link(&files, "nada.png", "a.md"), None);
    }
}

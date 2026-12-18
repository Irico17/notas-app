//! Keeping `[[wikilinks]]` pointing at a note after it is renamed or moved.

use crate::meta::file_stem;

/// How links to a renamed note are rewritten (see [`rename_wikilinks`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRename {
    /// Old vault-relative path (with `.md`).
    pub old_rel: String,
    /// New vault-relative path (with `.md`).
    pub new_rel: String,
    /// Bare `[[Name]]` links mean this note (no other note shares its old name).
    pub old_bare_unique: bool,
    /// The new name is unique, so rewritten bare links can stay bare.
    pub new_bare_unique: bool,
}

fn strip_md(s: &str) -> (&str, bool) {
    match s.len().checked_sub(3) {
        Some(i) if s.is_char_boundary(i) && s[i..].eq_ignore_ascii_case(".md") => (&s[..i], true),
        _ => (s, false),
    }
}

/// The new target for one link target, or `None` when it does not point at the note.
fn new_target(target: &str, r: &LinkRename) -> Option<String> {
    let norm = target.trim().replace('\\', "/");
    let (t, had_md) = strip_md(&norm);
    let (old_path, _) = strip_md(&r.old_rel);
    let (new_path, _) = strip_md(&r.new_rel);
    let ext = if had_md { ".md" } else { "" };
    if t.eq_ignore_ascii_case(old_path) && t.contains('/') {
        return Some(format!("{new_path}{ext}"));
    }
    if !t.contains('/') && r.old_bare_unique && t.eq_ignore_ascii_case(file_stem(&r.old_rel)) {
        return Some(if r.new_bare_unique {
            format!("{}{ext}", file_stem(&r.new_rel))
        } else {
            format!("{new_path}{ext}")
        });
    }
    // A root-level note linked by its path is also a bare name; handled above.
    None
}

/// Rewrites one line (outside fenced code), skipping inline code spans.
fn rewrite_line(line: &str, r: &LinkRename, out: &mut String) -> bool {
    let mut changed = false;
    let mut in_code = false;
    let mut rest = line;
    while !rest.is_empty() {
        if in_code {
            match rest.find('`') {
                Some(i) => {
                    out.push_str(&rest[..=i]);
                    rest = &rest[i + 1..];
                    in_code = false;
                }
                None => {
                    out.push_str(rest);
                    break;
                }
            }
            continue;
        }
        let next_tick = rest.find('`');
        let next_link = rest.find("[[");
        match (next_link, next_tick) {
            (Some(l), t) if t.is_none_or(|t| l < t) => {
                out.push_str(&rest[..l]);
                let inner_start = l + 2;
                let Some(end) = rest[inner_start..].find("]]") else {
                    out.push_str(&rest[l..]);
                    break;
                };
                let inner = &rest[inner_start..inner_start + end];
                // Target ends at the first `|` or `#` (an escaped `\|` in tables keeps its `\`).
                let cut = inner.find(['|', '#']).unwrap_or(inner.len());
                let mut target = &inner[..cut];
                let mut suffix = &inner[cut..];
                if target.ends_with('\\') && suffix.starts_with('|') {
                    target = &target[..target.len() - 1];
                    suffix = &inner[cut - 1..];
                }
                match new_target(target, r) {
                    Some(t) if !inner.contains('\n') => {
                        out.push_str("[[");
                        out.push_str(&t);
                        out.push_str(suffix);
                        out.push_str("]]");
                        changed = true;
                    }
                    _ => {
                        out.push_str(&rest[l..inner_start + end + 2]);
                    }
                }
                rest = &rest[inner_start + end + 2..];
            }
            (_, Some(t)) => {
                out.push_str(&rest[..=t]);
                rest = &rest[t + 1..];
                in_code = true;
            }
            _ => {
                out.push_str(rest);
                break;
            }
        }
    }
    changed
}

/// Rewrites the `[[wikilinks]]` (and `![[embeds]]`) of `content` that point at a renamed
/// note: `[[Name]]`, `[[Name|alias]]`, `[[Name#Heading]]`, `[[folder/Name]]`, with or without
/// `.md`, case-insensitive like Obsidian. Aliases, headings and everything else are kept byte
/// for byte; fenced code and inline code are not touched. `None` when nothing changed.
pub fn rename_wikilinks(content: &str, r: &LinkRename) -> Option<String> {
    if !content.contains("[[") {
        return None;
    }
    let mut out = String::with_capacity(content.len() + 16);
    let mut changed = false;
    let mut fence: Option<&str> = None;
    for line in content.split_inclusive('\n') {
        let t = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| t.starts_with(m));
        match (fence, marker) {
            (None, Some(m)) => {
                fence = Some(m);
                out.push_str(line);
                continue;
            }
            (Some(f), Some(m)) if f == m => {
                fence = None;
                out.push_str(line);
                continue;
            }
            (Some(_), _) => {
                out.push_str(line);
                continue;
            }
            _ => {}
        }
        changed |= rewrite_line(line, r, &mut out);
    }
    (changed && out != content).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(old: &str, new: &str) -> LinkRename {
        LinkRename {
            old_rel: old.into(),
            new_rel: new.into(),
            old_bare_unique: true,
            new_bare_unique: true,
        }
    }

    #[test]
    fn exact_forms_only() {
        let rn = r("Ideas/Redes.md", "Ideas/Redes IP.md");
        let src = "Ver [[Redes]], [[redes|la red]], [[Redes#Subnetting]] y ![[Redes]].\n\
                   [[Ideas/Redes.md|x]] [[Ideas/Redes]] [[Redes 2]] [[Redesx]] [[Otra/Redes]] [[Redes\\|t]]\n";
        assert_eq!(
            rename_wikilinks(src, &rn).unwrap(),
            "Ver [[Redes IP]], [[Redes IP|la red]], [[Redes IP#Subnetting]] y ![[Redes IP]].\n\
             [[Ideas/Redes IP.md|x]] [[Ideas/Redes IP]] [[Redes 2]] [[Redesx]] [[Otra/Redes]] [[Redes IP\\|t]]\n"
        );
    }

    #[test]
    fn code_is_left_alone() {
        let rn = r("A.md", "B.md");
        let src = "`[[A]]` [[A]]\n```\n[[A]]\n```\n~~~md\n[[A]]\n~~~\n[[A";
        assert_eq!(
            rename_wikilinks(src, &rn).unwrap(),
            "`[[A]]` [[B]]\n```\n[[A]]\n```\n~~~md\n[[A]]\n~~~\n[[A"
        );
        assert_eq!(rename_wikilinks("sin enlaces", &rn), None);
        assert_eq!(rename_wikilinks("[[Z]]", &rn), None);
    }

    #[test]
    fn ambiguous_names() {
        // Another "Redes" exists: bare links are not ours.
        let mut rn = r("x/Redes.md", "x/Red.md");
        rn.old_bare_unique = false;
        assert_eq!(
            rename_wikilinks("[[Redes]] [[x/Redes]]", &rn).unwrap(),
            "[[Redes]] [[x/Red]]"
        );
        // The new name is taken elsewhere: write the path.
        let mut rn = r("x/Redes.md", "x/Red.md");
        rn.new_bare_unique = false;
        assert_eq!(rename_wikilinks("[[Redes]]", &rn).unwrap(), "[[x/Red]]");
    }
}

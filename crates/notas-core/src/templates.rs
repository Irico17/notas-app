//! Note templates, compatible with Obsidian's core "Templates" plugin (pure).
//!
//! Variables: `{{title}}`, `{{date}}`, `{{time}}`, `{{date:FORMAT}}`, `{{time:FORMAT}}` with
//! moment.js formats (see [`format_moment_lang`]), case-insensitive, plus Obsidian's offsets
//! `{{date+1d}}`, `{{date-2w:YYYY-MM-DD}}` (units `y Q M w d h m s`). Unknown `{{...}}` stay.

use std::collections::BTreeMap;

use chrono::{Duration, Months, NaiveDateTime};
use serde_json::Value;

use crate::model::Lang;
use crate::paths::{format_moment_lang, normalize_rel};
use crate::search::fold;

/// Default `{{date}}` format (Obsidian's).
pub const DEFAULT_DATE_FORMAT: &str = "YYYY-MM-DD";
/// Default `{{time}}` format (Obsidian's).
pub const DEFAULT_TIME_FORMAT: &str = "HH:mm";

/// Template settings of a vault (`.obsidian/templates.json` when present).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateConfig {
    /// Templates folder, vault-relative (`None` = not configured).
    pub folder: Option<String>,
    /// Format of `{{date}}`.
    pub date_format: String,
    /// Format of `{{time}}`.
    pub time_format: String,
}

impl Default for TemplateConfig {
    fn default() -> Self {
        TemplateConfig {
            folder: None,
            date_format: DEFAULT_DATE_FORMAT.to_string(),
            time_format: DEFAULT_TIME_FORMAT.to_string(),
        }
    }
}

/// Reads `.obsidian/templates.json` (`folder`, `dateFormat`, `timeFormat`); missing or
/// invalid values give the defaults.
pub fn templates_config_from_obsidian(templates_json: Option<&str>) -> TemplateConfig {
    let v: Value = templates_json
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or(Value::Null);
    let field = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let d = TemplateConfig::default();
    TemplateConfig {
        folder: field("folder")
            .map(|f| normalize_rel(&f))
            .filter(|f| !f.is_empty()),
        date_format: field("dateFormat").unwrap_or(d.date_format),
        time_format: field("timeFormat").unwrap_or(d.time_format),
    }
}

/// Whether a folder name looks like a templates folder: `Plantillas`, `Templates`,
/// `_templates`, `99-Plantillas`, `99 Templates`, `Plantilla`... (any case and accents).
pub fn is_templates_folder_name(name: &str) -> bool {
    let n = fold(name);
    let core = n.trim_start_matches(|c: char| {
        c.is_ascii_digit() || c == '_' || c == '-' || c == '.' || c == ' '
    });
    matches!(
        core.trim(),
        "plantillas" | "plantilla" | "templates" | "template"
    )
}

/// Picks the templates folder among vault-relative folder paths: the shallowest whose name
/// passes [`is_templates_folder_name`] (ties: shortest path, then input order).
pub fn detect_templates_folder(folders: &[String]) -> Option<String> {
    folders
        .iter()
        .map(|f| normalize_rel(f))
        .filter(|f| {
            let name = f.rsplit('/').next().unwrap_or(f);
            !f.is_empty() && is_templates_folder_name(name)
        })
        .enumerate()
        .min_by_key(|(i, f)| (f.matches('/').count(), f.len(), *i))
        .map(|(_, f)| f)
}

/// The template configured for the folder a new note goes to: the entry of `map`
/// (vault-relative folder → template path) with the longest folder that contains
/// `note_rel`. The key `""` (or `"/"`) is the whole vault.
pub fn template_for_folder<'a>(
    map: &'a BTreeMap<String, String>,
    note_rel: &str,
) -> Option<&'a str> {
    let note = normalize_rel(note_rel).to_lowercase();
    let parent = note.rsplit_once('/').map_or("", |(p, _)| p).to_string();
    map.iter()
        .filter(|(_, t)| !t.trim().is_empty())
        .filter_map(|(folder, t)| {
            let f = normalize_rel(folder).to_lowercase();
            let inside = f.is_empty() || parent == f || parent.starts_with(&format!("{f}/"));
            inside.then_some((f.len(), t.as_str()))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, t)| t)
}

/// Display name of a template (its file name without `.md`).
pub fn template_name(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.strip_suffix(".md").unwrap_or(name)
}

/// Parses `+3d` / `-2 w` (Obsidian offsets) at the start of `s`; returns the time shift
/// and the rest.
fn parse_offset(s: &str, at: NaiveDateTime) -> Option<(NaiveDateTime, &str)> {
    let s = s.trim_start();
    let sign = match s.chars().next()? {
        '+' => 1i64,
        '-' => -1i64,
        _ => return None,
    };
    let rest = s[1..].trim_start();
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let n: i64 = rest[..digits].parse().ok()?;
    let rest = rest[digits..].trim_start();
    let unit = rest.chars().next()?;
    let months = |m: i64| -> Option<NaiveDateTime> {
        let m = u32::try_from(m).ok()?;
        if sign > 0 {
            at.checked_add_months(Months::new(m))
        } else {
            at.checked_sub_months(Months::new(m))
        }
    };
    let shifted = match unit {
        'y' | 'Y' => months(n * 12)?,
        'Q' | 'q' => months(n * 3)?,
        'M' => months(n)?,
        'w' | 'W' => at.checked_add_signed(Duration::try_weeks(sign * n)?)?,
        'd' | 'D' => at.checked_add_signed(Duration::try_days(sign * n)?)?,
        'h' | 'H' => at.checked_add_signed(Duration::try_hours(sign * n)?)?,
        'm' => at.checked_add_signed(Duration::try_minutes(sign * n)?)?,
        's' => at.checked_add_signed(Duration::try_seconds(sign * n)?)?,
        _ => return None,
    };
    Some((shifted, &rest[unit.len_utf8()..]))
}

/// Renders one `{{...}}` body, or `None` to leave it as written.
fn render_var(
    inner: &str,
    title: &str,
    at: NaiveDateTime,
    lang: Lang,
    cfg: &TemplateConfig,
) -> Option<String> {
    let inner = inner.trim();
    let key_len = inner.chars().take_while(char::is_ascii_alphabetic).count();
    let key = inner[..key_len].to_ascii_lowercase();
    let mut rest = &inner[key_len..];
    let mut when = at;
    if key != "title" {
        if let Some((t, r)) = parse_offset(rest, at) {
            when = t;
            rest = r;
        }
    }
    let rest = rest.trim_start();
    let fmt = match rest.strip_prefix(':') {
        Some(f) => Some(f.trim()),
        None if rest.is_empty() => None,
        None => return None,
    };
    match key.as_str() {
        "title" if fmt.is_none() => Some(title.to_string()),
        "date" => Some(format_moment_lang(
            fmt.unwrap_or(&cfg.date_format),
            when,
            lang,
        )),
        "time" => Some(format_moment_lang(
            fmt.unwrap_or(&cfg.time_format),
            when,
            lang,
        )),
        _ => None,
    }
}

/// Fills a template's variables (see the module docs). `title` is the note's name.
pub fn render_template_with(
    template: &str,
    title: &str,
    at: NaiveDateTime,
    lang: Lang,
    cfg: &TemplateConfig,
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[i..]);
            return out;
        };
        match render_var(&after[..end], title, at, lang, cfg) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[i..i + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 17)
            .unwrap()
            .and_hms_opt(9, 5, 7)
            .unwrap()
    }

    fn r(t: &str) -> String {
        render_template_with(t, "Mi nota", at(), Lang::Es, &TemplateConfig::default())
    }

    #[test]
    fn variables() {
        assert_eq!(r("# {{title}}"), "# Mi nota");
        assert_eq!(r("{{date}} {{time}}"), "2026-12-17 09:05");
        assert_eq!(
            r("{{DATE}} {{ Time }} {{Title}}"),
            "2026-12-17 09:05 Mi nota"
        );
        assert_eq!(
            r("{{date:dddd D [de] MMMM YYYY}} · {{time:HH:mm:ss}}"),
            "jueves 17 de diciembre 2026 · 09:05:07"
        );
        assert_eq!(r("{{date:ddd DD/MM/YY}}"), "jue. 17/12/26");
        let en = render_template_with(
            "{{date:dddd, MMMM Do}}",
            "",
            at(),
            Lang::En,
            &TemplateConfig::default(),
        );
        assert_eq!(en, "Thursday, December 17th");
    }

    #[test]
    fn offsets() {
        assert_eq!(r("{{date+1d}}"), "2026-12-18");
        assert_eq!(r("{{date-1w:YYYY-MM-DD}}"), "2026-12-10");
        assert_eq!(r("{{date+1M:MMMM}}"), "enero");
        assert_eq!(r("{{date + 1y:YYYY}}"), "2027");
        assert_eq!(r("{{time+30m}}"), "09:35");
        assert_eq!(r("{{time-10h}}"), "23:05");
    }

    #[test]
    fn unknown_and_broken_stay() {
        assert_eq!(
            r("{{other}} {{title:x}} {{date+}} {{oops"),
            "{{other}} {{title:x}} {{date+}} {{oops"
        );
        assert_eq!(r("a {{}} b"), "a {{}} b");
        assert_eq!(r("sin variables"), "sin variables");
    }

    #[test]
    fn obsidian_config() {
        let c = templates_config_from_obsidian(Some(
            r#"{"folder":"/99 - Plantillas/","dateFormat":"DD/MM/YYYY","timeFormat":""}"#,
        ));
        assert_eq!(c.folder.as_deref(), Some("99 - Plantillas"));
        assert_eq!(c.date_format, "DD/MM/YYYY");
        assert_eq!(c.time_format, "HH:mm");
        let out = render_template_with("{{date}}", "", at(), Lang::Es, &c);
        assert_eq!(out, "17/12/2026");
        assert_eq!(
            templates_config_from_obsidian(None),
            TemplateConfig::default()
        );
        assert_eq!(
            templates_config_from_obsidian(Some("nope")),
            TemplateConfig::default()
        );
    }

    #[test]
    fn folder_detection() {
        for ok in [
            "Plantillas",
            "templates",
            "_Templates",
            "99-Plantillas",
            "99 - Plantilla",
            "Templates ",
        ] {
            assert!(is_templates_folder_name(ok), "{ok}");
        }
        for no in ["Mis plantillas viejas", "Notas", "temp"] {
            assert!(!is_templates_folder_name(no), "{no}");
        }
        let folders: Vec<String> = ["Clase", "Clase/Plantillas", "Recursos", "99-Plantillas"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            detect_templates_folder(&folders).as_deref(),
            Some("99-Plantillas")
        );
        assert_eq!(
            detect_templates_folder(&folders[..2]).as_deref(),
            Some("Clase/Plantillas")
        );
        assert_eq!(detect_templates_folder(&[]), None);
    }

    #[test]
    fn per_folder_templates() {
        let mut m = BTreeMap::new();
        m.insert("".to_string(), "T/General.md".to_string());
        m.insert("Clase".to_string(), "T/Clase.md".to_string());
        m.insert("Clase/Redes".to_string(), "T/Redes.md".to_string());
        m.insert("Vacia".to_string(), " ".to_string());
        assert_eq!(
            template_for_folder(&m, "Clase/Redes/x.md"),
            Some("T/Redes.md")
        );
        assert_eq!(
            template_for_folder(&m, "clase/otra/x.md"),
            Some("T/Clase.md")
        );
        assert_eq!(template_for_folder(&m, "Clases/x.md"), Some("T/General.md"));
        assert_eq!(template_for_folder(&m, "Vacia/x.md"), Some("T/General.md"));
        assert_eq!(template_for_folder(&m, "x.md"), Some("T/General.md"));
        m.remove("");
        assert_eq!(template_for_folder(&m, "x.md"), None);
        assert_eq!(template_name("T/Reunión semanal.md"), "Reunión semanal");
    }
}

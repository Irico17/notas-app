//! Reading Obsidian's own configuration files (pure: callers pass the JSON text).

use serde_json::Value;

use crate::model::{Lang, VaultInfo, VaultLayout};
use crate::paths::{normalize_rel, with_md};

fn parse(json: Option<&str>) -> Value {
    json.and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or(Value::Null)
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Builds the layout from `.obsidian/daily-notes.json` and `.obsidian/app.json` (either may be
/// missing or invalid; defaults are used then).
///
/// - `daily-notes.json`: `folder`, `format` (default `YYYY-MM-DD`).
/// - `app.json`: `newFileLocation: "folder"` + `newFileFolderPath` → `notes_folder`;
///   `attachmentFolderPath` → `attachments_folder` (`"/"` = root, `"./x"` = next to the note).
/// - The inbox is `Bandeja.md` / `Inbox.md` at the root.
pub fn layout_from_obsidian(
    daily_notes_json: Option<&str>,
    app_json: Option<&str>,
    lang: Lang,
) -> VaultLayout {
    let daily = parse(daily_notes_json);
    let app = parse(app_json);
    let mut layout = VaultLayout::for_lang(lang);
    if let Some(folder) = str_field(&daily, "folder") {
        layout.daily_folder = normalize_rel(folder);
    }
    if let Some(format) = str_field(&daily, "format") {
        layout.daily_format = format.to_string();
    }
    if str_field(&app, "newFileLocation") == Some("folder") {
        layout.notes_folder = str_field(&app, "newFileFolderPath")
            .map(normalize_rel)
            .unwrap_or_default();
    }
    if let Some(att) = str_field(&app, "attachmentFolderPath") {
        layout.attachments_folder = match att {
            "/" => String::new(),
            "./" | "." => "./".to_string(),
            a if a.starts_with("./") => format!("./{}", normalize_rel(&a[2..])),
            a => normalize_rel(a),
        };
    }
    layout
}

/// The daily-note template configured in `daily-notes.json` (vault-relative, with `.md`).
pub fn daily_template_from_obsidian(daily_notes_json: Option<&str>) -> Option<String> {
    let daily = parse(daily_notes_json);
    str_field(&daily, "template")
        .map(|t| with_md(&normalize_rel(t)))
        .filter(|t| t != ".md")
}

/// Vaults listed in Obsidian's global `obsidian.json`, open ones first, then most recent.
/// Invalid JSON gives an empty list.
pub fn parse_obsidian_vaults(obsidian_json: &str) -> Vec<VaultInfo> {
    let root = parse(Some(obsidian_json));
    let Some(vaults) = root.get("vaults").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out: Vec<VaultInfo> = vaults
        .values()
        .filter_map(|v| {
            let path = str_field(v, "path")?.to_string();
            let name = path
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_string();
            Some(VaultInfo {
                name,
                open: v.get("open").and_then(Value::as_bool).unwrap_or(false),
                ts: v.get("ts").and_then(Value::as_i64).unwrap_or(0),
                path,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.open
            .cmp(&a.open)
            .then(b.ts.cmp(&a.ts))
            .then(a.path.cmp(&b.path))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_defaults() {
        let l = layout_from_obsidian(None, Some("not json"), Lang::Es);
        assert_eq!(l, VaultLayout::default());
        assert_eq!(l.inbox_file, "Bandeja.md");
        assert_eq!(
            layout_from_obsidian(None, None, Lang::En).inbox_file,
            "Inbox.md"
        );
    }

    #[test]
    fn layout_from_config() {
        let daily =
            r#"{"folder":"/Diario/","format":"YYYY/MM/YYYY-MM-DD","template":"Plantillas/Diario"}"#;
        let app = r#"{"newFileLocation":"folder","newFileFolderPath":"Notas","attachmentFolderPath":"./adjuntos"}"#;
        let l = layout_from_obsidian(Some(daily), Some(app), Lang::Es);
        assert_eq!(l.daily_folder, "Diario");
        assert_eq!(l.daily_format, "YYYY/MM/YYYY-MM-DD");
        assert_eq!(l.notes_folder, "Notas");
        assert_eq!(l.attachments_folder, "./adjuntos");
        assert_eq!(
            daily_template_from_obsidian(Some(daily)).as_deref(),
            Some("Plantillas/Diario.md")
        );
        assert_eq!(daily_template_from_obsidian(Some("{}")), None);
    }

    #[test]
    fn layout_variants() {
        let l = layout_from_obsidian(
            Some(r#"{"format":""}"#),
            Some(
                r#"{"newFileLocation":"current","newFileFolderPath":"X","attachmentFolderPath":"/"}"#,
            ),
            Lang::Es,
        );
        assert_eq!(
            (
                l.daily_format.as_str(),
                l.notes_folder.as_str(),
                l.attachments_folder.as_str()
            ),
            ("YYYY-MM-DD", "", "")
        );
        let l = layout_from_obsidian(
            None,
            Some(r#"{"attachmentFolderPath":"Archivos/img"}"#),
            Lang::Es,
        );
        assert_eq!(l.attachments_folder, "Archivos/img");
        let l = layout_from_obsidian(None, Some(r#"{"attachmentFolderPath":"./"}"#), Lang::Es);
        assert_eq!(l.attachments_folder, "./");
    }

    #[test]
    fn vaults_json() {
        let j = r#"{"vaults":{
            "a":{"path":"C:\\Users\\me\\Vault A","ts":10},
            "b":{"path":"/Users/me/Notas/","ts":5,"open":true},
            "c":{"path":"/x/Recent","ts":20},
            "d":{"ts":1}
        },"frame":"hidden"}"#;
        let v = parse_obsidian_vaults(j);
        let names: Vec<_> = v.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["Notas", "Recent", "Vault A"]);
        assert!(v[0].open && !v[1].open);
        assert_eq!(v[2].path, "C:\\Users\\me\\Vault A");
        assert!(parse_obsidian_vaults("{").is_empty());
        assert!(parse_obsidian_vaults("{}").is_empty());
    }
}

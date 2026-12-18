//! # notas-wasm
//!
//! WebAssembly wrapper of [`notas_core`] for the Obsidian plugin. Every export is a
//! camelCase JS function; structured arguments and results are plain JS objects with
//! camelCase keys (see the DTOs below).
//!
//! The logic lives in plain Rust functions (`*_impl`, `Dto` types) that are unit tested
//! natively; the `#[wasm_bindgen]` functions only convert `JsValue`s and call JS callbacks.

use notas_core::chrono::{NaiveDate, NaiveDateTime};
use notas_core::{Capture, Destination, Lang, NoteMeta, VaultLayout, WriteMode, WritePlan};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

// ───────────────────────────── DTOs (camelCase) ─────────────────────────────

/// `VaultLayout` as seen from JS.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutDto {
    /// Folder for new notes.
    pub notes_folder: String,
    /// Inbox file.
    pub inbox_file: String,
    /// Daily notes folder.
    pub daily_folder: String,
    /// moment format of the daily note name.
    pub daily_format: String,
    /// Attachments folder.
    pub attachments_folder: String,
}

impl Default for LayoutDto {
    fn default() -> Self {
        VaultLayout::default().into()
    }
}

impl From<VaultLayout> for LayoutDto {
    fn from(l: VaultLayout) -> Self {
        LayoutDto {
            notes_folder: l.notes_folder,
            inbox_file: l.inbox_file,
            daily_folder: l.daily_folder,
            daily_format: l.daily_format,
            attachments_folder: l.attachments_folder,
        }
    }
}

impl From<LayoutDto> for VaultLayout {
    fn from(l: LayoutDto) -> Self {
        VaultLayout {
            notes_folder: l.notes_folder,
            inbox_file: l.inbox_file,
            daily_folder: l.daily_folder,
            daily_format: l.daily_format,
            attachments_folder: l.attachments_folder,
        }
    }
}

/// `Capture` as seen from JS; `at` is a local ISO date-time (`2026-01-02T10:30:00`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureDto {
    /// Optional title.
    pub title: Option<String>,
    /// Markdown body.
    pub body: String,
    /// Tags (with or without `#`).
    pub tags: Vec<String>,
    /// Local ISO date-time.
    pub at: String,
}

/// `WritePlan` as seen from JS: `mode` is `"create"` or `"append"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDto {
    /// Vault-relative path.
    pub path: String,
    /// `"create"` or `"append"`.
    pub mode: String,
    /// Full text (create) or block to append (append).
    pub content: String,
}

impl From<WritePlan> for PlanDto {
    fn from(p: WritePlan) -> Self {
        PlanDto {
            path: p.path,
            mode: match p.mode {
                WriteMode::Create => "create",
                WriteMode::Append => "append",
            }
            .to_string(),
            content: p.content,
        }
    }
}

/// `NoteMeta` as seen from JS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NoteMetaDto {
    /// Vault-relative path.
    pub path: String,
    /// Title.
    pub title: String,
    /// Preview text.
    pub preview: String,
    /// Modification time (ms).
    pub modified_ms: i64,
    /// Tags.
    pub tags: Vec<String>,
    /// Has audio embeds.
    pub has_audio: bool,
    /// Has image embeds.
    pub has_image: bool,
    /// Open tasks.
    pub tasks_open: u32,
    /// Done tasks.
    pub tasks_done: u32,
    /// Pinned.
    pub pinned: bool,
}

impl From<NoteMeta> for NoteMetaDto {
    fn from(m: NoteMeta) -> Self {
        NoteMetaDto {
            path: m.path,
            title: m.title,
            preview: m.preview,
            modified_ms: m.modified_ms,
            tags: m.tags,
            has_audio: m.has_audio,
            has_image: m.has_image,
            tasks_open: m.tasks_open,
            tasks_done: m.tasks_done,
            pinned: m.pinned,
        }
    }
}

impl From<NoteMetaDto> for NoteMeta {
    fn from(m: NoteMetaDto) -> Self {
        NoteMeta {
            path: m.path,
            title: m.title,
            preview: m.preview,
            modified_ms: m.modified_ms,
            tags: m.tags,
            has_audio: m.has_audio,
            has_image: m.has_image,
            tasks_open: m.tasks_open,
            tasks_done: m.tasks_done,
            pinned: m.pinned,
        }
    }
}

// ───────────────────────────── parsing helpers ─────────────────────────────

/// `"es"`, `"es-PE"`, `"en_US"`, anything else → English; empty → Spanish.
pub fn parse_lang(s: &str) -> Lang {
    if s.trim().is_empty() {
        Lang::Es
    } else {
        Lang::from_locale(s)
    }
}

/// Parses `2026-01-02T10:30:00[.123][Z]`, `2026-01-02 10:30[:00]` or `2026-01-02T10:30`.
pub fn parse_datetime(s: &str) -> Result<NaiveDateTime, String> {
    let s = s.trim().trim_end_matches('Z');
    // Drop a numeric UTC offset (`+02:00`): the plugin sends local time, the offset is noise.
    let s = match s.rfind(['+']) {
        Some(i) if i > 10 => &s[..i],
        _ => s,
    };
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(dt);
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Ok(d.and_hms_opt(0, 0, 0).expect("midnight is valid"));
    }
    Err(format!("invalid date-time: {s:?}"))
}

/// Parses `2026-01-02` (a date-time is accepted; its time is ignored).
pub fn parse_date(s: &str) -> Result<NaiveDate, String> {
    let s = s.trim();
    let head = s.get(..10).unwrap_or(s);
    NaiveDate::parse_from_str(head, "%Y-%m-%d").map_err(|_| format!("invalid date: {s:?}"))
}

// ───────────────────────────── testable logic ─────────────────────────────

/// See [`planCapture`].
pub fn plan_capture_impl(
    layout: LayoutDto,
    destination: Destination,
    capture: CaptureDto,
    lang: &str,
    exists: &dyn Fn(&str) -> bool,
) -> Result<PlanDto, String> {
    let at = parse_datetime(&capture.at)?;
    let cap = Capture {
        title: capture.title,
        body: capture.body,
        tags: capture.tags,
        at,
    };
    let layout: VaultLayout = layout.into();
    Ok(notas_core::plan_capture(&layout, &destination, &cap, parse_lang(lang), exists).into())
}

/// See [`dailyNotePath`].
pub fn daily_note_path_impl(
    layout: LayoutDto,
    iso_date: &str,
    lang: &str,
) -> Result<String, String> {
    let layout: VaultLayout = layout.into();
    Ok(notas_core::daily_note_path_lang(
        &layout,
        parse_date(iso_date)?,
        parse_lang(lang),
    ))
}

/// See [`formatMoment`].
pub fn format_moment_impl(fmt: &str, iso_datetime: &str, lang: &str) -> Result<String, String> {
    Ok(notas_core::format_moment_lang(
        fmt,
        parse_datetime(iso_datetime)?,
        parse_lang(lang),
    ))
}

/// See [`layoutFromObsidian`].
pub fn layout_from_obsidian_impl(
    daily_notes_json: Option<&str>,
    app_json: Option<&str>,
    lang: &str,
) -> LayoutDto {
    notas_core::layout_from_obsidian(daily_notes_json, app_json, parse_lang(lang)).into()
}

/// See [`search`].
pub fn search_impl(
    notes: Vec<NoteMetaDto>,
    bodies: &dyn Fn(&str) -> Option<String>,
    query: &str,
) -> Vec<u32> {
    let notes: Vec<NoteMeta> = notes.into_iter().map(Into::into).collect();
    notas_core::search(&notes, bodies, query)
        .into_iter()
        .map(|i| i as u32)
        .collect()
}

// ───────────────────────────── JS exports ─────────────────────────────

fn js_err(e: impl ToString) -> JsError {
    JsError::new(&e.to_string())
}

fn to_js<T: Serialize>(v: &T) -> Result<JsValue, JsError> {
    // json_compatible: plain objects, `null` for None, numbers (not BigInt) for i64.
    v.serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(js_err)
}

fn from_js<T: serde::de::DeserializeOwned>(v: JsValue) -> Result<T, JsError> {
    serde_wasm_bindgen::from_value(v).map_err(js_err)
}

/// Decides where and how a capture is written.
///
/// `layout`: `{notesFolder, inboxFile, dailyFolder, dailyFormat, attachmentsFolder}`;
/// `destination`: `"new" | "daily" | "inbox" | {append: path}`;
/// `capture`: `{title?, body, tags, at: "2026-01-02T10:30:00"}` (local time);
/// `lang`: `"es" | "en"`; `existsFn(path) => boolean`.
/// Returns `{path, mode: "create" | "append", content}`.
#[wasm_bindgen(js_name = planCapture)]
pub fn plan_capture(
    layout: JsValue,
    destination: JsValue,
    capture: JsValue,
    lang: &str,
    exists_fn: &js_sys::Function,
) -> Result<JsValue, JsError> {
    let exists = |p: &str| {
        exists_fn
            .call1(&JsValue::NULL, &JsValue::from_str(p))
            .map(|v| v.is_truthy())
            .unwrap_or(false)
    };
    let plan = plan_capture_impl(
        from_js(layout)?,
        from_js(destination)?,
        from_js(capture)?,
        lang,
        &exists,
    )
    .map_err(js_err)?;
    to_js(&plan)
}

/// `existing + separator + block`: the new text of a note after an append.
#[wasm_bindgen(js_name = applyAppend)]
pub fn apply_append(existing: &str, block: &str) -> String {
    notas_core::apply_append(existing, block)
}

/// Path of the daily note for `isoDate` (`2026-01-02`).
#[wasm_bindgen(js_name = dailyNotePath)]
pub fn daily_note_path(layout: JsValue, iso_date: &str, lang: &str) -> Result<String, JsError> {
    daily_note_path_impl(from_js(layout)?, iso_date, lang).map_err(js_err)
}

/// Formats a local ISO date-time with a moment.js format string.
#[wasm_bindgen(js_name = formatMoment)]
pub fn format_moment(fmt: &str, iso_date_time: &str, lang: &str) -> Result<String, JsError> {
    format_moment_impl(fmt, iso_date_time, lang).map_err(js_err)
}

/// Makes a string safe to use as a file name.
#[wasm_bindgen(js_name = sanitizeFilename)]
pub fn sanitize_filename(s: &str) -> String {
    notas_core::sanitize_filename(s)
}

/// Reads a note back: `{path, title, preview, modifiedMs, tags, hasAudio, hasImage, tasksOpen, tasksDone, pinned}`.
#[wasm_bindgen(js_name = noteMeta)]
pub fn note_meta(path: &str, content: &str, modified_ms: f64) -> Result<JsValue, JsError> {
    let meta: NoteMetaDto = notas_core::note_meta(path, content, modified_ms as i64).into();
    to_js(&meta)
}

/// Indices (into `notes`) of the notes matching `query`, most relevant first.
/// `bodiesFn(path) => string | null | undefined` is called lazily.
#[wasm_bindgen]
pub fn search(
    notes: JsValue,
    bodies_fn: &js_sys::Function,
    query: &str,
) -> Result<Vec<u32>, JsError> {
    let notes: Vec<NoteMetaDto> = from_js(notes)?;
    let bodies = |p: &str| {
        bodies_fn
            .call1(&JsValue::NULL, &JsValue::from_str(p))
            .ok()
            .and_then(|v| v.as_string())
    };
    Ok(search_impl(notes, &bodies, query))
}

/// Layout from the text of `.obsidian/daily-notes.json` and `.obsidian/app.json` (either may be
/// `null`/`undefined`).
#[wasm_bindgen(js_name = layoutFromObsidian)]
pub fn layout_from_obsidian(
    daily_notes_json: Option<String>,
    app_json: Option<String>,
    lang: &str,
) -> Result<JsValue, JsError> {
    to_js(&layout_from_obsidian_impl(
        daily_notes_json.as_deref(),
        app_json.as_deref(),
        lang,
    ))
}

/// Cleans tags: strips `#`, replaces invalid characters, drops empties and duplicates.
#[wasm_bindgen(js_name = normalizeTags)]
pub fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    notas_core::normalize_tags(&tags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(body: &str) -> CaptureDto {
        CaptureDto {
            title: None,
            body: body.into(),
            tags: vec!["#idea".into(), "Idea".into(), "dos palabras".into()],
            at: "2026-01-02T10:30:00".into(),
        }
    }

    #[test]
    fn parses_datetimes() {
        for s in [
            "2026-01-02T10:30:00",
            "2026-01-02T10:30:00.123Z",
            "2026-01-02 10:30",
            "2026-01-02T10:30",
            "2026-01-02T10:30:00+02:00",
        ] {
            let dt = parse_datetime(s).unwrap_or_else(|e| panic!("{s}: {e}"));
            assert_eq!(dt.format("%Y-%m-%d %H:%M").to_string(), "2026-01-02 10:30");
        }
        assert!(parse_datetime("ayer").is_err());
        assert_eq!(
            parse_date("2026-01-02T23:59:59").unwrap().to_string(),
            "2026-01-02"
        );
        assert!(parse_date("nope").is_err());
    }

    #[test]
    fn lang_parsing() {
        assert_eq!(parse_lang("es-PE"), Lang::Es);
        assert_eq!(parse_lang("en_US"), Lang::En);
        assert_eq!(parse_lang(""), Lang::Es);
    }

    #[test]
    fn plans_a_new_note_and_dedupes_names() {
        let mut c = cap("Comprar pan");
        c.title = Some("Lista".into());
        let layout = LayoutDto::default();
        let p = plan_capture_impl(
            layout.clone(),
            Destination::NewNote,
            c.clone(),
            "es",
            &|_| false,
        )
        .unwrap();
        assert_eq!(p.mode, "create");
        assert_eq!(p.path, "Lista.md");
        assert!(p.content.contains("Comprar pan"));
        assert!(p.content.contains("idea"));

        let taken = |x: &str| x.eq_ignore_ascii_case("lista.md");
        let p2 = plan_capture_impl(layout, Destination::NewNote, c, "es", &taken).unwrap();
        assert_eq!(p2.path, "Lista 2.md");
    }

    #[test]
    fn plans_inbox_daily_and_append() {
        let layout = LayoutDto {
            daily_folder: "Diario".into(),
            ..LayoutDto::default()
        };
        let p = plan_capture_impl(layout.clone(), Destination::Inbox, cap("x"), "es", &|_| {
            true
        })
        .unwrap();
        assert_eq!((p.path.as_str(), p.mode.as_str()), ("Bandeja.md", "append"));
        let en = layout_from_obsidian_impl(None, None, "en");
        let p = plan_capture_impl(en, Destination::Inbox, cap("x"), "en", &|_| false).unwrap();
        assert_eq!((p.path.as_str(), p.mode.as_str()), ("Inbox.md", "create"));
        let p = plan_capture_impl(layout.clone(), Destination::Daily, cap("x"), "es", &|_| {
            false
        })
        .unwrap();
        assert_eq!(p.path, "Diario/2026-01-02.md");
        assert!(p.content.starts_with("## 10:30"));
        let dest = Destination::Append {
            path: "Proyectos/Casa".into(),
        };
        let p = plan_capture_impl(layout, dest, cap("x"), "es", &|_| true).unwrap();
        assert_eq!(
            (p.path.as_str(), p.mode.as_str()),
            ("Proyectos/Casa.md", "append")
        );
    }

    #[test]
    fn bad_date_is_an_error() {
        let mut c = cap("x");
        c.at = "mañana".into();
        assert!(
            plan_capture_impl(LayoutDto::default(), Destination::Inbox, c, "es", &|_| {
                false
            })
            .is_err()
        );
    }

    #[test]
    fn dto_json_is_camel_case() {
        let l: LayoutDto = serde_json::from_str(
            r#"{"notesFolder":"N","inboxFile":"I.md","dailyFolder":"D","dailyFormat":"YYYY","attachmentsFolder":"A"}"#,
        )
        .unwrap();
        assert_eq!(l.notes_folder, "N");
        let v = serde_json::to_value(LayoutDto::default()).unwrap();
        assert!(v.get("dailyFormat").is_some() && v.get("daily_format").is_none());
        let d: Destination = serde_json::from_str(r#"{"append":"a/b.md"}"#).unwrap();
        assert_eq!(
            d,
            Destination::Append {
                path: "a/b.md".into()
            }
        );
        let d: Destination = serde_json::from_str(r#""daily""#).unwrap();
        assert_eq!(d, Destination::Daily);
        let c: CaptureDto =
            serde_json::from_str(r#"{"body":"b","at":"2026-01-02T10:30:00"}"#).unwrap();
        assert!(c.tags.is_empty() && c.title.is_none());
    }

    #[test]
    fn daily_path_and_moment() {
        let layout = LayoutDto {
            daily_folder: "Diario".into(),
            daily_format: "YYYY/MM/DD".into(),
            ..LayoutDto::default()
        };
        assert_eq!(
            daily_note_path_impl(layout, "2026-03-04", "es").unwrap(),
            "Diario/2026/03/04.md"
        );
        assert_eq!(
            format_moment_impl("dddd D [de] MMMM", "2026-01-02T10:30:00", "es").unwrap(),
            "viernes 2 de enero"
        );
        assert_eq!(
            format_moment_impl("dddd", "2026-01-02T10:30:00", "en").unwrap(),
            "Friday"
        );
    }

    #[test]
    fn obsidian_layout() {
        let l = layout_from_obsidian_impl(
            Some(r#"{"folder":"Diario","format":"DD-MM-YYYY"}"#),
            Some(r#"{"newFileLocation":"folder","newFileFolderPath":"Notas"}"#),
            "es",
        );
        assert_eq!(l.daily_folder, "Diario");
        assert_eq!(l.daily_format, "DD-MM-YYYY");
        assert_eq!(l.notes_folder, "Notas");
        let l = layout_from_obsidian_impl(None, Some("{rota"), "en");
        assert_eq!(l.inbox_file, "Inbox.md");
    }

    #[test]
    fn search_ranks_by_title() {
        let notes = vec![
            NoteMetaDto {
                path: "a.md".into(),
                title: "Receta".into(),
                ..Default::default()
            },
            NoteMetaDto {
                path: "b.md".into(),
                title: "Pan".into(),
                ..Default::default()
            },
        ];
        let r = search_impl(
            notes,
            &|p| (p == "a.md").then(|| "lleva pan".to_string()),
            "pan",
        );
        assert_eq!(r, vec![1, 0]);
    }

    #[test]
    fn small_helpers() {
        assert_eq!(apply_append("a", "b\n"), "a\n\nb\n");
        assert_eq!(
            normalize_tags(vec!["#A".into(), "a".into(), " b c ".into()]),
            vec!["A", "b-c"]
        );
        assert!(!sanitize_filename("a/b:c").contains('/'));
        let m: NoteMetaDto = notas_core::note_meta("x.md", "# Hola\n- [ ] t\n#tag", 5).into();
        assert_eq!(
            (m.title.as_str(), m.tasks_open, m.modified_ms),
            ("Hola", 1, 5)
        );
    }
}

//! App settings (`settings.json`). Every field has a default and unknown or invalid values
//! fall back to it, so old or hand-edited files always load.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{Destination, Lang};

/// Implements `Deserialize` starting from `Default` and taking each known field only when it
/// has the right shape: missing, unknown or invalid values never make loading fail.
macro_rules! lenient_struct {
    ($ty:ident { $($field:ident),* $(,)? }) => {
        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let mut out = $ty::default();
                if let serde_json::Value::Object(map) = serde_json::Value::deserialize(d)? {
                    for (k, v) in map {
                        match k.as_str() {
                            $(
                                stringify!($field) => {
                                    if let Ok(v) = serde_json::from_value(v) {
                                        out.$field = v;
                                    }
                                }
                            )*
                            // Unknown keys (newer versions, other tools) are kept as they are.
                            _ => {
                                out.extra.insert(k, v);
                            }
                        }
                    }
                }
                Ok(out)
            }
        }
    };
}

/// Unknown JSON keys of a settings object, written back unchanged on save.
pub type Extra = serde_json::Map<String, serde_json::Value>;

/// Interface language choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLang {
    /// Follow the system language.
    #[default]
    Auto,
    /// Spanish.
    Es,
    /// English.
    En,
}

impl UiLang {
    /// Resolves `Auto` with the system locale tag (e.g. `"es-PE"`).
    pub fn resolve(self, system_locale: &str) -> Lang {
        match self {
            UiLang::Es => Lang::Es,
            UiLang::En => Lang::En,
            UiLang::Auto => Lang::from_locale(system_locale),
        }
    }
}

/// Visual theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Habitual (default).
    #[default]
    Habitual,
    /// Ficha.
    Ficha,
    /// Bitácora.
    Bitacora,
}

/// Background of the Ficha theme in dark mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FichaTone {
    /// Soft black (default).
    #[default]
    Carbon,
    /// Pure black.
    Negro,
    /// Dark gray.
    Pizarra,
}

/// Light/dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the system.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// AI provider choice (the API key lives in the system keyring, never here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    /// AI disabled.
    #[default]
    Off,
    /// Local `claude` CLI (user's subscription).
    ClaudeCode,
    /// Anthropic HTTP API.
    Api,
}

/// What happens after saving a capture with Ctrl+Enter (desktop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AfterSave {
    /// Clear the editor and stay.
    #[default]
    Stay,
    /// Clear the editor and hide the window.
    Hide,
}

/// Voice dictation settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoiceSettings {
    /// Dictation enabled.
    pub enabled: bool,
    /// Input device name; `None` = system default.
    pub device: Option<String>,
    /// Keep the model's punctuation and capitals.
    pub auto_punctuation: bool,
    /// Keep the dictation audio as a `.wav` attachment (voice note).
    pub keep_audio: bool,
    /// Keep the speech model in memory all the time (~700 MB) instead of freeing it when idle.
    pub keep_loaded: bool,
    /// Local voice bridge for the Obsidian plugin (`127.0.0.1`, token-protected).
    pub bridge_enabled: bool,
    /// Unknown keys, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            enabled: true,
            device: None,
            auto_punctuation: true,
            keep_audio: false,
            keep_loaded: false,
            bridge_enabled: true,
            extra: Extra::new(),
        }
    }
}

/// AI settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct AiSettings {
    /// Provider.
    pub provider: AiProvider,
    /// Model id for the API provider; `""` = provider default.
    pub model: String,
    /// Unknown keys, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

/// Last window geometry (logical pixels).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WindowSettings {
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
    /// Left position, if known.
    pub x: Option<f64>,
    /// Top position, if known.
    pub y: Option<f64>,
    /// Unknown keys, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for WindowSettings {
    fn default() -> Self {
        WindowSettings {
            width: 720.0,
            height: 520.0,
            x: None,
            y: None,
            extra: Extra::new(),
        }
    }
}

/// A folder kept in sync with a GitHub repository (desktop).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncTarget {
    /// Absolute path of the folder (the repository root).
    pub folder: String,
    /// Minutes between automatic syncs; `0` = manual only (the UI offers 5, 15, 30, 60).
    pub interval_min: u32,
    /// Sync shortly after the app starts.
    pub sync_on_start: bool,
    /// Last successful sync (ms since the epoch), `0` = never.
    pub last_sync_ms: i64,
    /// Unknown keys, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for SyncTarget {
    fn default() -> Self {
        SyncTarget {
            folder: String::new(),
            interval_min: 15,
            sync_on_start: true,
            last_sync_ms: 0,
            extra: Extra::new(),
        }
    }
}

/// All user settings. Serialized as JSON with `snake_case` keys.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    /// `"auto" | "es" | "en"`.
    pub lang: UiLang,
    /// `"habitual" | "ficha" | "bitacora"`.
    pub theme: Theme,
    /// `"carbon" | "negro" | "pizarra"`: dark background of the Ficha theme.
    pub ficha_tone: FichaTone,
    /// `"system" | "light" | "dark"`.
    pub appearance: Appearance,
    /// Global shortcut, e.g. `"Ctrl+Alt+N"`.
    pub hotkey: String,
    /// Current vault / notes folder (absolute); `None` = not chosen yet.
    pub vault: Option<String>,
    /// Destination preselected in the capture window.
    pub default_destination: Destination,
    /// Pinned notes per vault: vault path → vault-relative note paths.
    pub pins: BTreeMap<String, Vec<String>>,
    /// Voice dictation.
    pub voice: VoiceSettings,
    /// AI.
    pub ai: AiSettings,
    /// Launch at login.
    pub start_with_system: bool,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Window geometry.
    pub window: WindowSettings,
    /// After Ctrl+Enter: stay or hide the window (desktop).
    pub after_save: AfterSave,
    /// Inbox file override, vault-relative (`""` = the existing `Bandeja.md` / `Inbox.md`,
    /// else the language default).
    pub inbox_file: String,
    /// Folder for new notes override, vault-relative (`""` = Obsidian's setting / the root).
    pub new_note_folder: String,
    /// Sidebar collapsed (desktop).
    pub side_collapsed: bool,
    /// Folders synced with GitHub (desktop).
    pub sync: Vec<SyncTarget>,
    /// Look for new releases on GitHub (one request, at most every 24 h; desktop).
    pub check_updates: bool,
    /// Time of the last successful update check (ms since the Unix epoch, 0 = never).
    pub last_update_check_ms: i64,
    /// Release the user chose to skip (e.g. `"0.3.0"`); empty = none.
    pub skipped_update: String,
    /// Templates folder, vault-relative (`""` = Obsidian's `templates.json`, else a folder
    /// named like `Plantillas` / `Templates`).
    pub templates_folder: String,
    /// Default template per folder: vault-relative folder (`""` = whole vault) → template
    /// path, used for notes created from the quick switcher.
    pub folder_templates: BTreeMap<String, String>,
    /// Unknown keys, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: UiLang::Auto,
            theme: Theme::Habitual,
            ficha_tone: FichaTone::Carbon,
            appearance: Appearance::System,
            hotkey: "Ctrl+Alt+N".to_string(),
            vault: None,
            default_destination: Destination::NewNote,
            pins: BTreeMap::new(),
            voice: VoiceSettings::default(),
            ai: AiSettings::default(),
            start_with_system: false,
            close_to_tray: true,
            window: WindowSettings::default(),
            after_save: AfterSave::Stay,
            inbox_file: String::new(),
            new_note_folder: String::new(),
            side_collapsed: false,
            sync: Vec::new(),
            check_updates: true,
            last_update_check_ms: 0,
            skipped_update: String::new(),
            templates_folder: String::new(),
            folder_templates: BTreeMap::new(),
            extra: Extra::new(),
        }
    }
}

lenient_struct!(SyncTarget {
    folder,
    interval_min,
    sync_on_start,
    last_sync_ms,
});
lenient_struct!(VoiceSettings {
    enabled,
    device,
    auto_punctuation,
    keep_audio,
    keep_loaded,
    bridge_enabled,
});
lenient_struct!(AiSettings { provider, model });
lenient_struct!(WindowSettings {
    width,
    height,
    x,
    y
});
lenient_struct!(Settings {
    lang,
    theme,
    ficha_tone,
    appearance,
    hotkey,
    vault,
    default_destination,
    pins,
    voice,
    ai,
    start_with_system,
    close_to_tray,
    window,
    after_save,
    inbox_file,
    new_note_folder,
    side_collapsed,
    sync,
    check_updates,
    last_update_check_ms,
    skipped_update,
    templates_folder,
    folder_templates,
});

impl Settings {
    /// Parses settings JSON; invalid JSON gives the defaults, invalid fields their default.
    pub fn from_json(json: &str) -> Settings {
        serde_json::from_str(json).unwrap_or_default()
    }

    /// Pretty JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Pinned notes of a vault (most recently pinned first).
    pub fn pins_for(&self, vault: &str) -> &[String] {
        self.pins.get(vault).map_or(&[], Vec::as_slice)
    }

    /// Whether `rel` is pinned in `vault`.
    pub fn is_pinned(&self, vault: &str, rel: &str) -> bool {
        self.pins_for(vault).iter().any(|p| p == rel)
    }

    /// Pins (at the front) or unpins a note.
    pub fn set_pinned(&mut self, vault: &str, rel: &str, pinned: bool) {
        let list = self.pins.entry(vault.to_string()).or_default();
        list.retain(|p| p != rel);
        if pinned {
            list.insert(0, rel.to_string());
        }
        if list.is_empty() {
            self.pins.remove(vault);
        }
    }

    /// The sync target of exactly this folder (paths compared without case / separator noise).
    pub fn sync_target(&self, folder: &str) -> Option<&SyncTarget> {
        self.sync.iter().find(|t| same_folder(&t.folder, folder))
    }

    /// Adds or updates the sync target of `folder` with `f`.
    pub fn upsert_sync_target(&mut self, folder: &str, f: impl FnOnce(&mut SyncTarget)) {
        let i = match self
            .sync
            .iter()
            .position(|t| same_folder(&t.folder, folder))
        {
            Some(i) => i,
            None => {
                self.sync.push(SyncTarget {
                    folder: folder.to_string(),
                    ..SyncTarget::default()
                });
                self.sync.len() - 1
            }
        };
        f(&mut self.sync[i]);
    }

    /// Removes the sync target of `folder`.
    pub fn remove_sync_target(&mut self, folder: &str) {
        self.sync.retain(|t| !same_folder(&t.folder, folder));
    }

    /// Keeps a pin when a note is renamed or moved.
    pub fn rename_pin(&mut self, vault: &str, from: &str, to: &str) {
        if let Some(list) = self.pins.get_mut(vault) {
            for p in list.iter_mut().filter(|p| *p == from) {
                *p = to.to_string();
            }
        }
    }
}

/// Same folder path, ignoring separators, a trailing separator and case.
fn same_folder(a: &str, b: &str) -> bool {
    let n = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    n(a) == n(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_roundtrip() {
        let s = Settings::default();
        assert_eq!(s.hotkey, "Ctrl+Alt+N");
        assert!(s.close_to_tray && s.voice.enabled && s.voice.auto_punctuation);
        let mut s2 = s.clone();
        s2.theme = Theme::Bitacora;
        s2.ficha_tone = FichaTone::Pizarra;
        s2.ai.provider = AiProvider::ClaudeCode;
        s2.default_destination = Destination::Append {
            path: "a.md".into(),
        };
        s2.set_pinned("/v", "a.md", true);
        let json = s2.to_json();
        assert!(
            json.contains("\"bitacora\"")
                && json.contains("\"claude_code\"")
                && json.contains("{\n    \"append\": \"a.md\"\n  }")
        );
        assert_eq!(Settings::from_json(&json), s2);
    }

    #[test]
    fn old_and_broken_files_load() {
        assert_eq!(Settings::from_json("{}"), Settings::default());
        assert_eq!(Settings::from_json("garbage"), Settings::default());
        let s = Settings::from_json(
            r#"{"theme":"neon","ficha_tone":"rosa","lang":"es","hotkey":5,"voice":{"enabled":false},"window":{"width":"x","height":600},"default_destination":"daily","extra":1}"#,
        );
        assert_eq!(s.theme, Theme::Habitual);
        assert_eq!(s.ficha_tone, FichaTone::Carbon);
        assert_eq!(s.lang, UiLang::Es);
        assert_eq!(s.hotkey, "Ctrl+Alt+N");
        assert!(!s.voice.enabled && s.voice.auto_punctuation);
        assert_eq!((s.window.width, s.window.height), (720.0, 600.0));
        assert_eq!(s.default_destination, Destination::Daily);
    }

    #[test]
    fn unknown_keys_survive_a_save() {
        let s = Settings::from_json(
            r#"{"theme":"ficha","future":{"a":[1,2]},"voice":{"enabled":true,"engine":"x"},"ai":{"temp":0.5},"window":{"width":800,"height":600,"maximized":true}}"#,
        );
        assert_eq!(s.theme, Theme::Ficha);
        assert_eq!(s.extra["future"], serde_json::json!({"a":[1,2]}));
        let back: serde_json::Value = serde_json::from_str(&s.to_json()).unwrap();
        assert_eq!(back["future"]["a"][1], 2);
        assert_eq!(back["voice"]["engine"], "x");
        assert_eq!(back["ai"]["temp"], 0.5);
        assert_eq!(back["window"]["maximized"], true);
        assert_eq!(Settings::from_json(&s.to_json()), s);
    }

    #[test]
    fn desktop_fields() {
        let s = Settings::default();
        assert_eq!(s.after_save, AfterSave::Stay);
        assert!(s.voice.bridge_enabled && !s.voice.keep_audio && !s.side_collapsed);
        let s = Settings::from_json(
            r#"{"after_save":"hide","inbox_file":"Cosas.md","new_note_folder":"N","side_collapsed":true,"voice":{"keep_audio":true,"bridge_enabled":false}}"#,
        );
        assert_eq!(s.after_save, AfterSave::Hide);
        assert_eq!(
            (s.inbox_file.as_str(), s.new_note_folder.as_str()),
            ("Cosas.md", "N")
        );
        assert!(s.side_collapsed && s.voice.keep_audio && !s.voice.bridge_enabled);
        assert!(s.extra.is_empty());
    }

    #[test]
    fn update_fields() {
        let s = Settings::default();
        assert!(s.check_updates && s.last_update_check_ms == 0 && s.skipped_update.is_empty());
        let s = Settings::from_json(
            r#"{"check_updates":false,"last_update_check_ms":5,"skipped_update":"0.3.0"}"#,
        );
        assert!(!s.check_updates && s.last_update_check_ms == 5 && s.skipped_update == "0.3.0");
        assert!(s.extra.is_empty());
    }

    #[test]
    fn pins() {
        let mut s = Settings::default();
        s.set_pinned("/v", "a.md", true);
        s.set_pinned("/v", "b.md", true);
        s.set_pinned("/v", "a.md", true);
        assert_eq!(s.pins_for("/v"), ["a.md", "b.md"]);
        s.rename_pin("/v", "b.md", "c/b.md");
        assert!(s.is_pinned("/v", "c/b.md"));
        s.set_pinned("/v", "a.md", false);
        s.set_pinned("/v", "c/b.md", false);
        assert!(s.pins.is_empty());
        assert!(s.pins_for("/other").is_empty());
    }

    #[test]
    fn sync_targets() {
        let s = Settings::from_json(
            r#"{"sync":[{"folder":"C:\\N","interval_min":30,"future":1},{"folder":"D:/x","interval_min":"bad"}]}"#,
        );
        assert_eq!(s.sync.len(), 2);
        assert_eq!(s.sync[0].interval_min, 30);
        assert!(s.sync[0].sync_on_start && s.sync[0].last_sync_ms == 0);
        assert_eq!(s.sync[1].interval_min, 15, "invalid value falls back");
        let back: serde_json::Value = serde_json::from_str(&s.to_json()).unwrap();
        assert_eq!(back["sync"][0]["future"], 1);
        let mut s = s;
        assert!(s.sync_target("c:/n/").is_some());
        s.upsert_sync_target("c:/N", |t| t.last_sync_ms = 5);
        assert_eq!(s.sync.len(), 2);
        assert_eq!(s.sync[0].last_sync_ms, 5);
        s.upsert_sync_target("E:/new", |t| t.interval_min = 0);
        assert_eq!(s.sync[2].interval_min, 0);
        s.remove_sync_target("d:\\x");
        assert_eq!(s.sync.len(), 2);
        assert!(Settings::default().sync.is_empty());
    }

    #[test]
    fn template_settings() {
        let s = Settings::default();
        assert!(s.templates_folder.is_empty() && s.folder_templates.is_empty());
        let s = Settings::from_json(
            r#"{"templates_folder":"Plantillas","folder_templates":{"Clase":"Plantillas/Clase.md"}}"#,
        );
        assert_eq!(s.templates_folder, "Plantillas");
        assert_eq!(s.folder_templates["Clase"], "Plantillas/Clase.md");
        assert_eq!(Settings::from_json(&s.to_json()), s);
        let bad = Settings::from_json(r#"{"folder_templates":[1]}"#);
        assert!(bad.folder_templates.is_empty());
    }

    #[test]
    fn lang_resolution() {
        assert_eq!(UiLang::Auto.resolve("es-PE"), Lang::Es);
        assert_eq!(UiLang::Auto.resolve("en_US.UTF-8"), Lang::En);
        assert_eq!(UiLang::En.resolve("es"), Lang::En);
    }
}

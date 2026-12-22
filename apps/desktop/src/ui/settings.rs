use dioxus::prelude::*;
use notas_core::{AfterSave, AiProvider, Appearance, Destination, FichaTone, Theme, UiLang};

use crate::actions;
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::*;
use crate::system;
use crate::ui::cls;
use crate::ui::editor_pane::ModelCard;
use crate::voice;

#[component]
pub fn SettingsSheet(tab: SettingsTab) -> Element {
    let state = use_app();
    let lang = state.lang();
    let close = move |_| {
        let mut s = state.settings_open;
        s.set(None);
    };
    let nav = move |t: SettingsTab, key: &'static str| {
        rsx! {
            button {
                class: cls("sheet-nav-item", &[(tab == t, "is-active")]),
                onclick: move |_| {
                    let mut s = state.settings_open;
                    s.set(Some(t));
                },
                {tr(lang, key)}
            }
        }
    };
    rsx! {
        div {
            class: "sheet-backdrop",
            onclick: close,
            div {
                class: "sheet",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr(lang, "settings"),
                onclick: move |e| e.stop_propagation(),
                div { class: "sheet-head",
                    h2 { class: "sheet-title", {tr(lang, "settings")} }
                    button { class: "icon-btn", "aria-label": tr(lang, "close"), onclick: close, Icon { name: "close" } }
                }
                div { class: "sheet-body",
                    nav { class: "sheet-nav",
                        {nav(SettingsTab::General, "tab_general")}
                        {nav(SettingsTab::Appearance, "tab_appearance")}
                        {nav(SettingsTab::Notes, "tab_notes")}
                        {nav(SettingsTab::Voice, "tab_voice")}
                        {nav(SettingsTab::Ai, "tab_ai")}
                        {nav(SettingsTab::Sync, "tab_sync")}
                        {nav(SettingsTab::About, "tab_about")}
                    }
                    div { class: "sheet-panel",
                        match tab {
                            SettingsTab::General => rsx! { GeneralTab {} },
                            SettingsTab::Appearance => rsx! { AppearanceTab {} },
                            SettingsTab::Notes => rsx! { NotesTab {} },
                            SettingsTab::Voice => rsx! { VoiceTab {} },
                            SettingsTab::Ai => rsx! { AiTab {} },
                            SettingsTab::Sync => rsx! { SyncTab {} },
                            SettingsTab::About => rsx! { AboutTab {} },
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Field(
    label: String,
    hint: Option<String>,
    #[props(default)] error: bool,
    children: Element,
) -> Element {
    rsx! {
        div { class: "field",
            div { class: "field-text",
                div { class: "field-label", "{label}" }
                if let Some(h) = hint {
                    div { class: cls("field-hint", &[(error, "is-error")]), "{h}" }
                }
            }
            div { class: "field-control", {children} }
        }
    }
}

#[component]
fn GeneralTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    let s = state.settings.read().clone();
    let mut capturing = use_signal(|| false);
    let hotkey = system::effective_hotkey(&s.hotkey);
    let hk_err = state.hotkey_error.read().clone();
    let hk_hint = match &hk_err {
        Some(e) => e.clone(),
        None => tr(
            lang,
            if capturing() {
                "hotkey_capture_hint"
            } else {
                "hotkey_hint"
            },
        )
        .to_string(),
    };
    rsx! {
        div { class: "sheet-section", {tr(lang, "section_language")} }
        Field { label: tr(lang, "language").to_string(), hint: Some(tr(lang, "language_hint").to_string()),
            select {
                class: "select",
                value: match s.lang { UiLang::Auto => "auto", UiLang::Es => "es", UiLang::En => "en" },
                onchange: move |e| {
                    let v = match e.value().as_str() { "es" => UiLang::Es, "en" => UiLang::En, _ => UiLang::Auto };
                    state.update_settings(|s| s.lang = v);
                },
                option { value: "auto", selected: s.lang == UiLang::Auto, {tr(lang, "lang_auto")} }
                option { value: "es", selected: s.lang == UiLang::Es, "Español" }
                option { value: "en", selected: s.lang == UiLang::En, "English" }
            }
        }
        div { class: "sheet-section", {tr(lang, "section_window")} }
        Field { label: tr(lang, "hotkey").to_string(), hint: Some(hk_hint), error: hk_err.is_some(),
            input {
                class: cls("input hotkey-input", &[(capturing(), "is-capturing")]),
                r#type: "text",
                readonly: true,
                "data-capture": "1",
                value: if capturing() { tr(lang, "hotkey_press").to_string() } else { hotkey.clone() },
                onfocus: move |_| capturing.set(true),
                onblur: move |_| capturing.set(false),
                onkeydown: move |e| {
                    e.prevent_default();
                    if e.key() == Key::Escape {
                        capturing.set(false);
                        state.shell().send(crate::shell::ShellCmd::Focus(".sheet-title".into(), false));
                        return;
                    }
                    let m = e.modifiers();
                    let code = e.code().to_string();
                    let Some(combo) = system::hotkey_from_parts(m.ctrl(), m.alt(), m.shift(), m.meta(), &code) else { return };
                    let mut err = state.hotkey_error;
                    match system::parse_hotkey(&combo) {
                        Err(k) => err.set(Some(tr(state.lang(), k).to_string())),
                        Ok(_) => match actions::register_hotkey(state, &combo) {
                            Ok(()) => {
                                err.set(None);
                                state.update_settings(|s| s.hotkey = combo.clone());
                                capturing.set(false);
                                crate::actions::toast(state, ToastKind::Success, trf(state.lang(), "hotkey_set", &[&combo]), None);
                            }
                            Err(k) => err.set(Some(trf(state.lang(), k, &[&combo]))),
                        },
                    }
                },
            }
            if system::effective_hotkey(&s.hotkey) != system::default_hotkey() {
                button { class: "btn btn-ghost", onclick: move |_| {
                    let d = system::default_hotkey().to_string();
                    let mut err = state.hotkey_error;
                    match actions::register_hotkey(state, &d) {
                        Ok(()) => { err.set(None); state.update_settings(|s| s.hotkey = d.clone()); }
                        Err(k) => err.set(Some(trf(state.lang(), k, &[&d]))),
                    }
                }, {tr(lang, "reset")} }
            }
        }
        Field { label: tr(lang, "close_to_tray").to_string(), hint: Some(tr(lang, "close_to_tray_hint").to_string()),
            input { r#type: "checkbox", class: "switch", checked: s.close_to_tray, "aria-label": tr(lang, "close_to_tray"),
                onchange: move |e| { let v = e.checked(); state.update_settings(|s| s.close_to_tray = v); } }
        }
        Field { label: tr(lang, "start_with_system").to_string(), hint: Some(tr(lang, "start_with_system_hint").to_string()),
            input { r#type: "checkbox", class: "switch", checked: s.start_with_system, "aria-label": tr(lang, "start_with_system"),
                onchange: move |e| {
                    let v = e.checked();
                    match system::set_autostart(v) {
                        Ok(()) => state.update_settings(|s| s.start_with_system = v),
                        Err(err) => {
                            log::error!("autostart: {err}");
                            actions::toast(state, ToastKind::Error, trf(state.lang(), "autostart_failed", &[&err]), None);
                        }
                    }
                } }
        }
        Field { label: tr(lang, "after_save").to_string(), hint: Some(tr(lang, "after_save_hint").to_string()),
            div { class: "segmented",
                button { class: cls("seg-btn", &[(s.after_save == AfterSave::Stay, "is-active")]),
                    onclick: move |_| state.update_settings(|s| s.after_save = AfterSave::Stay), {tr(lang, "after_save_stay")} }
                button { class: cls("seg-btn", &[(s.after_save == AfterSave::Hide, "is-active")]),
                    onclick: move |_| state.update_settings(|s| s.after_save = AfterSave::Hide), {tr(lang, "after_save_hide")} }
            }
        }
        div { class: "sheet-section", {tr(lang, "section_shortcuts")} }
        div { class: "shortcut-list",
            for (k, d) in [("Ctrl+O", "sc_switcher"), ("Ctrl+N", "sc_new"), ("Ctrl+Shift+N", "sc_from_template"), ("Ctrl+Enter", "sc_save"), ("Alt+1…4", "sc_dest"), ("Ctrl+F", "sc_search"), ("Ctrl+J", "sc_ai"), ("Ctrl+Shift+Space", "sc_dictate"), ("Ctrl+Shift+R", "sc_voice_note"), ("Ctrl+Shift+D", "sc_draw"), ("Ctrl+Shift+G", "sc_glossary"), ("Ctrl+Shift+T", "sc_theme"), ("Ctrl+\\", "sc_sidebar"), ("Ctrl+L", "sc_task"), ("Ctrl+Alt+T", "sc_table"), ("Esc", "sc_esc")] {
                div { class: "shortcut-row", key: "{k}",
                    span { {tr(lang, d)} }
                    span { class: "kbd", {crate::ui::display_keys(k)} }
                }
            }
        }
    }
}

#[component]
fn AppearanceTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    let s = state.settings.read().clone();
    let card = move |t: Theme, key: &'static str, swatch: &'static str| {
        rsx! {
            button {
                class: cls("theme-card", &[(s.theme == t, "is-active")]),
                "data-swatch": swatch,
                "aria-pressed": if s.theme == t { "true" } else { "false" },
                onclick: move |_| state.update_settings(|s| s.theme = t),
                span { class: "theme-swatch",
                    span { class: "sw-side" }
                    span { class: "sw-list" }
                    span { class: "sw-page" }
                }
                span { class: "theme-name", {tr(lang, key)} }
                span { class: "theme-desc", {tr(lang, match t { Theme::Habitual => "theme_habitual_desc", Theme::Ficha => "theme_ficha_desc", Theme::Bitacora => "theme_bitacora_desc" })} }
            }
        }
    };
    let tone = move |t: FichaTone, key: &'static str, desc: &'static str, swatch: &'static str| {
        rsx! {
            button {
                class: cls("theme-card", &[(s.ficha_tone == t, "is-active")]),
                "data-swatch": swatch,
                "aria-pressed": if s.ficha_tone == t { "true" } else { "false" },
                onclick: move |_| state.update_settings(|s| s.ficha_tone = t),
                span { class: "theme-swatch",
                    span { class: "sw-side" }
                    span { class: "sw-list" }
                    span { class: "sw-page" }
                }
                span { class: "theme-name", {tr(lang, key)} }
                span { class: "theme-desc", {tr(lang, desc)} }
            }
        }
    };
    let seg = move |a: Appearance, key: &'static str| {
        rsx! {
            button { class: cls("seg-btn", &[(s.appearance == a, "is-active")]),
                onclick: move |_| state.update_settings(|s| s.appearance = a), {tr(lang, key)} }
        }
    };
    rsx! {
        div { class: "sheet-section", {tr(lang, "theme")} }
        div { class: "theme-grid",
            {card(Theme::Habitual, "theme_habitual", "habitual")}
            {card(Theme::Ficha, "theme_ficha", "ficha")}
            {card(Theme::Bitacora, "theme_bitacora", "bitacora")}
        }
        Field { label: tr(lang, "appearance").to_string(), hint: Some(tr(lang, "appearance_hint").to_string()),
            div { class: "segmented",
                {seg(Appearance::System, "appearance_system")}
                {seg(Appearance::Light, "appearance_light")}
                {seg(Appearance::Dark, "appearance_dark")}
            }
        }
        // Last, so choosing Ficha never moves the controls above.
        if s.theme == Theme::Ficha {
            div { class: "sheet-section", {tr(lang, "ficha_tone")} }
            if !state.dark() {
                div { class: "field-hint", {tr(lang, "ficha_tone_light")} }
            }
            div { class: "theme-grid tone-grid",
                {tone(FichaTone::Carbon, "tone_carbon", "tone_carbon_desc", "ficha-carbon")}
                {tone(FichaTone::Negro, "tone_negro", "tone_negro_desc", "ficha-negro")}
                {tone(FichaTone::Pizarra, "tone_pizarra", "tone_pizarra_desc", "ficha-pizarra")}
            }
        }
    }
}

#[component]
fn NotesTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    let s = state.settings.read().clone();
    let vault = state.vault.read().clone();
    let root = vault
        .as_ref()
        .map(|v| v.root.display().to_string())
        .unwrap_or_default();
    let layout_inbox = vault
        .as_ref()
        .map(|v| v.layout.inbox_file.clone())
        .unwrap_or_default();
    let daily = vault
        .as_ref()
        .map(|v| format!("{}/{}", v.layout.daily_folder, v.layout.daily_format))
        .unwrap_or_default();
    let mut inbox = use_signal(|| s.inbox_file.clone());
    let mut folder = use_signal(|| s.new_note_folder.clone());
    let dest_val = match s.default_destination {
        Destination::NewNote => "new",
        Destination::Daily => "daily",
        Destination::Inbox => "inbox",
        Destination::Append { .. } => "inbox",
    };
    rsx! {
        div { class: "sheet-section", {tr(lang, "section_vault")} }
        Field { label: tr(lang, "vault_folder").to_string(), hint: Some(root.clone()),
            button { class: "btn", onclick: move |_| actions::choose_folder(state), Icon { name: "folder", class: "icon-sm" } {tr(lang, "choose")} }
        }
        if vault.as_ref().is_some_and(|v| v.is_obsidian()) {
            div { class: "field-note", Icon { name: "info", class: "icon-sm" } {trf(lang, "obsidian_detected", &[daily.trim_start_matches('/')])} }
        }
        div { class: "sheet-section", {tr(lang, "section_capture")} }
        Field { label: tr(lang, "inbox_file").to_string(), hint: Some(tr(lang, "inbox_file_hint").to_string()),
            input { class: "input", r#type: "text", placeholder: "{layout_inbox}", value: "{inbox}",
                oninput: move |e| inbox.set(e.value()),
                onchange: move |_| {
                    let v = inbox.peek().trim().to_string();
                    state.update_settings(|s| s.inbox_file = v);
                    actions::reopen_vault(state);
                } }
        }
        Field { label: tr(lang, "notes_folder").to_string(), hint: Some(tr(lang, "notes_folder_hint").to_string()),
            input { class: "input", r#type: "text", placeholder: tr(lang, "vault_root"), value: "{folder}",
                oninput: move |e| folder.set(e.value()),
                onchange: move |_| {
                    let v = folder.peek().trim().to_string();
                    state.update_settings(|s| s.new_note_folder = v);
                    actions::reopen_vault(state);
                } }
        }
        Field { label: tr(lang, "default_dest").to_string(), hint: Some(tr(lang, "default_dest_hint").to_string()),
            select { class: "select", value: dest_val,
                onchange: move |e| {
                    let d = match e.value().as_str() { "daily" => Destination::Daily, "inbox" => Destination::Inbox, _ => Destination::NewNote };
                    state.update_settings(|s| s.default_destination = d.clone());
                    if state.is_compose() { let mut dd = state.dest; dd.set(d); }
                },
                option { value: "new", selected: dest_val == "new", {tr(lang, "dest_new")} }
                option { value: "daily", selected: dest_val == "daily", {tr(lang, "dest_daily")} }
                option { value: "inbox", selected: dest_val == "inbox", {tr(lang, "dest_inbox")} }
            }
        }
        crate::ui::templates::TemplatesSection {}
    }
}

fn dir_size(p: &std::path::Path) -> u64 {
    std::fs::read_dir(p)
        .map(|r| {
            r.flatten()
                .map(|e| match e.metadata() {
                    Ok(m) if m.is_dir() => dir_size(&e.path()),
                    Ok(m) => m.len(),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

#[component]
fn VoiceTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    let s = state.settings.read().clone();
    let mic = state.mic_test.read().clone();
    // Re-check on every render of this tab (cheap: a few stat calls).
    let ready = use_memo(move || {
        let _ = state.model.read().downloading;
        voice::models_ready()
    })();
    let size_mb = if ready {
        dir_size(&notas_voice::models_dir()) / 1_000_000
    } else {
        0
    };
    let devices = use_hook(notas_voice::input_devices);
    let mic_icon = if mic.running { "stop" } else { "mic" };
    let device = s.voice.device.clone().unwrap_or_default();
    rsx! {
        div { class: "sheet-section", {tr(lang, "section_model")} }
        if ready {
            Field { label: tr(lang, "model_title").to_string(), hint: Some(trf(lang, "model_installed", &[&size_mb.to_string()])),
                button { class: "btn btn-danger", onclick: move |_| {
                    match voice::remove_models() {
                        Ok(()) => { let mut m = state.model; m.with_mut(|m| m.done = 0); actions::toast(state, ToastKind::Info, tr(state.lang(), "model_removed"), None); }
                        Err(e) => actions::toast(state, ToastKind::Error, trf(state.lang(), "model_remove_failed", &[&e]), None),
                    }
                }, Icon { name: "trash", class: "icon-sm" } {tr(lang, "remove")} }
            }
        } else {
            div { class: "field field-card", ModelCard { closable: false } }
        }
        div { class: "sheet-section", {tr(lang, "section_mic")} }
        Field { label: tr(lang, "microphone").to_string(), hint: Some(tr(lang, "microphone_hint").to_string()),
            select { class: "select", value: "{device}",
                onchange: move |e| {
                    let v = e.value();
                    let d = (!v.is_empty()).then_some(v);
                    crate::ws_bridge::set_device(d.clone());
                    state.update_settings(|s| s.voice.device = d);
                },
                option { value: "", selected: device.is_empty(), {tr(lang, "mic_default")} }
                for d in devices.iter() {
                    option { key: "{d}", value: "{d}", selected: &device == d, "{d}" }
                }
            }
        }
        Field {
            label: tr(lang, "mic_test").to_string(),
            hint: Some(match (&mic.error, mic.running, mic.text.is_empty()) {
                (Some(e), _, _) => e.clone(),
                (None, true, true) => tr(lang, "mic_test_speak").to_string(),
                (None, _, false) => format!("“{}”", mic.text),
                _ => tr(lang, "mic_test_hint").to_string(),
            }),
            error: mic.error.is_some(),
            if mic.running {
                span { class: "meter", span { class: "meter-fill", style: "--level:{mic.level:.2}" } }
            }
            button {
                class: "btn",
                disabled: !ready || state.dictation.read().active(),
                onclick: move |_| {
                    let mut mt = state.mic_test;
                    if mt.peek().running {
                        voice::stop_mic_test();
                        mt.with_mut(|m| { m.running = false; m.level = 0.0; });
                    } else {
                        mt.set(MicTest { running: true, ..Default::default() });
                        voice::start_mic_test(state.settings.peek().voice.device.clone());
                    }
                },
                Icon { name: mic_icon, class: "icon-sm" }
                {tr(lang, if mic.running { "stop" } else { "test" })}
            }
        }
        Field { label: tr(lang, "keep_audio").to_string(), hint: Some(tr(lang, "keep_audio_hint").to_string()),
            input { r#type: "checkbox", class: "switch", checked: s.voice.keep_audio, "aria-label": tr(lang, "keep_audio"),
                onchange: move |e| { let v = e.checked(); state.update_settings(|s| s.voice.keep_audio = v); } }
        }
        Field { label: tr(lang, "keep_loaded").to_string(), hint: Some(tr(lang, "keep_loaded_hint").to_string()),
            input { r#type: "checkbox", class: "switch", checked: s.voice.keep_loaded, "aria-label": tr(lang, "keep_loaded"),
                onchange: move |e| { let v = e.checked(); state.update_settings(|s| s.voice.keep_loaded = v); } }
        }
        div { class: "sheet-section", {tr(lang, "section_obsidian")} }
        Field { label: tr(lang, "bridge").to_string(), hint: Some(tr(lang, "bridge_hint").to_string()),
            input { r#type: "checkbox", class: "switch", checked: s.voice.bridge_enabled, "aria-label": tr(lang, "bridge"),
                onchange: move |e| { let v = e.checked(); state.update_settings(|s| s.voice.bridge_enabled = v); } }
        }
    }
}

#[component]
fn AiTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    let s = state.settings.read().clone();
    let mut key = use_signal(String::new);
    let mut has_key = use_signal(notas_ai::has_api_key);
    let cc_available = use_hook(notas_ai::claude_code_available);
    let cc_icon = if cc_available { "ok" } else { "alert" };
    let test = state.ai_test.read().clone();
    let mut testing = use_signal(|| false);
    use_effect(move || {
        if state.ai_test.read().is_some() {
            testing.set(false);
        }
    });
    let seg = move |p: AiProvider, k: &'static str| {
        rsx! {
            button { class: cls("seg-btn", &[(s.ai.provider == p, "is-active")]),
                onclick: move |_| {
                    let mut t = state.ai_test;
                    t.set(None);
                    state.update_settings(|s| s.ai.provider = p);
                }, {tr(lang, k)} }
        }
    };
    let model = if s.ai.model.is_empty() {
        notas_ai::DEFAULT_MODEL.to_string()
    } else {
        s.ai.model.clone()
    };
    rsx! {
        div { class: "sheet-section", {tr(lang, "section_ai")} }
        Field { label: tr(lang, "ai_provider").to_string(), hint: Some(tr(lang, "ai_provider_hint").to_string()),
            div { class: "segmented",
                {seg(AiProvider::Off, "ai_off")}
                {seg(AiProvider::ClaudeCode, "ai_claude_code")}
                {seg(AiProvider::Api, "ai_api")}
            }
        }
        if s.ai.provider == AiProvider::ClaudeCode {
            div { class: cls("field-note", &[(!cc_available, "is-error")]),
                Icon { name: cc_icon, class: "icon-sm" }
                {tr(lang, if cc_available { "cc_found" } else { "cc_missing" })}
            }
        }
        if s.ai.provider == AiProvider::Api {
            Field { label: tr(lang, "ai_model").to_string(), hint: Some(tr(lang, "ai_model_hint").to_string()),
                select { class: "select", value: "{model}",
                    onchange: move |e| { let v = e.value(); state.update_settings(|s| s.ai.model = v); },
                    option { value: notas_ai::MODEL_OPUS, selected: model == notas_ai::MODEL_OPUS, "Claude Opus" }
                    option { value: notas_ai::MODEL_SONNET, selected: model == notas_ai::MODEL_SONNET, "Claude Sonnet" }
                    option { value: notas_ai::MODEL_HAIKU, selected: model == notas_ai::MODEL_HAIKU, "Claude Haiku" }
                }
            }
            Field { label: tr(lang, "api_key").to_string(), hint: Some(tr(lang, if has_key() { "api_key_saved" } else { "api_key_hint" }).to_string()),
                if has_key() {
                    span { class: "chip", Icon { name: "key", class: "icon-sm" } {tr(lang, "saved_key")} }
                    button { class: "btn btn-danger", onclick: move |_| {
                        match notas_ai::delete_api_key() {
                            Ok(()) => has_key.set(false),
                            Err(e) => actions::toast(state, ToastKind::Error, e.to_string(), None),
                        }
                    }, {tr(lang, "delete_key")} }
                } else {
                    input { class: "input", r#type: "password", autocomplete: "off", spellcheck: "false",
                        placeholder: "sk-ant-…", value: "{key}", oninput: move |e| key.set(e.value()) }
                    button { class: "btn btn-primary", disabled: key.read().trim().is_empty(), onclick: move |_| {
                        let k = key.peek().trim().to_string();
                        match notas_ai::set_api_key(&k) {
                            Ok(()) => { key.set(String::new()); has_key.set(true); }
                            Err(e) => actions::toast(state, ToastKind::Error, e.to_string(), None),
                        }
                    }, {tr(lang, "save")} }
                }
            }
        }
        if s.ai.provider != AiProvider::Off {
            Field {
                label: tr(lang, "ai_test").to_string(),
                hint: Some(match &test {
                    Some(Ok(m)) => trf(lang, "ai_test_ok", &[m]),
                    Some(Err(e)) => e.clone(),
                    None => tr(lang, if testing() { "ai_testing" } else { "ai_test_hint" }).to_string(),
                }),
                error: matches!(test, Some(Err(_))),
                button { class: "btn", disabled: testing(), onclick: move |_| {
                    let mut t = state.ai_test;
                    t.set(None);
                    testing.set(true);
                    crate::ai::test(crate::ai::provider(&state.settings.peek().ai));
                }, {tr(lang, "test_connection")} }
            }
        }
        div { class: "field-note", Icon { name: "info", class: "icon-sm" } {tr(lang, "ai_privacy")} }
    }
}

#[component]
fn SyncTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    use_hook(move || crate::sync::load_account(state));
    let targets = state.settings.read().sync.clone();
    let map = state.sync.read().clone();
    let account = state.sync_account.read().clone();
    let mut token = use_signal(String::new);
    let mut saving = use_signal(|| false);
    let mut token_msg = use_signal(|| None::<Result<String, String>>);
    let vault_root = state.vault.read().as_ref().map(|v| v.root.clone());
    rsx! {
        div { class: "sheet-section", {tr(lang, "sync_folders")} }
        if targets.is_empty() {
            p { class: "about-text", {tr(lang, "sync_none")} }
        }
        div { class: "about-links",
            button { class: "btn", onclick: move |_| crate::sync::open_clone(state),
                Icon { name: "cloud-down", class: "icon-sm" } {tr(lang, "clone_from_github")} }
        }
        for t in targets {
            {
                let fs = map.get(&t.folder).cloned().unwrap_or_default();
                let name = std::path::Path::new(&t.folder).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| t.folder.clone());
                let (icon, line) = if fs.running {
                    ("sync", tr(lang, "sync_running").to_string())
                } else if let Some((_, e)) = &fs.error {
                    ("cloud-alert", e.clone())
                } else {
                    let when = if t.last_sync_ms > 0 { crate::sync::when(lang, t.last_sync_ms) } else { tr(lang, "sync_never").to_string() };
                    let repo = fs.status.as_ref().and_then(|s| s.web_url.clone().or(s.remote_url.clone())).unwrap_or_default();
                    ("cloud-check", format!("{} · {}", when, repo.trim_start_matches("https://")))
                };
                let interval = match t.interval_min { 0 => tr(lang, "sync_manual").to_string(), m => trf(lang, "sync_every", &[&m.to_string()]) };
                let f1 = t.folder.clone();
                let f2 = t.folder.clone();
                let vr = vault_root.clone();
                rsx! {
                    div { class: "field", key: "{t.folder}",
                        div { class: "field-text",
                            div { class: "field-label sync-target-name", Icon { name: icon, class: "icon-sm" } "{name}" }
                            div { class: cls("field-hint", &[(fs.error.is_some(), "is-error")]), title: "{t.folder}", "{line}" }
                            div { class: "field-hint", "{interval}" }
                        }
                        div { class: "field-control",
                            button { class: "btn", disabled: fs.running, onclick: move |_| crate::sync::run_sync(state, f1.clone(), true),
                                {tr(lang, "sync_now")} }
                            button { class: "btn btn-ghost", onclick: move |_| {
                                let folder = std::path::PathBuf::from(&f2);
                                let vault = vr.clone().filter(|v| crate::sync::within(&f2, &v.to_string_lossy())).unwrap_or_else(|| folder.clone());
                                crate::sync::open_sheet(state, vault, folder);
                            }, {tr(lang, "sync_open")} }
                        }
                    }
                }
            }
        }
        div { class: "sheet-section", {tr(lang, "sync_account")} }
        match &account {
            None => rsx! { div { class: "sync-loading", span { class: "spinner" } {tr(lang, "sync_checking_account")} } },
            Some(a) => rsx! {
                Field {
                    label: "GitHub CLI".to_string(),
                    hint: Some(if a.gh { trf(lang, "sync_gh_ok", &[a.gh_user.as_deref().unwrap_or("GitHub")]) } else { tr(lang, "sync_gh_missing").to_string() }),
                    if a.gh {
                        span { class: "chip", Icon { name: "ok", class: "icon-sm" } {a.gh_user.clone().unwrap_or_default()} }
                    } else {
                        button { class: "btn", onclick: |_| system::open_url("https://cli.github.com"), Icon { name: "globe", class: "icon-sm" } {tr(lang, "sync_get_gh")} }
                    }
                    button { class: "btn btn-ghost", onclick: move |_| crate::sync::load_account(state), {tr(lang, "sync_recheck")} }
                }
                Field {
                    label: tr(lang, "sync_token").to_string(),
                    hint: Some(match token_msg() {
                        Some(Ok(login)) => trf(lang, "sync_token_ok", &[&login]),
                        Some(Err(e)) => e,
                        None => tr(lang, if a.token { "sync_token_saved" } else { "sync_token_hint" }).to_string(),
                    }),
                    error: matches!(token_msg(), Some(Err(_))),
                    if a.token {
                        span { class: "chip", Icon { name: "key", class: "icon-sm" } {tr(lang, "saved_key")} }
                        button { class: "btn btn-danger", onclick: move |_| {
                            match notas_sync::delete_github_token() {
                                Ok(()) => { token_msg.set(None); crate::sync::load_account(state); }
                                Err(e) => actions::toast(state, ToastKind::Error, e.message(state.lang()), None),
                            }
                        }, {tr(lang, "sync_token_delete")} }
                    } else {
                        input { class: "input", r#type: "password", autocomplete: "off", spellcheck: "false",
                            placeholder: "github_pat_…", value: "{token}", "aria-label": tr(lang, "sync_token"),
                            oninput: move |e| token.set(e.value()) }
                        button { class: "btn btn-primary", disabled: token.read().trim().is_empty() || saving(), onclick: move |_| {
                            let t = token.peek().trim().to_string();
                            saving.set(true);
                            spawn(async move {
                                let lang = state.lang();
                                let res = tokio::task::spawn_blocking(move || notas_sync::set_github_token(&t)).await;
                                saving.set(false);
                                match res {
                                    Ok(Ok(login)) => { token.set(String::new()); token_msg.set(Some(Ok(login))); crate::sync::load_account(state); }
                                    Ok(Err(e)) => token_msg.set(Some(Err(e.message(lang)))),
                                    Err(_) => {}
                                }
                            });
                        }, {tr(lang, if saving() { "sync_token_checking" } else { "sync_token_save" })} }
                    }
                }
                if !a.token {
                    div { class: "about-links",
                        button { class: "btn btn-ghost", onclick: |_| system::open_url(crate::ui::sync_sheet::token_url()), Icon { name: "key", class: "icon-sm" } {tr(lang, "sync_token_create")} }
                    }
                }
            },
        }
        div { class: "sheet-section", {tr(lang, "sync_help_title")} }
        p { class: "about-text", {tr(lang, "sync_help")} }
        p { class: "about-text", {tr(lang, "sync_help_conflicts")} }
        p { class: "about-text", {tr(lang, "sync_privacy")} }
    }
}

#[component]
fn AboutTab() -> Element {
    let state = use_app();
    let lang = state.lang();
    let cfg = crate::prefs::config_dir();
    rsx! {
        div { class: "about",
            img { class: "about-icon", src: crate::ICON_DATA_URL.as_str(), alt: "" }
            div {
                div { class: "about-name", "Notas" }
                div { class: "field-hint", {trf(lang, "version", &[env!("CARGO_PKG_VERSION")])} }
            }
        }
        UpdatesSection {}
        div { class: "sheet-section", {tr(lang, "privacy")} }
        p { class: "about-text", {tr(lang, "privacy_text")} }
        div { class: "sheet-section", {tr(lang, "licenses")} }
        p { class: "about-text", {tr(lang, "licenses_text")} }
        div { class: "about-links",
            button { class: "btn", onclick: |_| system::open_url("https://github.com/Irico17/notas-app/blob/main/NOTICE.md"), Icon { name: "globe", class: "icon-sm" } {tr(lang, "third_party")} }
            button { class: "btn", onclick: |_| system::open_url("https://github.com/Irico17/notas-app"), Icon { name: "share", class: "icon-sm" } {tr(lang, "source_code")} }
            button { class: "btn btn-ghost", onclick: move |_| system::reveal(&cfg.join("notas.log")), Icon { name: "reveal", class: "icon-sm" } {tr(lang, "open_logs")} }
        }
    }
}

#[component]
fn UpdatesSection() -> Element {
    let state = use_app();
    let lang = state.lang();
    let (on, last) = {
        let s = state.settings.read();
        (s.check_updates, s.last_update_check_ms)
    };
    let ui = state.update.read().clone();
    let status = if ui.checking {
        tr(lang, "checking").to_string()
    } else if let Some(r) = ui.available.as_ref() {
        trf(lang, "update_available_about", &[&r.version])
    } else {
        match ui.note {
            Some(UpdateNote::UpToDate) => tr(lang, "up_to_date").to_string(),
            Some(UpdateNote::Failed) => tr(lang, "check_failed").to_string(),
            None => match crate::update::last_checked(last) {
                Some(t) => trf(lang, "last_checked", &[&t]),
                None => tr(lang, "never_checked").to_string(),
            },
        }
    };
    let last_line = crate::update::last_checked(last).map(|t| trf(lang, "last_checked", &[&t]));
    rsx! {
        div { class: "sheet-section", {tr(lang, "section_updates")} }
        Field { label: tr(lang, "check_updates").to_string(), hint: Some(tr(lang, "check_updates_hint").to_string()),
            input { r#type: "checkbox", class: "switch", checked: on, "aria-label": tr(lang, "check_updates"),
                onchange: move |e| { let v = e.checked(); state.update_settings(|s| s.check_updates = v); } }
        }
        Field { label: tr(lang, "check_now").to_string(), hint: Some(status),
            button { class: "btn", disabled: ui.checking, onclick: move |_| crate::update::check_now(state, true),
                Icon { name: "download", class: "icon-sm" } {tr(lang, if ui.checking { "checking" } else { "check_now" })} }
        }
        if ui.note.is_some() {
            if let Some(l) = last_line {
                div { class: "field-hint", "{l}" }
            }
        }
    }
}

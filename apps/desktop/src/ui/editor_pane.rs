use chrono::{Local, TimeZone};
use dioxus::prelude::*;
use notas_ai::Action;
use notas_core::Destination;

use crate::actions;
use crate::editor::EdCmd;
use crate::i18n::{self, tr, trf};
use crate::icons::Icon;
use crate::state::*;
use crate::ui::folder_menu::FolderMenu;
use crate::ui::{cls, kbd};

fn fmt_elapsed(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

#[component]
pub fn EditorPane() -> Element {
    let state = use_app();
    let lang = state.lang();
    let compose = state.is_compose();
    let selected = state.selected.read().clone();
    let vault = state.vault.read().clone();
    let vault_name = actions::vault_name(state);
    let dest = state.dest.read().clone();
    let meta = selected
        .as_ref()
        .and_then(|p| state.notes.read().iter().find(|n| &n.path == p).cloned());
    let when = match &meta {
        Some(m) => Local
            .timestamp_millis_opt(m.modified_ms)
            .single()
            .unwrap_or_else(Local::now),
        None => Local::now(),
    };
    let folder = match &selected {
        Some(p) => Some(notas_core::paths::parent_rel(p).to_string()),
        None => actions::compose_folder(state),
    };
    let location = match folder {
        Some(f) if f.is_empty() => vault_name,
        Some(f) => format!("{vault_name} › {}", f.replace('/', " › ")),
        None => format!("{vault_name} › {}", actions::dest_label(lang, &dest)),
    };
    // Shown in the card header or under the date, depending on the theme.
    let folder_open = *state.popover.read() == Popover::Folder(None);
    let folder_button = rsx! {
        button {
            class: "folder-btn",
            title: tr(lang, if compose { "save_to_folder" } else { "move_to" }),
            "aria-haspopup": "listbox",
            "aria-expanded": if folder_open { "true" } else { "false" },
            onclick: move |_| {
                let mut p = state.popover;
                p.set(if folder_open { Popover::None } else { Popover::Folder(None) });
            },
            span { "{location}" }
            Icon { name: "down", class: "icon-sm" }
        }
    };
    let popover = state.popover.read().clone();
    let dictation = state.dictation.read().clone();
    let voice_note = (state.voice_note)();
    let ai_ui = state.ai.read().clone();
    let model = state.model.read().clone();
    let is_obsidian = vault.as_ref().is_some_and(|v| v.is_obsidian());
    let tags: Vec<String> = state.tags.read().clone();
    let note_icon = if meta.as_ref().is_some_and(|m| m.pinned) {
        "pin"
    } else {
        "notes"
    };
    let dest_icon = match dest {
        Destination::NewNote => "notes",
        Destination::Daily => "cal",
        Destination::Inbox => "inbox",
        Destination::Append { .. } => "edit",
    };

    rsx! {
        main { class: "editor",
            div { class: "editor-top",
                button {
                    class: "icon-btn side-toggle",
                    title: tr(lang, "toggle_sidebar"),
                    "aria-label": tr(lang, "toggle_sidebar"),
                    onclick: move |_| actions::toggle_sidebar(state),
                    Icon { name: "sidebar" }
                }
                button {
                    class: "icon-btn pane-back",
                    "aria-label": tr(lang, "back_to_list"),
                    onclick: move |_| {
                        let mut p = state.pane_editor;
                        p.set(false);
                    },
                    Icon { name: "notes" }
                }
                span { class: "editor-top-spacer" }
                span { class: "anchor",
                    if compose {
                        button {
                            class: "dest",
                            title: tr(lang, "dest_hint"),
                            "aria-haspopup": "menu",
                            onclick: move |_| {
                                let mut p = state.popover;
                                let open = matches!(*p.peek(), Popover::Dest(_));
                                p.set(if open { Popover::None } else { Popover::Dest(false) });
                            },
                            Icon { name: dest_icon }
                            span { class: "dest-label", {actions::dest_label(lang, &dest)} }
                            Icon { name: "down", class: "icon-sm" }
                        }
                    } else {
                        button {
                            class: "dest",
                            "aria-haspopup": "menu",
                            onclick: move |_| {
                                let mut p = state.popover;
                                let open = *p.peek() == Popover::NoteMenu;
                                p.set(if open { Popover::None } else { Popover::NoteMenu });
                            },
                            Icon { name: note_icon }
                            span { class: "dest-label", {tr(lang, "note_menu")} }
                            Icon { name: "down", class: "icon-sm" }
                        }
                    }
                    if let Popover::Dest(picker) = popover {
                        DestMenu { picker }
                    }
                    if popover == Popover::NoteMenu {
                        NoteMenu {}
                    }
                }
                if is_obsidian {
                    button {
                        class: "icon-btn",
                        title: tr(lang, "open_in_obsidian"),
                        "aria-label": tr(lang, "open_in_obsidian"),
                        onclick: move |_| actions::open_in_obsidian(state, state.selected.peek().clone()),
                        Icon { name: "share" }
                    }
                }
            }

            div { class: "page",
                div { class: "page-main",
                    div { class: "page-head",
                        div { class: "card-head",
                            {folder_button.clone()}
                            span { {when.format("%d·%m·%Y — %H:%M").to_string()} }
                        }
                        div { class: "page-when",
                            {folder_button}
                            span { {i18n::long_datetime(lang, when.naive_local())} }
                        }
                        if folder_open {
                            FolderMenu { at: None }
                        }
                    }
                    input {
                        class: "page-title",
                        r#type: "text",
                        spellcheck: "false",
                        placeholder: tr(lang, if compose { "title_ph" } else { "title_ph_edit" }),
                        "aria-label": tr(lang, "title"),
                        value: "{state.title}",
                        oninput: move |e| {
                            let mut t = state.title;
                            t.set(e.value());
                        },
                        onkeydown: move |e| {
                            if e.key() == Key::Enter {
                                e.prevent_default();
                                if !state.is_compose() {
                                    actions::commit_title(state);
                                }
                                state.editor().send(EdCmd::Focus);
                            }
                        },
                        onblur: move |_| {
                            if !state.is_compose() {
                                actions::commit_title(state);
                            }
                        },
                    }
                    Tags { tags: tags.clone() }
                    div { class: "page-row",
                        // Filled and positioned by the editor (NotasEditor.setMargin).
                        div { class: "page-margin", id: "margin-host", "aria-hidden": "true" }
                        div { id: "editor-host" }
                    }
                }
            }

            if dictation.active() {
                DictationPill {}
            }
            if !matches!(ai_ui, AiUi::Idle) {
                AiPanel {}
            }

            div { class: "toolbar",
                button {
                    class: cls("tool", &[(dictation.active() && !voice_note, "is-recording")]),
                    title: tr(lang, "dictate_hint"),
                    disabled: dictation.active() && voice_note,
                    onclick: move |_| actions::toggle_dictation(state),
                    Icon { name: "mic" }
                    span {
                        match dictation {
                            _ if voice_note => tr(lang, "dictate").to_string(),
                            Dictation::Recording { .. } => trf(lang, "listening_t", &[&fmt_elapsed((state.elapsed)())]),
                            Dictation::Starting(_) => tr(lang, "mic_starting").to_string(),
                            Dictation::Stopping(_) => tr(lang, "mic_stopping").to_string(),
                            Dictation::Idle => tr(lang, "dictate").to_string(),
                        }
                    }
                }
                button {
                    class: cls("tool", &[(dictation.active() && voice_note, "is-recording")]),
                    title: tr(lang, "voice_note_hint"),
                    disabled: dictation.active() && !voice_note,
                    onclick: move |_| actions::toggle_voice_note(state),
                    Icon { name: "voice-note" }
                    span { {tr(lang, "voice_note")} }
                }
                button {
                    class: "tool is-compact",
                    title: tr(lang, "list_hint"),
                    onclick: move |_| state.editor().send(EdCmd::ToggleTask),
                    Icon { name: "check" }
                    span { {tr(lang, "list")} }
                }
                button {
                    class: "tool is-compact",
                    title: tr(lang, "image_hint"),
                    onclick: move |_| actions::pick_image(state),
                    Icon { name: "photo" }
                    span { {tr(lang, "image")} }
                }
                button {
                    class: "tool is-compact",
                    title: tr(lang, "document_hint"),
                    "aria-label": tr(lang, "document"),
                    onclick: move |_| actions::pick_document(state),
                    Icon { name: "document" }
                    span { {tr(lang, "document")} }
                }
                button {
                    class: "tool is-compact",
                    title: tr(lang, "drawing_hint"),
                    onclick: move |_| actions::new_drawing(state),
                    Icon { name: "draw" }
                    span { {tr(lang, "drawing")} }
                }
                span { class: "anchor",
                    button {
                        class: cls("tool", &[(matches!(popover, Popover::Ai(_)), "is-active")]),
                        title: tr(lang, "ai_hint"),
                        "aria-haspopup": "menu",
                        onclick: move |_| {
                            let mut p = state.popover;
                            let open = matches!(*p.peek(), Popover::Ai(_));
                            p.set(if open { Popover::None } else { Popover::Ai(None) });
                        },
                        Icon { name: "spark" }
                        span { {tr(lang, "ai")} }
                    }
                    if let Popover::Ai(prompt) = popover {
                        AiMenu { prompt }
                    }
                }
                SaveStatus {}
            }

            if model.card {
                ModelStage {}
            }
        }
    }
}

/// Tag chips with an inline input: the capture's tags in compose mode, the note's
/// frontmatter `tags:` when editing (changes are written back to the file).
#[component]
fn Tags(tags: Vec<String>) -> Element {
    let state = use_app();
    let lang = state.lang();
    let mut input = use_signal(String::new);
    let mut add = move |raw: String| {
        let cleaned: Vec<String> = raw
            .split([',', ' '])
            .map(|t| t.trim().trim_start_matches('#').to_string())
            .filter(|t| !t.is_empty())
            .collect();
        input.set(String::new());
        if cleaned.is_empty() {
            return;
        }
        let mut v = state.tags.peek().clone();
        let before = v.len();
        for t in cleaned {
            if !v.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                v.push(t);
            }
        }
        if v.len() != before {
            actions::set_note_tags(state, v);
        }
    };
    let remove = move |i: usize| {
        let mut v = state.tags.peek().clone();
        if i < v.len() {
            v.remove(i);
            actions::set_note_tags(state, v);
        }
    };
    rsx! {
        div { class: "tags", role: "group", "aria-label": tr(lang, "tags"),
            for (i, t) in tags.iter().enumerate() {
                span { key: "{t}", class: "tag",
                    "#{t}"
                    button {
                        class: "tag-x",
                        title: trf(lang, "remove_tag", &[t]),
                        "aria-label": trf(lang, "remove_tag", &[t]),
                        onclick: move |_| remove(i),
                        Icon { name: "close", class: "icon-sm" }
                    }
                }
            }
            input {
                class: "tag-input",
                r#type: "text",
                spellcheck: "false",
                placeholder: tr(lang, "add_tag"),
                title: tr(lang, "add_tag_hint"),
                "aria-label": tr(lang, "add_tag"),
                value: "{input}",
                oninput: move |e| {
                    let v = e.value();
                    if v.ends_with(' ') || v.ends_with(',') {
                        add(v);
                    } else {
                        input.set(v);
                    }
                },
                onkeydown: move |e| {
                    match e.key() {
                        Key::Enter => {
                            e.prevent_default();
                            let v = input.peek().clone();
                            if v.trim().is_empty() {
                                state.editor().send(EdCmd::Focus);
                            } else {
                                add(v);
                            }
                        }
                        Key::Backspace if input.peek().is_empty() => {
                            let n = state.tags.peek().len();
                            if n > 0 {
                                remove(n - 1);
                            }
                        }
                        _ => {}
                    }
                },
                onblur: move |_| {
                    let v = input.peek().clone();
                    add(v);
                },
            }
        }
    }
}

#[component]
fn SaveStatus() -> Element {
    let state = use_app();
    let lang = state.lang();
    if state.is_compose() {
        let dest = state.dest.read().clone();
        let has_text = !state.doc.read().trim().is_empty() || !state.title.read().trim().is_empty();
        return rsx! {
            span { class: "saved",
                span { class: "saved-hint", {kbd("Ctrl+Enter")} }
                button {
                    class: "btn btn-primary btn-sm",
                    disabled: !has_text,
                    title: trf(lang, "save_to", &[&actions::dest_label(lang, &dest)]),
                    onclick: move |_| actions::save_capture(state),
                    Icon { name: "send", class: "icon-sm" }
                    {tr(lang, "save")}
                }
            }
        };
    }
    let ss = (state.save_state)();
    let (class, icon, key) = match ss {
        SaveState::Saved => ("saved", "ok", "saved"),
        SaveState::Saving => ("saved is-saving", "edit", "saving"),
        SaveState::Error => ("saved is-error", "alert", "save_error"),
        SaveState::Conflict => ("saved is-error", "alert", "save_conflict"),
    };
    rsx! {
        span { class: "{class}", role: "status",
            Icon { name: icon, class: "icon-sm" }
            {tr(lang, key)}
        }
    }
}

#[component]
fn DestMenu(picker: bool) -> Element {
    let state = use_app();
    let lang = state.lang();
    let dest = state.dest.read().clone();
    let mut filter = use_signal(String::new);
    let item = move |d: Destination,
                     icon: &'static str,
                     key: &'static str,
                     desc: &'static str,
                     k: &'static str| {
        let active = std::mem::discriminant(&d) == std::mem::discriminant(&state.dest.read());
        let is_append = matches!(d, Destination::Append { .. });
        rsx! {
            button {
                class: cls("pop-item", &[(active, "is-active")]),
                role: "menuitemradio",
                onclick: move |_| {
                    if is_append {
                        let mut p = state.popover;
                        p.set(Popover::Dest(true));
                        state.shell().send(crate::shell::ShellCmd::Focus(".pick-input".into(), false));
                    } else {
                        actions::set_dest(state, d.clone());
                        state.editor().send(EdCmd::Focus);
                    }
                },
                Icon { name: icon }
                span { class: "pop-text",
                    span { {tr(lang, key)} }
                    span { class: "pop-desc", {tr(lang, desc)} }
                }
                span { class: "kbd", "{k}" }
            }
        }
    };
    if picker {
        let q = filter.read().to_lowercase();
        let paths: Vec<String> = state
            .all_paths
            .read()
            .iter()
            .filter(|p| q.is_empty() || p.to_lowercase().contains(&q))
            .take(8)
            .cloned()
            .collect();
        return rsx! {
            div { class: "pop pop-down pop-wide", role: "menu",
                div { class: "pop-title", {tr(lang, "append_pick")} }
                input {
                    class: "input pick-input",
                    r#type: "text",
                    placeholder: tr(lang, "append_search"),
                    value: "{filter}",
                    oninput: move |e| filter.set(e.value()),
                    onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                    onkeydown: move |e| {
                        if e.key() == Key::Enter {
                            let q = filter.peek().to_lowercase();
                            let first = state.all_paths.peek().iter().find(|p| q.is_empty() || p.to_lowercase().contains(&q)).cloned();
                            if let Some(p) = first {
                                actions::set_dest(state, Destination::Append { path: p });
                                state.editor().send(EdCmd::Focus);
                            }
                        }
                    },
                }
                if paths.is_empty() {
                    div { class: "pop-empty", {tr(lang, "no_matches")} }
                }
                for p in paths {
                    {
                        let pp = p.clone();
                        let name = p.rsplit('/').next().unwrap_or(&p).trim_end_matches(".md").to_string();
                        let folder = p.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
                        rsx! {
                            button {
                                key: "{p}",
                                class: "pop-item",
                                onclick: move |_| {
                                    actions::set_dest(state, Destination::Append { path: pp.clone() });
                                    state.editor().send(EdCmd::Focus);
                                },
                                Icon { name: "notes" }
                                span { class: "pop-text",
                                    span { "{name}" }
                                    if !folder.is_empty() { span { class: "pop-desc", "{folder}" } }
                                }
                            }
                        }
                    }
                }
            }
        };
    }
    let append_dest = match &dest {
        Destination::Append { path } => Destination::Append { path: path.clone() },
        _ => Destination::Append {
            path: String::new(),
        },
    };
    rsx! {
        div { class: "pop pop-down", role: "menu",
            div { class: "pop-title", {tr(lang, "save_in")} }
            {item(Destination::NewNote, "notes", "dest_new", "dest_new_desc", "Alt+1")}
            {item(Destination::Daily, "cal", "dest_daily", "dest_daily_desc", "Alt+2")}
            {item(Destination::Inbox, "inbox", "dest_inbox", "dest_inbox_desc", "Alt+3")}
            {item(append_dest, "edit", "dest_append", "dest_append_desc", "Alt+4")}
        }
    }
}

#[component]
fn NoteMenu() -> Element {
    let state = use_app();
    let lang = state.lang();
    let Some(path) = state.selected.read().clone() else {
        return rsx! {};
    };
    let pinned = state
        .vault_key()
        .is_some_and(|k| state.settings.read().is_pinned(&k, &path));
    let is_obsidian = state.vault.read().as_ref().is_some_and(|v| v.is_obsidian());
    let (p1, p2, p3, p4) = (path.clone(), path.clone(), path.clone(), path.clone());
    let github = crate::sync::note_web_url(state, &path);
    rsx! {
        div { class: "pop pop-down", role: "menu",
            div { class: "pop-title", "{path}" }
            button { class: "pop-item", role: "menuitem", onclick: move |_| actions::toggle_pin(state, p1.clone()),
                Icon { name: "pin" }
                {tr(lang, if pinned { "unpin" } else { "pin" })}
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| {
                    let mut p = state.popover;
                    p.set(Popover::Folder(None));
                },
                Icon { name: "folder" }
                {tr(lang, "move_to_dots")}
            }
            if is_obsidian {
                button { class: "pop-item", role: "menuitem", onclick: move |_| actions::open_in_obsidian(state, Some(p2.clone())),
                    Icon { name: "share" }
                    {tr(lang, "open_in_obsidian")}
                }
            }
            if let Some(url) = github {
                button { class: "pop-item", role: "menuitem", title: "{url}", onclick: move |_| {
                    actions::close_popover(state);
                    crate::system::open_url(&url);
                },
                    Icon { name: "repo" }
                    {tr(lang, "view_on_github")}
                }
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| crate::history::open(state),
                Icon { name: "history" }
                {tr(lang, "history_title")}
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| actions::reveal_note(state, p3.clone()),
                Icon { name: "reveal" }
                {tr(lang, "reveal")}
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| actions::new_note(state, true),
                Icon { name: "edit" }
                {tr(lang, "new_note")}
                span { class: "kbd", {crate::ui::mod_key("N")} }
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| crate::palette::open(state, crate::palette::Mode::Templates(crate::palette::TemplateUse::NewNote)),
                Icon { name: "template" }
                {tr(lang, "cmd_new_from_template")}
                span { class: "kbd", {crate::ui::display_keys("Ctrl+Shift+N")} }
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| crate::palette::open(state, crate::palette::Mode::Templates(crate::palette::TemplateUse::Insert)),
                Icon { name: "template" }
                {tr(lang, "cmd_insert_template")}
            }
            div { class: "pop-sep" }
            button { class: "pop-item is-danger", role: "menuitem", onclick: move |_| actions::trash_note(state, p4.clone()),
                Icon { name: "trash" }
                {tr(lang, "delete_note")}
            }
        }
    }
}

#[component]
fn AiMenu(prompt: Option<AiPrompt>) -> Element {
    let state = use_app();
    let lang = state.lang();
    let mut text = use_signal(String::new);
    if let Some(kind) = prompt {
        let (title, ph) = match kind {
            AiPrompt::Ask => ("ai_ask_title", "ai_ask_ph"),
            AiPrompt::Translate => ("ai_translate_title", "ai_translate_ph"),
        };
        let submit = move || {
            let v = text.peek().trim().to_string();
            let action = match kind {
                AiPrompt::Ask => {
                    if v.is_empty() {
                        return;
                    }
                    Action::Ask(v)
                }
                AiPrompt::Translate => Action::Translate(v),
            };
            actions::run_ai(state, action);
        };
        return rsx! {
            div { class: "pop pop-up pop-wide", role: "dialog",
                div { class: "pop-title", {tr(lang, title)} }
                div { class: "pop-form",
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: tr(lang, ph),
                        value: "{text}",
                        oninput: move |e| text.set(e.value()),
                        onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                        onkeydown: move |e| { if e.key() == Key::Enter { submit(); } },
                    }
                    button { class: "btn btn-primary", onclick: move |_| submit(),
                        Icon { name: "send", class: "icon-sm" }
                        {tr(lang, "ai_run")}
                    }
                }
            }
        };
    }
    let item = move |action: Action, key: &'static str| {
        rsx! {
            button { class: "pop-item", role: "menuitem", onclick: move |_| actions::run_ai(state, action.clone()),
                {tr(lang, key)}
            }
        }
    };
    rsx! {
        div { class: "pop pop-up", role: "menu",
            div { class: "pop-title pop-title-row",
                span { {tr(lang, "ai_menu_title")} }
                span { class: "kbd", {crate::ui::mod_key("J")} }
            }
            {item(Action::Improve, "ai_improve")}
            {item(Action::Fix, "ai_fix")}
            {item(Action::Summarize, "ai_summarize")}
            {item(Action::Tasks, "ai_tasks")}
            {item(Action::Format, "ai_format")}
            button { class: "pop-item", role: "menuitem", onclick: move |_| { let mut p = state.popover; p.set(Popover::Ai(Some(AiPrompt::Translate))); },
                {tr(lang, "ai_translate_menu")}
            }
            {item(Action::Continue, "ai_continue")}
            {item(Action::TitleTags, "ai_title_tags")}
            div { class: "pop-sep" }
            button { class: "pop-item", role: "menuitem", onclick: move |_| { let mut p = state.popover; p.set(Popover::Ai(Some(AiPrompt::Ask))); },
                Icon { name: "spark" }
                {tr(lang, "ai_ask_menu")}
            }
        }
    }
}

#[component]
fn AiPanel() -> Element {
    let state = use_app();
    let lang = state.lang();
    let ai = state.ai.read().clone();
    let close = move |_| {
        let mut a = state.ai;
        a.set(AiUi::Idle);
    };
    let body = match ai {
        AiUi::Idle => return rsx! {},
        AiUi::Running { label, .. } => rsx! {
            div { class: "ai-head",
                Icon { name: "spark" }
                span { class: "ai-title", "{label}" }
                button { class: "icon-btn", "aria-label": tr(lang, "cancel"), onclick: close, Icon { name: "close" } }
            }
            div { class: "ai-loading",
                span { class: "spinner" }
                {tr(lang, "ai_thinking")}
            }
        },
        AiUi::Error(e) => rsx! {
            div { class: "ai-head",
                Icon { name: "alert" }
                span { class: "ai-title", {tr(lang, "ai_error")} }
                button { class: "icon-btn", "aria-label": tr(lang, "close"), onclick: close, Icon { name: "close" } }
            }
            div { class: "ai-body ai-error", "{e}" }
        },
        AiUi::Result {
            label,
            text,
            title_tags,
            on_selection,
        } => {
            let tt = if title_tags {
                notas_ai::parse_title_tags(&text)
            } else {
                None
            };
            rsx! {
                div { class: "ai-head",
                    Icon { name: "spark" }
                    span { class: "ai-title", "{label}" }
                    span { class: "ai-scope", {tr(lang, if on_selection { "ai_on_selection" } else { "ai_on_note" })} }
                    button { class: "icon-btn", "aria-label": tr(lang, "close"), onclick: close, Icon { name: "close" } }
                }
                if let Some(tt) = tt {
                    div { class: "ai-body",
                        div { class: "ai-tt-title", "{tt.title}" }
                        div { class: "tags ai-tt-tags",
                            for t in tt.tags { span { class: "tag", "#{t}" } }
                        }
                    }
                    div { class: "ai-actions",
                        button { class: "btn btn-primary", onclick: move |_| actions::ai_replace(state), Icon { name: "ok", class: "icon-sm" } {tr(lang, "apply")} }
                        button { class: "btn", onclick: move |_| actions::ai_copy(state), Icon { name: "copy", class: "icon-sm" } {tr(lang, "copy")} }
                    }
                } else {
                    div { class: "ai-body", "{text}" }
                    div { class: "ai-actions",
                        button { class: "btn btn-primary", onclick: move |_| actions::ai_replace(state), Icon { name: "replace", class: "icon-sm" } {tr(lang, "replace")} }
                        button { class: "btn", onclick: move |_| actions::ai_insert_below(state), Icon { name: "below", class: "icon-sm" } {tr(lang, "insert_below")} }
                        button { class: "btn", onclick: move |_| actions::ai_copy(state), Icon { name: "copy", class: "icon-sm" } {tr(lang, "copy")} }
                    }
                }
            }
        }
    };
    rsx! {
        div { class: "pop ai-panel", role: "dialog", {body} }
    }
}

#[component]
fn DictationPill() -> Element {
    let state = use_app();
    let lang = state.lang();
    let d = state.dictation.read().clone();
    let level = (state.level)();
    let label = match d {
        Dictation::Starting(_) => tr(lang, "mic_starting"),
        Dictation::Stopping(_) => tr(lang, "mic_stopping"),
        _ if (state.voice_note)() => tr(lang, "recording_voice_note"),
        _ => tr(lang, "listening"),
    };
    let note = (state.voice_note)();
    let keep = state.settings.read().voice.keep_audio && !note;
    let mic_icon: &'static str = if note { "voice-note" } else { "mic" };
    rsx! {
        div { class: "dictation-pill",
            span { class: "dictation-mic", Icon { name: mic_icon } }
            span { class: "dictation-label", role: "status", "{label}" }
            span { class: "dictation-time", {fmt_elapsed((state.elapsed)())} }
            if keep { span { class: "chip", {tr(lang, "recording_audio")} } }
            span { class: "meter", span { class: "meter-fill", style: "--level:{level:.2}" } }
            button { class: "dictation-stop", onclick: move |_| actions::toggle_dictation(state), {tr(lang, "stop")} }
        }
    }
}

/// The model card over the editor (first use of dictation).
#[component]
fn ModelStage() -> Element {
    rsx! {
        div { class: "stage",
            ModelCard { closable: true }
        }
    }
}

/// Voice model download card (also used in settings).
#[component]
pub fn ModelCard(closable: bool) -> Element {
    let state = use_app();
    let lang = state.lang();
    let m = state.model.read().clone();
    let mb = |b: u64| format!("{}", b / 1_000_000);
    let pct = if m.total > 0 {
        (m.done as f64 / m.total as f64 * 100.0).min(100.0)
    } else {
        0.0
    };
    rsx! {
        div { class: "model-card",
            div { class: "model-title", {tr(lang, "model_title")} }
            div { class: "model-sub", {tr(lang, "model_sub")} }
            if m.downloading {
                div { class: "progress", div { class: "progress-bar", style: "--p:{pct:.1}%" } }
                div { class: "model-meta",
                    span { {trf(lang, "mb_of_mb", &[&mb(m.done), &mb(m.total)])} }
                    span { "{pct:.0}%" }
                    button { class: "btn btn-ghost", onclick: move |_| actions::cancel_download(state), {tr(lang, "cancel")} }
                }
            } else {
                if let Some(e) = m.error.clone() {
                    div { class: "model-error", Icon { name: "alert", class: "icon-sm" } {trf(lang, "model_failed", &[&e])} }
                }
                div { class: "model-actions",
                    button { class: "btn btn-primary", onclick: move |_| actions::download_models(state),
                        Icon { name: "download", class: "icon-sm" }
                        {tr(lang, if m.error.is_some() { "retry" } else { "download" })}
                    }
                    if closable {
                        button { class: "btn btn-ghost", onclick: move |_| {
                            let mut mm = state.model;
                            mm.with_mut(|m| { m.card = false; m.then_dictate = false; });
                        }, {tr(lang, "not_now")} }
                    }
                }
            }
        }
    }
}

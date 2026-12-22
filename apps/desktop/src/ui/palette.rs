//! Quick switcher / command palette modal (see `crate::palette`).

use std::time::Duration;

use dioxus::prelude::*;

use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::palette::{self, Cmd, Item, Mode, Palette, TemplateUse};
use crate::state::use_app;
use crate::ui::{cls, display_keys};

/// `text` with the chars at `positions` (indices into `text.chars()` plus `offset`) in <mark>.
fn marked(text: &str, positions: &[usize], offset: usize) -> Element {
    let mut runs: Vec<(bool, String)> = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let on = positions.binary_search(&(i + offset)).is_ok();
        match runs.last_mut() {
            Some((m, s)) if *m == on => s.push(c),
            _ => runs.push((on, c.to_string())),
        }
    }
    rsx! {
        for (k, (on, s)) in runs.into_iter().enumerate() {
            if on {
                mark { key: "{k}", "{s}" }
            } else {
                span { key: "{k}", "{s}" }
            }
        }
    }
}

fn ranges_to_positions(ranges: &[(usize, usize)]) -> Vec<usize> {
    ranges.iter().flat_map(|&(a, b)| a..b).collect()
}

/// Char index where the title starts inside a note path.
fn title_offset(path: &str) -> usize {
    path.rfind('/').map_or(0, |i| path[..=i].chars().count())
}

#[component]
pub fn PaletteView(palette: Palette) -> Element {
    let state = use_app();
    let lang = state.lang();
    let mode = palette.mode.clone();
    let mut query = use_signal(|| palette.query.clone());
    let mut sel = use_signal(|| 0usize);

    let tmode = mode.clone();
    let templates = use_resource(move || {
        let m = tmode.clone();
        async move {
            match m {
                Mode::Templates(_) => palette::load_templates(state).await,
                _ => None,
            }
        }
    });
    let hits = use_resource(move || {
        let q = query();
        async move {
            let term = palette::search_term(&q)?.to_string();
            if term.is_empty() {
                return Some(Vec::new());
            }
            tokio::time::sleep(Duration::from_millis(140)).await;
            Some(palette::search_text(state, term).await)
        }
    });

    let q = query();
    let tpl_state = templates.read().clone();
    let tpl_list = tpl_state
        .as_ref()
        .and_then(|t| t.as_ref())
        .map(|(_, l)| l.clone());
    let hit_state = hits.read().clone().flatten();
    let items = palette::items(state, &mode, &q, tpl_list.as_deref(), hit_state.as_deref());
    let count = items.len();
    let current = if count == 0 { 0 } else { sel().min(count - 1) };

    // Keep the selected row visible.
    use_effect(move || {
        let _ = sel();
        document::eval(
            "requestAnimationFrame(() => document.querySelector('.palette-item.is-selected')?.scrollIntoView({block: 'nearest'}))",
        );
    });

    let commands = palette::command_term(&q).is_some() && mode == Mode::Notes;
    let searching = palette::search_term(&q).is_some() && mode == Mode::Notes;
    let (sigil, head_icon) = match &mode {
        Mode::Notes if commands => (Some(">"), "search"),
        Mode::Notes if searching => (Some("#"), "search"),
        Mode::Notes => (None, "search"),
        Mode::Templates(_) => (None, "template"),
        Mode::Name { .. } => (None, "edit"),
    };
    let placeholder = match &mode {
        Mode::Notes => tr(lang, "pal_ph_notes"),
        Mode::Templates(TemplateUse::NewNote) => tr(lang, "pal_ph_template_new"),
        Mode::Templates(TemplateUse::Insert) => tr(lang, "pal_ph_template_insert"),
        Mode::Name { .. } => tr(lang, "pal_ph_name"),
    };
    let chip = match &mode {
        Mode::Templates(TemplateUse::NewNote) => Some(tr(lang, "pal_chip_new").to_string()),
        Mode::Templates(TemplateUse::Insert) => Some(tr(lang, "pal_chip_insert").to_string()),
        Mode::Name { template: Some(t) } => Some(trf(
            lang,
            "pal_chip_template",
            &[notas_core::template_name(t)],
        )),
        _ => None,
    };
    let notes_folder = state
        .vault
        .read()
        .as_ref()
        .map(|v| v.layout.notes_folder.clone())
        .unwrap_or_default();

    let key_items = items.clone();
    let key_mode = mode.clone();
    let onkeydown = move |e: KeyboardEvent| {
        let m = e.modifiers();
        let ctrl = m.ctrl() || m.meta();
        match e.key() {
            Key::ArrowDown => {
                e.prevent_default();
                if count > 0 {
                    sel.set((current + 1) % count);
                }
            }
            Key::ArrowUp => {
                e.prevent_default();
                if count > 0 {
                    sel.set((current + count - 1) % count);
                }
            }
            Key::PageDown => {
                e.prevent_default();
                if count > 0 {
                    sel.set((current + 8).min(count - 1));
                }
            }
            Key::PageUp => {
                e.prevent_default();
                sel.set(current.saturating_sub(8));
            }
            Key::Enter => {
                e.prevent_default();
                let create = ctrl || m.shift();
                palette::activate(
                    state,
                    &key_mode,
                    key_items.get(current).cloned(),
                    &query.peek(),
                    create,
                );
            }
            Key::Escape => {
                e.prevent_default();
                palette::close(state, true);
            }
            Key::Backspace if query.peek().is_empty() && matches!(key_mode, Mode::Name { .. }) => {
                e.prevent_default();
                palette::open(state, Mode::Templates(TemplateUse::NewNote));
            }
            Key::Character(c) if ctrl => match c.to_ascii_lowercase().as_str() {
                "o" | "p" => {
                    e.prevent_default();
                    palette::close(state, true);
                }
                "n" if m.shift() => {
                    e.prevent_default();
                    palette::open(state, Mode::Templates(TemplateUse::NewNote));
                }
                _ => {}
            },
            _ => {}
        }
    };

    let empty = if count > 0 {
        None
    } else {
        Some(match &mode {
            Mode::Templates(_) => match &tpl_state {
                None => (tr(lang, "pal_loading").to_string(), false),
                Some(None) => (tr(lang, "pal_no_templates_folder").to_string(), true),
                Some(Some((folder, list))) if list.is_empty() => {
                    (trf(lang, "pal_templates_empty", &[folder]), true)
                }
                Some(Some(_)) => (tr(lang, "pal_no_results").to_string(), false),
            },
            Mode::Notes if searching => {
                if palette::search_term(&q).is_some_and(str::is_empty) {
                    (tr(lang, "pal_search_hint").to_string(), false)
                } else if hits.read().is_none() || hit_state.is_none() {
                    (tr(lang, "pal_searching").to_string(), false)
                } else {
                    (tr(lang, "pal_no_results").to_string(), false)
                }
            }
            _ => (tr(lang, "pal_no_results").to_string(), false),
        })
    };

    let enter_label = match &mode {
        Mode::Notes if commands => tr(lang, "pal_run"),
        Mode::Templates(TemplateUse::Insert) => tr(lang, "pal_insert"),
        Mode::Templates(TemplateUse::NewNote) => tr(lang, "pal_choose"),
        Mode::Name { .. } => tr(lang, "pal_create"),
        Mode::Notes => tr(lang, "pal_open"),
    };

    rsx! {
        div {
            class: "palette-backdrop",
            onclick: move |_| palette::close(state, true),
            div {
                class: "palette",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr(lang, "pal_title"),
                onclick: move |e| e.stop_propagation(),
                div { class: "palette-head",
                    if let Some(s) = sigil {
                        span { class: "palette-sigil", "{s}" }
                    } else {
                        Icon { name: head_icon }
                    }
                    input {
                        class: "palette-input",
                        r#type: "text",
                        spellcheck: "false",
                        autocomplete: "off",
                        "data-capture": "1",
                        role: "combobox",
                        "aria-expanded": "true",
                        "aria-controls": "palette-list",
                        placeholder: placeholder,
                        value: "{query}",
                        onmounted: move |e| async move {
                            let _ = e.data().set_focus(true).await;
                        },
                        oninput: move |e| {
                            query.set(e.value());
                            sel.set(0);
                        },
                        onkeydown: onkeydown,
                    }
                    if let Some(c) = chip {
                        span { class: "palette-chip", "{c}" }
                    }
                }
                div { class: "palette-list", id: "palette-list", role: "listbox",
                    for (i, item) in items.into_iter().enumerate() {
                        Row {
                            key: "{i}",
                            item: item.clone(),
                            selected: i == current,
                            index: i,
                            mode: mode.clone(),
                            notes_folder: notes_folder.clone(),
                            on_hover: move |i: usize| if *sel.peek() != i { sel.set(i) },
                        }
                    }
                    if let Some((msg, settings)) = empty {
                        div { class: "palette-empty",
                            span { "{msg}" }
                            if settings {
                                button {
                                    class: "btn",
                                    onclick: move |_| palette::run(state, Cmd::TemplateSettings),
                                    Icon { name: "gear", class: "icon-sm" }
                                    {tr(lang, "pal_template_settings")}
                                }
                            }
                        }
                    }
                }
                div { class: "palette-foot",
                    span { span { class: "kbd", "↑↓" } {tr(lang, "pal_move")} }
                    span { span { class: "kbd", "Enter" } {enter_label} }
                    if mode == Mode::Notes && !commands && !searching {
                        span { span { class: "kbd", "Shift+Enter" } {tr(lang, "pal_create")} }
                        span { span { class: "kbd", ">" } {tr(lang, "pal_commands")} }
                        span { span { class: "kbd", "#" } {tr(lang, "pal_text")} }
                    }
                    if matches!(mode, Mode::Name { .. }) {
                        span { span { class: "kbd", {tr(lang, "pal_backspace")} } {tr(lang, "pal_back")} }
                    }
                    span { span { class: "kbd", "Esc" } {tr(lang, "pal_close")} }
                }
            }
        }
    }
}

#[component]
fn Row(
    item: Item,
    selected: bool,
    index: usize,
    mode: Mode,
    notes_folder: String,
    on_hover: EventHandler<usize>,
) -> Element {
    let state = use_app();
    let lang = state.lang();
    let act_item = item.clone();
    let act_mode = mode.clone();
    let (icon, title, sub, keys): (&'static str, Element, Option<Element>, Option<String>) =
        match &item {
            Item::Note { path, positions } => {
                let (folder, name) = palette::split_path(path);
                let off = title_offset(path);
                (
                    "notes",
                    marked(name, positions, off),
                    (!folder.is_empty()).then(|| marked(folder, positions, 0)),
                    None,
                )
            }
            Item::Create { name, template } => {
                let shown = if name.is_empty() {
                    tr(lang, "untitled").to_string()
                } else {
                    name.clone()
                };
                let folder = if shown.contains('/') {
                    String::new()
                } else {
                    notes_folder.clone()
                };
                let mut sub = if folder.is_empty() {
                    if shown.contains('/') {
                        String::new()
                    } else {
                        tr(lang, "pal_in_root").to_string()
                    }
                } else {
                    trf(lang, "pal_in_folder", &[&folder])
                };
                if let Some(t) = template {
                    if !sub.is_empty() {
                        sub.push_str(" · ");
                    }
                    sub.push_str(&trf(
                        lang,
                        "pal_chip_template",
                        &[notas_core::template_name(t)],
                    ));
                }
                let keys = if mode == Mode::Notes {
                    "Shift+Enter"
                } else {
                    "Enter"
                };
                (
                    "folder-plus",
                    rsx! { span { {trf(lang, "pal_create_named", &[&shown])} } },
                    (!sub.is_empty()).then(|| rsx! { span { "{sub}" } }),
                    Some(keys.to_string()),
                )
            }
            Item::Command {
                label,
                icon,
                keys,
                positions,
                ..
            } => (
                *icon,
                marked(label, positions, 0),
                None,
                keys.map(display_keys),
            ),
            Item::Hit(h) => {
                let (folder, name) = palette::split_path(&h.path);
                let pos = ranges_to_positions(&h.ranges);
                let where_ = if folder.is_empty() {
                    String::new()
                } else {
                    format!("{folder} · ")
                };
                (
                    "notes",
                    rsx! { span { "{name}" } },
                    Some(rsx! {
                        span { class: "palette-where", "{where_}" }
                        {marked(&h.snippet, &pos, 0)}
                    }),
                    h.line.map(|l| trf(lang, "pal_line", &[&l.to_string()])),
                )
            }
            Item::Template { rel, positions } => {
                let name = notas_core::template_name(rel);
                ("template", marked(name, positions, 0), None, None)
            }
        };
    rsx! {
        button {
            class: cls("palette-item", &[(selected, "is-selected")]),
            role: "option",
            "aria-selected": if selected { "true" } else { "false" },
            tabindex: "-1",
            onmousemove: move |_| on_hover.call(index),
            onmousedown: move |e| e.prevent_default(),
            onclick: move |_| palette::activate(state, &act_mode, Some(act_item.clone()), "", false),
            Icon { name: icon }
            span { class: "palette-text",
                span { class: "palette-title", {title} }
                if let Some(s) = sub {
                    span { class: "palette-sub", {s} }
                }
            }
            if let Some(k) = keys {
                span { class: "kbd", "{k}" }
            }
        }
    }
}

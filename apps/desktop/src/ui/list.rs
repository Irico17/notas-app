use chrono::{Datelike, Local, NaiveDate, TimeZone};
use dioxus::prelude::*;
use notas_core::{Lang, NoteMeta, View};

use crate::actions;
use crate::i18n::{self, tr, trf};
use crate::icons::Icon;
use crate::state::{use_app, Popover};
use crate::ui::cls;

fn local(ms: i64) -> chrono::DateTime<Local> {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Local::now)
}

/// Group heading for a date relative to today.
fn group_label(lang: Lang, d: NaiveDate, today: NaiveDate) -> String {
    let days = (today - d).num_days();
    match days {
        0 => tr(lang, "today").to_string(),
        1 => tr(lang, "yesterday").to_string(),
        2..=6 => i18n::weekday(lang, d.weekday()).to_string(),
        _ if d.year() == today.year() => i18n::day_month(lang, d),
        _ => i18n::short_date(lang, d),
    }
}

/// Bold prefix of the preview line.
fn when_label(lang: Lang, ms: i64, today: NaiveDate) -> String {
    let dt = local(ms);
    let d = dt.date_naive();
    match (today - d).num_days() {
        0 => dt.format("%H:%M").to_string(),
        1 => tr(lang, "yesterday").to_string(),
        2..=6 => i18n::weekday_short(lang, d.weekday()).to_string(),
        _ => i18n::short_date(lang, d),
    }
}

/// Rows rendered at first and added each time the end gets near.
const PAGE: usize = 120;

struct Group {
    label: String,
    items: Vec<NoteMeta>,
}

fn group(lang: Lang, notes: &[NoteMeta], searching: bool) -> Vec<Group> {
    let today = Local::now().date_naive();
    let mut out: Vec<Group> = Vec::new();
    if searching {
        if !notes.is_empty() {
            out.push(Group {
                label: tr(lang, "results").to_string(),
                items: notes.to_vec(),
            });
        }
        return out;
    }
    let pinned: Vec<NoteMeta> = notes.iter().filter(|n| n.pinned).cloned().collect();
    let separate = !pinned.is_empty() && pinned.len() < notes.len();
    if separate {
        out.push(Group {
            label: tr(lang, "pinned").to_string(),
            items: pinned,
        });
    }
    let rest = notes.iter().filter(|n| !separate || !n.pinned);
    for n in rest {
        let label = group_label(lang, local(n.modified_ms).date_naive(), today);
        match out.last_mut() {
            Some(g) if g.label == label && g.label != tr(lang, "pinned") => g.items.push(n.clone()),
            _ => out.push(Group {
                label,
                items: vec![n.clone()],
            }),
        }
    }
    out
}

#[component]
pub fn NoteList() -> Element {
    let state = use_app();
    let lang = state.lang();
    let notes = state.notes.read().clone();
    let query = state.query.read().clone();
    let searching = !query.trim().is_empty();
    let selected = state.selected.read().clone();
    let view = (state.view)();
    let vault_name = state
        .vault
        .read()
        .as_ref()
        .and_then(|v| v.root.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let today = Local::now().date_naive();
    // Rows are added as the list is scrolled: thousands at once would freeze the window.
    let mut shown = use_signal(|| PAGE);
    use_effect(move || {
        // Another view, search or vault starts from the top.
        let _ = (state.view.read(), state.query.read(), state.vault.read());
        shown.set(PAGE);
    });
    let total = notes.len();
    let visible = (shown)().min(total);
    let groups = group(lang, &notes[..visible], searching);
    let loading = (state.list_loading)();
    let no_vault = state.vault.read().is_none();
    let title_key = match view {
        View::All => "notes_title",
        View::Inbox => "view_inbox",
        View::Daily => "view_daily",
        View::Pinned => "view_pinned",
    };

    rsx! {
        section { class: "list",
            div { class: "list-head",
                h1 { class: "list-title", {tr(lang, title_key)} }
                button {
                    class: "icon-btn",
                    title: tr(lang, "new_note_hint"),
                    "aria-label": tr(lang, "new_note"),
                    onclick: move |_| actions::new_note(state, true),
                    Icon { name: "edit" }
                }
                button {
                    class: "icon-btn",
                    title: tr(lang, "new_from_template_hint"),
                    "aria-label": tr(lang, "cmd_new_from_template"),
                    onclick: move |_| crate::palette::open(state, crate::palette::Mode::Templates(crate::palette::TemplateUse::NewNote)),
                    Icon { name: "template" }
                }
            }
            label { class: "search",
                Icon { name: "search" }
                input {
                    class: "search-input",
                    r#type: "search",
                    spellcheck: "false",
                    placeholder: trf(lang, "search_in", &[&vault_name]),
                    value: "{state.query_input}",
                    oninput: move |e| {
                        let mut q = state.query_input;
                        q.set(e.value());
                    },
                    onkeydown: move |e| {
                        if e.key() == Key::Enter {
                            let first = state.notes.peek().first().map(|n| n.path.clone());
                            if let Some(p) = first {
                                actions::open_note(state, p);
                            }
                        }
                    },
                }
                if !state.query_input.read().is_empty() {
                    button {
                        class: "search-clear",
                        "aria-label": tr(lang, "clear_search"),
                        onclick: move |e| {
                            e.stop_propagation();
                            let mut q = state.query_input;
                            q.set(String::new());
                        },
                        Icon { name: "close", class: "icon-sm" }
                    }
                }
            }
            div { class: "list-scroll",
                onscroll: move |e| {
                    let left = e.scroll_height() as f64 - e.scroll_top() - e.client_height() as f64;
                    if left < 900.0 && *shown.peek() < total {
                        shown += PAGE;
                    }
                },
                if (state.first_run)() && !no_vault && !searching {
                    Welcome {}
                }
                if groups.is_empty() && (loading || no_vault) {
                    div { class: "skel", "aria-busy": "true", "aria-label": tr(lang, "loading_notes"),
                        for i in 0..6 {
                            div { key: "{i}", class: "skel-row",
                                span { class: "skel-bar w1" }
                                span { class: "skel-bar w2" }
                            }
                        }
                    }
                } else if groups.is_empty() {
                    EmptyList { searching, view }
                }
                for g in groups {
                    div { key: "g-{g.label}", class: "group-title", "{g.label}" }
                    for n in g.items {
                        {
                            let active = selected.as_deref() == Some(n.path.as_str());
                            let p_open = n.path.clone();
                            let p_ctx = n.path.clone();
                            let dt = local(n.modified_ms);
                            let time = dt.format("%H:%M").to_string();
                            let when = when_label(lang, n.modified_ms, today);
                            let preview = if n.preview.is_empty() { tr(lang, "no_text").to_string() } else { n.preview.clone() };
                            let tasks = (n.tasks_open + n.tasks_done > 0).then(|| format!("{}/{}", n.tasks_done, n.tasks_open + n.tasks_done));
                            rsx! {
                                button {
                                    key: "{n.path}",
                                    class: cls("list-item", &[(active, "is-active"), (n.pinned, "is-pinned")]),
                                    title: "{n.path}",
                                    "aria-current": if active { "true" },
                                    onclick: move |_| actions::open_note(state, p_open.clone()),
                                    oncontextmenu: move |e| {
                                        e.prevent_default();
                                        let c = e.client_coordinates();
                                        let mut p = state.popover;
                                        p.set(Popover::Item(p_ctx.clone(), c.x, c.y));
                                    },
                                    span { class: "list-item-time", "{time}" }
                                    span { class: "list-item-body",
                                        span { class: "list-item-title",
                                            if n.pinned { Icon { name: "pin", class: "pin-mark" } }
                                            span { "{n.title}" }
                                            if n.has_audio { Icon { name: "mic", class: "ind" } }
                                            if n.has_image { Icon { name: "photo", class: "ind" } }
                                            if let Some(t) = tasks { span { class: "ind-tasks", "{t}" } }
                                        }
                                        span { class: "list-item-preview",
                                            b { class: "list-item-when", "{when}" }
                                            "{preview}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn EmptyList(searching: bool, view: View) -> Element {
    let state = use_app();
    let lang = state.lang();
    let (icon, title, sub) = if searching {
        ("search", "empty_search_title", "empty_search_sub")
    } else {
        match view {
            View::Pinned => ("pin", "empty_pinned_title", "empty_pinned_sub"),
            View::Inbox => ("inbox", "empty_inbox_title", "empty_inbox_sub"),
            View::Daily => ("cal", "empty_daily_title", "empty_daily_sub"),
            View::All => ("notes", "empty_all_title", "empty_all_sub"),
        }
    };
    rsx! {
        div { class: "empty empty-list",
            Icon { name: icon, class: "empty-icon" }
            div { class: "empty-title", {tr(lang, title)} }
            div { class: "empty-sub",
                if sub == "empty_all_sub" {
                    {trf(lang, sub, &[&crate::system::effective_hotkey(&state.settings.read().hotkey)])}
                } else {
                    {tr(lang, sub).to_string()}
                }
            }
            if !searching && view == View::All {
                button {
                    class: "btn btn-primary",
                    style: "margin-top:12px",
                    onclick: move |_| actions::new_note(state, true),
                    Icon { name: "edit" }
                    {tr(lang, "new_note")}
                }
                if !(state.first_run)() {
                    div { class: "empty-sub empty-elsewhere", {tr(lang, "empty_elsewhere")} }
                    div { class: "empty-actions",
                        button { class: "btn btn-sm", onclick: move |_| actions::choose_folder(state),
                            Icon { name: "folder", class: "icon-sm" } {tr(lang, "choose_folder")} }
                        button { class: "btn btn-sm", onclick: move |_| crate::sync::open_clone(state),
                            Icon { name: "cloud-down", class: "icon-sm" } {tr(lang, "clone_from_github")} }
                    }
                }
            }
        }
    }
}

/// First run: where the notes go, and the two ways to bring existing ones.
#[component]
fn Welcome() -> Element {
    let state = use_app();
    let lang = state.lang();
    let root = state
        .vault
        .read()
        .as_ref()
        .map(|v| v.root.display().to_string())
        .unwrap_or_default();
    let dismiss = move |_| {
        let mut f = state.first_run;
        f.set(false);
    };
    rsx! {
        section { class: "welcome", role: "region", "aria-label": tr(lang, "welcome_title"),
            div { class: "welcome-title", {tr(lang, "welcome_title")} }
            p { class: "welcome-text", title: "{root}", {trf(lang, "welcome_text", &[&root])} }
            div { class: "welcome-actions",
                button { class: "btn btn-sm btn-primary", onclick: move |_| crate::sync::open_clone(state),
                    Icon { name: "cloud-down", class: "icon-sm" } {tr(lang, "clone_from_github")} }
                button { class: "btn btn-sm", onclick: move |_| { let mut f = state.first_run; f.set(false); actions::choose_folder(state); },
                    Icon { name: "folder", class: "icon-sm" } {tr(lang, "choose_folder")} }
                button { class: "btn btn-sm btn-ghost", onclick: dismiss, {tr(lang, "welcome_dismiss")} }
            }
        }
    }
}

/// Right-click menu of a list item.
#[component]
pub fn ItemMenu(path: String, x: f64, y: f64) -> Element {
    let state = use_app();
    let lang = state.lang();
    let pinned = state
        .vault_key()
        .is_some_and(|k| state.settings.read().is_pinned(&k, &path));
    let is_obsidian = state.vault.read().as_ref().is_some_and(|v| v.is_obsidian());
    let (p1, p2, p3, p4) = (path.clone(), path.clone(), path.clone(), path.clone());
    let (p5, p6) = (path.clone(), path.clone());
    // Keep the menu inside the window.
    let style = format!("position:fixed; left:min({x}px, calc(100vw - 230px)); top:min({y}px, calc(100vh - 266px));");
    rsx! {
        div { class: "pop", role: "menu", style: "{style}",
            button { class: "pop-item", role: "menuitem", onclick: move |_| actions::toggle_pin(state, p1.clone()),
                Icon { name: "pin" }
                {tr(lang, if pinned { "unpin" } else { "pin" })}
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| {
                    let mut p = state.popover;
                    p.set(Popover::Folder(Some((p6.clone(), x, y))));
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
            button { class: "pop-item", role: "menuitem", onclick: move |_| actions::reveal_note(state, p3.clone()),
                Icon { name: "reveal" }
                {tr(lang, "reveal")}
            }
            button { class: "pop-item", role: "menuitem", onclick: move |_| crate::sync::open_for_note(state, p5.clone()),
                Icon { name: "cloud" }
                {tr(lang, "sync_note_folder")}
            }
            div { class: "pop-sep" }
            button { class: "pop-item is-danger", role: "menuitem", onclick: move |_| actions::trash_note(state, p4.clone()),
                Icon { name: "trash" }
                {tr(lang, "delete_note")}
            }
        }
    }
}

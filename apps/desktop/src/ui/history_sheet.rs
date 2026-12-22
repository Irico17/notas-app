//! "Historial de versiones" side sheet: commits of the open note, diff against the current
//! text, restore / copy.

use dioxus::prelude::*;
use notas_core::DiffKind;

use crate::history::{self, Versions, HISTORY};
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::use_app;
use crate::ui::cls;

#[component]
pub fn HistorySheetView() -> Element {
    let state = use_app();
    let lang = state.lang();
    let Some(sheet) = HISTORY.read().clone() else {
        return rsx! {};
    };
    let close = move |_| history::close();
    let name = sheet
        .note
        .rsplit('/')
        .next()
        .unwrap_or(&sheet.note)
        .trim_end_matches(".md")
        .to_string();
    let current = history::current_text(state);
    let selected = sheet.selected;
    let content = sheet.content.clone();
    let diff = match &content {
        Some(Ok(old)) => Some(notas_core::line_diff(old, &current)),
        _ => None,
    };
    let (added, removed) = diff.as_ref().map_or((0, 0), |d| {
        (
            d.iter().filter(|l| l.kind == DiffKind::Added).count(),
            d.iter().filter(|l| l.kind == DiffKind::Removed).count(),
        )
    });
    let can_act = matches!(content, Some(Ok(_)));

    rsx! {
        div {
            class: "sheet-backdrop is-side",
            onclick: close,
            div {
                class: "sheet history-sheet",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr(lang, "history_title"),
                onclick: move |e| e.stop_propagation(),
                div { class: "sheet-head",
                    Icon { name: "history", class: "sheet-head-icon" }
                    div { class: "history-head-text",
                        h2 { class: "sheet-title", {tr(lang, "history_title")} }
                        div { class: "history-note", title: "{sheet.note}", "{name}" }
                    }
                    button { class: "icon-btn", "aria-label": tr(lang, "close"), onclick: close, Icon { name: "close" } }
                }
                match sheet.versions.clone() {
                    Versions::Loading => rsx! {
                        div { class: "sync-loading history-pad", span { class: "spinner" } {tr(lang, "history_loading")} }
                    },
                    Versions::NotRepo => rsx! {
                        div { class: "history-empty",
                            Icon { name: "repo", class: "history-empty-icon" }
                            p { {tr(lang, "history_not_repo")} }
                            button { class: "btn btn-primary", onclick: move |_| history::open_sync(state),
                                Icon { name: "cloud", class: "icon-sm" }
                                {tr(lang, "history_open_sync")}
                            }
                        }
                    },
                    Versions::Error(e) => rsx! {
                        div { class: "field-note is-error history-pad", role: "alert", Icon { name: "alert", class: "icon-sm" }
                            span { {trf(lang, "history_error", &[&e])} }
                        }
                    },
                    Versions::List(list) if list.is_empty() => rsx! {
                        div { class: "history-empty",
                            Icon { name: "history", class: "history-empty-icon" }
                            p { {tr(lang, "history_none")} }
                        }
                    },
                    Versions::List(list) => rsx! {
                        div { class: "history-body",
                            div { class: "history-list", role: "listbox", "aria-label": tr(lang, "history_title"),
                                for (i, c) in list.iter().enumerate() {
                                    button {
                                        key: "{c.id}",
                                        class: cls("history-item", &[(selected == Some(i), "is-active")]),
                                        role: "option",
                                        "aria-selected": selected == Some(i),
                                        onclick: move |_| history::select(state, i),
                                        span { class: "history-when", {crate::sync::when(lang, c.time_ms)} }
                                        span { class: "history-msg", title: "{c.summary}", "{c.summary}" }
                                        span { class: "history-meta", "{c.author} · " span { class: "sync-mono", "{c.short}" } }
                                    }
                                }
                            }
                            div { class: "history-view",
                                div { class: "history-bar",
                                    span { class: "history-bar-label",
                                        if diff.as_ref().is_some_and(|_| added + removed == 0) {
                                            {tr(lang, "history_same")}
                                        } else {
                                            {tr(lang, "history_changes")}
                                            if diff.is_some() {
                                                span { class: "history-count is-add", "+{added}" }
                                                span { class: "history-count is-del", "−{removed}" }
                                            }
                                        }
                                    }
                                    button { class: "btn", disabled: !can_act, onclick: move |_| history::copy(state),
                                        Icon { name: "copy", class: "icon-sm" }
                                        {tr(lang, "history_copy")}
                                    }
                                    button { class: "btn btn-primary", disabled: !can_act, onclick: move |_| history::restore(state),
                                        Icon { name: "replace", class: "icon-sm" }
                                        {tr(lang, "history_restore")}
                                    }
                                }
                                match (&content, &diff) {
                                    (Some(Err(e)), _) => rsx! {
                                        div { class: "field-note is-error history-pad", Icon { name: "alert", class: "icon-sm" } span { {trf(lang, "history_error", &[e])} } }
                                    },
                                    (_, Some(d)) => rsx! {
                                        div { class: "history-diff", role: "region", "aria-label": tr(lang, "history_changes"),
                                            for (k, l) in d.iter().enumerate() {
                                                div {
                                                    key: "{k}",
                                                    class: match l.kind {
                                                        DiffKind::Same => "dl",
                                                        DiffKind::Added => "dl is-add",
                                                        DiffKind::Removed => "dl is-del",
                                                    },
                                                    span { class: "dl-sign", "aria-hidden": "true",
                                                        match l.kind { DiffKind::Same => " ", DiffKind::Added => "+", DiffKind::Removed => "−" }
                                                    }
                                                    span { class: "dl-text", "{l.text}" }
                                                }
                                            }
                                        }
                                    },
                                    _ => rsx! {
                                        div { class: "sync-loading history-pad", span { class: "spinner" } {tr(lang, "history_loading_version")} }
                                    },
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}

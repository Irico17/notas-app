//! "Repaso": one card at a time, answer hidden until asked for.

use dioxus::prelude::*;

use crate::actions;
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::review::{self, REVIEW};
use crate::state::use_app;

fn plain(s: &str) -> String {
    notas_core::clean_inline(s)
}

/// Focuses a button as soon as it appears, so the whole session works from the keyboard.
fn focus(e: MountedEvent) {
    spawn(async move {
        let _ = e.set_focus(true).await;
    });
}

#[component]
pub fn ReviewSheet() -> Element {
    let state = use_app();
    let lang = state.lang();
    let Some(r) = REVIEW.read().clone() else {
        return rsx! {};
    };
    let left = r.queue.len();
    let pct = if r.total > 0 {
        (r.total - left.min(r.total)) as f64 / r.total as f64 * 100.0
    } else {
        0.0
    };
    let running = r.queue.front().cloned();
    let glossary = r.glossary.clone();
    let open_glossary = move |_| {
        if let Some(g) = glossary.clone() {
            review::close();
            actions::open_note(state, g);
        }
    };
    let undefined = (r.undefined > 0).then(|| {
        if r.undefined == 1 {
            tr(lang, "review_undefined_one").to_string()
        } else {
            trf(lang, "review_undefined", &[&r.undefined.to_string()])
        }
    });
    rsx! {
        div { class: "sheet-backdrop", onclick: move |_| review::close(),
            div {
                class: "sheet review-sheet",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr(lang, "review"),
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| {
                    match e.key().to_string().as_str() {
                        "1" => review::answer(false),
                        "2" => review::answer(true),
                        _ => {}
                    }
                },
                div { class: "sheet-head",
                    h2 { class: "sheet-title", {tr(lang, "review")} }
                    if running.is_some() {
                        span { class: "review-count tabular", {trf(lang, "review_left", &[&(r.total - left.min(r.total) + 1).min(r.total).to_string(), &r.total.to_string()])} }
                    }
                    button { class: "icon-btn", title: tr(lang, "close"), "aria-label": tr(lang, "close"), onclick: move |_| review::close(), Icon { name: "close" } }
                }
                if r.loading {
                    div { class: "review-body", span { class: "spinner" } }
                } else if let Some(item) = running {
                    div { class: "progress review-progress", div { class: "progress-bar", style: "--p:{pct:.0}%" } }
                    div { class: "review-body", "aria-live": "polite",
                        div { class: "review-front", {plain(&item.card.front)} }
                        if r.shown {
                            div { class: "review-back", {plain(&item.card.back)} }
                        }
                    }
                    div { class: "review-actions",
                        if r.shown {
                            button { class: "btn", onclick: move |_| review::answer(false),
                                {tr(lang, "review_again")} span { class: "kbd", "1" } }
                            button { class: "btn btn-primary", onmounted: focus, onclick: move |_| review::answer(true),
                                {tr(lang, "review_knew")} span { class: "kbd", "2" } }
                        } else {
                            button { class: "btn btn-primary", onmounted: focus, onclick: move |_| review::show_answer(),
                                {tr(lang, "review_show")} }
                        }
                    }
                } else {
                    div { class: "review-body",
                        if r.total > 0 {
                            Icon { name: "ok", class: "empty-icon" }
                            div { class: "review-front", {tr(lang, "review_done")} }
                            p { class: "review-sub", {trf(lang, "review_done_sub", &[&r.knew.to_string(), &r.total.to_string()])} }
                        } else if r.all > 0 {
                            Icon { name: "ok", class: "empty-icon" }
                            div { class: "review-front", {tr(lang, "review_uptodate")} }
                            p { class: "review-sub", {trf(lang, "review_uptodate_sub", &[&r.all.to_string()])} }
                        } else {
                            Icon { name: "cards", class: "empty-icon" }
                            div { class: "review-front", {tr(lang, "review_empty")} }
                            p { class: "review-sub", {tr(lang, "review_empty_sub")} }
                            code { class: "review-example", {tr(lang, "review_example")} }
                        }
                        if let Some(u) = undefined {
                            p { class: "review-sub", "{u}" }
                        }
                    }
                    div { class: "review-actions",
                        if r.glossary.is_some() {
                            button { class: "btn", onclick: open_glossary, Icon { name: "book", class: "icon-sm" } {tr(lang, "review_open_glossary")} }
                        }
                        if r.total == 0 && r.all > 0 {
                            button { class: "btn", onclick: move |_| review::start(state, true), {tr(lang, "review_anyway")} }
                        }
                        button { class: "btn btn-primary", onmounted: focus, onclick: move |_| review::close(), {tr(lang, "close")} }
                    }
                }
            }
        }
    }
}

//! Non-intrusive "update available" card (bottom-left); the tray carries the same notice.

use dioxus::prelude::*;

use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::use_app;
use crate::update;

fn pct(done: u64, total: u64) -> u64 {
    (done * 100).checked_div(total).map_or(0, |p| p.min(100))
}

#[component]
pub fn UpdateBanner() -> Element {
    let state = use_app();
    let lang = state.lang();
    let ui = state.update.read().clone();
    let Some(rel) = ui.available.clone().filter(|_| !ui.dismissed) else {
        return rsx! {};
    };
    let can_install = cfg!(windows) && rel.installer.is_some() && rel.sums_url.is_some();
    rsx! {
        div { class: "update-card", role: "status", "aria-live": "polite",
            div { class: "update-head",
                Icon { name: "download" }
                div { class: "update-text",
                    div { class: "model-title", {trf(lang, "update_title", &[&rel.version])} }
                    div { class: "model-sub", {trf(lang, "update_sub", &[update::current_version()])} }
                }
                if ui.download.is_none() {
                    button { class: "icon-btn", title: tr(lang, "update_later"), "aria-label": tr(lang, "update_later"),
                        onclick: move |_| update::dismiss(state), Icon { name: "close", class: "icon-sm" } }
                }
            }
            if let Some((done, total)) = ui.download {
                {
                    let p = pct(done, total);
                    rsx! {
                        div { class: "progress", div { class: "progress-bar", style: "--p:{p}%" } }
                        div { class: "model-meta",
                            span { {if total > 0 && done >= total { tr(lang, "update_verifying").to_string() } else { trf(lang, "update_downloading", &[&format!("{p} %")]) }} }
                        }
                    }
                }
            } else {
                if ui.error.is_some() {
                    div { class: "field-hint is-error", {tr(lang, "update_failed")} }
                }
                div { class: "update-actions",
                    button { class: "btn btn-primary btn-sm", onclick: move |_| update::install(state),
                        {tr(lang, if can_install { "update_install" } else { "update_open" })} }
                    button { class: "btn btn-sm", onclick: move |_| update::open_notes(state), {tr(lang, "update_notes")} }
                    button { class: "btn btn-ghost btn-sm", onclick: move |_| update::skip(state), {tr(lang, "update_skip")} }
                }
            }
        }
    }
}

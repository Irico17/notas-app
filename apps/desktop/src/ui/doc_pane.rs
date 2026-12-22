//! The document open beside the note: its name, the notes that use it and the viewer
//! (`editor/src/docview`, mounted in `#doc-host`).

use dioxus::prelude::*;
use serde::Deserialize;
use serde_json::json;

use crate::actions;
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::js;
use crate::state::*;
use crate::ui::cls;

#[derive(Deserialize)]
struct DocMsg {
    ev: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    page: u32,
}

#[component]
pub fn DocPane() -> Element {
    let state = use_app();
    let lang = state.lang();

    let bridge = use_hook(|| CopyValue::new(document::eval(js::DOC_BRIDGE)));
    // Only another document or page is sent, not the list of notes arriving later.
    let doc = use_memo(move || {
        state
            .doc_view
            .read()
            .as_ref()
            .map(|d| (d.rel.clone(), d.kind.code(), d.page, d.name.clone(), d.seq))
    });
    use_effect(move || {
        if let Some((rel, kind, page, name, _)) = doc() {
            let msg = json!({
                "url": format!("/docdata/{}", crate::system::uri_encode(&rel)),
                "key": format!("{}|{rel}", state.vault_key().unwrap_or_default()),
                "kind": kind,
                "page": page,
                "name": name,
                "lang": if state.lang() == notas_core::Lang::En { "en" } else { "es" },
            });
            if let Err(e) = bridge.peek().send(msg) {
                log::error!("document bridge send: {e:?}");
            }
        }
    });
    use_future(move || async move {
        let mut eval = *bridge.peek();
        loop {
            match eval.recv::<DocMsg>().await {
                Ok(m) => match m.ev.as_str() {
                    "cite" => actions::cite_doc(state, m.text, m.page),
                    "url" => actions::on_link(state, "url", &m.text),
                    "external" => actions::open_doc_outside(state),
                    "error" => log::error!("document viewer: {}", m.text),
                    other => log::debug!("document viewer: unknown event {other}"),
                },
                Err(e) => {
                    log::error!("document bridge closed: {e:?}");
                    break;
                }
            }
        }
    });
    use_drop(|| {
        document::eval("window.NotasDoc?.close();");
    });

    let Some(doc) = state.doc_view.read().clone() else {
        return rsx! {};
    };
    let used = doc.used.clone().unwrap_or_default();
    let used_label = match used.len() {
        1 => tr(lang, "doc_used_1").to_string(),
        n => trf(lang, "doc_used_n", &[&n.to_string()]),
    };
    let notes_open = *state.popover.read() == Popover::DocNotes;
    let current = state.selected.read().clone();

    rsx! {
        aside { class: "doc-pane", "aria-label": "{doc.name}",
            div { class: "doc-split", id: "doc-split", role: "separator", tabindex: "0", "aria-orientation": "vertical", "aria-valuemin": "25", "aria-valuemax": "70" }
            div { class: "doc-head",
                Icon { name: "document" }
                h2 { class: "doc-name", title: "{doc.rel}", "{doc.name}" }
                if doc.used.is_some() {
                    span { class: "anchor",
                        button {
                            class: cls("doc-used", &[(notes_open, "is-active")]),
                            title: tr(lang, "doc_used_title"),
                            "aria-haspopup": "menu",
                            "aria-expanded": "{notes_open}",
                            onclick: move |_| {
                                let mut p = state.popover;
                                let open = *p.peek() == Popover::DocNotes;
                                p.set(if open { Popover::None } else { Popover::DocNotes });
                                if !open {
                                    spawn(actions::find_doc_notes(state));
                                }
                            },
                            Icon { name: "notes", class: "icon-sm" }
                            "{used_label}"
                        }
                        if notes_open {
                            div { class: "pop pop-down doc-notes", role: "menu",
                                div { class: "pop-title", {tr(lang, if used.is_empty() { "doc_used_none" } else { "doc_used_title" })} }
                                for rel in used {
                                    button {
                                        key: "{rel}",
                                        class: cls("pop-item", &[(current.as_ref() == Some(&rel), "is-active")]),
                                        role: "menuitem",
                                        title: "{rel}",
                                        onclick: {
                                            let rel = rel.clone();
                                            move |_| {
                                                actions::close_popover(state);
                                                actions::open_note(state, rel.clone());
                                            }
                                        },
                                        Icon { name: "notes" }
                                        span { class: "doc-note-name", {actions::stem(&rel)} }
                                    }
                                }
                            }
                        }
                    }
                }
                button {
                    class: "icon-btn",
                    title: tr(lang, "doc_outside"),
                    "aria-label": tr(lang, "doc_outside"),
                    onclick: move |_| actions::open_doc_outside(state),
                    Icon { name: "external" }
                }
                button {
                    class: "icon-btn",
                    title: tr(lang, "reveal"),
                    "aria-label": tr(lang, "reveal"),
                    onclick: move |_| actions::reveal_doc(state),
                    Icon { name: "reveal" }
                }
                button {
                    class: "icon-btn",
                    title: tr(lang, "doc_close"),
                    "aria-label": tr(lang, "doc_close"),
                    onclick: move |_| actions::close_doc(state),
                    Icon { name: "close" }
                }
            }
            div { class: "doc-host", id: "doc-host" }
        }
    }
}

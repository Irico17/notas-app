use dioxus::prelude::*;

use crate::actions;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::state::{use_app, ToastKind};
use crate::ui::cls;

#[component]
pub fn Toasts() -> Element {
    let state = use_app();
    let toasts = state.toasts.read().clone();
    let lang = state.lang();
    rsx! {
        div { class: "toast-stack", role: "status", "aria-live": "polite",
            for t in toasts {
                {
                    let icon = match t.kind {
                        ToastKind::Success => "ok",
                        ToastKind::Error => "alert",
                        ToastKind::Info => "info",
                    };
                    let id = t.id;
                    rsx! {
                        div {
                            key: "{t.id}",
                            class: cls("toast", &[(t.kind == ToastKind::Success, "is-success"), (t.kind == ToastKind::Error, "is-error"), (t.sticky, "is-sticky")]),
                            role: if t.kind == ToastKind::Error { "alert" } else { "status" },
                            Icon { name: icon }
                            span { class: "toast-text", "{t.text}" }
                            for (label, action) in t.actions.clone() {
                                button {
                                    key: "{label}",
                                    class: "toast-action",
                                    onclick: move |_| actions::run_toast_action(state, id, action.clone()),
                                    "{label}"
                                }
                            }
                            button {
                                class: "toast-close",
                                title: tr(lang, "dismiss"),
                                "aria-label": tr(lang, "dismiss"),
                                onclick: move |_| actions::dismiss_toast(state, id),
                                Icon { name: "close", class: "icon-sm" }
                            }
                        }
                    }
                }
            }
        }
    }
}

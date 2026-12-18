//! Settings → Notas → Plantillas: templates folder and default template per folder.

use dioxus::prelude::*;

use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::use_app;

#[component]
pub fn TemplatesSection() -> Element {
    let state = use_app();
    let lang = state.lang();
    let s = state.settings.read().clone();
    let mut folder = use_signal(|| s.templates_folder.clone());
    let mut new_folder = use_signal(String::new);
    let mut new_tpl = use_signal(String::new);
    // Detected folder, its templates and the vault folders; reloads when the setting changes.
    let info = use_resource(move || {
        let over = state.settings.read().templates_folder.clone();
        let vault = state.vault.read().clone();
        async move {
            let vault = vault?;
            crate::actions::blocking(move || {
                let detected = vault.templates_folder("");
                let used = vault.templates_folder(&over);
                let list = used
                    .as_deref()
                    .map(|f| vault.list_templates(f))
                    .unwrap_or_default();
                (detected, list, vault.folders(3))
            })
            .await
        }
    });
    let (detected, templates, folders) = info.read().clone().flatten().unwrap_or_default();
    let hint = format!(
        "{} {}",
        tr(lang, "templates_folder_hint"),
        trf(
            lang,
            "templates_detected",
            &[detected.as_deref().unwrap_or(tr(lang, "templates_none"))]
        )
    );
    let map: Vec<(String, String)> = s
        .folder_templates
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    rsx! {
        div { class: "sheet-section", {tr(lang, "section_templates")} }
        div { class: "field",
            div { class: "field-text",
                div { class: "field-label", {tr(lang, "templates_folder")} }
                div { class: "field-hint", "{hint}" }
            }
            div { class: "field-control",
                input { class: "input", r#type: "text", list: "tpl-folders",
                    placeholder: detected.clone().unwrap_or_default(),
                    value: "{folder}",
                    oninput: move |e| folder.set(e.value()),
                    onchange: move |_| {
                        let v = folder.peek().trim().trim_matches('/').to_string();
                        state.update_settings(|s| s.templates_folder = v);
                    } }
            }
        }
        datalist { id: "tpl-folders",
            for f in folders.iter() {
                option { key: "{f}", value: "{f}" }
            }
        }
        div { class: "field-note", Icon { name: "info", class: "icon-sm" } {tr(lang, "templates_vars")} }
        div { class: "field",
            div { class: "field-text",
                div { class: "field-label", {tr(lang, "folder_templates")} }
                div { class: "field-hint", {tr(lang, "folder_templates_hint")} }
            }
        }
        div { class: "tpl-map",
            for (f, t) in map.into_iter() {
                div { class: "tpl-row", key: "{f}",
                    span { class: "tpl-folder", title: "{f}",
                        if f.is_empty() { {tr(lang, "folder_templates_whole")} } else { "{f}" }
                    }
                    span { class: "tpl-arrow", "→" }
                    span { class: "tpl-name", title: "{t}", {notas_core::template_name(&t).to_string()} }
                    button { class: "icon-btn", title: tr(lang, "fold_tpl_remove"), "aria-label": tr(lang, "fold_tpl_remove"),
                        onclick: move |_| {
                            let k = f.clone();
                            state.update_settings(|s| { s.folder_templates.remove(&k); });
                        },
                        Icon { name: "close", class: "icon-sm" }
                    }
                }
            }
            div { class: "tpl-row",
                input { class: "input", r#type: "text", list: "tpl-folders",
                    placeholder: tr(lang, "folder_templates_folder_ph"),
                    value: "{new_folder}",
                    oninput: move |e| new_folder.set(e.value()) }
                select { class: "select",
                    onchange: move |e| new_tpl.set(e.value()),
                    option { value: "", selected: new_tpl.read().is_empty(), {tr(lang, "folder_templates_pick")} }
                    for t in templates.iter() {
                        option { key: "{t}", value: "{t}", selected: *new_tpl.read() == *t, {notas_core::template_name(t).to_string()} }
                    }
                }
                button { class: "btn", disabled: new_tpl.read().is_empty(),
                    onclick: move |_| {
                        let f = notas_core::normalize_rel(new_folder.peek().trim());
                        let t = new_tpl.peek().clone();
                        if t.is_empty() { return; }
                        state.update_settings(|s| { s.folder_templates.insert(f, t); });
                        new_folder.set(String::new());
                        new_tpl.set(String::new());
                    },
                    {tr(lang, "add")}
                }
            }
        }
    }
}

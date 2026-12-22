//! Folder picker: moves a note to another folder of the vault, or chooses where the note
//! being written will be created. Typing filters; a name that doesn't exist can be created.

use dioxus::prelude::*;

use crate::actions::{self, blocking};
use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::*;
use crate::ui::cls;

/// How deep folders are listed (deeper ones can still be typed).
const DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq)]
enum Choice {
    /// An existing folder (empty: the vault itself).
    Folder(String),
    New(String),
}

/// What the picker offers for `query`: the vault root and every folder, or the ones that match
/// best first, plus creating the typed one when it doesn't exist.
fn choices(folders: &[String], query: &str) -> Vec<Choice> {
    let query = query.trim();
    if query.is_empty() {
        return std::iter::once(String::new())
            .chain(folders.iter().cloned())
            .map(Choice::Folder)
            .collect();
    }
    let labels: Vec<&str> = folders.iter().map(String::as_str).collect();
    let mut out: Vec<Choice> = notas_core::fuzzy::rank_labels(&labels, query)
        .into_iter()
        .map(|(i, _)| Choice::Folder(folders[i].clone()))
        .collect();
    if let Some(new) = notas_core::paths::clean_folder(query) {
        let exists = folders
            .iter()
            .any(|f| f.to_lowercase() == new.to_lowercase());
        if !exists {
            out.push(Choice::New(new));
        }
    }
    out
}

/// `at`: opened from the notes list for that note at (x, y); else for the open note.
#[component]
pub fn FolderMenu(at: Option<(String, f64, f64)>) -> Element {
    let state = use_app();
    let lang = state.lang();
    let mut query = use_signal(String::new);
    let mut sel = use_signal(|| None::<usize>);
    let folders = use_resource(move || async move {
        let vault = state.vault.peek().clone()?;
        blocking(move || vault.folders(DEPTH)).await
    });
    use_effect(move || {
        let _ = (sel(), folders.read().is_some());
        document::eval(
            "requestAnimationFrame(() => document.querySelector('.folder-list .is-selected')?.scrollIntoView({block: 'nearest'}))",
        );
    });

    let note = at
        .as_ref()
        .map(|a| a.0.clone())
        .or_else(|| state.selected.read().clone());
    let current = match &note {
        Some(p) => Some(notas_core::paths::parent_rel(p).to_string()),
        None => actions::compose_folder(state),
    };
    let vault_name = actions::vault_name(state);
    let list = match folders.read().as_ref() {
        Some(f) => choices(f.as_deref().unwrap_or_default(), &query.read()),
        None => Vec::new(),
    };
    // Starts on the current folder; on the best match while typing.
    let selected = sel()
        .unwrap_or_else(|| {
            list.iter()
                .position(|c| matches!((c, &current), (Choice::Folder(f), Some(cur)) if f == cur))
                .filter(|_| query.read().trim().is_empty())
                .unwrap_or(0)
        })
        .min(list.len().saturating_sub(1));
    let count = list.len();

    let choose = {
        let note = note.clone();
        move |c: Choice| {
            let (Choice::Folder(folder) | Choice::New(folder)) = c;
            match note.clone() {
                Some(p) => actions::move_note(state, p, folder),
                None => actions::set_compose_folder(state, folder),
            }
        }
    };
    let (key_list, key_choose) = (list.clone(), choose.clone());
    let style = match &at {
        Some((_, x, y)) => format!("position:fixed; left:min({x}px, calc(100vw - 316px)); top:clamp(8px, {y}px, calc(100vh - 400px));"),
        None => String::new(),
    };
    rsx! {
        div { class: cls("pop pop-wide folder-pop", &[(at.is_none(), "pop-left")]), style: "{style}",
            div { class: "pop-title", {tr(lang, if note.is_some() { "move_to" } else { "save_to_folder" })} }
            input {
                class: "input pick-input",
                r#type: "text",
                spellcheck: "false",
                role: "combobox",
                placeholder: tr(lang, "folder_search"),
                "aria-label": tr(lang, "folder_search"),
                "aria-expanded": "true",
                "aria-controls": "folder-list",
                "aria-activedescendant": if count > 0 { "folder-{selected}" },
                value: "{query}",
                oninput: move |e| {
                    query.set(e.value());
                    sel.set(None);
                },
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                onkeydown: move |e| match e.key() {
                    Key::ArrowDown if count > 0 => {
                        e.prevent_default();
                        sel.set(Some((selected + 1) % count));
                    }
                    Key::ArrowUp if count > 0 => {
                        e.prevent_default();
                        sel.set(Some((selected + count - 1) % count));
                    }
                    Key::Enter => {
                        e.prevent_default();
                        if let Some(c) = key_list.get(selected) {
                            key_choose(c.clone());
                        }
                    }
                    _ => {}
                },
            }
            div { class: "folder-list", id: "folder-list", role: "listbox", "aria-label": tr(lang, "folders"),
                for (i, c) in list.into_iter().enumerate() {
                    {
                        let choose = choose.clone();
                        let pick = c.clone();
                        let (name, inside, icon) = match &c {
                            Choice::New(f) => (trf(lang, "folder_create", &[f]), String::new(), "plus"),
                            Choice::Folder(f) if f.is_empty() => (vault_name.clone(), tr(lang, "folder_root").to_string(), "folder"),
                            Choice::Folder(f) => {
                                let (up, name) = f.rsplit_once('/').unwrap_or(("", f));
                                (name.to_string(), up.replace('/', " › "), "folder")
                            }
                        };
                        let is_current = matches!((&c, &current), (Choice::Folder(f), Some(cur)) if f == cur);
                        rsx! {
                            button {
                                key: "{i}",
                                id: "folder-{i}",
                                class: cls("pop-item", &[(i == selected, "is-selected"), (is_current, "is-active")]),
                                role: "option",
                                tabindex: "-1",
                                "aria-selected": if i == selected { "true" } else { "false" },
                                onclick: move |_| choose(pick.clone()),
                                Icon { name: icon }
                                span { class: "pop-text",
                                    span { "{name}" }
                                    if !inside.is_empty() { span { class: "pop-desc", "{inside}" } }
                                }
                                if is_current { Icon { name: "ok", class: "icon-sm" } }
                            }
                        }
                    }
                }
                if count == 0 && folders.read().is_some() {
                    div { class: "pop-empty", {tr(lang, "folder_bad_name")} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_choices() {
        let f: Vec<String> = ["00-Inbox", "10-Notas", "10-Notas/Redes"]
            .map(String::from)
            .into();
        let folder = |s: &str| Choice::Folder(s.into());
        assert_eq!(choices(&f, " ").len(), 4);
        assert_eq!(choices(&f, "")[0], folder(""));
        // Best match first, creating last.
        assert_eq!(
            choices(&f, "redes"),
            [folder("10-Notas/Redes"), Choice::New("redes".into())]
        );
        assert_eq!(choices(&f, "10-notas/redes"), [folder("10-Notas/Redes")]);
        assert_eq!(
            choices(&f, "/20-Labs//HTB/"),
            [Choice::New("20-Labs/HTB".into())]
        );
        assert_eq!(choices(&f, "../fuera"), []);
        assert_eq!(choices(&f, ".git"), []);
    }
}

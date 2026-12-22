use std::path::{Path, PathBuf};

use dioxus::prelude::*;
use notas_core::View;

use crate::actions;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::state::{use_app, SettingsTab};
use crate::sync::{self, Indicator};
use crate::ui::cls;

fn same_dir(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    n(a) == n(b)
}

/// Sync state icon of a vault entry (inline SVG, same family as the others).
#[component]
fn SyncInd(path: PathBuf) -> Element {
    let state = use_app();
    let lang = state.lang();
    let ind = sync::indicator(state, &path.to_string_lossy());
    let (icon, class, key) = match ind {
        Indicator::Off => ("cloud", "is-off", "sync_ind_off"),
        Indicator::Synced => ("cloud-check", "is-ok", "sync_ind_ok"),
        Indicator::Syncing => ("sync", "is-busy", "sync_ind_busy"),
        Indicator::Pending => ("cloud-up", "is-pending", "sync_ind_pending"),
        Indicator::Error => ("cloud-alert", "is-error", "sync_ind_error"),
    };
    let label = tr(lang, key);
    rsx! {
        button {
            class: "sync-ind {class}",
            title: "{label}",
            "aria-label": "{label}",
            onclick: move |_| sync::open_for_vault(state, path.clone()),
            Icon { name: icon, class: "icon-sm" }
        }
    }
}

#[component]
pub fn Sidebar() -> Element {
    let state = use_app();
    let lang = state.lang();
    let vaults = state.vaults.read().clone();
    let current: Option<PathBuf> = state.vault.read().as_ref().map(|v| v.root.clone());
    let counts = (state.counts)();
    let view = (state.view)();
    let own = notas_core::default_notes_dir();
    let is_current = |p: &Path| current.as_deref().is_some_and(|c| same_dir(c, p));
    let own_active = is_current(&own);
    let custom = current
        .clone()
        .filter(|c| !same_dir(c, &own) && !vaults.iter().any(|v| same_dir(Path::new(&v.path), c)));
    let count_label = |n: usize| if n > 0 { n.to_string() } else { String::new() };
    // Synced folders that are not listed otherwise (cloned as plain folders, for example).
    let synced: Vec<PathBuf> = state
        .settings
        .read()
        .sync
        .iter()
        .map(|t| PathBuf::from(&t.folder))
        .filter(|p| {
            !same_dir(p, &own)
                && !current.as_deref().is_some_and(|c| same_dir(c, p))
                && !vaults
                    .iter()
                    .any(|v| sync::within(&p.to_string_lossy(), &v.path))
                && !sync::within(&p.to_string_lossy(), &own.to_string_lossy())
        })
        .collect();

    let view_item = move |v: View, icon: &'static str, key: &'static str, n: usize| {
        rsx! {
            button {
                class: cls("side-item", &[(view == v, "is-active")]),
                "aria-current": if view == v { "true" },
                onclick: move |_| actions::set_view(state, v),
                Icon { name: icon }
                span { class: "side-label", {tr(lang, key)} }
                span { class: "side-count", {count_label(n)} }
            }
        }
    };

    rsx! {
        aside { class: "side", "aria-label": tr(lang, "sidebar"),
            div { class: "side-title", {tr(lang, "vaults")} }
            for v in vaults.iter().cloned() {
                {
                    let active = is_current(Path::new(&v.path));
                    let path = PathBuf::from(&v.path);
                    let p2 = path.clone();
                    rsx! {
                        div { key: "{v.path}", class: "side-row",
                        button {
                            class: cls("side-item", &[(active, "is-active")]),
                            "aria-current": if active { "true" },
                            title: "{v.path}",
                            onclick: move |_| actions::open_vault(state, path.clone()),
                            oncontextmenu: move |e| { e.prevent_default(); sync::open_for_vault(state, p2.clone()); },
                            span { class: "vault-dot", Icon { name: "folder" } }
                            span { class: "side-label", "{v.name}" }
                            if active { span { class: "side-count", {count_label(counts.all)} } }
                        }
                        SyncInd { path: PathBuf::from(&v.path) }
                        }
                    }
                }
            }
            if let Some(c) = custom {
                {
                    let c2 = c.clone();
                    rsx! {
                        div { class: "side-row",
                        button {
                            class: "side-item is-active",
                            "aria-current": "true",
                            title: "{c.display()}",
                            oncontextmenu: move |e| { e.prevent_default(); sync::open_for_vault(state, c2.clone()); },
                            span { class: "vault-dot", Icon { name: "folder" } }
                            span { class: "side-label", {c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()} }
                            span { class: "side-count", {count_label(counts.all)} }
                        }
                        SyncInd { path: c.clone() }
                        }
                    }
                }
            }
            for p in synced {
                {
                    let (p1, p2) = (p.clone(), p.clone());
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                    rsx! {
                        div { key: "{p.display()}", class: "side-row",
                        button {
                            class: "side-item",
                            title: "{p.display()}",
                            onclick: move |_| actions::open_vault(state, p1.clone()),
                            oncontextmenu: move |e| { e.prevent_default(); sync::open_for_vault(state, p2.clone()); },
                            span { class: "vault-dot", Icon { name: "folder" } }
                            span { class: "side-label", "{name}" }
                        }
                        SyncInd { path: p.clone() }
                        }
                    }
                }
            }
            div { class: "side-row",
            button {
                class: cls("side-item", &[(own_active, "is-active")]),
                "aria-current": if own_active { "true" },
                title: "{own.display()}",
                onclick: move |_| actions::open_vault(state, notas_core::default_notes_dir()),
                oncontextmenu: move |e| { e.prevent_default(); sync::open_for_vault(state, notas_core::default_notes_dir()); },
                span { class: "vault-dot", Icon { name: "notes" } }
                span { class: "side-label", {tr(lang, "own_folder")} }
                if own_active { span { class: "side-count", {count_label(counts.all)} } }
            }
            SyncInd { path: own.clone() }
            }
            button {
                class: "side-item side-item-muted",
                onclick: move |_| actions::choose_folder(state),
                span { class: "vault-dot", Icon { name: "folder-plus" } }
                span { class: "side-label", {tr(lang, "choose_folder")} }
            }
            button {
                class: "side-item side-item-muted",
                onclick: move |_| sync::open_clone(state),
                span { class: "vault-dot", Icon { name: "cloud-down" } }
                span { class: "side-label", {tr(lang, "clone_side")} }
            }
            div { class: "side-title", {tr(lang, "views")} }
            {view_item(View::All, "notes", "view_all", counts.all)}
            {view_item(View::Inbox, "inbox", "view_inbox", counts.inbox)}
            {view_item(View::Daily, "cal", "view_daily", counts.daily)}
            {view_item(View::Pinned, "pin", "view_pinned", counts.pinned)}
            button {
                class: "side-item",
                title: tr(lang, "review_hint"),
                onclick: move |_| {
                    let mut o = state.side_open;
                    o.set(false);
                    crate::review::open(state);
                },
                Icon { name: "cards" }
                span { class: "side-label", {tr(lang, "review")} }
            }
            div { class: "side-spacer" }
            button {
                class: "side-item",
                onclick: move |_| {
                    let mut s = state.settings_open;
                    s.set(Some(SettingsTab::General));
                    let mut o = state.side_open;
                    o.set(false);
                },
                Icon { name: "gear" }
                span { class: "side-label", {tr(lang, "settings")} }
            }
        }
    }
}

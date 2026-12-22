//! "Clonar desde GitHub" sheet: bring a repository of notes to this computer, as a plain
//! notes folder or as an Obsidian vault, and keep it synced.

use std::path::Path;

use dioxus::prelude::*;
use notas_sync::{ClonePhase, ErrorKind};

use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::*;
use crate::sync;
use crate::system;
use crate::ui::cls;
use crate::ui::sync_sheet::AccountNote;

const GH_CLI_URL: &str = "https://cli.github.com";
const GIT_URL: &str = "https://git-scm.com/downloads";
const OBSIDIAN_URL: &str = "https://obsidian.md/download";

fn phase_key(p: ClonePhase) -> &'static str {
    match p {
        ClonePhase::Preparing => "clone_phase_prepare",
        ClonePhase::Receiving => "clone_phase_receive",
        ClonePhase::Resolving => "clone_phase_resolve",
        ClonePhase::CheckingOut => "clone_phase_checkout",
    }
}

#[component]
pub fn CloneSheetView() -> Element {
    let state = use_app();
    let lang = state.lang();
    let Some(c) = state.clone_sheet.read().clone() else {
        return rsx! {};
    };
    let account = state.sync_account.read().clone();
    let git_missing = account.as_ref().is_some_and(|a| !a.git);
    let can_list = account.as_ref().is_some_and(|a| a.gh || a.token);
    let obs = c.obsidian;
    let obs_installed = obs.is_some_and(|o| o.installed);
    let running = c.running;
    let name_ok = notas_sync::valid_folder_name(&c.name);
    let can_clone = !running
        && !git_missing
        && !c.remote.trim().is_empty()
        && name_ok
        && !c.parent.trim().is_empty();
    let dest = Path::new(c.parent.trim())
        .join(c.name.trim())
        .to_string_lossy()
        .into_owned();
    let close = move |_| sync::close_clone(state);
    let progress_text = match c.progress {
        Some((p, pct)) if pct > 0 => trf(
            lang,
            "clone_progress_pct",
            &[tr(lang, phase_key(p)), &pct.to_string()],
        ),
        Some((p, _)) => tr(lang, phase_key(p)).to_string(),
        None => tr(lang, "clone_phase_connect").to_string(),
    };

    rsx! {
        div {
            class: "sheet-backdrop",
            onclick: close,
            div {
                class: "sheet sync-sheet clone-sheet",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr(lang, "clone_title"),
                onclick: move |e| e.stop_propagation(),
                div { class: "sheet-head",
                    Icon { name: "cloud-down", class: "sheet-head-icon" }
                    h2 { class: "sheet-title", {tr(lang, "clone_title")} }
                    button { class: "icon-btn", "aria-label": tr(lang, "close"), disabled: running, onclick: close, Icon { name: "close" } }
                }
                div { class: "sync-body",
                    p { class: "clone-intro", {tr(lang, "clone_intro")} }
                    if git_missing {
                        div { class: "field-note is-error", Icon { name: "alert", class: "icon-sm" }
                            span { {tr(lang, "sync_git_missing")} }
                            button { class: "btn btn-sm", onclick: |_| system::open_url(GIT_URL), {tr(lang, "sync_install_git")} }
                        }
                    }
                    AccountNote {}

                    div { class: "sheet-section", {tr(lang, "clone_repo")} }
                    div { class: "field",
                        div { class: "field-text",
                            div { class: "field-label", {tr(lang, "sync_remote")} }
                            div { class: "field-hint", {tr(lang, "clone_remote_hint")} }
                        }
                        div { class: "field-control",
                            input { class: "input clone-input", r#type: "text", spellcheck: "false", value: "{c.remote}",
                                disabled: running,
                                placeholder: "usuario/notas", "aria-label": tr(lang, "sync_remote"),
                                oninput: move |e| sync::set_clone_remote(state, e.value()) }
                        }
                    }
                    if can_list && !running {
                        match c.repos.clone() {
                            None => rsx! {
                                button { class: "btn btn-ghost sync-list-btn", onclick: move |_| sync::clone_load_repos(state),
                                    Icon { name: "repo", class: "icon-sm" }
                                    {tr(lang, "sync_list_repos")}
                                }
                            },
                            Some(Err(e)) => rsx! { div { class: "field-hint is-error", "{e}" } },
                            Some(Ok(repos)) => {
                                let q = notas_core::fold(c.filter.trim());
                                let shown: Vec<notas_sync::RemoteRepo> = repos.into_iter().filter(|r| q.is_empty() || notas_core::fold(&r.name_with_owner).contains(&q)).collect();
                                let current = c.remote.trim().to_string();
                                rsx! {
                                    div { class: "repo-picker",
                                        input { class: "input repo-filter", r#type: "search", value: "{c.filter}", placeholder: tr(lang, "sync_filter"),
                                            "aria-label": tr(lang, "sync_filter"),
                                            oninput: move |e| sync::edit_clone(state, |c| c.filter = e.value()) }
                                        div { class: "repo-list", role: "listbox", "aria-label": tr(lang, "clone_repo"),
                                            if shown.is_empty() {
                                                div { class: "pop-empty", {tr(lang, "sync_no_repos")} }
                                            }
                                            for r in shown {
                                                {
                                                    let n = r.name_with_owner.clone();
                                                    let active = current == n;
                                                    let icon: &'static str = if r.private { "lock" } else { "repo" };
                                                    rsx! {
                                                        button {
                                                            key: "{r.name_with_owner}",
                                                            class: cls("repo-item", &[(active, "is-active")]),
                                                            role: "option",
                                                            "aria-selected": if active { "true" } else { "false" },
                                                            onclick: move |_| sync::set_clone_remote(state, n.clone()),
                                                            Icon { name: icon, class: "icon-sm" }
                                                            span { class: "repo-name", "{r.name_with_owner}" }
                                                            span { class: "repo-vis", {tr(lang, if r.private { "sync_private_short" } else { "sync_public_short" })} }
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

                    div { class: "sheet-section", {tr(lang, "clone_dest")} }
                    div { class: "field",
                        div { class: "field-text",
                            div { class: "field-label", {tr(lang, "clone_parent")} }
                            div { class: "field-hint", {tr(lang, "clone_parent_hint")} }
                        }
                        div { class: "field-control",
                            input { class: "input clone-input", r#type: "text", spellcheck: "false", value: "{c.parent}",
                                disabled: running, "aria-label": tr(lang, "clone_parent"),
                                oninput: move |e| sync::edit_clone(state, |c| { c.parent = e.value(); c.error = None; }) }
                            button { class: "btn", disabled: running, onclick: move |_| sync::clone_pick_parent(state),
                                Icon { name: "folder", class: "icon-sm" }
                                {tr(lang, "choose")}
                            }
                        }
                    }
                    div { class: "field",
                        div { class: "field-text",
                            div { class: "field-label", {tr(lang, "clone_name")} }
                            if name_ok || c.name.is_empty() {
                                div { class: "field-hint sync-path", title: "{dest}", "{dest}" }
                            } else {
                                div { class: "field-hint is-error", {tr(lang, "clone_name_bad")} }
                            }
                        }
                        div { class: "field-control",
                            input { class: "input clone-input", r#type: "text", spellcheck: "false", value: "{c.name}",
                                disabled: running, "aria-label": tr(lang, "clone_name"),
                                oninput: move |e| sync::edit_clone(state, |c| { c.name = e.value(); c.name_edited = true; c.error = None; }) }
                        }
                    }

                    div { class: "sheet-section", {tr(lang, "clone_use_as")} }
                    div { class: "use-as", role: "radiogroup", "aria-label": tr(lang, "clone_use_as"),
                        button {
                            class: cls("use-card", &[(!c.as_obsidian, "is-active")]),
                            role: "radio",
                            "aria-checked": if !c.as_obsidian { "true" } else { "false" },
                            disabled: running,
                            onclick: move |_| sync::edit_clone(state, |c| c.as_obsidian = false),
                            span { class: "use-card-head", Icon { name: "notes", class: "icon-sm" } {tr(lang, "clone_as_folder")} }
                            span { class: "use-card-hint", {tr(lang, "clone_as_folder_hint")} }
                        }
                        button {
                            class: cls("use-card", &[(c.as_obsidian, "is-active")]),
                            role: "radio",
                            "aria-checked": if c.as_obsidian { "true" } else { "false" },
                            disabled: running || !obs_installed,
                            title: if obs.is_some() && !obs_installed { tr(lang, "clone_obsidian_missing") } else { "" },
                            onclick: move |_| sync::edit_clone(state, |c| c.as_obsidian = true),
                            span { class: "use-card-head", Icon { name: "vault", class: "icon-sm" } {tr(lang, "clone_as_obsidian")} }
                            span { class: "use-card-hint", {tr(lang, "clone_as_obsidian_hint")} }
                        }
                    }
                    if obs.is_some() && !obs_installed {
                        div { class: "field-note", Icon { name: "info", class: "icon-sm" }
                            span { {tr(lang, "clone_obsidian_missing")} }
                            button { class: "btn btn-sm", onclick: |_| system::open_url(OBSIDIAN_URL), {tr(lang, "clone_get_obsidian")} }
                        }
                    }
                    if c.as_obsidian && obs_installed {
                        div { class: "field",
                            div { class: "field-text",
                                div { class: "field-label", {tr(lang, "clone_open_obsidian")} }
                                div { class: "field-hint", {tr(lang, "clone_open_obsidian_hint")} }
                            }
                            div { class: "field-control",
                                input { r#type: "checkbox", class: "switch", checked: c.open_obsidian, disabled: running,
                                    "aria-label": tr(lang, "clone_open_obsidian"),
                                    onchange: move |e| sync::edit_clone(state, |c| c.open_obsidian = e.checked()) }
                            }
                        }
                        if obs.is_some_and(|o| o.running) {
                            div { class: "field-note", Icon { name: "info", class: "icon-sm" }
                                span { {tr(lang, "clone_obsidian_running")} }
                            }
                        }
                    }

                    div { class: "sheet-section", {tr(lang, "clone_after")} }
                    div { class: "field",
                        div { class: "field-text",
                            div { class: "field-label", {tr(lang, "clone_auto")} }
                            div { class: "field-hint", {tr(lang, "clone_auto_hint")} }
                        }
                        div { class: "field-control",
                            select { class: "select", value: "{c.interval}", disabled: running, "aria-label": tr(lang, "clone_auto"),
                                onchange: move |e| {
                                    let v: u32 = e.value().parse().unwrap_or(0);
                                    sync::edit_clone(state, |c| c.interval = v);
                                },
                                for (v, k) in [(0u32, "sync_manual"), (5, "sync_5"), (15, "sync_15"), (30, "sync_30"), (60, "sync_60")] {
                                    option { key: "{v}", value: "{v}", selected: c.interval == v, {tr(lang, k)} }
                                }
                            }
                        }
                    }
                    div { class: "field",
                        div { class: "field-text",
                            div { class: "field-label", {tr(lang, "clone_open_here")} }
                            div { class: "field-hint", {tr(lang, "clone_open_here_hint")} }
                        }
                        div { class: "field-control",
                            input { r#type: "checkbox", class: "switch", checked: c.open_here, disabled: running,
                                "aria-label": tr(lang, "clone_open_here"),
                                onchange: move |e| sync::edit_clone(state, |c| c.open_here = e.checked()) }
                        }
                    }

                    if let Some((kind, text)) = c.error.clone() {
                        div { class: "field-note is-error", role: "alert", Icon { name: "alert", class: "icon-sm" }
                            span { "{text}" }
                            match kind {
                                ErrorKind::GitMissing => rsx! {
                                    button { class: "btn btn-sm", onclick: |_| system::open_url(GIT_URL), {tr(lang, "sync_install_git")} }
                                },
                                ErrorKind::Auth | ErrorKind::RepoNotFound | ErrorKind::GhMissing => rsx! {
                                    button { class: "btn btn-sm", onclick: |_| system::open_url(GH_CLI_URL), {tr(lang, "sync_get_gh")} }
                                },
                                _ => rsx! {},
                            }
                        }
                        if matches!(kind, ErrorKind::Auth | ErrorKind::RepoNotFound) {
                            div { class: "field-hint clone-guide", {tr(lang, "clone_auth_guide")} }
                        }
                    }

                    div { class: "sync-actions",
                        if running {
                            div { class: "sync-inline clone-progress", role: "status", "aria-live": "polite",
                                span { class: "spinner" }
                                span { "{progress_text}" }
                            }
                            button { class: "btn", onclick: move |_| sync::cancel_clone(), {tr(lang, "cancel")} }
                        } else {
                            button { class: "btn btn-primary", disabled: !can_clone,
                                onclick: move |_| sync::start_clone(state),
                                Icon { name: "cloud-down", class: "icon-sm" }
                                {tr(lang, "clone_btn")}
                            }
                            button { class: "btn btn-ghost", onclick: close, {tr(lang, "cancel")} }
                        }
                    }
                    div { class: "field-note", Icon { name: "info", class: "icon-sm" } span { {tr(lang, "clone_privacy")} } }
                }
            }
        }
    }
}

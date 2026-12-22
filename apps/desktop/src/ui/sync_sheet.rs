//! "Sincronizar con GitHub" sheet: status of a folder and create / connect / sync / disconnect.

use dioxus::prelude::*;
use notas_sync::ErrorKind;

use crate::i18n::{tr, trf};
use crate::icons::Icon;
use crate::state::*;
use crate::sync;
use crate::system;
use crate::ui::cls;

const GH_CLI_URL: &str = "https://cli.github.com";
const TOKEN_URL: &str = "https://github.com/settings/personal-access-tokens/new";

#[component]
fn Row(label: String, children: Element) -> Element {
    rsx! {
        div { class: "sync-row",
            span { class: "sync-row-label", "{label}" }
            span { class: "sync-row-value", {children} }
        }
    }
}

#[component]
pub fn SyncSheetView() -> Element {
    let state = use_app();
    let lang = state.lang();
    // Repository name typed for a folder (else the folder's suggested name).
    let mut name_edit = use_signal(|| None::<(std::path::PathBuf, String)>);
    let mut private = use_signal(|| true);
    let mut desc = use_signal(String::new);
    let mut remote = use_signal(String::new);
    let mut filter = use_signal(String::new);
    let Some(sheet) = state.sync_sheet.read().clone() else {
        return rsx! {};
    };
    let close = move |_| sync::close_sheet(state);
    let folder_s = sheet.folder.to_string_lossy().into_owned();
    let settings = state.settings.read().clone();
    let target = settings.sync_target(&folder_s).cloned();
    let fs = target
        .as_ref()
        .and_then(|t| state.sync.read().get(&t.folder).cloned())
        .unwrap_or_default();
    let account = state.sync_account.read().clone();
    let st = sheet.status.clone();
    let busy = sheet.busy;
    let loading = busy == Some(SheetBusy::Status) && st.is_none();
    let connected = st.as_ref().is_some_and(|s| s.connected());
    let nested = st.as_ref().and_then(|s| s.nested_in.clone());
    let running = fs.running;

    let name = match &*name_edit.read() {
        Some((f, n)) if *f == sheet.folder => n.clone(),
        _ => notas_sync::suggest_repo_name(&sheet.folder),
    };
    let folder_for_input = sheet.folder.clone();

    let name_ok = notas_sync::valid_repo_name(name.trim());
    let name_create = name.trim().to_string();
    let can_create = account.as_ref().is_some_and(|a| a.git && (a.gh || a.token));
    let can_list = account.as_ref().is_some_and(|a| a.gh || a.token);
    let any_busy = busy.is_some_and(|b| b != SheetBusy::Status) || running;

    let interval = target.as_ref().map_or(15, |t| t.interval_min);
    let on_start = target.as_ref().is_none_or(|t| t.sync_on_start);
    let error = sheet.error.clone().or(fs.error.clone());

    rsx! {
        div {
            class: "sheet-backdrop",
            onclick: close,
            div {
                class: "sheet sync-sheet",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr(lang, "sync_title"),
                onclick: move |e| e.stop_propagation(),
                div { class: "sheet-head",
                    Icon { name: "cloud", class: "sheet-head-icon" }
                    h2 { class: "sheet-title", {tr(lang, "sync_title")} }
                    button { class: "icon-btn", "aria-label": tr(lang, "close"), onclick: close, Icon { name: "close" } }
                }
                div { class: "sync-body",
                    div { class: "field",
                        div { class: "field-text",
                            div { class: "field-label", {tr(lang, "sync_folder")} }
                            div { class: "field-hint sync-path", title: "{folder_s}", "{folder_s}" }
                        }
                        div { class: "field-control",
                            button { class: "btn", disabled: any_busy, onclick: move |_| sync::pick_subfolder(state),
                                Icon { name: "folder", class: "icon-sm" }
                                {tr(lang, "sync_pick_sub")}
                            }
                        }
                    }

                    if account.as_ref().is_some_and(|a| !a.git) {
                        div { class: "field-note is-error", Icon { name: "alert", class: "icon-sm" }
                            span { {tr(lang, "sync_git_missing")} }
                            button { class: "btn btn-sm", onclick: |_| system::open_url("https://git-scm.com/downloads"), {tr(lang, "sync_install_git")} }
                        }
                    }
                    if let Some(root) = nested.clone() {
                        div { class: "field-note is-error", Icon { name: "alert", class: "icon-sm" }
                            span { {notas_sync::Error::new(ErrorKind::Nested(root), "").message(lang)} }
                        }
                    }
                    if let Some((kind, text)) = error.clone() {
                        div { class: "field-note is-error", role: "alert", Icon { name: "alert", class: "icon-sm" }
                            span { "{text}" }
                            if kind == ErrorKind::GhMissing {
                                button { class: "btn btn-sm", onclick: |_| system::open_url(GH_CLI_URL), {tr(lang, "sync_get_gh")} }
                            }
                        }
                    }

                    if loading {
                        div { class: "sync-loading", span { class: "spinner" } {tr(lang, "sync_reading")} }
                    } else if connected {
                        {
                            let s = st.clone().unwrap_or_default();
                            let remote_label = s.web_url.clone().or(s.remote_url.clone()).unwrap_or_default();
                            let web = s.web_url.clone();
                            let changes = if s.ahead == 0 && s.behind == 0 && s.dirty_files == 0 {
                                tr(lang, "sync_up_to_date").to_string()
                            } else {
                                let mut parts = Vec::new();
                                if s.dirty_files > 0 { parts.push(trf(lang, "sync_dirty", &[&s.dirty_files.to_string()])); }
                                if s.ahead > 0 { parts.push(trf(lang, "sync_ahead", &[&s.ahead.to_string()])); }
                                if s.behind > 0 { parts.push(trf(lang, "sync_behind", &[&s.behind.to_string()])); }
                                parts.join(" · ")
                            };
                            let last = s.last_sync.or(target.as_ref().map(|t| t.last_sync_ms).filter(|m| *m > 0));
                            rsx! {
                                div { class: "sheet-section", {tr(lang, "sync_status")} }
                                div { class: "sync-rows",
                                    Row { label: tr(lang, "sync_repo").to_string(),
                                        if let Some(url) = web {
                                            button { class: "link-btn", title: "{url}", onclick: move |_| system::open_url(&url),
                                                Icon { name: "repo", class: "icon-sm" }
                                                span { "{remote_label}" }
                                            }
                                        } else {
                                            span { class: "sync-mono", "{remote_label}" }
                                        }
                                    }
                                    Row { label: tr(lang, "sync_branch").to_string(),
                                        span { class: "sync-mono", {s.branch.clone().unwrap_or_else(|| "—".into())} }
                                    }
                                    Row { label: tr(lang, "sync_changes").to_string(), "{changes}" }
                                    Row { label: tr(lang, "sync_last").to_string(),
                                        if running {
                                            span { class: "sync-inline", span { class: "spinner" } {tr(lang, "sync_running")} }
                                        } else if let Some(ms) = last {
                                            {sync::when(lang, ms)}
                                        } else {
                                            {tr(lang, "sync_never")}
                                        }
                                    }
                                    if let Some((app, id)) = sheet.obsidian.clone().filter(|(a, id)| a.installed || id.is_some()) {
                                        Row { label: tr(lang, "obsidian_label").to_string(),
                                            span { class: "sync-inline sync-obsidian",
                                                span { {tr(lang, if id.is_some() { "obsidian_is_vault" } else { "obsidian_not_vault" })} }
                                                if app.installed {
                                                    button { class: "btn btn-sm", onclick: move |_| sync::sheet_obsidian(state),
                                                        Icon { name: "vault", class: "icon-sm" }
                                                        {tr(lang, if id.is_some() { "obsidian_open" } else { "obsidian_register" })}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if !fs.conflicts.is_empty() {
                                        Row { label: tr(lang, "sync_conflict_label").to_string(),
                                            span { class: "sync-conflicts", {fs.conflicts.join(", ")} }
                                        }
                                    }
                                }
                                div { class: "sync-actions",
                                    button { class: "btn btn-primary", disabled: any_busy || nested.is_some(),
                                        onclick: move |_| sync::sync_sheet_folder(state),
                                        if running { span { class: "spinner spinner-on-accent" } } else { Icon { name: "sync", class: "icon-sm" } }
                                        {tr(lang, "sync_now")}
                                    }
                                }
                                div { class: "sheet-section", {tr(lang, "sync_auto")} }
                                div { class: "field",
                                    div { class: "field-text",
                                        div { class: "field-label", {tr(lang, "sync_interval")} }
                                        div { class: "field-hint", {tr(lang, "sync_interval_hint")} }
                                    }
                                    div { class: "field-control",
                                        select { class: "select", value: "{interval}", "aria-label": tr(lang, "sync_interval"),
                                            onchange: move |e| {
                                                let v: u32 = e.value().parse().unwrap_or(0);
                                                let f = folder_s_for(state);
                                                state.update_settings(|s| s.upsert_sync_target(&f, |t| t.interval_min = v));
                                            },
                                            for (v, k) in [(0u32, "sync_manual"), (5, "sync_5"), (15, "sync_15"), (30, "sync_30"), (60, "sync_60")] {
                                                option { key: "{v}", value: "{v}", selected: interval == v, {tr(lang, k)} }
                                            }
                                        }
                                    }
                                }
                                div { class: "field",
                                    div { class: "field-text",
                                        div { class: "field-label", {tr(lang, "sync_on_start")} }
                                        div { class: "field-hint", {tr(lang, "sync_on_start_hint")} }
                                    }
                                    div { class: "field-control",
                                        input { r#type: "checkbox", class: "switch", checked: on_start, "aria-label": tr(lang, "sync_on_start"),
                                            onchange: move |e| {
                                                let v = e.checked();
                                                let f = folder_s_for(state);
                                                state.update_settings(|s| s.upsert_sync_target(&f, |t| t.sync_on_start = v));
                                            } }
                                    }
                                }
                                if target.is_some() {
                                    div { class: "field",
                                        div { class: "field-text",
                                            div { class: "field-label", {tr(lang, "sync_disconnect")} }
                                            div { class: "field-hint", {tr(lang, "sync_disconnect_hint")} }
                                        }
                                        div { class: "field-control",
                                            button { class: "btn btn-danger", disabled: any_busy, onclick: move |_| sync::disconnect(state),
                                                {tr(lang, "sync_disconnect")}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if nested.is_none() {
                        AccountNote {}
                        div { class: "sheet-section", {tr(lang, "sync_create")} }
                        div { class: "field",
                            div { class: "field-text",
                                div { class: "field-label", {tr(lang, "sync_repo_name")} }
                                div { class: cls("field-hint", &[(!name_ok, "is-error")]),
                                    {tr(lang, if name_ok { "sync_repo_name_hint" } else { "sync_repo_name_bad" })}
                                }
                            }
                            div { class: "field-control",
                                input { class: "input", r#type: "text", spellcheck: "false", value: "{name}",
                                    "aria-label": tr(lang, "sync_repo_name"),
                                    oninput: move |e| name_edit.set(Some((folder_for_input.clone(), e.value()))) }
                            }
                        }
                        div { class: "field",
                            div { class: "field-text",
                                div { class: "field-label", {tr(lang, "sync_private")} }
                                div { class: "field-hint", {tr(lang, if private() { "sync_private_hint" } else { "sync_public_hint" })} }
                            }
                            div { class: "field-control",
                                input { r#type: "checkbox", class: "switch", checked: private(), "aria-label": tr(lang, "sync_private"),
                                    onchange: move |e| private.set(e.checked()) }
                            }
                        }
                        div { class: "field",
                            div { class: "field-text",
                                div { class: "field-label", {tr(lang, "sync_description")} }
                            }
                            div { class: "field-control",
                                input { class: "input", r#type: "text", value: "{desc}", placeholder: tr(lang, "sync_optional"),
                                    "aria-label": tr(lang, "sync_description"),
                                    oninput: move |e| desc.set(e.value()) }
                            }
                        }
                        div { class: "sync-actions",
                            button { class: "btn btn-primary", disabled: any_busy || !name_ok || !can_create,
                                onclick: move |_| sync::create_repo(state, name_create.clone(), *private.peek(), desc.peek().clone()),
                                if busy == Some(SheetBusy::Create) { span { class: "spinner spinner-on-accent" } } else { Icon { name: "cloud-up", class: "icon-sm" } }
                                {tr(lang, if busy == Some(SheetBusy::Create) { "sync_creating" } else { "sync_create_btn" })}
                            }
                        }

                        div { class: "sheet-section", {tr(lang, "sync_connect")} }
                        div { class: "field",
                            div { class: "field-text",
                                div { class: "field-label", {tr(lang, "sync_remote")} }
                                div { class: "field-hint", {tr(lang, "sync_remote_hint")} }
                            }
                            div { class: "field-control",
                                input { class: "input sync-remote-input", r#type: "text", spellcheck: "false", value: "{remote}",
                                    placeholder: "usuario/notas", "aria-label": tr(lang, "sync_remote"),
                                    oninput: move |e| remote.set(e.value()),
                                    onkeydown: move |e| if e.key() == Key::Enter && !remote.peek().trim().is_empty() {
                                        sync::connect_repo(state, remote.peek().trim().to_string());
                                    } }
                                button { class: "btn", disabled: any_busy || remote.read().trim().is_empty() || account.as_ref().is_some_and(|a| !a.git),
                                    onclick: move |_| sync::connect_repo(state, remote.peek().trim().to_string()),
                                    if busy == Some(SheetBusy::Connect) { span { class: "spinner" } }
                                    {tr(lang, if busy == Some(SheetBusy::Connect) { "sync_connecting" } else { "sync_connect_btn" })}
                                }
                            }
                        }
                        if can_list {
                            match sheet.repos.clone() {
                                None => rsx! {
                                    button { class: "btn btn-ghost sync-list-btn", onclick: move |_| sync::load_repos(state),
                                        Icon { name: "repo", class: "icon-sm" }
                                        {tr(lang, "sync_list_repos")}
                                    }
                                },
                                Some(Err(e)) => rsx! { div { class: "field-hint is-error", "{e}" } },
                                Some(Ok(repos)) => {
                                    let q = notas_core::fold(filter.read().trim());
                                    let shown: Vec<notas_sync::RemoteRepo> = repos.into_iter().filter(|r| q.is_empty() || notas_core::fold(&r.name_with_owner).contains(&q)).collect();
                                    rsx! {
                                        div { class: "repo-picker",
                                            input { class: "input repo-filter", r#type: "search", value: "{filter}", placeholder: tr(lang, "sync_filter"),
                                                "aria-label": tr(lang, "sync_filter"),
                                                oninput: move |e| filter.set(e.value()) }
                                            div { class: "repo-list", role: "listbox",
                                                if shown.is_empty() {
                                                    div { class: "pop-empty", {tr(lang, "sync_no_repos")} }
                                                }
                                                for r in shown {
                                                    RepoItem { key: "{r.name_with_owner}", repo: r.clone(), active: *remote.read().trim() == *r.name_with_owner, remote }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "field-note", Icon { name: "info", class: "icon-sm" } span { {tr(lang, "sync_privacy")} } }
                    }
                }
            }
        }
    }
}

#[component]
fn RepoItem(repo: notas_sync::RemoteRepo, active: bool, remote: Signal<String>) -> Element {
    let state = use_app();
    let lang = state.lang();
    let n = repo.name_with_owner.clone();
    let mut remote = remote;
    let icon: &'static str = if repo.private { "lock" } else { "repo" };
    rsx! {
        button {
            class: cls("repo-item", &[(active, "is-active")]),
            role: "option",
            "aria-selected": if active { "true" } else { "false" },
            onclick: move |_| remote.set(n.clone()),
            Icon { name: icon, class: "icon-sm" }
            span { class: "repo-name", "{repo.name_with_owner}" }
            span { class: "repo-vis", {tr(lang, if repo.private { "sync_private_short" } else { "sync_public_short" })} }
        }
    }
}

/// The folder of the open sheet, as a settings key (the existing target's spelling if any).
fn folder_s_for(state: AppState) -> String {
    let f = state
        .sync_sheet
        .peek()
        .as_ref()
        .map(|s| s.folder.to_string_lossy().into_owned())
        .unwrap_or_default();
    state
        .settings
        .peek()
        .sync_target(&f)
        .map(|t| t.folder.clone())
        .unwrap_or(f)
}

/// Which GitHub account will be used, or what to install.
#[component]
pub fn AccountNote() -> Element {
    let state = use_app();
    let lang = state.lang();
    let account = state.sync_account.read().clone();
    let Some(a) = account else {
        return rsx! {
            div { class: "sync-loading", span { class: "spinner" } {tr(lang, "sync_checking_account")} }
        };
    };
    if a.gh {
        let user = a.gh_user.clone().unwrap_or_else(|| "GitHub".into());
        rsx! {
            div { class: "field-note", Icon { name: "ok", class: "icon-sm" }
                span { {trf(lang, "sync_account_gh", &[&user])} }
            }
        }
    } else if a.token {
        rsx! {
            div { class: "field-note", Icon { name: "key", class: "icon-sm" }
                span { {tr(lang, "sync_account_token")} }
            }
        }
    } else {
        rsx! {
            div { class: "field-note", Icon { name: "info", class: "icon-sm" }
                span { {tr(lang, "sync_account_none")} }
                button { class: "btn btn-sm", onclick: |_| system::open_url(GH_CLI_URL), {tr(lang, "sync_get_gh")} }
                button { class: "btn btn-sm btn-ghost", onclick: move |_| {
                    sync::close_sheet(state);
                    let mut c = state.clone_sheet;
                    if c.peek().as_ref().is_some_and(|c| !c.running) {
                        c.set(None);
                    }
                    let mut s = state.settings_open;
                    s.set(Some(SettingsTab::Sync));
                }, {tr(lang, "sync_use_token")} }
            }
        }
    }
}

/// Link to create a fine-grained token.
pub fn token_url() -> &'static str {
    TOKEN_URL
}

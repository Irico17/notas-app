use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::tao::window::Theme as TaoTheme;
use dioxus::desktop::wry::http::Response;
use dioxus::desktop::{use_asset_handler, use_tray_menu_event_handler, use_wry_event_handler};
use dioxus::prelude::*;
use notas_core::View;

use crate::actions;
use crate::bus;
use crate::editor::EdCmd;
use crate::i18n::{tr, trf};
use crate::state::*;
use crate::system;
use crate::tray;
use crate::ui::clone_sheet::CloneSheetView;
use crate::ui::cls;
use crate::ui::editor_pane::EditorPane;
use crate::ui::history_sheet::HistorySheetView;
use crate::ui::list::{ItemMenu, NoteList};
use crate::ui::palette::PaletteView;
use crate::ui::settings::SettingsSheet;
use crate::ui::sidebar::Sidebar;
use crate::ui::sync_sheet::SyncSheetView;
use crate::ui::toast::Toasts;
use crate::ui::update_banner::UpdateBanner;

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("bmp") => "image/bmp",
        Some("avif") => "image/avif",
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("m4a") => "audio/mp4",
        Some("ogg" | "oga") => "audio/ogg",
        Some("webm") => "audio/webm",
        Some("flac") => "audio/flac",
        Some("mp4") => "video/mp4",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// The vault to open at startup: the stored one if it still exists, else the open (or most
/// recent) Obsidian vault, else `Documents/Notas`. Runs off the UI thread.
fn initial_vault_root(stored: Option<String>, vaults: &[notas_core::VaultInfo]) -> PathBuf {
    if let Some(p) = stored.map(PathBuf::from).filter(|p| p.is_dir()) {
        return p;
    }
    vaults
        .iter()
        .find(|v| v.open)
        .or(vaults.first())
        .map(|v| PathBuf::from(&v.path))
        .unwrap_or_else(notas_core::default_notes_dir)
}

#[component]
pub fn App() -> Element {
    use_hook(actions::set_app_scope);
    let boot = crate::boot();
    let editor_co = use_coroutine(crate::editor::run);
    let shell_co = use_coroutine(crate::shell::run);
    let state = use_context_provider(|| {
        let (doc, title, tags) = boot.draft.clone();
        let has_draft = !doc.is_empty() || !title.is_empty() || !tags.is_empty();
        AppState {
            editor_co,
            shell_co,
            hotkey_handle: Signal::new(None),
            settings: Signal::new(boot.settings.clone()),
            system_dark: Signal::new(boot.system_dark),
            system_lang: Signal::new(boot.system_lang),
            vaults: Signal::new(Vec::new()),
            vault: Signal::new(None),
            view: Signal::new(View::All),
            query_input: Signal::new(String::new()),
            query: Signal::new(String::new()),
            notes: Signal::new(Vec::new()),
            all_paths: Signal::new(Vec::new()),
            counts: Signal::new(Counts::default()),
            list_loading: Signal::new(false),
            reload: Signal::new(0),
            selected: Signal::new(None),
            doc: Signal::new(doc),
            front: Signal::new(String::new()),
            title: Signal::new(title),
            title_orig: Signal::new(String::new()),
            tags: Signal::new(tags),
            disk: Signal::new(None),
            disk_gen: Signal::new(0),
            conflict: Signal::new(None),
            created: Signal::new(None),
            vault_stamp: Signal::new(None),
            dest: Signal::new(boot.settings.default_destination.clone()),
            draft: Signal::new(None),
            save_state: Signal::new(SaveState::Saved),
            autosave_gen: Signal::new(0),
            editor_ready: Signal::new(false),
            popover: Signal::new(Popover::None),
            settings_open: Signal::new(None),
            side_open: Signal::new(false),
            pane_editor: Signal::new(has_draft),
            toasts: Signal::new(Vec::new()),
            dictation: Signal::new(Dictation::Idle),
            voice_note: Signal::new(false),
            level: Signal::new(0.0),
            elapsed: Signal::new(0),
            model: Signal::new(ModelUi::default()),
            ai: Signal::new(AiUi::Idle),
            ai_ctx: Signal::new((false, false, String::new())),
            ai_test: Signal::new(None),
            mic_test: Signal::new(MicTest::default()),
            hotkey_error: Signal::new(None),
            sync: Signal::new(Default::default()),
            sync_sheet: Signal::new(None),
            sync_account: Signal::new(None),
            clone_sheet: Signal::new(None),
            first_run: Signal::new(boot.settings.vault.is_none()),
            update: Signal::new(UpdateUi::default()),
            palette: Signal::new(None),
            recent: Signal::new(Vec::new()),
        }
    });

    // Startup: vault, global shortcut, voice bridge device.
    use_hook(move || {
        crate::startup_mark("first render");
        let stored = state.settings.peek().vault.clone();
        spawn(async move {
            let found = tokio::task::spawn_blocking(move || {
                let vaults = notas_core::detect_vaults();
                let root = initial_vault_root(stored, &vaults);
                (vaults, root)
            })
            .await;
            if let Ok((vaults, root)) = found {
                let mut v = state.vaults;
                v.set(vaults);
                actions::open_vault(state, root);
            }
        });
        let hk = system::effective_hotkey(&state.settings.peek().hotkey);
        if let Err(k) = actions::register_hotkey(state, &hk) {
            // Started hidden, the toast alone would go unseen: keep a trace in notas.log.
            log::warn!("global shortcut {hk} not registered: {k}");
            let msg = trf(state.lang(), k, &[&hk]);
            let mut e = state.hotkey_error;
            e.set(Some(msg.clone()));
            actions::toast(state, ToastKind::Error, msg, None);
        }
        crate::ws_bridge::set_device(state.settings.peek().voice.device.clone());
        if voice_downloading() {
            let mut m = state.model;
            m.with_mut(|m| m.downloading = true);
        }
    });

    // GitHub sync: targets for the scheduler, language of its messages, first statuses.
    use_effect(move || {
        let targets = state.settings.read().sync.clone();
        notas_sync::set_lang(state.lang());
        crate::sync::set_targets(targets);
    });
    use_hook(move || crate::sync::refresh_all(state));
    use_hook(move || crate::update::start(state));

    // Theme, appearance and language → page attributes and native title bar.
    use_effect(move || actions::apply_theme(state));

    // Tray (kept alive by the hook) and its labels.
    let tray_icon = use_hook(|| Rc::new(tray::init(state.lang())));
    use_tray_menu_event_handler(tray::on_menu);
    use_effect({
        let tray_icon = tray_icon.clone();
        move || {
            let lang = state.lang();
            if let Some(t) = tray_icon.as_ref() {
                t.relabel(lang);
                let v = state
                    .update
                    .read()
                    .available
                    .as_ref()
                    .map(|r| r.version.clone());
                t.set_update(lang, v.as_deref());
            }
            let ph = if state.selected.peek().is_none() {
                tr(lang, "ph_compose")
            } else {
                tr(lang, "ph_edit")
            };
            state.editor().send(EdCmd::SetPlaceholder(ph.to_string()));
        }
    });

    // Voice bridge on/off.
    use_effect(move || crate::ws_bridge::set_enabled(state.settings.read().voice.bridge_enabled));

    // Events from threads.
    use_future(move || async move {
        let Some(mut rx) = bus::take_receiver() else {
            return;
        };
        while let Some(ev) = rx.recv().await {
            actions::handle_event(state, ev);
        }
    });

    // Dictation timer.
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Dictation::Recording { since, .. } = &*state.dictation.peek() {
                let s = since.elapsed().as_secs();
                if *state.elapsed.peek() != s {
                    let mut e = state.elapsed;
                    e.set(s);
                }
            }
        }
    });

    // External changes (other apps editing the vault) every 2 s while visible.
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let visible = {
                let w = dioxus::desktop::window();
                w.window.is_visible() && !w.window.is_minimized()
            };
            if visible {
                actions::poll_disk(state).await;
            }
        }
    });

    // Search debounce.
    use_effect(move || {
        let q = state.query_input.read().clone();
        spawn(async move {
            tokio::time::sleep(Duration::from_millis(180)).await;
            if *state.query_input.peek() == q && *state.query.peek() != q {
                let mut s = state.query;
                s.set(q);
                actions::reload(state);
            }
        });
    });

    // Native window events.
    use_wry_event_handler(move |event, _| {
        if let Event::WindowEvent { event, .. } = event {
            match event {
                WindowEvent::ThemeChanged(t) => {
                    let mut d = state.system_dark;
                    let dark = *t == TaoTheme::Dark;
                    if *d.peek() != dark {
                        d.set(dark);
                    }
                }
                WindowEvent::Focused(true) => {
                    spawn(actions::poll_disk(state));
                    crate::sync::on_focus(state);
                }
                WindowEvent::CloseRequested => {
                    if state.settings.peek().close_to_tray {
                        actions::hide_window(state);
                    } else {
                        actions::quit(state);
                    }
                }
                _ => {}
            }
        }
    });

    // Vault attachments for the editor: /attachment/<link>, resolved from the open note like
    // Obsidian does. Only regular files inside the vault, up to MAX_ATTACHMENT_BYTES.
    use_asset_handler("attachment", move |req, responder| {
        let name = percent_decode(req.uri().path().trim_start_matches("/attachment/"));
        let vault = state.vault.peek().clone();
        let note = vault
            .as_ref()
            .map(|v| actions::editing_note_rel(state, v))
            .unwrap_or_default();
        std::thread::spawn(move || {
            let found = vault.and_then(|v| v.embed_path(&note, &name)).filter(|p| {
                std::fs::metadata(p).is_ok_and(|m| m.len() <= notas_core::MAX_ATTACHMENT_BYTES)
            });
            let resp = match found.and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
                Some((p, bytes)) => Response::builder()
                    .status(200)
                    .header("Content-Type", mime(&p))
                    .header("Cache-Control", "no-cache")
                    .body(bytes),
                None => Response::builder().status(404).body(Vec::new()),
            };
            match resp {
                Ok(r) => responder.respond(r),
                Err(e) => log::error!("attachment response: {e}"),
            }
        });
    });

    let side_collapsed = state.settings.read().side_collapsed;
    let app_class = cls(
        "app",
        &[
            (side_collapsed, "is-side-collapsed"),
            ((state.side_open)(), "is-side-open"),
        ],
    );
    let pane = if (state.pane_editor)() {
        "editor"
    } else {
        "list"
    };
    let popover = state.popover.read().clone();
    let settings_open = (state.settings_open)();

    rsx! {
        div { class: "{app_class}", "data-pane": pane,
            div { class: "scrim", onclick: move |_| { let mut o = state.side_open; o.set(false); } }
            Sidebar {}
            NoteList {}
            EditorPane {}
        }
        if popover != Popover::None {
            div {
                class: "pop-catcher",
                onclick: move |_| actions::close_popover(state),
                oncontextmenu: move |e| { e.prevent_default(); actions::close_popover(state); },
            }
        }
        if let Popover::Item(path, x, y) = popover {
            ItemMenu { path, x, y }
        }
        if let Some(tab) = settings_open {
            SettingsSheet { tab }
        }
        if state.sync_sheet.read().is_some() {
            SyncSheetView {}
        }
        if state.clone_sheet.read().is_some() {
            CloneSheetView {}
        }
        UpdateBanner {}
        HistorySheetView {}
        if let Some(p) = state.palette.read().clone() {
            PaletteView { key: "{p.id}", palette: p }
        }
        Toasts {}
    }
}

fn voice_downloading() -> bool {
    crate::voice::is_downloading()
}

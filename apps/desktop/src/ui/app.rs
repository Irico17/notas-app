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
use crate::ui::doc_pane::DocPane;
use crate::ui::editor_pane::EditorPane;
use crate::ui::folder_menu::FolderMenu;
use crate::ui::history_sheet::HistorySheetView;
use crate::ui::list::{ItemMenu, NoteList};
use crate::ui::palette::PaletteView;
use crate::ui::review_sheet::ReviewSheet;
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

/// `bytes=a-b` / `bytes=a-` of a file of `len` bytes → (start, end) inclusive, at most
/// `max` bytes long.
fn parse_range(h: &str, len: u64, max: u64) -> Option<(u64, u64)> {
    let (a, b) = h.trim().strip_prefix("bytes=")?.split_once('-')?;
    let start: u64 = a.trim().parse().ok()?;
    if start >= len {
        return None;
    }
    let end = b.trim().parse::<u64>().unwrap_or(len - 1).min(len - 1);
    (end >= start).then(|| (start, end.min(start + max - 1)))
}

/// A vault file for the editor. Audio and video are served in ranges, so a long recording is
/// neither read whole nor limited in size; `bars` asks for the waveform of a WAV as JSON.
fn attachment_response(
    path: &Path,
    range: Option<&str>,
    bars: Option<usize>,
) -> dioxus::desktop::wry::http::Result<Response<Vec<u8>>> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: u64 = 2 * 1024 * 1024;
    let missing = || Response::builder().status(404).body(Vec::new());
    let Ok(mut file) = std::fs::File::open(path) else {
        return missing();
    };
    if let Some(n) = bars.filter(|n| (1..=512).contains(n)) {
        return match notas_voice::wav_peaks(std::io::BufReader::new(file), n) {
            Some(p) => Response::builder()
                .header("Content-Type", "application/json")
                .body(serde_json::json!(p).to_string().into_bytes()),
            None => missing(),
        };
    }
    let len = file.metadata().map_or(0, |m| m.len());
    let kind = mime(path);
    let media = kind.starts_with("audio/") || kind.starts_with("video/");
    if let Some((from, to)) = range
        .filter(|_| media)
        .and_then(|h| parse_range(h, len, CHUNK))
    {
        let mut buf = vec![0; (to - from + 1) as usize];
        if file.seek(SeekFrom::Start(from)).is_err() || file.read_exact(&mut buf).is_err() {
            return missing();
        }
        return Response::builder()
            .status(206)
            .header("Content-Type", kind)
            .header("Accept-Ranges", "bytes")
            .header("Content-Range", format!("bytes {from}-{to}/{len}"))
            .header("Cache-Control", "no-cache")
            .body(buf);
    }
    let mut buf = Vec::new();
    if len > notas_core::MAX_ATTACHMENT_BYTES || file.read_to_end(&mut buf).is_err() {
        return missing();
    }
    Response::builder()
        .header("Content-Type", kind)
        .header("Accept-Ranges", "bytes")
        .header("Cache-Control", "no-cache")
        .body(buf)
}

fn viewer_mime(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        // Module scripts are refused with any other type.
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// A document for the viewer or its card (see the `docdata` handler).
fn document_response(
    path: &Path,
    query: &str,
) -> dioxus::desktop::wry::http::Result<Response<Vec<u8>>> {
    let json = |v: serde_json::Value| {
        Response::builder()
            .header("Content-Type", "application/json")
            .header("Cache-Control", "no-cache")
            .body(v.to_string().into_bytes())
    };
    if query == "info" {
        let size = std::fs::metadata(path).map_or(0, |m| m.len());
        return json(serde_json::json!({ "size": size }));
    }
    let Some(sheet) = query.strip_prefix("sheet=").and_then(|n| n.parse().ok()) else {
        return attachment_response(path, None, None);
    };
    // A damaged book must not leave the viewer waiting, whatever the reader does with it.
    let read = std::panic::catch_unwind(|| crate::docs::read_sheet(path, sheet))
        .unwrap_or_else(|_| Err("the reader failed".into()));
    match read {
        Ok(v) => json(v),
        Err(e) => {
            log::warn!("spreadsheet {}: {e}", path.display());
            Response::builder().status(422).body(Vec::new())
        }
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
            compose_folder: Signal::new(None),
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
            board_open: Signal::new(false),
            doc_view: Signal::new(None),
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
        if !dioxus::desktop::window().window.is_visible() {
            system::webview_memory(true);
        }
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
                actions::recover_recordings(state);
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

    use_hook(|| system::fit_to_screen(&dioxus::desktop::window().window));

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

    use_effect(move || crate::voice::set_keep_loaded(state.settings.read().voice.keep_loaded));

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
        let range = req
            .headers()
            .get("range")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bars = req
            .uri()
            .query()
            .and_then(|q| q.strip_prefix("peaks="))
            .and_then(|n| n.parse::<usize>().ok());
        std::thread::spawn(move || {
            let found = vault.and_then(|v| v.embed_path(&note, &name));
            let resp = match found {
                Some(p) => attachment_response(&p, range.as_deref(), bars),
                None => Response::builder().status(404).body(Vec::new()),
            };
            match resp {
                Ok(r) => responder.respond(r),
                Err(e) => log::error!("attachment response: {e}"),
            }
        });
    });

    // The document viewer's own files, from the binary.
    use_asset_handler("docview", move |req, responder| {
        let name = percent_decode(req.uri().path().trim_start_matches("/docview/"));
        let resp = match crate::docs::viewer_file(&name) {
            Some(bytes) => Response::builder()
                .header("Content-Type", viewer_mime(&name))
                // Module scripts and workers go through CORS; WebKit is strict with app schemes.
                .header("Access-Control-Allow-Origin", "*")
                .body(bytes.to_vec()),
            None => Response::builder().status(404).body(Vec::new()),
        };
        match resp {
            Ok(r) => responder.respond(r),
            Err(e) => log::error!("viewer response: {e}"),
        }
    });

    // Documents: /docdata/<vault path> is the file, `?sheet=N` a spreadsheet's rows as JSON, and
    // /docdata/<link>?info the size of the document a card links to from the open note.
    use_asset_handler("docdata", move |req, responder| {
        let name = percent_decode(req.uri().path().trim_start_matches("/docdata/"));
        let vault = state.vault.peek().clone();
        let query = req.uri().query().unwrap_or_default().to_string();
        let note = match (&vault, query.as_str()) {
            (Some(v), "info") => actions::editing_note_rel(state, v),
            _ => String::new(),
        };
        std::thread::spawn(move || {
            let found = vault
                .filter(|_| crate::docs::DocKind::of(&name).is_some())
                .and_then(|v| v.embed_path(&note, &name));
            let resp = match found {
                Some(p) => document_response(&p, &query),
                None => Response::builder().status(404).body(Vec::new()),
            };
            match resp {
                Ok(r) => responder.respond(r),
                Err(e) => log::error!("document response: {e}"),
            }
        });
    });

    let side_collapsed = state.settings.read().side_collapsed;
    let doc_open = state.doc_view.read().is_some();
    let app_class = cls(
        "app",
        &[
            (side_collapsed, "is-side-collapsed"),
            ((state.side_open)(), "is-side-open"),
            (doc_open, "has-doc"),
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
            if doc_open {
                DocPane {}
            }
        }
        if popover != Popover::None {
            div {
                class: "pop-catcher",
                onclick: move |_| actions::close_popover(state),
                oncontextmenu: move |e| { e.prevent_default(); actions::close_popover(state); },
            }
        }
        if let Popover::Item(path, x, y) = popover.clone() {
            ItemMenu { path, x, y }
        }
        if let Popover::Folder(Some(at)) = popover {
            FolderMenu { at }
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
        ReviewSheet {}
        if let Some(p) = state.palette.read().clone() {
            PaletteView { key: "{p.id}", palette: p }
        }
        Toasts {}
    }
}

fn voice_downloading() -> bool {
    crate::voice::is_downloading()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100, 40), Some((0, 39)));
        assert_eq!(parse_range("bytes=90-", 100, 40), Some((90, 99)));
        assert_eq!(parse_range("bytes=10-19", 100, 40), Some((10, 19)));
        assert_eq!(parse_range("bytes=100-", 100, 40), None);
        assert_eq!(parse_range("bytes=5-2", 100, 40), None);
        assert_eq!(parse_range("items=0-1", 100, 40), None);
    }
}

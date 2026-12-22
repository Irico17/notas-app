//! Everything the UI does: vault and notes, compose and autosave, window, voice, AI, keys.
//! Functions take the `Copy` [`AppState`] and spawn tasks where IO is involved; blocking
//! disk work runs on `spawn_blocking`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use dioxus::core::{current_scope_id, Runtime, ScopeId};
use dioxus::desktop::tao::window::Theme as TaoTheme;
use dioxus::prelude::*;
use notas_ai::Action;
use notas_core::{AfterSave, Capture, Destination, FichaTone, Lang, Theme, Vault, View};
use notas_voice::VoiceEvent;

use crate::bus::AppEvent;
use crate::disk::{self, Check};
use crate::docs::{DocKind, DocView};
use crate::editor::{self, EdCmd};
use crate::i18n::{tr, trf};
use crate::prefs::config_dir;
use crate::shell::ShellCmd;
use crate::state::*;
use crate::{ai, system, voice, ws_bridge};

// ---------------------------------------------------------------------------------------
// helpers

fn t(state: AppState, key: &str) -> &'static str {
    tr(state.lang(), key)
}

pub fn lang_code(l: Lang) -> &'static str {
    match l {
        Lang::Es => "es",
        Lang::En => "en",
    }
}

/// Increments a counter signal.
fn bump(mut s: Signal<u64>) {
    let v = *s.peek() + 1;
    s.set(v);
}

/// Vault-relative path of the note being edited (or where the compose text will be saved).
pub fn editing_note_rel(state: AppState, vault: &Vault) -> String {
    current_note_rel(state, vault)
}

fn now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    match tokio::task::spawn_blocking(f).await {
        Ok(v) => Some(v),
        Err(e) => {
            log::error!("background task failed: {e}");
            None
        }
    }
}

pub fn toast(
    state: AppState,
    kind: ToastKind,
    text: impl Into<String>,
    action: Option<(String, ToastAction)>,
) {
    toast_full(state, kind, text, action.into_iter().collect(), false);
}

/// A toast with any number of action buttons; `sticky` ones stay until dismissed.
pub fn toast_full(
    state: AppState,
    kind: ToastKind,
    text: impl Into<String>,
    actions: Vec<(String, ToastAction)>,
    sticky: bool,
) -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let ms = if !actions.is_empty() {
        8000
    } else if kind == ToastKind::Error {
        7000
    } else {
        4000
    };
    let mut toasts = state.toasts;
    toasts.with_mut(|v| {
        v.push(Toast {
            id,
            kind,
            text: text.into(),
            actions,
            sticky,
        });
        // Keep at most 3, dropping the oldest non-sticky first.
        while v.len() > 3 {
            let i = v.iter().position(|t| !t.sticky).unwrap_or(0);
            v.remove(i);
        }
    });
    if !sticky {
        spawn_app(async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            toasts.with_mut(|v| v.retain(|t| t.id != id));
        });
    }
    id
}

pub fn dismiss_toast(state: AppState, id: u64) {
    let mut toasts = state.toasts;
    toasts.with_mut(|v| v.retain(|t| t.id != id));
}

pub fn close_popover(state: AppState) {
    let mut p = state.popover;
    if *p.peek() != Popover::None {
        p.set(Popover::None);
    }
}

// ---------------------------------------------------------------------------------------
// theme & window

pub fn theme_name(t: Theme) -> &'static str {
    match t {
        Theme::Habitual => "habitual",
        Theme::Ficha => "ficha",
        Theme::Bitacora => "bitacora",
    }
}

pub fn tone_name(t: FichaTone) -> &'static str {
    match t {
        FichaTone::Carbon => "carbon",
        FichaTone::Negro => "negro",
        FichaTone::Pizarra => "pizarra",
    }
}

/// Pushes theme attributes to the page and the native title bar.
pub fn apply_theme(state: AppState) {
    let dark = state.dark();
    let theme = theme_name(state.theme());
    state.shell().send(ShellCmd::Theme(
        theme,
        if dark { "dark" } else { "light" },
        tone_name(state.settings.read().ficha_tone),
        lang_code(state.lang()),
    ));
    let win = dioxus::desktop::window();
    let wanted = match state.settings.read().appearance {
        notas_core::Appearance::System => None,
        _ => Some(if dark {
            TaoTheme::Dark
        } else {
            TaoTheme::Light
        }),
    };
    win.window.set_theme(wanted);
}

pub fn cycle_theme(state: AppState) {
    state.update_settings(|s| {
        s.theme = match s.theme {
            Theme::Habitual => Theme::Ficha,
            Theme::Ficha => Theme::Bitacora,
            Theme::Bitacora => Theme::Habitual,
        }
    });
}

fn remember_geometry(state: AppState) {
    let win = dioxus::desktop::window();
    let w = &win.window;
    if w.is_minimized() || w.is_maximized() || !w.is_visible() {
        return;
    }
    let scale = w.scale_factor();
    let size = w.inner_size().to_logical::<f64>(scale);
    let pos = w.outer_position().ok().map(|p| p.to_logical::<f64>(scale));
    let changed = {
        let s = state.settings.peek();
        (s.window.width - size.width).abs() > 1.0
            || (s.window.height - size.height).abs() > 1.0
            || pos.is_some_and(|p| s.window.x != Some(p.x) || s.window.y != Some(p.y))
    };
    if changed {
        state.update_settings(|s| {
            s.window.width = size.width;
            s.window.height = size.height;
            if let Some(p) = pos {
                s.window.x = Some(p.x);
                s.window.y = Some(p.y);
            }
        });
    }
}

pub fn show_window() {
    let win = dioxus::desktop::window();
    system::webview_memory(false);
    win.window.set_visible(true);
    if win.window.is_minimized() {
        win.window.set_minimized(false);
    }
    win.window.set_focus();
    system::force_foreground(&win.window);
    if let Err(e) = win.webview.focus() {
        log::debug!("webview focus: {e}");
    }
}

pub fn hide_window(state: AppState) {
    remember_geometry(state);
    flush_now(state);
    save_draft(state);
    dioxus::desktop::window().window.set_visible(false);
    system::webview_memory(true);
}

/// Visible, not minimized and in front (the keyboard goes to it).
pub fn window_active() -> bool {
    let win = dioxus::desktop::window();
    win.window.is_visible()
        && !win.window.is_minimized()
        && (win.window.is_focused() || system::is_foreground(&win.window))
}

/// Global shortcut: hide when the window is visible and in front; otherwise (hidden,
/// minimized or behind other windows) show it, bring it to the front and start a new note.
pub fn toggle_window(state: AppState) {
    if window_active() {
        hide_window(state);
    } else {
        show_window();
        // Recording or drawing goes on in the note it belongs to.
        if !state.dictation.peek().active() && !*state.board_open.peek() {
            fresh_note(state);
        }
    }
}

pub fn quit(state: AppState) {
    remember_geometry(state);
    if state.dictation.peek().active() || SAVING_AUDIO.load(Ordering::SeqCst) {
        // Put the end of the recording and its transcription in the note first.
        dioxus::desktop::window().window.set_visible(false);
        spawn_app(async move {
            finish_voice(state).await;
            let text = editor::get_text(state).await;
            on_doc_change(state, text);
            promote_compose(state).await;
            quit_now(state);
        });
        return;
    }
    quit_now(state);
}

fn quit_now(state: AppState) {
    voice::cancel_download();
    ws_bridge::shutdown();
    save_draft(state);
    // Write pending edits synchronously before leaving.
    flush_now(state);
    log::info!("quit");
    log::logger().flush();
    std::process::exit(0);
}

// ---------------------------------------------------------------------------------------
// vault & list

/// Opens a vault folder with the user's overrides applied.
pub fn make_vault(root: &Path, lang: Lang, s: &notas_core::Settings) -> Result<Vault, String> {
    let mut v = Vault::open(root, lang).map_err(|e| e.to_string())?;
    v.apply_overrides(&s.inbox_file, &s.new_note_folder);
    Ok(v)
}

/// Switches to another vault / folder.
pub fn open_vault(state: AppState, root: PathBuf) {
    spawn_app(async move {
        finish_voice(state).await;
        flush_autosave(state).await;
        let lang = state.lang();
        let settings = state.settings.peek().clone();
        let r = root.clone();
        match blocking(move || make_vault(&r, lang, &settings)).await {
            Some(Ok(v)) => {
                let key = v.root.display().to_string();
                state.update_settings(|s| s.vault = Some(key));
                let mut vs = state.vault;
                vs.set(Some(Arc::new(v)));
                let mut doc = state.doc_view;
                doc.set(None);
                let mut sel = state.selected;
                if sel.peek().is_some() {
                    sel.set(None);
                    restore_compose(state);
                }
                let mut q = state.query_input;
                q.set(String::new());
                let mut q2 = state.query;
                q2.set(String::new());
                reload(state);
            }
            Some(Err(e)) => {
                log::error!("opening vault {}: {e}", root.display());
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "vault_open_failed", &[&e]),
                    None,
                );
            }
            None => {}
        }
    });
}

/// Re-reads the vault (after the layout overrides changed).
pub fn reopen_vault(state: AppState) {
    let root = state.vault.peek().as_ref().map(|v| v.root.clone());
    if let Some(r) = root {
        open_vault(state, r);
    }
}

pub fn choose_folder(state: AppState) {
    spawn_app(async move {
        let dlg = rfd::AsyncFileDialog::new().set_title(t(state, "choose_folder_title"));
        let dlg = match state.vault.peek().as_ref() {
            Some(v) => dlg.set_directory(&v.root),
            None => dlg,
        };
        if let Some(h) = dlg.pick_folder().await {
            open_vault(state, h.path().to_path_buf());
        }
    });
}

/// Reloads the notes list, the counts and the `[[` completion list.
pub fn reload(state: AppState) {
    let mut r = state.reload;
    let gen = *r.peek() + 1;
    r.set(gen);
    let Some(vault) = state.vault.peek().clone() else {
        let mut n = state.notes;
        n.set(Vec::new());
        return;
    };
    let view = *state.view.peek();
    let query = state.query.peek().clone();
    let pins = state.pins();
    let skip = state.selected.peek().clone();
    let mut loading = state.list_loading;
    loading.set(true);
    spawn_app(async move {
        let started = Instant::now();
        let res = blocking(move || {
            // Fingerprint first: a change made while listing shows up at the next poll.
            let stamp = vault.scan_stamp(skip.as_deref());
            let res = vault
                .overview(view, &query, &pins)
                .map_err(|e| e.to_string());
            (res, (skip, stamp))
        })
        .await;
        if *state.reload.peek() != gen {
            return; // a newer reload is running
        }
        loading.set(false);
        let Some((res, stamp)) = res else {
            return;
        };
        log::debug!("list reloaded in {:?}", started.elapsed());
        let mut vs = state.vault_stamp;
        vs.set(Some(stamp));
        match res {
            Ok(o) => {
                let mut c = state.counts;
                c.set(Counts {
                    all: o.all,
                    inbox: o.inbox,
                    daily: o.daily,
                    pinned: o.pinned,
                });
                let mut n = state.notes;
                n.set(o.notes);
                let mut ap = state.all_paths;
                if *ap.peek() != o.paths {
                    state.editor().send(EdCmd::SetNotes(o.paths.clone()));
                    ap.set(o.paths);
                }
            }
            Err(e) => {
                log::error!("listing notes: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "list_failed", &[&e]),
                    None,
                );
            }
        }
    });
}

pub fn set_view(state: AppState, view: View) {
    let mut v = state.view;
    v.set(view);
    let mut side = state.side_open;
    side.set(false);
    reload(state);
}

// ---------------------------------------------------------------------------------------
// notes: open, compose, autosave

pub fn stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

pub fn on_editor_ready(state: AppState) {
    let lang = state.lang();
    let doc = state.doc.peek().clone();
    if !doc.is_empty() {
        state.editor().send(EdCmd::Set(doc, false));
    }
    let ph = if state.is_compose() {
        tr(lang, "ph_compose")
    } else {
        tr(lang, "ph_edit")
    };
    state.editor().send(EdCmd::SetPlaceholder(ph.to_string()));
    state
        .editor()
        .send(EdCmd::SetNotes(state.all_paths.peek().clone()));
    update_margin(state);
    state.editor().send(EdCmd::Focus);
}

/// Opens an existing note for editing.
pub fn open_note(state: AppState, path: String) {
    close_popover(state);
    let mut pane = state.pane_editor;
    pane.set(true);
    spawn_app(async move {
        if state.selected.peek().as_deref() != Some(path.as_str()) {
            finish_voice(state).await;
            clear_ai(state);
        }
        flush_autosave(state).await;
        if state.is_compose() {
            promote_compose(state).await;
        }
        if state.is_compose() {
            stash_compose(state);
        }
        if auto_named_path().as_deref() != Some(path.as_str()) {
            set_auto_named(None);
        }
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        let p = path.clone();
        let res = blocking(move || {
            let created_fs = vault
                .resolve(&p)
                .ok()
                .and_then(|abs| std::fs::metadata(abs).ok())
                .and_then(|m| m.created().ok())
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).naive_local());
            match disk::read(&vault, &p) {
                Some((stamp, text)) => Ok((stamp, text, created_fs)),
                None => Err(vault
                    .read(&p)
                    .err()
                    .map_or_else(|| "?".to_string(), |e| e.to_string())),
            }
        })
        .await;
        match res {
            Some(Ok((stamp, full, created_fs))) => {
                let created = notas_core::frontmatter_created(&full).or(created_fs);
                let mut c = state.created;
                c.set(created);
                let mut sel = state.selected;
                sel.set(Some(path.clone()));
                crate::palette::remember(state, &path);
                let text = load_text(state, stamp, &full);
                let mut title = state.title;
                title.set(stem(&path));
                let mut to = state.title_orig;
                to.set(stem(&path));
                state.editor().send(EdCmd::Set(text, true));
                state
                    .editor()
                    .send(EdCmd::SetPlaceholder(t(state, "ph_edit").to_string()));
                update_margin(state);
            }
            Some(Err(e)) => {
                log::error!("reading {path}: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "read_failed", &[&e]),
                    None,
                );
                reload(state);
            }
            None => {}
        }
    });
}

/// Puts a note's text (as read from disk) in the state: frontmatter aside, tags from it,
/// body in `doc`; marks it saved. Returns the body for the editor.
fn load_text(state: AppState, stamp: disk::DiskStamp, full: &str) -> String {
    let (front, body) = notas_core::split_front_block(full);
    let mut fr = state.front;
    fr.set(front.to_string());
    let mut tags = state.tags;
    tags.set(notas_core::frontmatter_tags(full));
    let mut d = state.doc;
    d.set(body.to_string());
    let mut st = state.disk;
    st.set(Some(stamp));
    bump(state.disk_gen);
    let mut cf = state.conflict;
    cf.set(None);
    let mut ss = state.save_state;
    ss.set(SaveState::Saved);
    body.to_string()
}

/// Sends the Bitácora time margin for the current text: the `## HH:mm` headings of appended
/// blocks, and the note's creation time (or now, for a new capture) on the first line.
pub fn update_margin(state: AppState) {
    let doc = state.doc.peek().clone();
    let mut items: Vec<(usize, String)> = notas_core::block_times(&doc)
        .into_iter()
        .map(|(i, t)| (i + 1, t))
        .collect();
    let first_line_timed = items.first().is_some_and(|(l, _)| *l == 1)
        || doc
            .lines()
            .position(|l| !l.trim().is_empty())
            .is_some_and(|i| items.first().is_some_and(|(l, _)| *l == i + 1));
    if !first_line_timed {
        let first = if state.is_compose() {
            Some(now())
        } else {
            *state.created.peek()
        };
        if let Some(dt) = first {
            items.insert(0, (1, dt.format("%H:%M").to_string()));
        }
    }
    state.editor().send(EdCmd::Margin(items));
}

/// Keeps the compose draft aside while another note is open.
fn stash_compose(state: AppState) {
    let doc = state.doc.peek().clone();
    let title = state.title.peek().clone();
    let tags = state.tags.peek().clone();
    let mut d = state.draft;
    d.set(Some((doc, title, tags)));
}

fn restore_compose(state: AppState) {
    clear_ai(state);
    let (doc, title, tags) = state.draft.peek().clone().unwrap_or_default();
    let mut d = state.doc;
    d.set(doc.clone());
    let mut ti = state.title;
    ti.set(title);
    let mut to = state.title_orig;
    to.set(String::new());
    let mut tg = state.tags;
    tg.set(tags);
    let mut fr = state.front;
    fr.set(String::new());
    let mut st = state.disk;
    st.set(None);
    let mut cf = state.conflict;
    cf.set(None);
    let mut ss = state.save_state;
    ss.set(SaveState::Saved);
    state.editor().send(EdCmd::Set(doc, false));
    state
        .editor()
        .send(EdCmd::SetPlaceholder(t(state, "ph_compose").to_string()));
    update_margin(state);
}

/// Switches to compose mode (keeping an unsent draft) and optionally focuses the editor.
pub fn new_note(state: AppState, focus: bool) {
    close_popover(state);
    let mut pane = state.pane_editor;
    pane.set(true);
    spawn_app(async move {
        finish_voice(state).await;
        flush_autosave(state).await;
        if state.selected.peek().is_some() {
            let mut sel = state.selected;
            sel.set(None);
            restore_compose(state);
        }
        if focus {
            state.editor().send(EdCmd::Focus);
        }
    });
}

pub fn on_doc_change(state: AppState, text: String) {
    let mut d = state.doc;
    if *d.peek() == text {
        return;
    }
    d.set(text);
    schedule_autosave(state);
    update_margin(state);
}

pub(crate) fn schedule_autosave(state: AppState) {
    let mut g = state.autosave_gen;
    let gen = *g.peek() + 1;
    g.set(gen);
    let selected = state.selected.peek().clone();
    if selected.is_some() && *state.save_state.peek() != SaveState::Conflict {
        let mut ss = state.save_state;
        ss.set(SaveState::Saving);
    }
    spawn_app(async move {
        tokio::time::sleep(Duration::from_millis(900)).await;
        if *state.autosave_gen.peek() != gen {
            return;
        }
        match selected {
            // The file is being renamed or moved: saved under its new path right after.
            Some(_) if RENAMING.load(Ordering::SeqCst) => {}
            Some(path) if state.selected.peek().as_deref() == Some(path.as_str()) => {
                // Copy first: a borrow living until the end of this statement would span the
                // await, and an editor change arriving meanwhile would panic on `doc.set`.
                let text = state.doc.peek().clone();
                write_note(state, path, text, false).await;
            }
            None if state.is_compose() => {
                let promoted = promote_compose(state).await;
                if !promoted {
                    save_draft(state);
                }
            }
            _ => {}
        }
    });
}

/// Writes the open note unless it changed on disk since it was loaded (then the user
/// chooses, see [`raise_conflict`]); `force` overwrites anyway ("Mantener mío").
async fn write_note(state: AppState, path: String, text: String, force: bool) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let full = full_text(state, &text);
    let known = state.disk.peek().clone();
    let (p, t2) = (path.clone(), full.clone());
    let res = blocking(move || disk::write_checked(&vault, known.as_ref(), &p, &t2, force)).await;
    let mut ss = state.save_state;
    match res {
        Some(Ok(Ok(stamp))) => {
            if state.selected.peek().as_deref() == Some(path.as_str()) {
                let mut st = state.disk;
                st.set(Some(stamp));
                bump(state.disk_gen);
                let mut cf = state.conflict;
                cf.set(None);
            }
            // Only mark saved if nothing changed meanwhile.
            if *state.doc.peek() == text {
                ss.set(SaveState::Saved);
            } else if *ss.peek() == SaveState::Conflict {
                ss.set(SaveState::Saving);
            }
            update_meta(state, &path, &full);
            follow_first_line(state, &path, &text);
        }
        Some(Ok(Err(check))) => {
            log::warn!("{path} changed on disk; not overwriting ({check:?})");
            raise_conflict(state, &path, &check);
        }
        Some(Err(e)) => {
            log::error!("saving {path}: {e}");
            ss.set(SaveState::Error);
            toast(
                state,
                ToastKind::Error,
                trf(state.lang(), "save_failed", &[&e]),
                None,
            );
        }
        None => ss.set(SaveState::Error),
    }
}

/// The open note changed on disk while the editor has unsaved edits: keep both until the
/// user picks one (one sticky toast per disk version).
fn raise_conflict(state: AppState, path: &str, check: &Check) {
    let hash = match check {
        Check::Changed(st, _) => st.hash,
        _ => 0,
    };
    let mut ss = state.save_state;
    ss.set(SaveState::Conflict);
    let mut cf = state.conflict;
    if *cf.peek() == Some(hash) {
        return;
    }
    cf.set(Some(hash));
    let lang = state.lang();
    let missing = matches!(check, Check::Missing);
    let mut toasts = state.toasts;
    toasts.with_mut(|v| v.retain(|t| !t.sticky));
    let mut actions = vec![(
        tr(lang, "keep_mine").to_string(),
        ToastAction::KeepMine(path.to_string()),
    )];
    actions.push((
        tr(lang, if missing { "discard_mine" } else { "load_disk" }).to_string(),
        ToastAction::LoadDisk(path.to_string()),
    ));
    toast_full(
        state,
        ToastKind::Error,
        trf(
            lang,
            if missing {
                "conflict_missing"
            } else {
                "conflict_changed"
            },
            &[&stem(path)],
        ),
        actions,
        true,
    );
}

/// Applies a newer disk version of the open note (no unsaved edits, or "Cargar del disco").
pub(crate) fn apply_disk_version(state: AppState, stamp: disk::DiskStamp, full: &str) {
    let path = stamp.path.clone();
    let text = load_text(state, stamp, full);
    if let Some(dt) = notas_core::frontmatter_created(full) {
        let mut c = state.created;
        c.set(Some(dt));
    }
    state.editor().send(EdCmd::Reload(text));
    update_margin(state);
    update_meta(state, &path, full);
}

/// The open note vanished from disk and there is nothing unsaved: back to compose.
fn close_missing_note(state: AppState, path: &str) {
    bump(state.autosave_gen);
    let mut sel = state.selected;
    sel.set(None);
    restore_compose(state);
    toast(
        state,
        ToastKind::Info,
        trf(state.lang(), "note_gone", &[&stem(path)]),
        None,
    );
    reload(state);
}

/// Every ~2 s while the window is visible: notices edits made by other programs to the open
/// note and to the vault.
pub async fn poll_disk(state: AppState) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    // 1. The open note.
    let selected = state.selected.peek().clone();
    let known = state.disk.peek().clone();
    if let (Some(path), Some(known)) = (selected, known) {
        let gen = *state.disk_gen.peek();
        let v = vault.clone();
        let res = blocking(move || disk::check(&v, &known)).await;
        // While it is being moved, its file is missing from the old path.
        let still = *state.disk_gen.peek() == gen
            && state.selected.peek().as_deref() == Some(path.as_str())
            && !RENAMING.load(Ordering::SeqCst);
        match res {
            Some(Check::Same(st)) if still => {
                if state.disk.peek().as_ref() != Some(&st) {
                    let mut d = state.disk;
                    d.set(Some(st));
                }
            }
            Some(Check::Changed(st, full)) if still => {
                if full == full_text(state, &state.doc.peek()) {
                    let mut d = state.disk;
                    d.set(Some(st));
                } else if *state.save_state.peek() == SaveState::Saved {
                    log::info!("{path} changed on disk; reloading it");
                    apply_disk_version(state, st, &full);
                } else {
                    raise_conflict(state, &path, &Check::Changed(st, full));
                }
            }
            Some(Check::Missing) if still => {
                if *state.save_state.peek() == SaveState::Saved {
                    log::info!("{path} disappeared from disk");
                    close_missing_note(state, &path);
                } else {
                    raise_conflict(state, &path, &Check::Missing);
                }
            }
            _ => {}
        }
    }
    // 2. The rest of the vault.
    let skip = state.selected.peek().clone();
    let s2 = skip.clone();
    let Some(stamp) = blocking(move || vault.scan_stamp(s2.as_deref())).await else {
        return;
    };
    let known = state.vault_stamp.peek().clone();
    match known {
        Some((k_skip, k)) if k_skip == skip && k != stamp => {
            log::debug!("vault changed on disk; reloading the list");
            reload(state);
        }
        Some((k_skip, _)) if k_skip != skip => {
            // Another note is open now: just re-baseline.
            let mut vs = state.vault_stamp;
            vs.set(Some((skip, stamp)));
        }
        _ => {}
    }
}

/// Resolves a conflict toast.
fn resolve_conflict(state: AppState, path: String, keep_mine: bool) {
    if state.selected.peek().as_deref() != Some(path.as_str()) {
        return;
    }
    spawn_app(async move {
        if keep_mine {
            let text = editor::get_text(state).await;
            let mut ss = state.save_state;
            ss.set(SaveState::Saving);
            write_note(state, path, text, true).await;
            return;
        }
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        let p = path.clone();
        match blocking(move || disk::read(&vault, &p)).await {
            Some(Some((st, full))) => {
                bump(state.autosave_gen);
                apply_disk_version(state, st, &full);
            }
            Some(None) => close_missing_note(state, &path),
            None => {}
        }
    });
}

/// The editor text with the open note's frontmatter put back in front.
fn full_text(state: AppState, body: &str) -> String {
    notas_core::join_front_block(&state.front.peek(), body)
}

/// Tags edited in the header of an open note: written back to its frontmatter.
pub fn set_note_tags(state: AppState, tags: Vec<String>) {
    if state.is_compose() {
        let mut tg = state.tags;
        tg.set(tags);
        return;
    }
    let full = full_text(state, &state.doc.peek());
    let new_full = notas_core::set_frontmatter_tags(&full, &tags);
    let (front, _) = notas_core::split_front_block(&new_full);
    let mut fr = state.front;
    fr.set(front.to_string());
    let mut tg = state.tags;
    tg.set(notas_core::frontmatter_tags(&new_full));
    schedule_autosave(state);
}

/// Refreshes one list row after an autosave without walking the vault.
fn update_meta(state: AppState, path: &str, text: &str) {
    let mut notes = state.notes;
    let now_ms = chrono::Utc::now().timestamp_millis();
    notes.with_mut(|list| {
        if let Some(i) = list.iter().position(|m| m.path == path) {
            let pinned = list[i].pinned;
            let mut m = notas_core::note_meta(path, text, now_ms);
            m.pinned = pinned;
            list.remove(i);
            let at = if pinned {
                0
            } else {
                list.iter().position(|m| !m.pinned).unwrap_or(list.len())
            };
            list.insert(at, m);
        }
    });
}

/// Writes pending edits of the open note right away.
pub async fn flush_autosave(state: AppState) {
    if *state.save_state.peek() != SaveState::Saving {
        return;
    }
    let Some(path) = state.selected.peek().clone() else {
        return;
    };
    let mut g = state.autosave_gen;
    let gen = *g.peek() + 1;
    g.set(gen);
    let text = editor::get_text(state).await;
    write_note(state, path, text, false).await;
}

/// Synchronous flush (hide / quit paths). If the file changed on disk meanwhile, the
/// editor's text goes to a `(conflicto)` copy next to it instead of overwriting.
fn flush_now(state: AppState) {
    let pending = matches!(
        *state.save_state.peek(),
        SaveState::Saving | SaveState::Conflict
    );
    if !pending {
        return;
    }
    let (Some(v), Some(p)) = (state.vault.peek().clone(), state.selected.peek().clone()) else {
        return;
    };
    bump(state.autosave_gen);
    let full = full_text(state, &state.doc.peek());
    let known = state.disk.peek().clone();
    let mut ss = state.save_state;
    match disk::write_checked(&v, known.as_ref(), &p, &full, false) {
        Ok(Ok(stamp)) => {
            let mut st = state.disk;
            st.set(Some(stamp));
            ss.set(SaveState::Saved);
        }
        Ok(Err(_)) => {
            let copy = disk::conflict_copy_rel(&v, &p, tr(state.lang(), "conflict_word"));
            match v.write(&copy, &full) {
                Ok(()) => log::warn!("{p} changed on disk; unsaved edits written to {copy}"),
                Err(e) => log::error!("saving conflict copy {copy}: {e}"),
            }
        }
        Err(e) => {
            log::error!("saving {p}: {e}");
            ss.set(SaveState::Error);
        }
    }
}

// new notes saved while typing ------------------------------------------------------------

/// A compose capture is being written as a new note (one at a time).
static PROMOTING: AtomicBool = AtomicBool::new(false);
/// The open note is being renamed or moved.
static RENAMING: AtomicBool = AtomicBool::new(false);
/// Note created while typing with no title: (path, name last taken from its first line).
static AUTO_NAMED: Mutex<Option<(String, String)>> = Mutex::new(None);

struct Defer<F: FnMut()>(F);
impl<F: FnMut()> Drop for Defer<F> {
    fn drop(&mut self) {
        (self.0)()
    }
}

/// Waits for its turn to rename or move a note.
async fn rename_turn() -> Defer<impl FnMut()> {
    while RENAMING.swap(true, Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Defer(|| RENAMING.store(false, Ordering::SeqCst))
}

fn auto_named_path() -> Option<String> {
    AUTO_NAMED.lock().unwrap().as_ref().map(|a| a.0.clone())
}

fn set_auto_named(v: Option<(String, String)>) {
    *AUTO_NAMED.lock().unwrap() = v;
}

/// Compose mode going to a new note: writes it as a file and keeps editing that file, so
/// it autosaves like any other note. Returns `false` when it does not apply (another
/// destination, nothing typed yet) or the write failed; the caller keeps the draft then.
async fn promote_compose(state: AppState) -> bool {
    if !state.is_compose() || *state.dest.peek() != Destination::NewNote {
        return false;
    }
    let text = state.doc.peek().clone();
    if text.trim().is_empty() {
        return false;
    }
    if PROMOTING.swap(true, Ordering::SeqCst) {
        return false;
    }
    let _done = Defer(|| PROMOTING.store(false, Ordering::SeqCst));
    let Some(vault) = compose_vault(state) else {
        return false;
    };
    let title = state.title.peek().trim().to_string();
    let cap = Capture {
        title: (!title.is_empty()).then(|| title.clone()),
        body: text.clone(),
        tags: state.tags.peek().clone(),
        at: now(),
    };
    let res = blocking(
        move || -> Result<(String, Option<(disk::DiskStamp, String)>), String> {
            let rel = vault
                .save(&Destination::NewNote, &cap)
                .map_err(|e| e.to_string())?;
            let back = disk::read(&vault, &rel);
            Ok((rel, back))
        },
    )
    .await;
    let (rel, back) = match res {
        Some(Ok(v)) => v,
        Some(Err(e)) => {
            log::error!("saving new note: {e}");
            toast(
                state,
                ToastKind::Error,
                trf(state.lang(), "save_failed", &[&e]),
                None,
            );
            return false;
        }
        None => return false,
    };
    log::info!("new note saved while typing: {rel}");
    let mut cf = state.compose_folder;
    cf.set(None);
    if !state.is_compose() {
        // Another note was opened meanwhile: the stashed copy is now this file.
        let mut dr = state.draft;
        if dr.peek().as_ref().is_some_and(|(d, _, _)| *d == text) {
            dr.set(None);
        }
        let _ = std::fs::remove_file(draft_path());
        reload(state);
        return true;
    }
    let mut sel = state.selected;
    sel.set(Some(rel.clone()));
    crate::palette::remember(state, &rel);
    let name = stem(&rel);
    let mut ti = state.title;
    ti.set(name.clone());
    let mut to = state.title_orig;
    to.set(name.clone());
    let mut c = state.created;
    c.set(Some(now()));
    let mut cf = state.conflict;
    cf.set(None);
    let mut dr = state.draft;
    dr.set(None);
    let _ = std::fs::remove_file(draft_path());
    let written_body = match back {
        Some((stamp, full)) => {
            let (front, body) = notas_core::split_front_block(&full);
            let mut fr = state.front;
            fr.set(front.to_string());
            let mut tg = state.tags;
            tg.set(notas_core::frontmatter_tags(&full));
            let mut st = state.disk;
            st.set(Some(stamp));
            bump(state.disk_gen);
            body.to_string()
        }
        None => String::new(),
    };
    set_auto_named(title.is_empty().then(|| (rel.clone(), name)));
    state
        .editor()
        .send(EdCmd::SetPlaceholder(t(state, "ph_edit").to_string()));
    let mut ss = state.save_state;
    if *state.doc.peek() == written_body {
        ss.set(SaveState::Saved);
    } else {
        // Typed on meanwhile (or the file was normalized): write the editor's text.
        ss.set(SaveState::Saving);
        schedule_autosave(state);
    }
    reload(state);
    true
}

/// A note created while typing keeps its file name in step with its first line until the
/// user names it or leaves it.
fn follow_first_line(state: AppState, path: &str, text: &str) {
    if RENAMING.load(Ordering::SeqCst) {
        return;
    }
    let wanted = {
        let mut g = AUTO_NAMED.lock().unwrap();
        let Some((p, base)) = g.as_mut() else { return };
        if p != path {
            return;
        }
        match notas_core::auto_note_name(text) {
            Some(n) if n != *base => {
                *base = n.clone();
                n
            }
            _ => return,
        }
    };
    // Not while the user is editing the title field.
    if *state.title.peek() != *state.title_orig.peek() {
        return;
    }
    let mut ti = state.title;
    ti.set(wanted);
    rename_to_title(state, true);
}

/// Global shortcut: whatever was being written is saved (a new note is already a file; a
/// capture for another destination, or an old unsent draft, goes where it was headed) and
/// an empty new note opens.
pub fn fresh_note(state: AppState) {
    close_popover(state);
    let mut pane = state.pane_editor;
    pane.set(true);
    spawn_app(async move {
        finish_voice(state).await;
        while PROMOTING.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        flush_autosave(state).await;
        let (text, title, tags) = if state.is_compose() {
            (
                state.doc.peek().clone(),
                state.title.peek().trim().to_string(),
                state.tags.peek().clone(),
            )
        } else {
            state.draft.peek().clone().unwrap_or_default()
        };
        if !text.trim().is_empty() || !title.trim().is_empty() {
            let Some(vault) = compose_vault(state) else {
                return;
            };
            let dest = state.dest.peek().clone();
            let lang = state.lang();
            let cap = Capture {
                title: (!title.trim().is_empty()).then(|| title.trim().to_string()),
                body: text,
                tags,
                at: now(),
            };
            let d2 = dest.clone();
            match blocking(move || vault.save(&d2, &cap)).await {
                Some(Ok(rel)) => {
                    log::info!("pending capture saved to {rel}");
                    let msg = match &dest {
                        Destination::NewNote => trf(lang, "saved_as", &[&stem(&rel)]),
                        other => trf(lang, "saved_in", &[&dest_label(lang, other)]),
                    };
                    toast(
                        state,
                        ToastKind::Success,
                        msg,
                        Some((tr(lang, "open").to_string(), ToastAction::Open(rel))),
                    );
                }
                Some(Err(e)) => {
                    // Keep it where it is rather than lose it.
                    log::error!("saving pending capture: {e}");
                    toast(
                        state,
                        ToastKind::Error,
                        trf(lang, "save_failed", &[&e.to_string()]),
                        None,
                    );
                    return;
                }
                None => return,
            }
        }
        set_auto_named(None);
        let mut sel = state.selected;
        sel.set(None);
        let mut dr = state.draft;
        dr.set(None);
        let _ = std::fs::remove_file(draft_path());
        restore_compose(state);
        let default_dest = state.settings.peek().default_destination.clone();
        let mut d = state.dest;
        d.set(default_dest);
        let mut cf = state.compose_folder;
        cf.set(None);
        reload(state);
        state.editor().send(EdCmd::Focus);
    });
}

// compose draft persisted across restarts -------------------------------------------------

fn draft_path() -> PathBuf {
    config_dir().join("draft.json")
}

pub fn save_draft(state: AppState) {
    let (doc, title, tags) = if state.is_compose() {
        (
            state.doc.peek().clone(),
            state.title.peek().clone(),
            state.tags.peek().clone(),
        )
    } else {
        state.draft.peek().clone().unwrap_or_default()
    };
    if doc.trim().is_empty() && title.trim().is_empty() && tags.is_empty() {
        let _ = std::fs::remove_file(draft_path());
        return;
    }
    let json = serde_json::json!({ "text": doc, "title": title, "tags": tags });
    if let Err(e) = notas_core::atomic_write(&draft_path(), json.to_string().as_bytes()) {
        log::warn!("saving draft: {e}");
    }
}

pub fn load_draft() -> (String, String, Vec<String>) {
    let Ok(s) = std::fs::read_to_string(draft_path()) else {
        return Default::default();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else {
        return Default::default();
    };
    let text = v["text"].as_str().unwrap_or_default().to_string();
    let title = v["title"].as_str().unwrap_or_default().to_string();
    let tags = v["tags"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (text, title, tags)
}

/// Vault-relative path the compose capture will land in (for attachments).
fn compose_note_rel(vault: &Vault, dest: &Destination, lang: Lang) -> String {
    match dest {
        Destination::NewNote => notas_core::paths::join_rel(&vault.layout.notes_folder, "nota.md"),
        Destination::Daily => notas_core::daily_note_path_lang(&vault.layout, now().date(), lang),
        Destination::Inbox => vault.layout.inbox_file.clone(),
        Destination::Append { path } => path.clone(),
    }
}

fn current_note_rel(state: AppState, vault: &Vault) -> String {
    match state.selected.peek().clone() {
        Some(p) => p,
        None => compose_note_rel(
            compose_vault(state).as_deref().unwrap_or(vault),
            &state.dest.peek(),
            state.lang(),
        ),
    }
}

/// Name of the open vault's folder.
pub fn vault_name(state: AppState) -> String {
    state
        .vault
        .read()
        .as_ref()
        .and_then(|v| v.root.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The open vault, creating new notes in the folder chosen for this one.
fn compose_vault(state: AppState) -> Option<Arc<Vault>> {
    let mut v = state.vault.peek().clone()?;
    if let Some((key, folder)) = state.compose_folder.peek().clone() {
        if state.vault_key().as_deref() == Some(key.as_str()) {
            Arc::make_mut(&mut v).layout.notes_folder = folder;
        }
    }
    Some(v)
}

/// Folder where the new note being written will go; `None` when it is not going to a new note.
pub fn compose_folder(state: AppState) -> Option<String> {
    // Subscribes the caller.
    let _ = (state.compose_folder.read(), state.vault.read());
    (*state.dest.read() == Destination::NewNote)
        .then(|| compose_vault(state).map(|v| v.layout.notes_folder.clone()))
        .flatten()
}

pub fn set_compose_folder(state: AppState, folder: String) {
    let Some(key) = state.vault_key() else { return };
    let mut f = state.compose_folder;
    f.set(Some((key, folder)));
    set_dest(state, Destination::NewNote);
    state.editor().send(EdCmd::Focus);
}

pub fn dest_label(lang: Lang, dest: &Destination) -> String {
    match dest {
        Destination::NewNote => tr(lang, "dest_new").to_string(),
        Destination::Daily => tr(lang, "dest_daily").to_string(),
        Destination::Inbox => tr(lang, "dest_inbox").to_string(),
        Destination::Append { path } => trf(lang, "dest_append_to", &[&stem(path)]),
    }
}

/// Ctrl+Enter in compose mode: send the capture to the chosen destination.
pub fn save_capture(state: AppState) {
    if !state.is_compose() {
        // Editing: Ctrl+Enter just saves now.
        spawn_app(async move { flush_autosave(state).await });
        return;
    }
    spawn_app(async move {
        let text = editor::get_text(state).await;
        let title = state.title.peek().trim().to_string();
        let tags = state.tags.peek().clone();
        if text.trim().is_empty() && title.is_empty() {
            toast(state, ToastKind::Info, t(state, "nothing_to_save"), None);
            return;
        }
        let Some(vault) = compose_vault(state) else {
            toast(state, ToastKind::Error, t(state, "no_vault"), None);
            return;
        };
        let dest = state.dest.peek().clone();
        let lang = state.lang();
        let cap = Capture {
            title: (!title.is_empty()).then_some(title),
            body: text,
            tags,
            at: now(),
        };
        let d2 = dest.clone();
        match blocking(move || vault.save(&d2, &cap)).await {
            Some(Ok(rel)) => {
                log::info!("capture saved to {rel}");
                let mut cf = state.compose_folder;
                cf.set(None);
                let mut d = state.doc;
                d.set(String::new());
                let mut ti = state.title;
                ti.set(String::new());
                let mut tg = state.tags;
                tg.set(Vec::new());
                let mut dr = state.draft;
                dr.set(None);
                let _ = std::fs::remove_file(draft_path());
                state.editor().send(EdCmd::Set(String::new(), false));
                let msg = match &dest {
                    Destination::NewNote => trf(lang, "saved_as", &[&stem(&rel)]),
                    other => trf(lang, "saved_in", &[&dest_label(lang, other)]),
                };
                toast(
                    state,
                    ToastKind::Success,
                    msg,
                    Some((tr(lang, "open").to_string(), ToastAction::Open(rel))),
                );
                reload(state);
                if state.settings.peek().after_save == AfterSave::Hide {
                    hide_window(state);
                } else {
                    state.editor().send(EdCmd::Focus);
                }
            }
            Some(Err(e)) => {
                log::error!("saving capture: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(lang, "save_failed", &[&e.to_string()]),
                    None,
                );
            }
            None => {}
        }
    });
}

pub fn set_dest(state: AppState, dest: Destination) {
    let mut d = state.dest;
    d.set(dest);
    close_popover(state);
}

/// Alt+1..4.
pub fn dest_shortcut(state: AppState, n: u8) {
    if !state.is_compose() {
        return;
    }
    match n {
        1 => set_dest(state, Destination::NewNote),
        2 => set_dest(state, Destination::Daily),
        3 => set_dest(state, Destination::Inbox),
        _ => {
            let mut p = state.popover;
            p.set(Popover::Dest(true));
        }
    }
}

/// Title edited in edit mode: rename the file (links to it in the vault follow).
pub fn commit_title(state: AppState) {
    rename_to_title(state, false);
}

/// Renames the open note to the title field. `auto`: the name follows the first line of a
/// note created while typing (no toast, the note keeps following it).
fn rename_to_title(state: AppState, auto: bool) {
    let Some(old) = state.selected.peek().clone() else {
        return;
    };
    if !auto && auto_named_path().as_deref() == Some(old.as_str()) {
        // The user named it: stop following the first line.
        set_auto_named(None);
    }
    let new_title = state.title.peek().trim().to_string();
    let orig = state.title_orig.peek().clone();
    if new_title == orig {
        return;
    }
    let name = notas_core::sanitize_filename(&new_title);
    if name.is_empty() {
        let mut ti = state.title;
        ti.set(orig);
        return;
    }
    // Claim the new name now so the blur that follows Enter doesn't start a second rename.
    let mut claimed = state.title_orig;
    claimed.set(new_title.clone());
    spawn_app(async move {
        let _turn = rename_turn().await;
        // A rename or move just before this one may have changed the path.
        let Some(old) = state
            .selected
            .peek()
            .clone()
            .filter(|p| *p == old || (*state.title_orig.peek() == new_title && !auto))
        else {
            return;
        };
        flush_autosave(state).await;
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        let parent = old.rsplit_once('/').map_or("", |(p, _)| p).to_string();
        let wanted = notas_core::paths::join_rel(&parent, &format!("{name}.md"));
        let o = old.clone();
        let res = blocking(
            move || -> Result<(String, Option<(disk::DiskStamp, String)>), String> {
                let new_rel = if auto {
                    vault.rename_unlinked(&o, &wanted)
                } else {
                    vault.rename(&o, &wanted)
                }
                .map_err(|e| e.to_string())?;
                Ok((new_rel.clone(), disk::read(&vault, &new_rel)))
            },
        )
        .await;
        match res {
            Some(Ok((new_rel, read_back))) => {
                if !adopt_path(state, &old, &new_rel, read_back) {
                    reload(state);
                    return;
                }
                let final_name = stem(&new_rel);
                let mut ti = state.title;
                ti.set(final_name.clone());
                let mut to = state.title_orig;
                to.set(final_name.clone());
                // Keep a leading `# Old title` heading in step with the file name (not when
                // the name comes from that very line).
                let doc = state.doc.peek().clone();
                let h1 = format!("# {orig}");
                if !auto
                    && doc.lines().find(|l| !l.trim().is_empty()).map(str::trim)
                        == Some(h1.as_str())
                {
                    let renamed = doc.replacen(&h1, &format!("# {final_name}"), 1);
                    state.editor().send(EdCmd::Set(renamed.clone(), false));
                    on_doc_change(state, renamed);
                }
                if final_name != name && !auto {
                    toast(
                        state,
                        ToastKind::Info,
                        trf(state.lang(), "renamed_to", &[&final_name]),
                        None,
                    );
                }
                reload(state);
            }
            Some(Err(e)) => {
                let mut ti = state.title;
                ti.set(orig.clone());
                let mut to = state.title_orig;
                to.set(orig);
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "rename_failed", &[&e]),
                    None,
                );
                resume_autosave(state);
            }
            None => {}
        }
    });
}

/// After the file `old` became `new`: its pin, and the open note when it is that one (`true`).
fn adopt_path(
    state: AppState,
    old: &str,
    new: &str,
    read_back: Option<(disk::DiskStamp, String)>,
) -> bool {
    if let Some(k) = state.vault_key() {
        state.update_settings(|s| s.rename_pin(&k, old, new));
    }
    if let Some(a) = AUTO_NAMED.lock().unwrap().as_mut() {
        if a.0 == old {
            a.0 = new.to_string();
        }
    }
    // "Undo" of an earlier move follows the note.
    let is_undo =
        |a: &(String, ToastAction)| matches!(&a.1, ToastAction::UndoMove(at, _) if at == old);
    if state
        .toasts
        .peek()
        .iter()
        .any(|t| t.actions.iter().any(is_undo))
    {
        let name = new.rsplit('/').next().unwrap_or(new);
        let mut toasts = state.toasts;
        toasts.with_mut(|v| {
            for (_, a) in v.iter_mut().flat_map(|t| t.actions.iter_mut()) {
                if let ToastAction::UndoMove(at, back) = a {
                    if at == old {
                        *at = new.to_string();
                        let folder = notas_core::paths::parent_rel(back).to_string();
                        *back = notas_core::paths::join_rel(&folder, name);
                    }
                }
            }
        });
    }
    if state.selected.peek().as_deref() != Some(old) {
        return false;
    }
    let mut sel = state.selected;
    sel.set(Some(new.to_string()));
    if let Some((stamp, full)) = read_back {
        // The note itself may have had links rewritten; what was typed meanwhile wins.
        let typed = *state.save_state.peek() != SaveState::Saved;
        if !typed && full != full_text(state, &state.doc.peek()) {
            apply_disk_version(state, stamp, &full);
        } else {
            let mut st = state.disk;
            st.set(Some(stamp));
            bump(state.disk_gen);
        }
    }
    resume_autosave(state);
    true
}

/// Saves what was typed while the note was being renamed or moved.
fn resume_autosave(state: AppState) {
    if *state.save_state.peek() == SaveState::Saving {
        schedule_autosave(state);
    }
}

/// Moves a note to a folder of the vault (`""`: its root; created if missing).
pub fn move_note(state: AppState, path: String, folder: String) {
    close_popover(state);
    let open = state.selected.peek().as_deref() == Some(path.as_str());
    if open {
        state.editor().send(EdCmd::Focus);
    }
    if notas_core::paths::parent_rel(&path) == folder {
        return;
    }
    spawn_app(async move {
        let _turn = rename_turn().await;
        // Its name may have followed its first line meanwhile.
        let path = match state.selected.peek().clone() {
            Some(p)
                if open
                    && notas_core::paths::parent_rel(&p)
                        == notas_core::paths::parent_rel(&path) =>
            {
                match auto_named_path() {
                    Some(a) if a == p => p,
                    _ => path,
                }
            }
            _ => path,
        };
        let name = path.rsplit('/').next().unwrap_or(&path);
        let to = notas_core::paths::join_rel(&folder, name);
        relocate(state, path, to, true).await;
    });
}

/// Moves the file and says so; `undo` offers to put it back.
async fn relocate(state: AppState, from: String, to: String, undo: bool) {
    let lang = state.lang();
    if state.selected.peek().as_deref() == Some(from.as_str()) {
        flush_autosave(state).await;
        if *state.save_state.peek() == SaveState::Conflict {
            toast(state, ToastKind::Error, tr(lang, "move_conflict"), None);
            return;
        }
    }
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let f = from.clone();
    let res = blocking(move || {
        let new = vault.rename(&f, &to).map_err(|e| e.to_string())?;
        let back = disk::read(&vault, &new);
        Ok::<_, String>((new, back))
    })
    .await;
    match res {
        Some(Ok((new, back))) => {
            log::info!("note moved: {from} -> {new}");
            if adopt_path(state, &from, &new, back) {
                // A taken name gets a number.
                let name = stem(&new);
                if name != stem(&from) {
                    let (mut ti, mut to) = (state.title, state.title_orig);
                    ti.set(name.clone());
                    to.set(name);
                }
            }
            let folder = match notas_core::paths::parent_rel(&new) {
                "" => vault_name(state),
                f => f.replace('/', " › "),
            };
            let action = undo.then(|| {
                (
                    tr(lang, "undo").to_string(),
                    ToastAction::UndoMove(new.clone(), from.clone()),
                )
            });
            let text = trf(lang, "moved_note", &[&folder]);
            toast(state, ToastKind::Success, text, action);
            reload(state);
        }
        Some(Err(e)) => {
            log::error!("moving {from}: {e}");
            let text = trf(lang, "move_failed", &[&e]);
            toast(state, ToastKind::Error, text, None);
            resume_autosave(state);
        }
        None => {}
    }
}

// pins, trash, obsidian -------------------------------------------------------------------

pub fn toggle_pin(state: AppState, path: String) {
    close_popover(state);
    let Some(key) = state.vault_key() else { return };
    let pinned = state.settings.peek().is_pinned(&key, &path);
    state.update_settings(|s| s.set_pinned(&key, &path, !pinned));
    reload(state);
}

pub fn trash_note(state: AppState, path: String) {
    close_popover(state);
    spawn_app(async move {
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        if state.selected.peek().as_deref() == Some(path.as_str()) {
            // Don't let a pending autosave recreate the file.
            let mut g = state.autosave_gen;
            let gen = *g.peek() + 1;
            g.set(gen);
            let mut ss = state.save_state;
            ss.set(SaveState::Saved);
        }
        let p = path.clone();
        let res = blocking(move || vault.trash(&p).map_err(|e| e.to_string())).await;
        match res {
            Some(Ok(in_trash)) => {
                if let Some(k) = state.vault_key() {
                    if state.settings.peek().is_pinned(&k, &path) {
                        state.update_settings(|s| s.set_pinned(&k, &path, false));
                    }
                }
                if state.selected.peek().as_deref() == Some(path.as_str()) {
                    let mut sel = state.selected;
                    sel.set(None);
                    restore_compose(state);
                }
                let lang = state.lang();
                let action = Some((
                    tr(lang, "undo").to_string(),
                    ToastAction::UndoTrash(in_trash, path.clone()),
                ));
                toast(
                    state,
                    ToastKind::Info,
                    trf(lang, "moved_to_trash", &[&stem(&path)]),
                    action,
                );
                reload(state);
            }
            Some(Err(e)) => {
                log::error!("trash {path}: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "trash_failed", &[&e]),
                    None,
                );
            }
            None => {}
        }
    });
}

pub fn run_toast_action(state: AppState, id: u64, action: ToastAction) {
    dismiss_toast(state, id);
    match action {
        ToastAction::UndoTrash(in_trash, rel) => {
            spawn_app(async move {
                let Some(vault) = state.vault.peek().clone() else {
                    return;
                };
                let res =
                    blocking(move || vault.restore(&in_trash, &rel).map_err(|e| e.to_string()))
                        .await;
                match res {
                    Some(Ok(restored)) => {
                        toast(state, ToastKind::Success, t(state, "restored"), None);
                        reload(state);
                        open_note(state, restored);
                    }
                    Some(Err(e)) => toast(
                        state,
                        ToastKind::Error,
                        trf(state.lang(), "restore_failed", &[&e]),
                        None,
                    ),
                    None => {}
                }
            });
        }
        ToastAction::UndoMove(from, to) => {
            spawn_app(async move {
                let _turn = rename_turn().await;
                relocate(state, from, to, false).await;
            });
        }
        ToastAction::KeepMine(path) => resolve_conflict(state, path, true),
        ToastAction::LoadDisk(path) => resolve_conflict(state, path, false),
        ToastAction::Open(rel) => {
            show_window();
            open_note(state, rel);
        }
    }
}

pub fn open_in_obsidian(state: AppState, path: Option<String>) {
    close_popover(state);
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    if !vault.is_obsidian() {
        toast(state, ToastKind::Info, t(state, "not_obsidian"), None);
        return;
    }
    let name = vault
        .root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rel = path.unwrap_or_default();
    let url = if rel.is_empty() {
        format!("obsidian://open?vault={}", system::uri_encode(&name))
    } else {
        system::obsidian_url(&name, &rel)
    };
    system::open_url(&url);
}

pub fn reveal_note(state: AppState, path: String) {
    close_popover(state);
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    match vault.resolve(&path) {
        Ok(p) => system::reveal(&p),
        Err(e) => log::warn!("reveal {path}: {e}"),
    }
}

pub fn on_link(state: AppState, kind: &str, target: &str) {
    if kind == "doc" || (kind == "wiki" && DocKind::of(target).is_some()) {
        open_doc(state, target.to_string());
        return;
    }
    if kind == "url" {
        if !target.contains(':') && DocKind::of(target).is_some() {
            open_doc(state, target.to_string()); // [texto](archivo.pdf#page=5)
            return;
        }
        if target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("obsidian://")
            || target.starts_with("mailto:")
        {
            system::open_url(target);
        }
        return;
    }
    let name = target
        .split(['|', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let name = name.strip_suffix(".md").unwrap_or(&name).to_string();
    let paths = state.all_paths.peek().clone();
    let found = paths.iter().find(|p| {
        let pl = p.to_lowercase();
        let pl = pl.strip_suffix(".md").unwrap_or(&pl).to_string();
        pl == name || pl.rsplit('/').next() == Some(name.as_str())
    });
    match found.cloned() {
        Some(p) => open_note(state, p),
        None => toast(
            state,
            ToastKind::Info,
            trf(state.lang(), "link_missing", &[target]),
            None,
        ),
    }
}

// attachments -----------------------------------------------------------------------------

/// A pasted or dropped image the editor already shows as `![[name]]` (provisional): saves it in
/// the attachments folder and swaps the text for the final embed when it differs (another
/// name after de-duplication, a path, or a Markdown link per the vault's Obsidian settings).
/// `orig` is the dropped file's name ("" for a pasted image).
pub fn on_paste(state: AppState, name: String, orig: String, data_url: String) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let Some((head, b64)) = data_url
        .split_once(";base64,")
        .map(|(h, b)| (h.to_string(), b.to_string()))
    else {
        return;
    };
    let note_rel = current_note_rel(state, &vault);
    let lang = state.lang();
    spawn_app(async move {
        let res = blocking(move || -> Result<(String, String), String> {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.as_bytes())
                .map_err(|e| e.to_string())?;
            let file = if orig.trim().is_empty() {
                let ext = head.rsplit('/').next().unwrap_or("png");
                notas_core::pasted_image_name(lang, now(), ext)
            } else {
                orig
            };
            vault
                .save_attachment_link(&note_rel, &file, &bytes)
                .map_err(|e| e.to_string())
        })
        .await;
        match res {
            Some(Ok((rel, link))) => {
                let provisional = format!("![[{name}]]");
                if link != provisional {
                    let saved = rel.rsplit('/').next().unwrap_or(&rel).to_string();
                    state
                        .editor()
                        .send(EdCmd::RegisterMedia(saved, data_url.clone()));
                    state.editor().send(EdCmd::RegisterMedia(rel, data_url));
                    state.editor().send(EdCmd::ReplaceText(provisional, link));
                }
            }
            Some(Err(e)) => {
                log::error!("saving pasted image: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "attach_failed", &[&e]),
                    None,
                );
            }
            None => {}
        }
    });
}

pub fn attachment_url(name: &str) -> String {
    format!("/attachment/{}", system::uri_encode(name))
}

/// Opens the whiteboard for a new drawing (inserted at the cursor once saved).
pub fn new_drawing(state: AppState) {
    close_popover(state);
    let mut pane = state.pane_editor;
    pane.set(true);
    state.editor().send(EdCmd::Draw);
}

/// The whiteboard saved: `name` empty for a new drawing (a new `.svg` attachment, embedded at
/// the cursor), else the embed of the drawing that was edited (its file is rewritten).
pub fn on_drawing(state: AppState, name: String, svg: String) {
    let Some(vault) = state.vault.peek().clone() else {
        toast(state, ToastKind::Error, t(state, "no_vault"), None);
        return;
    };
    if svg.len() as u64 > notas_core::MAX_ATTACHMENT_BYTES {
        toast(
            state,
            ToastKind::Error,
            trf(state.lang(), "attach_failed", &["> 64 MB"]),
            None,
        );
        return;
    }
    let note_rel = current_note_rel(state, &vault);
    let file = format!(
        "{} {}.svg",
        t(state, "drawing_name"),
        chrono::Local::now().format("%Y%m%d %H%M%S")
    );
    spawn_app(async move {
        let existing = name.clone();
        let res = blocking(move || -> Result<Option<String>, String> {
            if !existing.is_empty() {
                let path = vault
                    .embed_path(&note_rel, &existing)
                    .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
                    .ok_or_else(|| existing.clone())?;
                notas_core::atomic_write(&path, svg.as_bytes()).map_err(|e| e.to_string())?;
                return Ok(None);
            }
            vault
                .save_attachment(&note_rel, &file, svg.as_bytes())
                .map(Some)
                .map_err(|e| e.to_string())
        })
        .await;
        match res {
            Some(Ok(Some(saved))) => {
                log::info!("drawing saved: {saved}");
                let url = attachment_url(&saved);
                state.editor().send(EdCmd::AddMedia(saved, url));
            }
            Some(Ok(None)) => log::info!("drawing updated: {name}"),
            Some(Err(e)) => {
                log::error!("saving drawing: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(state.lang(), "attach_failed", &[&e]),
                    None,
                );
            }
            None => {}
        }
    });
}

pub fn pick_image(state: AppState) {
    close_popover(state);
    spawn_app(async move {
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        let picked = rfd::AsyncFileDialog::new()
            .set_title(t(state, "pick_image"))
            .add_filter(
                t(state, "images"),
                &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"],
            )
            .pick_file()
            .await;
        let Some(file) = picked else { return };
        let note_rel = current_note_rel(state, &vault);
        let name = file.file_name();
        let path = file.path().to_path_buf();
        let res = blocking(move || -> Result<(String, String), String> {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            vault
                .save_attachment_link(&note_rel, &name, &bytes)
                .map_err(|e| e.to_string())
        })
        .await;
        match res {
            Some(Ok((rel, link))) => {
                state
                    .editor()
                    .send(EdCmd::AddEmbed(rel.clone(), attachment_url(&rel), link))
            }
            Some(Err(e)) => toast(
                state,
                ToastKind::Error,
                trf(state.lang(), "attach_failed", &[&e]),
                None,
            ),
            None => {}
        }
    });
}

// ---------------------------------------------------------------------------------------
// documents

/// Picks documents (PDF, Word, Excel...) and leaves a card for each at the cursor.
pub fn pick_document(state: AppState) {
    close_popover(state);
    spawn_app(async move {
        if state.vault.peek().is_none() {
            toast(state, ToastKind::Error, t(state, "no_vault"), None);
            return;
        }
        let picked = rfd::AsyncFileDialog::new()
            .set_title(t(state, "pick_document"))
            .add_filter(t(state, "documents"), crate::docs::DOC_EXTS)
            .pick_files()
            .await;
        for file in picked.unwrap_or_default() {
            let path = file.path().to_path_buf();
            attach_document(state, file.file_name(), move || {
                let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if size > notas_core::MAX_ATTACHMENT_BYTES {
                    return Err("> 64 MB".into());
                }
                std::fs::read(&path).map_err(|e| e.to_string())
            })
            .await;
        }
    });
}

/// A document dropped on the note (its bytes as a data URL; empty when it was too large).
pub fn on_doc_file(state: AppState, name: String, data_url: String) {
    if data_url.is_empty() {
        toast(state, ToastKind::Error, t(state, "doc_drop_large"), None);
        return;
    }
    spawn_app(async move {
        attach_document(state, name, move || {
            let (_, b64) = data_url.split_once(";base64,").ok_or("no data")?;
            base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| e.to_string())
        })
        .await;
    });
}

async fn attach_document(
    state: AppState,
    name: String,
    read: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let note_rel = current_note_rel(state, &vault);
    let res = blocking(move || {
        if DocKind::of_file(&name).is_none() {
            return Err(name);
        }
        let bytes = read()?;
        vault
            .save_attachment_link(&note_rel, &name, &bytes)
            .map_err(|e| e.to_string())
    })
    .await;
    match res {
        Some(Ok((rel, link))) => {
            state
                .editor()
                .send(EdCmd::AddEmbed(rel.clone(), attachment_url(&rel), link))
        }
        Some(Err(e)) => {
            log::error!("attaching a document: {e}");
            toast(
                state,
                ToastKind::Error,
                trf(state.lang(), "attach_failed", &[&e]),
                None,
            );
        }
        None => {}
    }
}

/// Opens the document a link of the current note points to: beside the note when Notas can show
/// it, else in its own program.
pub fn open_doc(state: AppState, target: String) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let note_rel = current_note_rel(state, &vault);
    spawn_app(async move {
        let link = target.clone();
        let v = vault.clone();
        let found = blocking(move || {
            let path = v.embed_path(&note_rel, &link)?;
            Some((v.rel_of(&path)?, path))
        })
        .await
        .flatten();
        let Some((rel, path)) = found else {
            toast(
                state,
                ToastKind::Info,
                trf(state.lang(), "doc_missing", &[&target]),
                None,
            );
            return;
        };
        let Some(kind) = DocKind::of(&rel) else {
            return;
        };
        if kind == DocKind::Other {
            system::open_document(&path);
            return;
        }
        let seq = state.doc_view.peek().as_ref().map_or(0, |d| d.seq) + 1;
        let mut view = state.doc_view;
        view.set(Some(DocView {
            name: rel.rsplit('/').next().unwrap_or(&rel).to_string(),
            page: crate::docs::page_of(&target),
            rel,
            kind,
            used: None,
            seq,
        }));
        find_doc_notes(state).await;
    });
}

/// Looks up the notes that use the open document.
pub async fn find_doc_notes(state: AppState) {
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let Some(rel) = state.doc_view.peek().as_ref().map(|d| d.rel.clone()) else {
        return;
    };
    // What was just typed counts too.
    flush_autosave(state).await;
    let wanted = rel.clone();
    let used = blocking(move || vault.notes_using(&rel).unwrap_or_default()).await;
    let mut view = state.doc_view;
    let mut open = view.write();
    if let Some(d) = open.as_mut().filter(|d| d.rel == wanted) {
        d.used = used;
    }
}

pub fn close_doc(state: AppState) {
    if state.doc_view.peek().is_none() {
        return;
    }
    if *state.popover.peek() == Popover::DocNotes {
        close_popover(state);
    }
    let mut view = state.doc_view;
    view.set(None);
    state.editor().send(EdCmd::Focus);
}

fn doc_path(state: AppState) -> Option<std::path::PathBuf> {
    let vault = state.vault.peek().clone()?;
    let rel = state.doc_view.peek().as_ref()?.rel.clone();
    vault.resolve(&rel).ok()
}

pub fn open_doc_outside(state: AppState) {
    if let Some(p) = doc_path(state) {
        system::open_document(&p);
    }
}

pub fn reveal_doc(state: AppState) {
    if let Some(p) = doc_path(state) {
        system::reveal(&p);
    }
}

/// Adds the text chosen in the document to the note as a quote with its source, or only the
/// link to the page when nothing is chosen.
pub fn cite_doc(state: AppState, text: String, page: u32) {
    let (Some(vault), Some(doc)) = (state.vault.peek().clone(), state.doc_view.peek().clone())
    else {
        return;
    };
    let note_rel = current_note_rel(state, &vault);
    let stem = doc
        .name
        .rsplit_once('.')
        .map_or(doc.name.as_str(), |(s, _)| s);
    let page = Some(page).filter(|p| *p > 0 && doc.kind == DocKind::Pdf);
    let label = match page {
        Some(p) => trf(state.lang(), "doc_page_label", &[stem, &p.to_string()]),
        None => stem.to_string(),
    };
    spawn_app(async move {
        let rel = doc.rel.clone();
        let Some(link) = blocking(move || vault.document_link(&note_rel, &rel, page, &label)).await
        else {
            return;
        };
        let quote = crate::docs::quote(&text, &link);
        state.editor().send(EdCmd::AddEmbed(
            doc.rel.clone(),
            attachment_url(&doc.rel),
            quote,
        ));
        toast(state, ToastKind::Success, t(state, "doc_cited"), None);
    });
}

// ---------------------------------------------------------------------------------------
// voice

pub fn toggle_dictation(state: AppState) {
    close_popover(state);
    let d = state.dictation.peek().clone();
    match d {
        Dictation::Idle => start_session(state, false),
        Dictation::Starting(id) | Dictation::Recording { id, .. } => {
            let mut dd = state.dictation;
            dd.set(Dictation::Stopping(id));
            voice::stop_app(id);
        }
        Dictation::Stopping(_) => {}
    }
}

/// Voice note: records the audio (a player card in the note) and types its transcription
/// below it. Stops a running session like the dictation button.
pub fn toggle_voice_note(state: AppState) {
    if matches!(*state.dictation.peek(), Dictation::Idle) {
        close_popover(state);
        start_session(state, true);
    } else {
        toggle_dictation(state);
    }
}

fn start_dictation(state: AppState) {
    start_session(state, false);
}

fn start_session(state: AppState, note: bool) {
    let mut vn = state.voice_note;
    if !voice::models_ready() {
        vn.set(note);
        let mut m = state.model;
        m.with_mut(|m| {
            m.card = true;
            m.then_dictate = true;
        });
        return;
    }
    match voice::owner() {
        Some(voice::Owner::Bridge(_)) => {
            toast(state, ToastKind::Info, t(state, "mic_busy_obsidian"), None);
            return;
        }
        Some(voice::Owner::MicTest) => voice::stop_mic_test(),
        _ => {}
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut d = state.dictation;
    d.set(Dictation::Starting(id));
    let mut e = state.elapsed;
    e.set(0);
    let device = state.settings.peek().voice.device.clone();
    let keep_audio = note || state.settings.peek().voice.keep_audio;
    vn.set(note);
    let backup = keep_audio.then(|| {
        config_dir().join(format!(
            "{BACKUP_PREFIX}{}.pcm",
            chrono::Local::now().format("%Y%m%d-%H%M%S%3f")
        ))
    });
    *BACKUP.lock().unwrap_or_else(|e| e.into_inner()) = backup.clone();
    voice::start_app(id, device, keep_audio, backup);
    if note {
        state.editor().send(EdCmd::VoiceAnchor(true));
    }
    state.editor().send(EdCmd::Focus);
}

const BACKUP_PREFIX: &str = "grabacion-";
/// The file the running recording is also written to; deleted once the audio is in the vault.
static BACKUP: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The audio of a finished session is being written to the vault.
static SAVING_AUDIO: AtomicBool = AtomicBool::new(false);

/// Takes the backup of the session that just ended (another one may start right away).
fn take_backup() -> Option<PathBuf> {
    BACKUP.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn discard_backup(backup: Option<PathBuf>) {
    if let Some(p) = backup {
        let _ = std::fs::remove_file(p);
    }
}

/// Stops a running dictation or voice note and waits until its last words and its audio are
/// in the note, so that changing notes (or quitting) neither loses them nor moves them to
/// another note.
async fn finish_voice(state: AppState) {
    let recording = matches!(
        *state.dictation.peek(),
        Dictation::Starting(_) | Dictation::Recording { .. }
    );
    if recording {
        toggle_dictation(state);
    }
    let pending = || state.dictation.peek().active() || SAVING_AUDIO.load(Ordering::SeqCst);
    if !pending() {
        return;
    }
    let start = Instant::now();
    while pending() && start.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    // The editor reports its last change ~60 ms after it.
    tokio::time::sleep(Duration::from_millis(150)).await;
}

/// Recordings left behind by a crash or a forced close become notes.
pub fn recover_recordings(state: AppState) {
    spawn_app(async move {
        // The vault opens in the background.
        for _ in 0..100 {
            if state.vault.peek().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        let title = t(state, "recovered_note").to_string();
        let audio = t(state, "voice_note_name").to_string();
        let current = BACKUP.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let saved = blocking(move || {
            let mut saved = Vec::new();
            for f in std::fs::read_dir(config_dir())
                .into_iter()
                .flatten()
                .flatten()
            {
                let name = f.file_name().to_string_lossy().into_owned();
                let Some(stamp) = name
                    .strip_prefix(BACKUP_PREFIX)
                    .and_then(|n| n.strip_suffix(".pcm"))
                else {
                    continue;
                };
                if current.as_deref() == Some(f.path().as_path()) {
                    continue;
                }
                let Ok(bytes) = std::fs::read(f.path()) else {
                    continue;
                };
                if let Some(wav) = notas_voice::recover_pcm(&bytes) {
                    let stamp: String = stamp.chars().take(15).collect();
                    let rel = notas_core::paths::join_rel(
                        &vault.layout.notes_folder,
                        &format!("{title} {stamp}.md"),
                    );
                    let res = vault
                        .save_attachment(&rel, &format!("{audio} {stamp}.wav"), &wav)
                        .and_then(|a| vault.create_note(&rel, &format!("![[{a}]]\n")));
                    match res {
                        Ok(rel) => {
                            log::info!("interrupted recording saved to {rel}");
                            saved.push(rel);
                        }
                        Err(e) => {
                            log::error!("recovering {name}: {e}");
                            continue; // keep it for the next start
                        }
                    }
                }
                let _ = std::fs::remove_file(f.path());
            }
            saved
        })
        .await
        .unwrap_or_default();
        if let Some(rel) = saved.last().cloned() {
            toast_full(
                state,
                ToastKind::Info,
                t(state, "recovered_toast"),
                vec![(t(state, "open").to_string(), ToastAction::Open(rel))],
                true,
            );
            reload(state);
        }
    });
}

fn friendly_voice_error(state: AppState, e: &str) -> String {
    let l = e.to_lowercase();
    let key = if l.contains("no input device")
        || l.contains("no default input")
        || l.contains("device not available")
        || l.contains("no microphone")
    {
        "voice_no_mic"
    } else if l.contains("onnx")
        || l.contains("onnxruntime")
        || l.contains("model")
        || l.contains("parakeet")
    {
        "voice_model_error"
    } else {
        "voice_error"
    };
    trf(state.lang(), key, &[e])
}

fn handle_voice(state: AppState, id: u64, ev: VoiceEvent) {
    let cur = state.dictation.peek().clone();
    if cur.id() != Some(id) {
        return;
    }
    if let Dictation::Starting(_) = cur {
        let mut d = state.dictation;
        let since = Instant::now();
        d.set(Dictation::Recording { id, since });
        // The clock, only while recording.
        spawn_app(async move {
            while matches!(&*state.dictation.peek(), Dictation::Recording { id: i, .. } if *i == id)
            {
                let s = since.elapsed().as_secs();
                let mut e = state.elapsed;
                if *e.peek() != s {
                    e.set(s);
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
    }
    match ev {
        VoiceEvent::Level(l) => {
            let mut lv = state.level;
            lv.set(l.clamp(0.0, 1.0));
        }
        VoiceEvent::SpeechStart => {}
        VoiceEvent::Partial(t) => state.editor().send(EdCmd::Ghost(t)),
        VoiceEvent::Final(t) => {
            if t.trim().is_empty() {
                state.editor().send(EdCmd::Ghost(String::new()));
            } else {
                state.editor().send(EdCmd::Commit(t));
            }
        }
        VoiceEvent::Error(e) => {
            log::warn!("dictation error: {e}");
            toast(
                state,
                ToastKind::Error,
                friendly_voice_error(state, &e),
                None,
            );
        }
        VoiceEvent::Stopped => {
            if !matches!(*state.dictation.peek(), Dictation::Stopping(_)) {
                let mut d = state.dictation;
                d.set(Dictation::Stopping(id));
                voice::stop_app(id);
            }
        }
    }
}

fn on_voice_stopped(state: AppState, id: u64, wav: Option<Vec<u8>>) {
    if state.dictation.peek().id() != Some(id) {
        return;
    }
    let mut d = state.dictation;
    d.set(Dictation::Idle);
    let mut lv = state.level;
    lv.set(0.0);
    state.editor().send(EdCmd::Ghost(String::new()));
    let note = *state.voice_note.peek();
    let mut vn = state.voice_note;
    vn.set(false);
    // Kept on disk when the audio cannot be saved: the next start recovers it.
    let backup = take_backup();
    let Some(wav) = wav else {
        if note {
            state.editor().send(EdCmd::VoiceAnchor(false));
        }
        return;
    };
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    let note_rel = current_note_rel(state, &vault);
    let name = format!(
        "{} {}.wav",
        t(state, "voice_note_name"),
        chrono::Local::now().format("%Y%m%d %H%M%S")
    );
    SAVING_AUDIO.store(true, Ordering::SeqCst);
    spawn_app(async move {
        let _done = Defer(|| SAVING_AUDIO.store(false, Ordering::SeqCst));
        let res = blocking(move || {
            vault
                .save_attachment(&note_rel, &name, &wav)
                .map_err(|e| e.to_string())
        })
        .await;
        match res {
            Some(Ok(saved)) => {
                discard_backup(backup);
                let url = attachment_url(&saved);
                state.editor().send(if note {
                    EdCmd::AddMediaAtAnchor(saved, url)
                } else {
                    EdCmd::AddMedia(saved, url)
                });
            }
            Some(Err(e)) => toast(
                state,
                ToastKind::Error,
                trf(state.lang(), "attach_failed", &[&e]),
                None,
            ),
            None => {}
        }
    });
}

pub fn download_models(state: AppState) {
    let mut m = state.model;
    m.with_mut(|m| {
        m.card = true;
        m.downloading = true;
        m.error = None;
    });
    voice::start_download();
}

pub fn cancel_download(state: AppState) {
    voice::cancel_download();
    let mut m = state.model;
    m.with_mut(|m| m.then_dictate = false);
}

// ---------------------------------------------------------------------------------------
// AI

pub fn ai_label(lang: Lang, action: &Action) -> String {
    let key = match action {
        Action::Improve => "ai_improve",
        Action::Fix => "ai_fix",
        Action::Summarize => "ai_summarize",
        Action::Tasks => "ai_tasks",
        Action::Format => "ai_format",
        Action::Translate(_) => "ai_translate",
        Action::Continue => "ai_continue",
        Action::TitleTags => "ai_title_tags",
        Action::Ask(_) => "ai_ask",
    };
    tr(lang, key).to_string()
}

pub fn run_ai(state: AppState, action: Action) {
    close_popover(state);
    let provider = ai::provider(&state.settings.peek().ai);
    if provider == notas_ai::Provider::Off {
        toast(state, ToastKind::Info, t(state, "ai_off_hint"), None);
        let mut s = state.settings_open;
        s.set(Some(SettingsTab::Ai));
        return;
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let lang = state.lang();
    let label = ai_label(lang, &action);
    spawn_app(async move {
        let sel = editor::get_selection(state).await;
        let on_selection = !sel.trim().is_empty() && !matches!(action, Action::TitleTags);
        let text = if on_selection {
            sel
        } else {
            editor::get_text(state).await
        };
        if text.trim().is_empty() {
            toast(state, ToastKind::Info, t(state, "ai_empty"), None);
            return;
        }
        let mut a = state.ai;
        a.set(AiUi::Running {
            id,
            label: label.clone(),
        });
        let title_tags = matches!(action, Action::TitleTags);
        let mut ctx = state.ai_ctx;
        ctx.set((on_selection, title_tags, text.clone()));
        ai::run(id, provider, action, text, lang_code(lang));
    });
}

fn on_ai_done(state: AppState, id: u64, res: Result<String, String>) {
    let label = match &*state.ai.peek() {
        AiUi::Running { id: rid, label } if *rid == id => label.clone(),
        _ => return,
    };
    let (on_selection, title_tags, _) = state.ai_ctx.peek().clone();
    let mut a = state.ai;
    a.set(match res {
        Ok(text) => AiUi::Result {
            label,
            text,
            title_tags,
            on_selection,
        },
        Err(e) => AiUi::Error(e),
    });
}

/// Another note opens: a result made for the previous one must not be applied to it.
fn clear_ai(state: AppState) {
    let mut a = state.ai;
    if !matches!(*a.peek(), AiUi::Idle) {
        a.set(AiUi::Idle);
    }
}

pub fn ai_replace(state: AppState) {
    let AiUi::Result {
        text,
        on_selection,
        title_tags,
        ..
    } = state.ai.peek().clone()
    else {
        return;
    };
    if title_tags {
        apply_title_tags(state, &text);
    } else if on_selection {
        state.editor().send(EdCmd::ReplaceSelection(text));
    } else {
        state.editor().send(EdCmd::ReplaceAll(text));
    }
    let mut a = state.ai;
    a.set(AiUi::Idle);
}

pub fn ai_insert_below(state: AppState) {
    let AiUi::Result {
        text, on_selection, ..
    } = state.ai.peek().clone()
    else {
        return;
    };
    if on_selection {
        let src = state.ai_ctx.peek().2.clone();
        state
            .editor()
            .send(EdCmd::ReplaceSelection(format!("{src}\n\n{text}")));
    } else {
        state.editor().send(EdCmd::AppendEnd(format!("{text}\n")));
    }
    let mut a = state.ai;
    a.set(AiUi::Idle);
}

pub fn ai_copy(state: AppState) {
    if let AiUi::Result {
        text, title_tags, ..
    } = state.ai.peek().clone()
    {
        let text = if title_tags {
            notas_ai::parse_title_tags(&text)
                .map(|tt| {
                    let tags: Vec<String> = tt.tags.iter().map(|t| format!("#{t}")).collect();
                    format!("{}\n{}", tt.title, tags.join(" "))
                })
                .unwrap_or(text)
        } else {
            text
        };
        state.shell().send(ShellCmd::Copy(text));
        toast(state, ToastKind::Success, t(state, "copied"), None);
    }
}

fn apply_title_tags(state: AppState, json: &str) {
    let Some(tt) = notas_ai::parse_title_tags(json) else {
        return;
    };
    let mut ti = state.title;
    ti.set(tt.title.clone());
    if state.is_compose() {
        let mut tg = state.tags;
        tg.with_mut(|v| {
            for t in tt.tags {
                if !v.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                    v.push(t);
                }
            }
        });
    } else {
        let mut tags = state.tags.peek().clone();
        for t in tt.tags {
            if !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                tags.push(t);
            }
        }
        set_note_tags(state, tags);
        commit_title(state);
    }
}

// ---------------------------------------------------------------------------------------
// global shortcut

/// Registers the global shortcut `s` (replacing the current one). On failure the previous
/// shortcut stays active and an i18n key is returned.
pub fn register_hotkey(state: AppState, s: &str) -> Result<(), &'static str> {
    let hk = system::parse_hotkey(s)?;
    let win = dioxus::desktop::window();
    let mut handle = state.hotkey_handle;
    let old = *handle.peek();
    if let Some(h) = old {
        win.remove_shortcut(h);
    }
    match win.create_shortcut(hk, |st| {
        if st == dioxus::desktop::HotKeyState::Pressed {
            crate::bus::send(AppEvent::HotkeyToggle);
        }
    }) {
        Ok(h) => {
            handle.set(Some(h));
            Ok(())
        }
        Err(e) => {
            log::warn!("registering shortcut {s}: {e:?}");
            handle.set(None);
            // Put the previous one back.
            let prev = system::effective_hotkey(&state.settings.peek().hotkey);
            if prev != s {
                if let Ok(phk) = system::parse_hotkey(&prev) {
                    if let Ok(h) = win.create_shortcut(phk, |st| {
                        if st == dioxus::desktop::HotKeyState::Pressed {
                            crate::bus::send(AppEvent::HotkeyToggle);
                        }
                    }) {
                        handle.set(Some(h));
                    }
                }
            }
            Err("hotkey_conflict")
        }
    }
}

// ---------------------------------------------------------------------------------------
// keyboard & bus

pub fn on_key(state: AppState, combo: &str) {
    match combo {
        "Mod+N" => new_note(state, true),
        "Mod+Enter" => save_capture(state),
        "Mod+F" => {
            let mut pane = state.pane_editor;
            pane.set(false);
            state
                .shell()
                .send(ShellCmd::Focus(".search-input".into(), true));
        }
        "Mod+J" => {
            let mut p = state.popover;
            let open = matches!(*p.peek(), Popover::Ai(_));
            p.set(if open {
                Popover::None
            } else {
                Popover::Ai(None)
            });
        }
        "Mod+Shift+Space" => toggle_dictation(state),
        "Mod+Shift+R" => toggle_voice_note(state),
        "Mod+Shift+D" => new_drawing(state),
        "Mod+Shift+G" => crate::review::add_word(state),
        "Mod+Shift+T" => cycle_theme(state),
        "Mod+\\" => toggle_sidebar(state),
        "Mod+," => {
            let mut s = state.settings_open;
            s.set(Some(SettingsTab::General));
        }
        "Mod+O" | "Mod+P" => crate::palette::toggle(state, crate::palette::Mode::Notes),
        "Mod+Shift+N" => crate::palette::open(
            state,
            crate::palette::Mode::Templates(crate::palette::TemplateUse::NewNote),
        ),
        "Alt+1" => dest_shortcut(state, 1),
        "Alt+2" => dest_shortcut(state, 2),
        "Alt+3" => dest_shortcut(state, 3),
        "Alt+4" => dest_shortcut(state, 4),
        "Escape" => escape(state),
        _ => {}
    }
}

/// Narrow windows slide the sidebar over the content; wide ones collapse it (remembered).
pub fn toggle_sidebar(state: AppState) {
    let win = dioxus::desktop::window();
    let w = win
        .window
        .inner_size()
        .to_logical::<f64>(win.window.scale_factor())
        .width;
    if w < 760.0 {
        let mut o = state.side_open;
        let v = !*o.peek();
        o.set(v);
    } else {
        state.update_settings(|s| s.side_collapsed = !s.side_collapsed);
    }
}

fn escape(state: AppState) {
    if state.palette.peek().is_some() {
        crate::palette::close(state, true);
    } else if *state.popover.peek() != Popover::None {
        close_popover(state);
    } else if !matches!(*state.ai.peek(), AiUi::Idle)
        && !matches!(*state.ai.peek(), AiUi::Running { .. })
    {
        let mut a = state.ai;
        a.set(AiUi::Idle);
    } else if crate::review::REVIEW.peek().is_some() {
        crate::review::close();
    } else if crate::history::HISTORY.peek().is_some() {
        crate::history::close();
    } else if state.sync_sheet.peek().is_some() {
        crate::sync::close_sheet(state);
    } else if state.settings_open.peek().is_some() {
        let mut s = state.settings_open;
        s.set(None);
    } else if *state.side_open.peek() {
        let mut s = state.side_open;
        s.set(false);
    } else if state.model.peek().card && !state.model.peek().downloading {
        let mut m = state.model;
        m.with_mut(|m| m.card = false);
    } else if state.dictation.peek().active() {
        toggle_dictation(state);
    } else {
        hide_window(state);
    }
}

pub fn handle_event(state: AppState, ev: AppEvent) {
    match ev {
        AppEvent::HotkeyToggle => toggle_window(state),
        AppEvent::SecondInstance => show_window(),
        AppEvent::TrayNew => {
            show_window();
            new_note(state, true);
        }
        AppEvent::TrayNotes => {
            show_window();
            let mut pane = state.pane_editor;
            pane.set(false);
            reload(state);
        }
        AppEvent::TrayDictate => {
            show_window();
            new_note(state, true);
            if !state.dictation.peek().active() {
                start_dictation(state);
            }
        }
        AppEvent::Update(e) => crate::update::on_event(state, e),
        AppEvent::Quit => quit(state),
        AppEvent::TraySync => crate::sync::sync_all(state),
        AppEvent::SyncDue(folder) => crate::sync::run_sync(state, folder, false),
        AppEvent::Voice(id, ev) => handle_voice(state, id, ev),
        AppEvent::VoiceStartFailed(id, e) => {
            if state.dictation.peek().id() == Some(id) {
                let mut d = state.dictation;
                d.set(Dictation::Idle);
                discard_backup(take_backup());
                let mut vn = state.voice_note;
                if *vn.peek() {
                    vn.set(false);
                    state.editor().send(EdCmd::VoiceAnchor(false));
                }
                toast(
                    state,
                    ToastKind::Error,
                    friendly_voice_error(state, &e),
                    None,
                );
            }
        }
        AppEvent::VoiceStopped(id, wav) => on_voice_stopped(state, id, wav),
        AppEvent::ModelProgress(done, total) => {
            let mut m = state.model;
            m.with_mut(|m| {
                m.downloading = true;
                m.done = done;
                m.total = total;
            });
        }
        AppEvent::ModelDone(err) => {
            let mut m = state.model;
            let then = state.model.peek().then_dictate;
            match err {
                None => {
                    m.with_mut(|m| {
                        m.downloading = false;
                        m.card = false;
                        m.error = None;
                        m.then_dictate = false;
                    });
                    toast(state, ToastKind::Success, t(state, "model_ready"), None);
                    if then {
                        // Whatever was asked for before the download: dictation or voice note.
                        let note = *state.voice_note.peek();
                        start_session(state, note);
                    }
                }
                Some(e) => m.with_mut(|m| {
                    m.downloading = false;
                    m.error = (e != "cancelled").then_some(e);
                }),
            }
        }
        AppEvent::AiDone(id, res) => on_ai_done(state, id, res),
        AppEvent::AiTestDone(res) => {
            let mut s = state.ai_test;
            s.set(Some(res));
        }
        AppEvent::MicTest(ev) => {
            let mut mt = state.mic_test;
            match ev {
                VoiceEvent::Level(l) => mt.with_mut(|m| m.level = l),
                VoiceEvent::Partial(t) | VoiceEvent::Final(t) if !t.trim().is_empty() => {
                    mt.with_mut(|m| m.text = t)
                }
                VoiceEvent::Error(e) => {
                    mt.with_mut(|m| m.error = Some(friendly_voice_error(state, &e)))
                }
                VoiceEvent::Stopped => mt.with_mut(|m| {
                    m.running = false;
                    m.level = 0.0;
                }),
                _ => {}
            }
        }
    }
}

thread_local! {
    static APP_SCOPE: std::cell::Cell<Option<ScopeId>> = const { std::cell::Cell::new(None) };
}

/// Remembers the root component's scope; app-level tasks are spawned there so closing the popover
/// or panel that started them does not cancel them.
pub fn set_app_scope() {
    APP_SCOPE.with(|s| s.set(Some(current_scope_id())));
}

pub(crate) fn spawn_app(fut: impl std::future::Future<Output = ()> + 'static) {
    match APP_SCOPE.with(|s| s.get()) {
        Some(id) => {
            Runtime::current().in_scope(id, || spawn(fut));
        }
        None => {
            spawn(fut);
        }
    }
}

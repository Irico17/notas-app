//! Rust side of the CodeMirror bridge: one long-lived `document::eval` channel.

use std::collections::HashMap;

use dioxus::prelude::*;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::oneshot;

use crate::actions;
use crate::i18n::tr;
use crate::js;
use crate::state::AppState;

/// Commands for the editor.
#[derive(Debug)]
pub enum EdCmd {
    /// Replace the document silently (no change event); `true` puts the cursor at the start.
    Set(String, bool),
    /// Replace the document silently keeping the cursor (file changed on disk).
    Reload(String),
    /// Time margin labels: (1-based line, "HH:mm").
    Margin(Vec<(usize, String)>),
    Focus,
    Ghost(String),
    Commit(String),
    /// Insert `![[name]]` and render it from `url`.
    AddMedia(String, String),
    /// Like `AddMedia`, where the voice note started (above its transcription).
    AddMediaAtAnchor(String, String),
    /// Voice note starts (`true`: remember where) / ends without audio (`false`).
    VoiceAnchor(bool),
    /// Register name → url without touching the text.
    RegisterMedia(String, String),
    /// Replace the whole document and report the change.
    ReplaceAll(String),
    /// Replace the whole document as a normal edit (undoable with Ctrl+Z).
    ReplaceDoc(String),
    ReplaceSelection(String),
    /// Append a block at the end of the document.
    AppendEnd(String),
    ToggleTask,
    /// Insert the embed `text` (its file `name` rendered from `url`) on its own line.
    AddEmbed(String, String, String),
    /// Replace the first occurrence of a text (undoable edit).
    ReplaceText(String, String),
    /// Note paths for `[[` completion.
    SetNotes(Vec<String>),
    SetPlaceholder(String),
    /// Insert text at the cursor (replacing the selection).
    Insert(String),
    /// Select a 1-based line and scroll it into view.
    GotoLine(usize),
    /// Insert an empty table at the cursor.
    InsertTable,
    /// Open the whiteboard for a new drawing.
    Draw,
    /// Current document text.
    Get(oneshot::Sender<String>),
    /// Selected text ("" when nothing is selected).
    Selection(oneshot::Sender<String>),
    /// Selected text, or the word at the cursor.
    Word(oneshot::Sender<String>),
}

#[derive(Deserialize)]
struct JsMsg {
    ev: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    data: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    id: u64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    orig: String,
}

/// The editor coroutine (started once by the root component).
pub async fn run(mut rx: UnboundedReceiver<EdCmd>) {
    let state = consume_context::<AppState>();
    let mut eval = document::eval(js::EDITOR_BRIDGE);
    let lang = state.lang();
    let init = json!({
        "value": state.doc.peek().clone(),
        "lang": if lang == notas_core::Lang::En { "en" } else { "es" },
        "placeholder": tr(lang, "ph_compose"),
    });
    if let Err(e) = eval.send(init) {
        log::error!("editor bridge: {e:?}");
    }
    let mut pending: HashMap<u64, oneshot::Sender<String>> = HashMap::new();
    let mut next_id: u64 = 1;
    loop {
        tokio::select! {
            cmd = rx.next() => {
                let Some(cmd) = cmd else { break };
                let msg = match cmd {
                    EdCmd::Set(text, start) => json!({"op": "set", "text": text, "start": start}),
                    EdCmd::Reload(text) => json!({"op": "reload", "text": text}),
                    EdCmd::Margin(items) => json!({"op": "margin", "items": items}),
                    EdCmd::Focus => json!({"op": "focus"}),
                    EdCmd::Ghost(text) => json!({"op": "ghost", "text": text}),
                    EdCmd::Commit(text) => json!({"op": "commit", "text": text}),
                    EdCmd::AddMedia(name, url) => json!({"op": "media", "name": name, "url": url}),
                    EdCmd::AddMediaAtAnchor(name, url) => json!({"op": "media", "name": name, "url": url, "anchor": true}),
                    EdCmd::VoiceAnchor(on) => json!({"op": "voiceAnchor", "on": on}),
                    EdCmd::RegisterMedia(name, url) => json!({"op": "register", "name": name, "url": url}),
                    EdCmd::ReplaceAll(text) => json!({"op": "replaceAll", "text": text}),
                    EdCmd::ReplaceDoc(text) => json!({"op": "replaceDoc", "text": text}),
                    EdCmd::ReplaceSelection(text) => json!({"op": "replaceSel", "text": text}),
                    EdCmd::AppendEnd(text) => json!({"op": "appendEnd", "text": text}),
                    EdCmd::ToggleTask => json!({"op": "task"}),
                    EdCmd::AddEmbed(name, url, text) => json!({"op": "media", "name": name, "url": url, "text": text}),
                    EdCmd::ReplaceText(from, to) => json!({"op": "replaceText", "from": from, "to": to}),
                    EdCmd::SetNotes(list) => json!({"op": "notes", "list": list}),
                    EdCmd::SetPlaceholder(text) => json!({"op": "placeholder", "text": text}),
                    EdCmd::Insert(text) => json!({"op": "insert", "text": text}),
                    EdCmd::GotoLine(line) => json!({"op": "gotoLine", "line": line}),
                    EdCmd::InsertTable => json!({"op": "table"}),
                    EdCmd::Draw => json!({"op": "draw"}),
                    EdCmd::Get(tx) => {
                        let id = next_id;
                        next_id += 1;
                        pending.insert(id, tx);
                        json!({"op": "get", "id": id})
                    }
                    EdCmd::Selection(tx) => {
                        let id = next_id;
                        next_id += 1;
                        pending.insert(id, tx);
                        json!({"op": "sel", "id": id})
                    }
                    EdCmd::Word(tx) => {
                        let id = next_id;
                        next_id += 1;
                        pending.insert(id, tx);
                        json!({"op": "word", "id": id})
                    }
                };
                if let Err(e) = eval.send(msg) {
                    log::error!("editor bridge send: {e:?}");
                }
            }
            msg = eval.recv::<JsMsg>() => {
                let m = match msg {
                    Ok(m) => m,
                    Err(e) => {
                        log::error!("editor bridge closed: {e:?}");
                        break;
                    }
                };
                match m.ev.as_str() {
                    "ready" => {
                        crate::startup_mark("editor ready");
                        let mut r = state.editor_ready;
                        r.set(true);
                        actions::on_editor_ready(state);
                    }
                    "change" => actions::on_doc_change(state, m.value),
                    "paste" => actions::on_paste(state, m.name, m.orig, m.data),
                    "docfile" => actions::on_doc_file(state, m.name, m.data),
                    "link" => actions::on_link(state, &m.kind, &m.target),
                    "drawing" => actions::on_drawing(state, m.name, m.data),
                    "board" => {
                        let mut b = state.board_open;
                        b.set(m.value == "open");
                    }
                    "reply" => {
                        if let Some(tx) = pending.remove(&m.id) {
                            let _ = tx.send(m.text);
                        }
                    }
                    "error" => log::error!("editor js: {}", m.msg),
                    other => log::debug!("editor bridge: unknown event {other}"),
                }
            }
        }
    }
}

/// Asks the editor for its current text (falls back to the mirrored text).
pub async fn get_text(state: AppState) -> String {
    let (tx, rx) = oneshot::channel();
    state.editor().send(EdCmd::Get(tx));
    match tokio::time::timeout(std::time::Duration::from_secs(2), rx).await {
        Ok(Ok(t)) => t,
        _ => state.doc.peek().clone(),
    }
}

/// Asks the editor for the selected text.
pub async fn get_selection(state: AppState) -> String {
    let (tx, rx) = oneshot::channel();
    state.editor().send(EdCmd::Selection(tx));
    match tokio::time::timeout(std::time::Duration::from_secs(2), rx).await {
        Ok(Ok(t)) => t,
        _ => String::new(),
    }
}

/// Asks the editor for the selected text, or the word at the cursor.
pub async fn get_word(state: AppState) -> String {
    let (tx, rx) = oneshot::channel();
    state.editor().send(EdCmd::Word(tx));
    match tokio::time::timeout(std::time::Duration::from_secs(2), rx).await {
        Ok(Ok(t)) => t,
        _ => String::new(),
    }
}

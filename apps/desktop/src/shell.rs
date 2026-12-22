//! Shell channel: keyboard shortcuts from the webview, theme attributes, focus, clipboard.

use dioxus::prelude::*;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;

use crate::actions;
use crate::js;
use crate::state::AppState;

#[derive(Debug)]
pub enum ShellCmd {
    /// (theme, "light"|"dark", Ficha dark tone, "es"|"en")
    Theme(&'static str, &'static str, &'static str, &'static str),
    /// Focus a CSS selector (and select its text).
    Focus(String, bool),
    Copy(String),
}

#[derive(Deserialize)]
struct JsMsg {
    ev: String,
    #[serde(default)]
    combo: String,
}

pub async fn run(mut rx: UnboundedReceiver<ShellCmd>) {
    let state = consume_context::<AppState>();
    let mut eval = document::eval(js::SHELL);
    loop {
        tokio::select! {
            cmd = rx.next() => {
                let Some(cmd) = cmd else { break };
                let msg = match cmd {
                    ShellCmd::Theme(theme, appearance, tone, lang) => json!({"op": "theme", "theme": theme, "appearance": appearance, "tone": tone, "lang": lang}),
                    ShellCmd::Focus(sel, select) => json!({"op": "focus", "sel": sel, "select": select}),
                    ShellCmd::Copy(text) => json!({"op": "copy", "text": text}),
                };
                if let Err(e) = eval.send(msg) {
                    log::error!("shell send: {e:?}");
                }
            }
            msg = eval.recv::<JsMsg>() => {
                match msg {
                    Ok(m) if m.ev == "key" => actions::on_key(state, &m.combo),
                    Ok(_) => {}
                    Err(e) => {
                        log::error!("shell channel closed: {e:?}");
                        break;
                    }
                }
            }
        }
    }
}

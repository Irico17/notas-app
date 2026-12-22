//! Local voice bridge for the Obsidian plugin.
//!
//! A WebSocket server on `127.0.0.1:<random port>`; `{port, token}` are written to
//! `<config>/bridge.json`. Clients connect to `ws://127.0.0.1:<port>/?token=<token>` (only
//! no Origin or an `app://obsidian…` Origin is accepted), then send `{"type":"start"}` /
//! `{"type":"stop"}` and receive `{"type":"partial"|"final"|"level"|"error"|"stopped"|"started", ...}`.
//! One dictation at a time (the microphone is shared with the app).

use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notas_voice::{LiveOptions, VoiceEvent};
use serde_json::json;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::{Error as WsError, Message};

use crate::prefs::config_dir;
use crate::voice::{self, Owner};

struct Server {
    stop: Arc<AtomicBool>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
static DEVICE: Mutex<Option<String>> = Mutex::new(None);
static NEXT_CONN: AtomicU64 = AtomicU64::new(1);

fn bridge_file() -> std::path::PathBuf {
    config_dir().join("bridge.json")
}

/// Microphone used for bridge sessions (follows the app setting).
pub fn set_device(device: Option<String>) {
    if let Ok(mut g) = DEVICE.lock() {
        *g = device;
    }
}

/// Starts or stops the server.
pub fn set_enabled(on: bool) {
    let Ok(mut g) = SERVER.lock() else { return };
    match (on, g.is_some()) {
        (true, false) => match start() {
            Ok(s) => *g = Some(s),
            Err(e) => log::error!("voice bridge: {e}"),
        },
        (false, true) => {
            if let Some(s) = g.take() {
                s.stop.store(true, Ordering::SeqCst);
            }
            let _ = std::fs::remove_file(bridge_file());
        }
        _ => {}
    }
}

/// Removes `bridge.json` (on quit).
pub fn shutdown() {
    set_enabled(false);
}

fn token() -> String {
    let mut b = [0u8; 24];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn start() -> std::io::Result<Server> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let tok = token();
    let info = json!({ "port": port, "token": tok, "pid": std::process::id(), "version": env!("CARGO_PKG_VERSION") });
    notas_core::atomic_write(
        &bridge_file(),
        serde_json::to_string_pretty(&info)
            .unwrap_or_default()
            .as_bytes(),
    )
    .map_err(|e| std::io::Error::other(e.to_string()))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    std::thread::Builder::new()
        .name("notas-bridge".into())
        .spawn(move || {
            log::info!("voice bridge listening on 127.0.0.1:{port}");
            while !stop2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let tok = tok.clone();
                        let stop = stop2.clone();
                        let _ = std::thread::Builder::new()
                            .name("notas-bridge-conn".into())
                            .spawn(move || serve(stream, &tok, stop));
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(120))
                    }
                    Err(e) => {
                        log::warn!("voice bridge accept: {e}");
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
            }
            log::info!("voice bridge stopped");
        })?;
    Ok(Server { stop })
}

fn origin_ok(origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(o) => o.starts_with("app://obsidian"),
    }
}

fn query_token(req: &Request) -> Option<String> {
    req.uri()
        .query()?
        .split('&')
        .find_map(|kv| kv.strip_prefix("token=").map(str::to_string))
}

fn reject(status: StatusCode, msg: &str) -> ErrorResponse {
    let mut r = ErrorResponse::new(Some(msg.to_string()));
    *r.status_mut() = status;
    r
}

fn serve(stream: TcpStream, tok: &str, stop: Arc<AtomicBool>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let callback = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let origin = req.headers().get("origin").and_then(|v| v.to_str().ok());
        if !origin_ok(origin) {
            log::warn!("voice bridge: rejected origin {origin:?}");
            return Err(reject(StatusCode::FORBIDDEN, "origin not allowed"));
        }
        if query_token(req).as_deref() != Some(tok) {
            log::warn!("voice bridge: bad token");
            return Err(reject(StatusCode::UNAUTHORIZED, "bad token"));
        }
        Ok(resp)
    };
    let mut ws = match tungstenite::accept_hdr(stream, callback) {
        Ok(ws) => ws,
        Err(e) => {
            log::debug!("voice bridge handshake: {e}");
            return;
        }
    };
    let _ = ws
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(40)));
    let id = NEXT_CONN.fetch_add(1, Ordering::SeqCst);
    let owner = Owner::Bridge(id);
    let (tx, rx) = mpsc::channel::<VoiceEvent>();
    let tx = Mutex::new(tx);
    let tx = Arc::new(tx);
    let mut active = false;
    let send = |ws: &mut tungstenite::WebSocket<TcpStream>, v: serde_json::Value| {
        ws.send(Message::text(v.to_string()))
    };
    if send(
        &mut ws,
        json!({"type": "hello", "version": env!("CARGO_PKG_VERSION")}),
    )
    .is_err()
    {
        return;
    }
    loop {
        if stop.load(Ordering::SeqCst) {
            let _ = ws.close(None);
            break;
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let kind = serde_json::from_str::<serde_json::Value>(t.as_str())
                    .ok()
                    .and_then(|v| v["type"].as_str().map(str::to_string))
                    .unwrap_or_default();
                match kind.as_str() {
                    "start" if !active => {
                        if !voice::models_ready() {
                            let _ = send(
                                &mut ws,
                                json!({"type": "error", "code": "models_missing", "message": "Voice models are not downloaded. Open Notas › Settings › Voice."}),
                            );
                            continue;
                        }
                        let device = DEVICE.lock().ok().and_then(|g| g.clone());
                        let tx2 = tx.clone();
                        let cb = Box::new(move |ev: VoiceEvent| {
                            if let Ok(t) = tx2.lock() {
                                let _ = t.send(ev);
                            }
                        });
                        match voice::start(
                            owner,
                            LiveOptions {
                                device,
                                keep_audio: false,
                                backup: None,
                            },
                            cb,
                        ) {
                            Ok(()) => {
                                active = true;
                                let _ = send(&mut ws, json!({"type": "started"}));
                            }
                            Err(e) => {
                                let code = if e == "busy" { "busy" } else { "start_failed" };
                                let _ = send(
                                    &mut ws,
                                    json!({"type": "error", "code": code, "message": e}),
                                );
                            }
                        }
                    }
                    "stop" if active => {
                        let _ = voice::stop(owner);
                        // `Stopped` arrives through the channel below.
                    }
                    "ping" => {
                        let _ = send(&mut ws, json!({"type": "pong"}));
                    }
                    _ => {}
                }
            }
            Ok(Message::Close(_)) => {
                // Complete the closing handshake (tungstenite queued the reply).
                let _ = ws.flush();
                break;
            }
            Ok(_) => {}
            Err(WsError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
        while let Ok(ev) = rx.try_recv() {
            let msg = match ev {
                VoiceEvent::Partial(t) => json!({"type": "partial", "text": t}),
                VoiceEvent::Final(t) => json!({"type": "final", "text": t}),
                VoiceEvent::Level(l) => json!({"type": "level", "value": l}),
                VoiceEvent::Error(e) => json!({"type": "error", "code": "voice", "message": e}),
                VoiceEvent::SpeechStart => json!({"type": "speech"}),
                VoiceEvent::Stopped => {
                    if active {
                        active = false;
                        let _ = voice::stop(owner);
                    }
                    json!({"type": "stopped"})
                }
            };
            if send(&mut ws, msg).is_err() {
                break;
            }
        }
    }
    if active {
        let _ = voice::stop(owner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert!(origin_ok(None));
        assert!(origin_ok(Some("app://obsidian.md")));
        assert!(!origin_ok(Some("https://evil.example")));
        assert!(!origin_ok(Some("null")));
    }
}

//! Process-wide event bus: background threads (tray, hotkey, voice, AI, downloads, the
//! single-instance listener) send [`AppEvent`]s; the root component consumes them.

use std::sync::{Mutex, OnceLock};

use notas_voice::VoiceEvent;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

/// Everything that reaches the UI from outside the webview.
#[derive(Debug)]
pub enum AppEvent {
    /// Global shortcut pressed.
    HotkeyToggle,
    /// A second launch asked us to show up.
    SecondInstance,
    /// Tray: "Nueva nota".
    TrayNew,
    /// Tray: "Mis notas".
    TrayNotes,
    /// Tray: "Dictar".
    TrayDictate,
    /// Tray: "Sincronizar ahora" (every synced folder).
    TraySync,
    /// The sync scheduler says this folder is due.
    SyncDue(String),
    /// Update check / download event (see `update.rs`).
    Update(crate::update::UpdateEvent),
    /// Tray: "Salir".
    Quit,
    /// A live dictation event of session `id`.
    Voice(u64, VoiceEvent),
    /// Starting session `id` failed.
    VoiceStartFailed(u64, String),
    /// Session `id` stopped; WAV bytes when audio was kept.
    VoiceStopped(u64, Option<Vec<u8>>),
    /// Model download progress (done, total).
    ModelProgress(u64, u64),
    /// Model download finished (error message on failure; `None` error = success).
    ModelDone(Option<String>),
    /// AI result for request `id`.
    AiDone(u64, Result<String, String>),
    /// AI "Probar" result.
    AiTestDone(Result<String, String>),
    /// Microphone test level / text.
    MicTest(VoiceEvent),
}

struct Bus {
    tx: UnboundedSender<AppEvent>,
    rx: Mutex<Option<UnboundedReceiver<AppEvent>>>,
}

fn bus() -> &'static Bus {
    static BUS: OnceLock<Bus> = OnceLock::new();
    BUS.get_or_init(|| {
        let (tx, rx) = unbounded_channel();
        Bus {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

/// Sends an event to the UI (never blocks; dropped if the UI is gone).
pub fn send(ev: AppEvent) {
    let _ = bus().tx.send(ev);
}

/// Takes the receiver (once; later calls get `None`).
pub fn take_receiver() -> Option<UnboundedReceiver<AppEvent>> {
    bus().rx.lock().ok().and_then(|mut g| g.take())
}

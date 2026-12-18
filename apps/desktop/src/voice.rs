//! Owns the one live microphone session of the process (UI dictation, the settings mic test
//! or the Obsidian bridge) and the model download.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use notas_voice::{LiveOptions, LiveSession, VoiceEvent};

use crate::bus::{self, AppEvent};

/// Who is using the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// Dictation in the app (session id).
    App(u64),
    /// Microphone test in settings.
    MicTest,
    /// The Obsidian plugin through the local bridge (connection id).
    Bridge(u64),
}

struct Slot {
    owner: Owner,
    session: Option<LiveSession>,
    stop_requested: bool,
}

static SLOT: Mutex<Option<Slot>> = Mutex::new(None);

type Callback = Box<dyn Fn(VoiceEvent) + Send + Sync>;

pub fn models_ready() -> bool {
    notas_voice::model_status(&notas_voice::models_dir()).ready
}

/// Current owner, if any.
pub fn owner() -> Option<Owner> {
    SLOT.lock().ok().and_then(|g| g.as_ref().map(|s| s.owner))
}

/// Claims the microphone for `owner` and starts a session. Blocking (opens the device).
pub fn start(owner: Owner, opts: LiveOptions, on_event: Callback) -> Result<(), String> {
    {
        let Ok(mut g) = SLOT.lock() else {
            return Err("voice state poisoned".into());
        };
        if let Some(s) = g.as_ref() {
            return Err(if s.owner == owner {
                "already running".into()
            } else {
                "busy".into()
            });
        }
        *g = Some(Slot {
            owner,
            session: None,
            stop_requested: false,
        });
    }
    let res = LiveSession::start(&notas_voice::models_dir(), opts, on_event);
    let Ok(mut g) = SLOT.lock() else {
        return Err("voice state poisoned".into());
    };
    match res {
        Ok(session) => {
            let stop_now = g.as_ref().is_some_and(|s| s.stop_requested);
            if stop_now {
                *g = None;
                drop(g);
                let _ = session.stop();
                return Err("cancelled".into());
            }
            if let Some(s) = g.as_mut() {
                s.session = Some(session);
            }
            Ok(())
        }
        Err(e) => {
            *g = None;
            log::error!("starting live session: {e:#}");
            Err(format!("{e:#}"))
        }
    }
}

/// Stops the session of `owner` (blocking up to ~1 s); returns the WAV when audio was kept.
pub fn stop(owner: Owner) -> Option<Vec<u8>> {
    let session = {
        let Ok(mut g) = SLOT.lock() else { return None };
        match g.as_mut() {
            Some(s) if s.owner == owner => match s.session.take() {
                Some(sess) => {
                    *g = None;
                    Some(sess)
                }
                None => {
                    s.stop_requested = true;
                    None
                }
            },
            _ => None,
        }
    };
    session.and_then(LiveSession::stop)
}

/// Starts app dictation in a background thread; results arrive on the bus.
pub fn start_app(id: u64, device: Option<String>, keep_audio: bool) {
    let _ = std::thread::Builder::new()
        .name("notas-dictation-start".into())
        .spawn(move || {
            let cb: Callback = Box::new(move |ev| bus::send(AppEvent::Voice(id, ev)));
            if let Err(e) = start(Owner::App(id), LiveOptions { device, keep_audio }, cb) {
                if e != "cancelled" {
                    bus::send(AppEvent::VoiceStartFailed(id, e));
                }
            }
        });
}

/// Stops app dictation in a background thread.
pub fn stop_app(id: u64) {
    let _ = std::thread::Builder::new()
        .name("notas-dictation-stop".into())
        .spawn(move || {
            let wav = stop(Owner::App(id));
            bus::send(AppEvent::VoiceStopped(id, wav));
        });
}

/// Microphone test (settings): level and text arrive as `AppEvent::MicTest`.
pub fn start_mic_test(device: Option<String>) {
    let _ = std::thread::Builder::new()
        .name("notas-mic-test".into())
        .spawn(move || {
            let cb: Callback = Box::new(|ev| bus::send(AppEvent::MicTest(ev)));
            if let Err(e) = start(
                Owner::MicTest,
                LiveOptions {
                    device,
                    keep_audio: false,
                },
                cb,
            ) {
                bus::send(AppEvent::MicTest(VoiceEvent::Error(e)));
                bus::send(AppEvent::MicTest(VoiceEvent::Stopped));
            }
        });
}

pub fn stop_mic_test() {
    let _ = std::thread::Builder::new()
        .name("notas-mic-test-stop".into())
        .spawn(|| {
            let _ = stop(Owner::MicTest);
        });
}

// ---------------------------------------------------------------------------------------
// Model download

static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn is_downloading() -> bool {
    DOWNLOADING.load(Ordering::SeqCst)
}

/// Starts downloading the models (no-op if already running).
pub fn start_download() {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return;
    }
    CANCEL.store(false, Ordering::SeqCst);
    let spawned = std::thread::Builder::new()
        .name("notas-model-download".into())
        .spawn(|| {
            let mut last = Instant::now() - Duration::from_secs(1);
            let mut progress = |done: u64, total: u64| {
                if last.elapsed() >= Duration::from_millis(120) || done >= total {
                    last = Instant::now();
                    bus::send(AppEvent::ModelProgress(done, total));
                }
            };
            let res =
                notas_voice::download_models(&notas_voice::models_dir(), &mut progress, &CANCEL);
            DOWNLOADING.store(false, Ordering::SeqCst);
            match res {
                Ok(()) => {
                    log::info!("voice models downloaded");
                    bus::send(AppEvent::ModelDone(None));
                }
                Err(e) => {
                    let msg = if CANCEL.load(Ordering::SeqCst) {
                        "cancelled".to_string()
                    } else {
                        format!("{e:#}")
                    };
                    log::warn!("model download: {msg}");
                    bus::send(AppEvent::ModelDone(Some(msg)));
                }
            }
        });
    if spawned.is_err() {
        DOWNLOADING.store(false, Ordering::SeqCst);
    }
}

pub fn cancel_download() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Deletes the downloaded models (refused while the microphone is in use).
pub fn remove_models() -> Result<(), String> {
    if owner().is_some() || is_downloading() {
        return Err("busy".into());
    }
    let dir = notas_voice::models_dir();
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

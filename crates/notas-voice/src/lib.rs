//! notas-voice — local, offline, *live* speech-to-text.
//!
//! Pipeline: microphone (cpal) → mono → 16 kHz resampler → Silero VAD v5 →
//! Parakeet TDT 0.6B v3 (int8 ONNX, 25 European languages, punctuation and
//! capitalization included). ONNX Runtime is loaded dynamically
//! (`onnxruntime.dll` / `libonnxruntime.dylib`), see [`runtime_path`].
//!
//! The UI contract (see `docs/CONTRACTS.md`):
//! * [`LiveSession::start`] opens the microphone and returns immediately.
//! * Events arrive on worker threads through the `on_event` callback:
//!   `Level` (~20/s), `SpeechStart`, `Partial` (~every 350 ms while speaking),
//!   `Final` (exactly one per `SpeechStart`, possibly empty), `Error`, `Stopped` (last).
//! * [`LiveSession::stop`] joins the workers and returns the recording as WAV
//!   (16 kHz, mono, 16-bit) when `keep_audio` is set.

mod audio;
mod download;
mod live;
mod parakeet;
mod resample;
mod runtime;
mod vad;
mod wav;

use std::path::{Path, PathBuf};

pub use anyhow::{Error, Result};
pub use audio::input_devices;
pub use download::{download_models, ensure_runtime, model_files, ModelFile, ORT_VERSION};
pub use live::{LiveOptions, LiveSession};
pub use parakeet::{preload, transcribe_samples, transcribe_wav, unload_idle};
pub use runtime::{runtime_lib_name, runtime_path};
pub use wav::{decode_wav_16k_mono, encode_wav_16k_mono, recover_pcm, wav_peaks};

/// Sample rate used by every model in this crate.
pub const SAMPLE_RATE: u32 = 16_000;

/// Events emitted by a [`LiveSession`].
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceEvent {
    /// Microphone level in `0.0..=1.0` (RMS mapped from -60 dBFS..0 dBFS), ~20 per second.
    Level(f32),
    /// The VAD detected the start of a speech segment.
    SpeechStart,
    /// Provisional text of the *current* segment (replace the previous partial).
    Partial(String),
    /// Final text of the segment (with punctuation). Exactly one per `SpeechStart`; may be empty.
    Final(String),
    /// Non-fatal or fatal error (a fatal one is followed by `Stopped`).
    Error(String),
    /// The session ended; no more events follow.
    Stopped,
}

/// State of the files in [`models_dir`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModelStatus {
    /// All model files present and ONNX Runtime found.
    pub ready: bool,
    /// Bytes [`download_models`] would have to fetch in total (models + runtime archive if missing).
    pub total_bytes: u64,
    /// Bytes already present (including partial `.part` downloads).
    pub present_bytes: u64,
}

/// `<data_dir>/notas/models` (`%APPDATA%\notas\models`, `~/Library/Application Support/notas/models`,
/// `~/.local/share/notas/models`).
pub fn models_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("notas")
        .join("models")
}

/// Checks which files exist (by size; hashes are verified at download time).
pub fn model_status(dir: &Path) -> ModelStatus {
    download::status(dir)
}

//! The live loop: capture → 16 kHz → VAD → Parakeet partials/finals.
//!
//! Threads:
//! * cpal's real-time callback: converts to mono `f32` and sends to an unbounded channel (never blocks).
//! * `notas-voice-audio`: owns the stream, resamples, runs the VAD (~0.1 ms / 32 ms frame),
//!   emits `Level`, records, and queues recognition jobs.
//! * `notas-voice-asr`: owns no audio; runs Parakeet jobs in order and emits
//!   `SpeechStart` / `Partial` / `Final`, so those are always correctly ordered.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};

use crate::audio::{self, AudioMsg};
use crate::resample::Resampler;
use crate::vad::{SegEvent, Segmenter, SileroVad, VadConfig, FRAME};
use crate::wav::{encode_wav_16k_mono, to_i16};
use crate::{parakeet, VoiceEvent, SAMPLE_RATE};

/// Interval between partial recognitions of the current segment.
const PARTIAL_EVERY: Duration = Duration::from_millis(350);
/// Don't run partials on less than this much audio.
const MIN_PARTIAL_SAMPLES: usize = 16_000 * 4 / 10;
/// Level events: one per 50 ms of audio (20/s).
const LEVEL_BLOCK: usize = 800;
/// No audio for this long ⇒ the device is considered lost.
const STALL: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Default)]
pub struct LiveOptions {
    /// Input device name from [`crate::input_devices`]; `None` = system default.
    pub device: Option<String>,
    /// Keep the 16 kHz recording and return it as WAV from [`LiveSession::stop`].
    pub keep_audio: bool,
    /// With `keep_audio`: also write the samples to this file while recording (raw 16-bit PCM),
    /// so a crash or a power cut does not lose them. See [`crate::recover_pcm`].
    pub backup: Option<PathBuf>,
}

type Emit = Arc<dyn Fn(VoiceEvent) + Send + Sync>;

/// A running live transcription. Dropping it stops it (like `stop()`, discarding audio).
pub struct LiveSession {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Option<Vec<u8>>>>,
}

enum Job {
    Start,
    Partial(Vec<f32>),
    Final(Vec<f32>),
}

impl LiveSession {
    /// Opens the microphone and starts transcribing. Returns once the device is open
    /// (models are loaded in the background if [`crate::preload`] was not called; until then
    /// partials are skipped and finals are queued).
    pub fn start(
        dir: &Path,
        opts: LiveOptions,
        on_event: Box<dyn Fn(VoiceEvent) + Send + Sync>,
    ) -> Result<LiveSession> {
        let st = crate::model_status(dir);
        if !st.ready {
            return Err(anyhow!(
                "speech models are not downloaded (call download_models)"
            ));
        }
        let emit: Emit = Arc::from(on_event);
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);
        let dir = dir.to_path_buf();
        let stop2 = stop.clone();
        let worker = std::thread::Builder::new()
            .name("notas-voice-audio".into())
            .spawn(move || audio_thread(dir, opts, emit, stop2, ready_tx))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(LiveSession {
                stop,
                worker: Some(worker),
            }),
            Ok(Err(e)) => {
                let _ = worker.join();
                Err(e)
            }
            Err(_) => {
                let _ = worker.join();
                Err(anyhow!("audio thread failed to start"))
            }
        }
    }

    /// Stops capture, waits for the last segment's `Final` and the `Stopped` event, and returns
    /// the recording (WAV, 16 kHz mono 16-bit) when `keep_audio` was set. Blocks up to ~1 s.
    pub fn stop(mut self) -> Option<Vec<u8>> {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().and_then(|w| w.join().ok()).flatten()
    }

    /// True while the session is capturing (false after a fatal device error).
    pub fn is_running(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| !w.is_finished())
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// Maps RMS to a 0..1 meter value (-60 dBFS → 0, 0 dBFS → 1).
pub(crate) fn level_from_rms(rms: f32) -> f32 {
    let db = 20.0 * (rms.max(1e-9)).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn audio_thread(
    dir: PathBuf,
    opts: LiveOptions,
    emit: Emit,
    stop: Arc<AtomicBool>,
    ready: mpsc::SyncSender<Result<()>>,
) -> Option<Vec<u8>> {
    let vad = match SileroVad::load(&dir) {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(e.context("loading VAD")));
            return None;
        }
    };
    let (tx, rx) = mpsc::channel::<AudioMsg>();
    let (cap, rate) = if let Some(wav) = fake_mic() {
        log::warn!("NOTAS_FAKE_MIC: recording from {}", wav.display());
        play_wav(&wav, tx);
        (None, SAMPLE_RATE)
    } else {
        match audio::open(opts.device.as_deref(), tx) {
            Ok(c) => {
                log::info!("live session on {:?} ({} Hz)", c.name, c.rate);
                let rate = c.rate;
                (Some(c), rate)
            }
            Err(e) => {
                let _ = ready.send(Err(e));
                return None;
            }
        }
    };
    let _ = ready.send(Ok(()));
    // The stream is dropped (device stopped) when the loop returns.
    let backup = opts.backup.filter(|_| opts.keep_audio).and_then(|p| {
        std::fs::File::create(&p)
            .map_err(|e| log::warn!("recording backup {}: {e}", p.display()))
            .ok()
    });
    run_loop(
        &dir,
        rate,
        rx,
        opts.keep_audio,
        backup,
        vad,
        emit,
        stop,
        cap,
    )
}

/// Debug builds only: `NOTAS_FAKE_MIC=file.wav` replaces the microphone, to test the app
/// without recording anybody.
fn fake_mic() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os("NOTAS_FAKE_MIC").map(PathBuf::from)
}

/// Sends the file in real time, over and over with a pause, until the session ends.
fn play_wav(path: &Path, tx: mpsc::Sender<AudioMsg>) {
    let mut audio = std::fs::read(path)
        .ok()
        .and_then(|b| crate::wav::decode_wav_16k_mono(&b).ok())
        .unwrap_or_default();
    audio.extend(vec![0.0; SAMPLE_RATE as usize * 2]);
    std::thread::spawn(move || loop {
        for c in audio.chunks(320) {
            if tx.send(AudioMsg::Samples(c.to_vec())).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

/// Everything after the device is open. `rx` carries mono audio at `rate`.
#[allow(clippy::too_many_arguments)]
fn run_loop(
    dir: &Path,
    rate: u32,
    rx: Receiver<AudioMsg>,
    keep_audio: bool,
    mut backup: Option<std::fs::File>,
    mut vad: SileroVad,
    emit: Emit,
    stop: Arc<AtomicBool>,
    cap: Option<audio::Capture>,
) -> Option<Vec<u8>> {
    let (job_tx, job_rx) = mpsc::channel::<Job>();
    let busy = Arc::new(AtomicBool::new(true));
    let partial_pending = Arc::new(AtomicBool::new(false));
    let asr = {
        let (dir, emit, busy, pp) = (
            dir.to_path_buf(),
            emit.clone(),
            busy.clone(),
            partial_pending.clone(),
        );
        std::thread::Builder::new()
            .name("notas-voice-asr".into())
            .spawn(move || asr_thread(&dir, job_rx, emit, busy, pp))
            .ok()
    };

    let mut resampler = Resampler::new(rate, SAMPLE_RATE);
    let mut seg = Segmenter::new(VadConfig::default());
    let mut buf16: Vec<f32> = Vec::new();
    let mut vad_pos = 0usize;
    let mut level = (0f32, 0usize);
    let mut recording: Vec<i16> = Vec::new();
    let mut backed_up = 0usize;
    let mut last_partial = Instant::now();
    let mut last_audio = Instant::now();
    let mut events = Vec::new();
    let mut vad_error_reported = false;

    while !stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(AudioMsg::Samples(x)) => {
                last_audio = Instant::now();
                let start = buf16.len();
                resampler.process(&x, &mut buf16);
                for &s in &buf16[start..] {
                    if keep_audio {
                        recording.push(to_i16(s));
                    }
                    level.0 += s * s;
                    level.1 += 1;
                    if level.1 == LEVEL_BLOCK {
                        emit(VoiceEvent::Level(level_from_rms(
                            (level.0 / LEVEL_BLOCK as f32).sqrt(),
                        )));
                        level = (0.0, 0);
                    }
                }
                // About once per second.
                if recording.len() - backed_up >= SAMPLE_RATE as usize {
                    if let Some(f) = backup.as_mut() {
                        use std::io::Write;
                        let bytes: Vec<u8> = recording[backed_up..]
                            .iter()
                            .flat_map(|s| s.to_le_bytes())
                            .collect();
                        if let Err(e) = f.write_all(&bytes) {
                            log::warn!("recording backup: {e}");
                            backup = None;
                        }
                    }
                    backed_up = recording.len();
                }
                while buf16.len() - vad_pos >= FRAME {
                    let frame = &buf16[vad_pos..vad_pos + FRAME];
                    let p = match vad.prob(frame) {
                        Ok(p) => p,
                        Err(e) => {
                            if !vad_error_reported {
                                emit(VoiceEvent::Error(format!("VAD: {e:#}")));
                                vad_error_reported = true;
                            }
                            0.0
                        }
                    };
                    seg.push(frame, p, &mut events);
                    vad_pos += FRAME;
                }
                buf16.drain(..vad_pos);
                vad_pos = 0;
                for ev in events.drain(..) {
                    match ev {
                        SegEvent::Start => {
                            last_partial = Instant::now();
                            let _ = job_tx.send(Job::Start);
                        }
                        SegEvent::End { audio, .. } => {
                            let _ = job_tx.send(Job::Final(audio));
                        }
                    }
                }
            }
            Ok(AudioMsg::Error { msg, fatal }) => {
                log::warn!("audio stream error: {msg}");
                emit(VoiceEvent::Error(format!("microphone: {msg}")));
                if fatal {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if last_audio.elapsed() > STALL {
            emit(VoiceEvent::Error(
                "the microphone stopped sending audio".into(),
            ));
            break;
        }
        if let Some(cur) = seg.current() {
            if cur.len() >= MIN_PARTIAL_SAMPLES
                && last_partial.elapsed() >= PARTIAL_EVERY
                && !busy.load(Ordering::SeqCst)
                && !partial_pending.load(Ordering::SeqCst)
            {
                partial_pending.store(true, Ordering::SeqCst);
                last_partial = Instant::now();
                let _ = job_tx.send(Job::Partial(cur.to_vec()));
            }
        }
    }

    drop(cap); // stop the device first
    if let Some(audio) = seg.flush() {
        let _ = job_tx.send(Job::Final(audio));
    }
    drop(job_tx);
    if let Some(h) = asr {
        let _ = h.join();
    }
    emit(VoiceEvent::Stopped);
    keep_audio.then(|| encode_wav_16k_mono(&recording))
}

fn asr_thread(
    dir: &Path,
    rx: Receiver<Job>,
    emit: Emit,
    busy: Arc<AtomicBool>,
    partial_pending: Arc<AtomicBool>,
) {
    busy.store(true, Ordering::SeqCst);
    let engine = match parakeet::engine(dir) {
        Ok(e) => Some(e),
        Err(e) => {
            emit(VoiceEvent::Error(format!("loading speech model: {e:#}")));
            None
        }
    };
    busy.store(false, Ordering::SeqCst);
    let mut queue: VecDeque<Job> = VecDeque::new();
    loop {
        while let Ok(j) = rx.try_recv() {
            queue.push_back(j);
        }
        let job = match queue.pop_front() {
            Some(j) => j,
            None => match rx.recv() {
                Ok(j) => j,
                Err(_) => break,
            },
        };
        match job {
            Job::Start => emit(VoiceEvent::SpeechStart),
            Job::Partial(audio) => {
                partial_pending.store(false, Ordering::SeqCst);
                // Stale if anything newer (e.g. the Final of this segment) is already waiting.
                let stale = !queue.is_empty() || {
                    while let Ok(j) = rx.try_recv() {
                        queue.push_back(j);
                    }
                    !queue.is_empty()
                };
                if stale {
                    continue;
                }
                if let Some(e) = &engine {
                    busy.store(true, Ordering::SeqCst);
                    let r = e
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .transcribe(&audio);
                    busy.store(false, Ordering::SeqCst);
                    match r {
                        Ok(t) if !t.is_empty() => emit(VoiceEvent::Partial(t)),
                        Ok(_) => {}
                        Err(e) => log::warn!("partial recognition failed: {e:#}"),
                    }
                }
            }
            Job::Final(audio) => {
                let text = match &engine {
                    Some(e) => {
                        busy.store(true, Ordering::SeqCst);
                        let r = e
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .transcribe(&audio);
                        busy.store(false, Ordering::SeqCst);
                        r.unwrap_or_else(|e| {
                            emit(VoiceEvent::Error(format!("recognition failed: {e:#}")));
                            String::new()
                        })
                    }
                    None => String::new(),
                };
                emit(VoiceEvent::Final(text));
            }
        }
    }
    parakeet::touch();
}

/// Splits a long recording into ≤ 25 s speech chunks for offline transcription.
pub(crate) fn split_for_offline(dir: &Path, samples: &[f32]) -> Result<Vec<Vec<f32>>> {
    if samples.len() <= 30 * 16_000 {
        return Ok(vec![samples.to_vec()]);
    }
    let mut vad = SileroVad::load(dir)?;
    let cfg = VadConfig {
        min_silence_ms: 300,
        max_segment_ms: 25_000,
        ..Default::default()
    };
    let mut seg = Segmenter::new(cfg);
    let mut events = Vec::new();
    let mut chunks = Vec::new();
    for frame in samples.chunks(FRAME) {
        let mut f = [0f32; FRAME];
        f[..frame.len()].copy_from_slice(frame);
        let p = vad.prob(&f)?;
        seg.push(&f, p, &mut events);
        for e in events.drain(..) {
            if let SegEvent::End { audio, .. } = e {
                chunks.push(audio);
            }
        }
    }
    if let Some(a) = seg.flush() {
        chunks.push(a);
    }
    Ok(chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_mapping() {
        assert_eq!(level_from_rms(0.0), 0.0);
        assert_eq!(level_from_rms(1.0), 1.0);
        assert!((level_from_rms(0.001) - 0.0).abs() < 1e-6); // -60 dB
        assert!((level_from_rms(0.0316) - 0.5).abs() < 0.01); // -30 dB
        assert_eq!(level_from_rms(4.0), 1.0);
    }

    /// End-to-end live loop without a microphone: feeds a WAV (set `NOTAS_VOICE_TEST_WAV`) at
    /// 48 kHz in 10 ms chunks, 2x real time, through resampler → VAD → Parakeet.
    /// Needs the models in `models_dir()`. Run: `cargo test -p notas-voice --release -- --ignored`
    #[test]
    #[ignore]
    fn live_loop_on_wav() {
        use std::sync::Mutex;
        let Some(path) = std::env::var_os("NOTAS_VOICE_TEST_WAV") else {
            eprintln!("NOTAS_VOICE_TEST_WAV not set; skipping");
            return;
        };
        let dir = crate::models_dir();
        let audio = crate::wav::decode_wav_16k_mono(&std::fs::read(path).unwrap()).unwrap();
        let mut x48 = vec![0f32; 48_000];
        x48.extend(crate::resample::resample_all(&audio, 16_000, 48_000));
        x48.extend(vec![0f32; 48_000 * 2]);
        crate::preload(&dir).unwrap();
        let vad = SileroVad::load(&dir).unwrap();
        let events: Arc<Mutex<Vec<(Instant, VoiceEvent)>>> = Arc::default();
        let ev2 = events.clone();
        let emit: Emit = Arc::new(move |e| ev2.lock().unwrap().push((Instant::now(), e)));
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let dir2 = dir.clone();
        let h = std::thread::spawn(move || {
            run_loop(&dir2, 48_000, rx, true, None, vad, emit, stop, None)
        });
        let t0 = Instant::now();
        for c in x48.chunks(480) {
            tx.send(AudioMsg::Samples(c.to_vec())).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(tx);
        let wav = h.join().unwrap().unwrap();
        let ev = events.lock().unwrap();
        for (t, e) in ev
            .iter()
            .filter(|(_, e)| !matches!(e, VoiceEvent::Level(_)))
        {
            eprintln!("{:>6} ms  {e:?}", (*t - t0).as_millis());
        }
        let levels = ev
            .iter()
            .filter(|(_, e)| matches!(e, VoiceEvent::Level(_)))
            .count();
        let secs = x48.len() as f64 / 48_000.0;
        eprintln!("levels: {levels} for {secs:.1} s of audio");
        assert!((levels as f64 - secs * 20.0).abs() < 3.0);
        assert!(ev.iter().any(|(_, e)| *e == VoiceEvent::SpeechStart));
        assert!(ev.iter().any(|(_, e)| matches!(e, VoiceEvent::Partial(_))));
        let finals: Vec<&String> = ev
            .iter()
            .filter_map(|(_, e)| {
                if let VoiceEvent::Final(t) = e {
                    Some(t)
                } else {
                    None
                }
            })
            .collect();
        let starts = ev
            .iter()
            .filter(|(_, e)| *e == VoiceEvent::SpeechStart)
            .count();
        assert_eq!(finals.len(), starts);
        assert!(!finals.iter().all(|f| f.is_empty()));
        assert_eq!(ev.last().unwrap().1, VoiceEvent::Stopped);
        let back = crate::wav::decode_wav_16k_mono(&wav).unwrap();
        assert!((back.len() as f64 / 16_000.0 - secs).abs() < 0.1);
    }
}

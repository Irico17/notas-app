//! Silero VAD v5 (ONNX) + a pure segmentation state machine.

use std::collections::VecDeque;
use std::path::Path;

use anyhow::{anyhow, Result};
use ort::session::Session;
use ort::value::Tensor;

use crate::runtime;

/// Samples per VAD window at 16 kHz (32 ms).
pub const FRAME: usize = 512;
const CONTEXT: usize = 64;

pub struct SileroVad {
    session: Session,
    state: Vec<f32>,
    context: [f32; CONTEXT],
    sr_scalar: bool,
}

impl SileroVad {
    pub fn load(dir: &Path) -> Result<Self> {
        runtime::init(dir)?;
        let session = runtime::session(&dir.join(crate::download::VAD_FILE), 1)?;
        let sr_scalar = session
            .inputs()
            .iter()
            .find(|i| i.name() == "sr")
            .and_then(|i| i.dtype().tensor_shape().map(|s| s.is_empty()))
            .unwrap_or(true);
        Ok(Self {
            session,
            state: vec![0.0; 2 * 128],
            context: [0.0; CONTEXT],
            sr_scalar,
        })
    }

    /// Speech probability of one 512-sample window at 16 kHz.
    pub fn prob(&mut self, frame: &[f32]) -> Result<f32> {
        debug_assert_eq!(frame.len(), FRAME);
        let mut input = Vec::with_capacity(CONTEXT + FRAME);
        input.extend_from_slice(&self.context);
        input.extend_from_slice(frame);
        let input =
            Tensor::from_array(([1usize, CONTEXT + FRAME], input)).map_err(|e| anyhow!("{e}"))?;
        let state = Tensor::from_array(([2usize, 1, 128], self.state.clone()))
            .map_err(|e| anyhow!("{e}"))?;
        let sr = if self.sr_scalar {
            Tensor::from_array(((), vec![16_000i64]))
        } else {
            Tensor::from_array(([1usize], vec![16_000i64]))
        }
        .map_err(|e| anyhow!("{e}"))?;
        let out = self
            .session
            .run(ort::inputs!["input" => input, "state" => state, "sr" => sr])
            .map_err(|e| anyhow!("silero: {e}"))?;
        let (_, p) = out["output"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("{e}"))?;
        let (_, s) = out["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("{e}"))?;
        self.state.copy_from_slice(s);
        self.context.copy_from_slice(&frame[FRAME - CONTEXT..]);
        Ok(p.first().copied().unwrap_or(0.0))
    }
}

/// Segmentation parameters (milliseconds at 16 kHz, 32 ms per frame).
#[derive(Debug, Clone, Copy)]
pub struct VadConfig {
    pub start_threshold: f32,
    /// Hysteresis: a frame counts as silence only below this.
    pub end_threshold: f32,
    pub min_silence_ms: u32,
    pub pre_roll_ms: u32,
    pub max_segment_ms: u32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            start_threshold: 0.5,
            end_threshold: 0.35,
            min_silence_ms: 600,
            pre_roll_ms: 250,
            max_segment_ms: 20_000,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum SegEvent {
    Start,
    /// The segment ended (silence or forced at `max_segment_ms`). `forced` segments are
    /// immediately followed by a new `Start` when speech continues.
    End {
        audio: Vec<f32>,
        forced: bool,
    },
}

/// Pure VAD state machine: feed 512-sample frames with their speech probability.
pub struct Segmenter {
    cfg: VadConfig,
    pre_roll: VecDeque<f32>,
    pre_roll_max: usize,
    segment: Vec<f32>,
    in_speech: bool,
    silence_frames: u32,
}

impl Segmenter {
    pub fn new(cfg: VadConfig) -> Self {
        let pre_roll_max = (cfg.pre_roll_ms as usize * 16).div_ceil(FRAME) * FRAME;
        Self {
            cfg,
            pre_roll: VecDeque::with_capacity(pre_roll_max + FRAME),
            pre_roll_max,
            segment: Vec::new(),
            in_speech: false,
            silence_frames: 0,
        }
    }

    #[cfg(test)]
    pub fn in_speech(&self) -> bool {
        self.in_speech
    }

    /// Audio of the segment in progress (pre-roll included), if any.
    pub fn current(&self) -> Option<&[f32]> {
        self.in_speech.then_some(self.segment.as_slice())
    }

    fn silence_frames_needed(&self) -> u32 {
        (self.cfg.min_silence_ms * 16).div_ceil(FRAME as u32).max(1)
    }

    pub fn push(&mut self, frame: &[f32], prob: f32, out: &mut Vec<SegEvent>) {
        if !self.in_speech {
            if prob >= self.cfg.start_threshold {
                self.in_speech = true;
                self.silence_frames = 0;
                self.segment.clear();
                self.segment.extend(self.pre_roll.drain(..));
                self.segment.extend_from_slice(frame);
                out.push(SegEvent::Start);
            } else {
                self.pre_roll.extend(frame.iter().copied());
                while self.pre_roll.len() > self.pre_roll_max {
                    self.pre_roll.pop_front();
                }
            }
            return;
        }
        self.segment.extend_from_slice(frame);
        if prob < self.cfg.end_threshold {
            self.silence_frames += 1;
        } else if prob >= self.cfg.start_threshold {
            self.silence_frames = 0;
        }
        if self.silence_frames >= self.silence_frames_needed() {
            self.in_speech = false;
            self.silence_frames = 0;
            out.push(SegEvent::End {
                audio: std::mem::take(&mut self.segment),
                forced: false,
            });
            self.pre_roll.clear();
        } else if self.segment.len() >= self.cfg.max_segment_ms as usize * 16 {
            // Force-close; speech continues in a fresh segment (no pre-roll: it is contiguous).
            out.push(SegEvent::End {
                audio: std::mem::take(&mut self.segment),
                forced: true,
            });
            out.push(SegEvent::Start);
            self.silence_frames = 0;
        }
    }

    /// Ends the segment in progress (used on stop).
    pub fn flush(&mut self) -> Option<Vec<f32>> {
        if !self.in_speech {
            return None;
        }
        self.in_speech = false;
        self.silence_frames = 0;
        Some(std::mem::take(&mut self.segment))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(probs: &[f32], cfg: VadConfig) -> (Vec<SegEvent>, Segmenter) {
        let mut s = Segmenter::new(cfg);
        let mut ev = Vec::new();
        for (i, &p) in probs.iter().enumerate() {
            s.push(&vec![i as f32; FRAME], p, &mut ev);
        }
        (ev, s)
    }

    #[test]
    fn start_and_end_with_pre_roll() {
        // 20 silent frames, 10 speech frames, 25 silent frames (600 ms = 19 frames).
        let mut probs = vec![0.1; 20];
        probs.extend(vec![0.9; 10]);
        probs.extend(vec![0.05; 25]);
        let (ev, s) = run(&probs, VadConfig::default());
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0], SegEvent::Start);
        match &ev[1] {
            SegEvent::End { audio, forced } => {
                assert!(!forced);
                // pre-roll: 250 ms → 4000 samples → 8 frames (rounded up to whole frames)
                let pre = 8;
                assert_eq!(audio.len(), (pre + 10 + 19) * FRAME);
                // first sample of the segment is from frame 20 - pre
                assert_eq!(audio[0], (20 - pre) as f32);
            }
            e => panic!("unexpected {e:?}"),
        }
        assert!(!s.in_speech());
    }

    #[test]
    fn short_pauses_do_not_split() {
        let mut probs = vec![0.9; 5];
        probs.extend(vec![0.1; 10]); // 320 ms pause < 600 ms
        probs.extend(vec![0.9; 5]);
        let (ev, s) = run(&probs, VadConfig::default());
        assert_eq!(ev, vec![SegEvent::Start]);
        assert!(s.in_speech());
        assert_eq!(s.current().unwrap().len(), 20 * FRAME);
    }

    #[test]
    fn hysteresis_band_keeps_counting() {
        // Probabilities between end (0.35) and start (0.5) neither reset nor add silence.
        let mut probs = vec![0.9; 3];
        probs.extend(vec![0.1; 10]);
        probs.extend(vec![0.4; 5]);
        probs.extend(vec![0.1; 9]);
        let (ev, _) = run(&probs, VadConfig::default());
        assert_eq!(ev.len(), 2, "{ev:?}");
    }

    #[test]
    fn force_close_long_segments() {
        let cfg = VadConfig {
            max_segment_ms: 1024,
            ..Default::default()
        }; // 32 frames
        let probs = vec![0.9; 70];
        let (ev, s) = run(&probs, cfg);
        let ends = ev
            .iter()
            .filter(|e| matches!(e, SegEvent::End { forced: true, .. }))
            .count();
        let starts = ev.iter().filter(|e| **e == SegEvent::Start).count();
        assert_eq!(ends, 2);
        assert_eq!(starts, 3);
        assert!(s.in_speech());
        for e in &ev {
            if let SegEvent::End { audio, .. } = e {
                assert_eq!(audio.len(), 32 * FRAME);
            }
        }
    }

    #[test]
    fn flush_returns_open_segment() {
        let (_, mut s) = run(&[0.9, 0.9], VadConfig::default());
        assert_eq!(s.flush().unwrap().len(), 2 * FRAME);
        assert!(s.flush().is_none());
    }

    #[test]
    fn silence_only_emits_nothing() {
        let (ev, s) = run(&vec![0.2; 200], VadConfig::default());
        assert!(ev.is_empty());
        assert!(s.current().is_none());
    }
}

//! Parakeet TDT 0.6B v3 (NeMo FastConformer + TDT decoder) on ONNX Runtime.
//!
//! Files from `istupakov/parakeet-tdt-0.6b-v3-onnx` (same tensor names as `onnx-asr`):
//! * `nemo128.onnx`: `waveforms[B,N] f32, waveforms_lens[B] i64 → features[B,128,T], features_lens[B]`
//! * `encoder-model.int8.onnx`: `audio_signal[B,128,T], length[B] → outputs[B,1024,T'], encoded_lengths[B]`
//! * `decoder_joint-model.int8.onnx`: `encoder_outputs[B,1024,1], targets[B,1], target_length[B],
//!   input_states_1/2[2,B,640] → outputs[B,1,1,V+D], output_states_1/2`
//!   where the first `V` logits are tokens (blank = last) and the remaining `D` are durations 0..D-1.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail, Context, Result};
use ort::session::Session;
use ort::value::{DynValue, Tensor, TensorElementType};

use crate::download::{DEC_FILE, ENC_FILE, PRE_FILE, VOCAB_FILE};
use crate::runtime;

/// Max non-blank tokens emitted for one encoder frame before forcing a step.
const MAX_SYMBOLS_PER_STEP: usize = 10;
/// Max audio per call: the model was trained on ≤ 400 s; we keep far below that.
const MAX_SAMPLES: usize = 6_399_999;

pub struct Parakeet {
    pre: Session,
    enc: Session,
    dec: Session,
    vocab: Vec<String>,
    blank: usize,
    target_ty: TensorElementType,
    target_len_ty: TensorElementType,
    state_layers: usize,
    state_hidden: usize,
}

fn int_tensor(ty: TensorElementType, shape: &[usize], v: &[i64]) -> Result<DynValue> {
    match ty {
        TensorElementType::Int32 => Tensor::from_array((
            shape.to_vec(),
            v.iter().map(|&x| x as i32).collect::<Vec<_>>(),
        ))
        .map(|t| t.into_dyn()),
        _ => Tensor::from_array((shape.to_vec(), v.to_vec())).map(|t| t.into_dyn()),
    }
    .map_err(|e| anyhow!("{e}"))
}

fn input_type(s: &Session, name: &str) -> Result<TensorElementType> {
    s.inputs()
        .iter()
        .find(|i| i.name() == name)
        .and_then(|i| i.dtype().tensor_type())
        .ok_or_else(|| anyhow!("model has no input `{name}`"))
}

fn read_i64(v: &DynValue) -> Result<i64> {
    if let Ok((_, d)) = v.try_extract_tensor::<i64>() {
        return d.first().copied().ok_or_else(|| anyhow!("empty tensor"));
    }
    let (_, d) = v.try_extract_tensor::<i32>().map_err(|e| anyhow!("{e}"))?;
    d.first()
        .map(|&x| x as i64)
        .ok_or_else(|| anyhow!("empty tensor"))
}

/// Parses `vocab.txt` (`<piece> <id>` per line) into an id-indexed table, `▁` → space.
pub(crate) fn parse_vocab(text: &str) -> Result<(Vec<String>, usize)> {
    let mut entries = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let (piece, id) = line
            .rsplit_once(' ')
            .ok_or_else(|| anyhow!("bad vocab line {line:?}"))?;
        let id: usize = id
            .trim()
            .parse()
            .with_context(|| format!("bad vocab id in {line:?}"))?;
        entries.push((id, piece.replace('\u{2581}', " ")));
    }
    let n = entries.iter().map(|(i, _)| i + 1).max().unwrap_or(0);
    let mut vocab = vec![String::new(); n];
    for (i, p) in entries {
        vocab[i] = p;
    }
    let blank = vocab
        .iter()
        .position(|p| p == "<blk>")
        .unwrap_or(n.saturating_sub(1));
    Ok((vocab, blank))
}

/// Joins SentencePiece pieces into text: leading space trimmed, no space before closing punctuation.
pub(crate) fn detokenize(vocab: &[String], ids: &[usize]) -> String {
    let mut raw = String::new();
    for &i in ids {
        if let Some(p) = vocab.get(i) {
            if p.starts_with('<') && p.ends_with('>') {
                continue; // <unk>, <blk>, special tokens
            }
            raw.push_str(p);
        }
    }
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if matches!(
            c,
            '.' | ',' | '?' | '!' | ';' | ':' | '…' | ')' | ']' | '}' | '%' | '»'
        ) {
            while out.ends_with(' ') {
                out.pop();
            }
        }
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

fn argmax(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in x.iter().enumerate() {
        if v > x[best] {
            best = i;
        }
    }
    best
}

/// Greedy TDT decoding (as NeMo / onnx-asr).
///
/// `step(frame, last_token, state)` runs the decoder+joint for encoder frame `frame` with the
/// previous non-blank token (`blank` at start) and returns `(logits[V + D], new_state)`.
/// The decoder state only advances on non-blank tokens; the duration head says how many frames
/// to skip (0 = stay on the frame, at most `max_symbols` times in a row).
pub(crate) fn tdt_greedy<S: Clone>(
    frames: usize,
    vocab_size: usize,
    blank: usize,
    max_symbols: usize,
    init: S,
    mut step: impl FnMut(usize, usize, &S) -> Result<(Vec<f32>, S)>,
) -> Result<Vec<usize>> {
    let mut tokens = Vec::new();
    let mut state = init;
    let mut t = 0usize;
    let mut emitted = 0usize;
    let mut last = blank;
    while t < frames {
        let (logits, next) = step(t, last, &state)?;
        if logits.len() <= vocab_size {
            bail!(
                "joint output has {} logits, expected > {vocab_size}",
                logits.len()
            );
        }
        let token = argmax(&logits[..vocab_size]);
        let duration = argmax(&logits[vocab_size..]);
        if token != blank {
            state = next;
            tokens.push(token);
            last = token;
            emitted += 1;
        }
        if duration > 0 || token == blank || emitted >= max_symbols {
            t += duration.max(1);
            emitted = 0;
        }
    }
    Ok(tokens)
}

impl Parakeet {
    pub fn load(dir: &Path) -> Result<Self> {
        runtime::init(dir)?;
        let threads = runtime::asr_threads();
        let pre = runtime::session(&dir.join(PRE_FILE), threads)?;
        let enc = runtime::session(&dir.join(ENC_FILE), threads)?;
        let dec = runtime::session(&dir.join(DEC_FILE), 1)?;
        let text = std::fs::read_to_string(dir.join(VOCAB_FILE)).context("reading vocab.txt")?;
        let (vocab, blank) = parse_vocab(&text)?;
        let target_ty = input_type(&dec, "targets")?;
        let target_len_ty = input_type(&dec, "target_length")?;
        let (state_layers, state_hidden) = dec
            .inputs()
            .iter()
            .find(|i| i.name() == "input_states_1")
            .and_then(|i| i.dtype().tensor_shape().map(|s| (s[0], s[2])))
            .filter(|(l, h)| *l > 0 && *h > 0)
            .map(|(l, h)| (l as usize, h as usize))
            .unwrap_or((2, 640));
        Ok(Self {
            pre,
            enc,
            dec,
            vocab,
            blank,
            target_ty,
            target_len_ty,
            state_layers,
            state_hidden,
        })
    }

    /// Transcribes 16 kHz mono audio. Returns "" for silence / too-short input.
    pub fn transcribe(&mut self, samples: &[f32]) -> Result<String> {
        if samples.len() < 1600 {
            return Ok(String::new()); // < 100 ms
        }
        let samples = &samples[..samples.len().min(MAX_SAMPLES)];
        let n = samples.len();

        // 1. log-mel features
        let wav =
            Tensor::from_array(([1usize, n], samples.to_vec())).map_err(|e| anyhow!("{e}"))?;
        let wav_len = Tensor::from_array(([1usize], vec![n as i64])).map_err(|e| anyhow!("{e}"))?;
        let pre_out = self
            .pre
            .run(ort::inputs!["waveforms" => wav, "waveforms_lens" => wav_len])
            .map_err(|e| anyhow!("preprocessor: {e}"))?;
        let (fshape, feats) = pre_out["features"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("{e}"))?;
        let fshape: Vec<usize> = fshape.iter().map(|&d| d as usize).collect();
        let feats = feats.to_vec();
        let flen = read_i64(&pre_out["features_lens"])?;
        drop(pre_out);

        // 2. encoder
        let feats = Tensor::from_array((fshape, feats)).map_err(|e| anyhow!("{e}"))?;
        let flen = Tensor::from_array(([1usize], vec![flen])).map_err(|e| anyhow!("{e}"))?;
        let enc_out = self
            .enc
            .run(ort::inputs!["audio_signal" => feats, "length" => flen])
            .map_err(|e| anyhow!("encoder: {e}"))?;
        let (eshape, enc) = enc_out["outputs"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow!("{e}"))?;
        if eshape.len() != 3 {
            bail!("unexpected encoder output shape {eshape:?}");
        }
        let (dim, tmax) = (eshape[1] as usize, eshape[2] as usize);
        let enc = enc.to_vec(); // [1, dim, T'] row-major
        let elen = (read_i64(&enc_out["encoded_lengths"])? as usize).min(tmax);
        drop(enc_out);

        // 3. TDT greedy decoding with the decoder+joint network
        let vocab_size = self.vocab.len();
        let state_len = self.state_layers * self.state_hidden;
        let sshape = [self.state_layers, 1, self.state_hidden];
        let (tt, tlt) = (self.target_ty, self.target_len_ty);
        let dec = &mut self.dec;
        let mut frame = vec![0f32; dim];
        let init = Arc::new((vec![0f32; state_len], vec![0f32; state_len]));
        let ids = tdt_greedy(
            elen,
            vocab_size,
            self.blank,
            MAX_SYMBOLS_PER_STEP,
            init,
            |t, last, st| {
                for (d, f) in frame.iter_mut().enumerate() {
                    *f = enc[d * tmax + t];
                }
                let inputs = ort::inputs![
                    "encoder_outputs" => Tensor::from_array(([1usize, dim, 1], frame.clone())).map_err(|e| anyhow!("{e}"))?,
                    "targets" => int_tensor(tt, &[1, 1], &[last as i64])?,
                    "target_length" => int_tensor(tlt, &[1], &[1])?,
                    "input_states_1" => Tensor::from_array((sshape, st.0.clone())).map_err(|e| anyhow!("{e}"))?,
                    "input_states_2" => Tensor::from_array((sshape, st.1.clone())).map_err(|e| anyhow!("{e}"))?,
                ];
                let out = dec.run(inputs).map_err(|e| anyhow!("decoder_joint: {e}"))?;
                let (_, logits) = out["outputs"]
                    .try_extract_tensor::<f32>()
                    .map_err(|e| anyhow!("{e}"))?;
                let (_, s1) = out["output_states_1"]
                    .try_extract_tensor::<f32>()
                    .map_err(|e| anyhow!("{e}"))?;
                let (_, s2) = out["output_states_2"]
                    .try_extract_tensor::<f32>()
                    .map_err(|e| anyhow!("{e}"))?;
                Ok((logits.to_vec(), Arc::new((s1.to_vec(), s2.to_vec()))))
            },
        )?;
        Ok(detokenize(&self.vocab, &ids))
    }
}

/// Process-wide engine cache: loading takes a couple of seconds, so it is done once and shared.
type Shared = Arc<Mutex<Parakeet>>;
static ENGINE: Mutex<Option<(PathBuf, Shared)>> = Mutex::new(None);
static LAST_USE: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Marks the recognizer as just used.
pub(crate) fn touch() {
    *LAST_USE.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
}

/// Frees the recognizer (~700 MB) when nobody uses it and nobody has for `idle`. The next
/// session loads it again while it already records, so no speech is lost. Returns whether it
/// was freed.
pub fn unload_idle(idle: std::time::Duration) -> bool {
    let recent = LAST_USE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| t.elapsed() < idle);
    if recent {
        return false;
    }
    // Busy loading: certainly in use.
    let Ok(mut g) = ENGINE.try_lock() else {
        return false;
    };
    if g.as_ref().is_some_and(|(_, e)| Arc::strong_count(e) == 1) {
        *g = None;
        return true;
    }
    false
}

pub(crate) fn engine(dir: &Path) -> Result<Shared> {
    touch();
    let mut g = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, e)) = g.as_ref() {
        if d == dir {
            return Ok(e.clone());
        }
    }
    let e = Arc::new(Mutex::new(Parakeet::load(dir)?));
    *g = Some((dir.to_path_buf(), e.clone()));
    Ok(e)
}

/// Loads (and caches) the recognizer so the first [`crate::LiveSession`] starts instantly.
/// Blocking (~1–3 s); call it from a background thread at app start once models are ready.
pub fn preload(dir: &Path) -> Result<()> {
    engine(dir).map(|_| ())
}

/// Transcribes 16 kHz mono `f32` samples (blocking). Long audio is split on silences by the VAD.
pub fn transcribe_samples(dir: &Path, samples: &[f32]) -> Result<String> {
    let eng = engine(dir)?;
    let chunks = crate::live::split_for_offline(dir, samples)?;
    let mut text = String::new();
    for c in chunks {
        let t = eng
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .transcribe(&c)?;
        if !t.is_empty() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&t);
        }
    }
    Ok(text)
}

/// Transcribes a recorded voice note (any WAV: rate/channels are converted). Blocking.
pub fn transcribe_wav(dir: &Path, wav_bytes: &[u8]) -> Result<String> {
    let samples = crate::wav::decode_wav_16k_mono(wav_bytes)?;
    transcribe_samples(dir, &samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocab_parsing_and_detokenize() {
        let text = "<unk> 0\n\u{2581}Hola 1\n, 2\n\u{2581}mun 3\ndo 4\n. 5\n\u{2581}¿ 6\nqué 7\n? 8\n<blk> 9\n";
        let (v, blank) = parse_vocab(text).unwrap();
        assert_eq!(v.len(), 10);
        assert_eq!(blank, 9);
        assert_eq!(v[1], " Hola");
        assert_eq!(
            detokenize(&v, &[1, 2, 3, 4, 5, 6, 7, 8]),
            "Hola, mundo. ¿qué?"
        );
        assert_eq!(detokenize(&v, &[0, 9]), "");
    }

    #[test]
    fn space_before_punctuation_is_removed() {
        let v: Vec<String> = vec![" a".into(), " ,".into(), " b".into(), " .".into()];
        assert_eq!(detokenize(&v, &[0, 1, 2, 3]), "a, b.");
    }

    /// Fake joint: scripted (token, duration) per call; state = number of non-blank tokens seen.
    fn fake(
        script: Vec<(usize, usize)>,
        v: usize,
        d: usize,
    ) -> impl FnMut(usize, usize, &usize) -> Result<(Vec<f32>, usize)> {
        let mut i = 0;
        move |_t, _last, st| {
            let (tok, dur) = script[i.min(script.len() - 1)];
            i += 1;
            let mut l = vec![0f32; v + d];
            l[tok] = 1.0;
            l[v + dur] = 1.0;
            Ok((l, st + 1))
        }
    }

    #[test]
    fn tdt_blank_advances_one_frame() {
        // V = 4 (blank = 3), D = 5. All blanks with duration 0 → one call per frame.
        let mut calls = 0;
        let mut f = fake(vec![(3, 0)], 4, 5);
        let toks = tdt_greedy(6, 4, 3, 10, 0usize, |t, l, s| {
            calls += 1;
            f(t, l, s)
        })
        .unwrap();
        assert!(toks.is_empty());
        assert_eq!(calls, 6);
    }

    #[test]
    fn tdt_durations_skip_frames() {
        // token 1 dur 2 at t=0 → t=2; token 2 dur 0 at t=2 (stay); blank dur 3 → t=5 ≥ 5 → done
        let mut frames_seen = Vec::new();
        let mut f = fake(vec![(1, 2), (2, 0), (3, 3)], 4, 5);
        let toks = tdt_greedy(5, 4, 3, 10, 0usize, |t, l, s| {
            frames_seen.push(t);
            f(t, l, s)
        })
        .unwrap();
        assert_eq!(toks, vec![1, 2]);
        assert_eq!(frames_seen, vec![0, 2, 2]);
    }

    #[test]
    fn tdt_last_token_and_state_only_on_non_blank() {
        let mut seen = Vec::new();
        let mut f = fake(vec![(0, 0), (3, 0), (1, 1), (3, 1)], 4, 5);
        let toks = tdt_greedy(3, 4, 3, 10, 0usize, |t, l, s| {
            seen.push((t, l, *s));
            f(t, l, s)
        })
        .unwrap();
        assert_eq!(toks, vec![0, 1]);
        // call 1: start (last = blank, state 0); call 2: last = 0, state 1 (advanced)
        // call 3 after blank: last still 0, state still 1; call 4: last = 1, state 2
        assert_eq!(seen, vec![(0, 3, 0), (0, 0, 1), (1, 0, 1), (2, 1, 2)]);
    }

    #[test]
    fn tdt_max_symbols_forces_progress() {
        // Always non-blank with duration 0: must still terminate (max 2 symbols per frame).
        let mut f = fake(vec![(1, 0)], 4, 5);
        let toks = tdt_greedy(3, 4, 3, 2, 0usize, &mut f).unwrap();
        assert_eq!(toks.len(), 6);
    }

    #[test]
    fn tdt_rejects_bad_logits() {
        let r = tdt_greedy(1, 4, 3, 2, 0usize, |_, _, s| Ok((vec![0.0; 4], *s)));
        assert!(r.is_err());
    }
}

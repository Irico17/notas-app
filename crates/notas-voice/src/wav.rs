//! WAV encode/decode helpers (16 kHz mono 16-bit PCM for recordings).

use std::io::Cursor;

use anyhow::{bail, Context, Result};

use crate::resample::{downmix, resample_all};
use crate::SAMPLE_RATE;

/// Converts a float sample to 16-bit PCM with clipping.
pub(crate) fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

/// Encodes 16 kHz mono 16-bit PCM samples as a WAV file.
pub fn encode_wav_16k_mono(samples: &[i16]) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cur = Cursor::new(Vec::with_capacity(44 + samples.len() * 2));
    {
        let mut w = hound::WavWriter::new(&mut cur, spec).expect("in-memory WAV writer");
        let mut w16 = w.get_i16_writer(samples.len() as u32);
        for &s in samples {
            w16.write_sample(s);
        }
        w16.flush().expect("in-memory WAV write");
        w.finalize().expect("in-memory WAV finalize");
    }
    cur.into_inner()
}

/// Turns a recording backup ([`crate::LiveOptions::backup`]) into a WAV; `None` when it holds
/// less than a second.
pub fn recover_pcm(bytes: &[u8]) -> Option<Vec<u8>> {
    let samples: Vec<i16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    (samples.len() >= SAMPLE_RATE as usize).then(|| encode_wav_16k_mono(&samples))
}

/// `bars` peak values (`0.0..=1.0`, relative to the loudest) of a 16-bit PCM WAV, reading a
/// sample of it: long recordings cost the same as short ones. `None` for other formats.
pub fn wav_peaks<R: std::io::Read + std::io::Seek>(r: R, bars: usize) -> Option<Vec<f32>> {
    let mut r = hound::WavReader::new(r).ok()?;
    let spec = r.spec();
    if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
        return None;
    }
    let frames = r.duration();
    if frames == 0 || bars == 0 {
        return None;
    }
    // Up to 8 windows of 256 frames per bar.
    let step = (frames as usize / bars).max(1);
    let mut peaks = Vec::with_capacity(bars);
    for b in 0..bars {
        let from = b * step;
        let windows = (step / 256).clamp(1, 8);
        let mut peak = 0i32;
        for w in 0..windows {
            let at = from + w * (step / windows);
            if at >= frames as usize || r.seek(at as u32).is_err() {
                break;
            }
            for s in r
                .samples::<i16>()
                .take(256.min(step) * spec.channels as usize)
                .flatten()
            {
                peak = peak.max(i32::from(s).abs());
            }
        }
        peaks.push(peak as f32);
    }
    let max = peaks.iter().copied().fold(1.0, f32::max);
    Some(peaks.into_iter().map(|p| p / max).collect())
}

/// Decodes any PCM/float WAV (any rate, any channel count) to 16 kHz mono `f32` in `[-1, 1]`.
pub fn decode_wav_16k_mono(bytes: &[u8]) -> Result<Vec<f32>> {
    let mut r = hound::WavReader::new(Cursor::new(bytes)).context("invalid WAV")?;
    let spec = r.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        bail!("invalid WAV header");
    }
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>()
                .map(|s| s.map(|v| v as f32 * scale))
                .collect::<Result<_, _>>()?
        }
    };
    let mut mono = Vec::with_capacity(interleaved.len() / spec.channels as usize);
    downmix(&interleaved, spec.channels as usize, &mut mono);
    Ok(resample_all(&mono, spec.sample_rate, SAMPLE_RATE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_and_recovery() {
        // One silent second, then a loud one.
        let mut s = vec![0i16; 16_000];
        s.extend((0..16_000).map(|i| if i % 2 == 0 { 9000 } else { -9000 }));
        let p = wav_peaks(Cursor::new(encode_wav_16k_mono(&s)), 10).unwrap();
        assert_eq!(p.len(), 10);
        assert!(p[..5].iter().all(|v| *v < 0.01) && p[5..].iter().all(|v| *v > 0.99));
        assert!(wav_peaks(Cursor::new(b"nope".to_vec()), 10).is_none());

        let pcm: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(recover_pcm(&pcm), Some(encode_wav_16k_mono(&s)));
        assert_eq!(recover_pcm(&pcm[..1000]), None);
    }

    #[test]
    fn roundtrip() {
        let pcm: Vec<i16> = (0..1600)
            .map(|i| ((i as f32 / 10.0).sin() * 10000.0) as i16)
            .collect();
        let bytes = encode_wav_16k_mono(&pcm);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(bytes.len(), 44 + pcm.len() * 2);
        // sample rate field
        assert_eq!(
            u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            16_000
        );
        let back = decode_wav_16k_mono(&bytes).unwrap();
        assert_eq!(back.len(), pcm.len());
        for (a, b) in pcm.iter().zip(&back) {
            assert!((*a as f32 / 32768.0 - b).abs() < 1e-4);
        }
    }

    #[test]
    fn empty_recording_is_valid_wav() {
        let bytes = encode_wav_16k_mono(&[]);
        assert_eq!(bytes.len(), 44);
        assert!(decode_wav_16k_mono(&bytes).unwrap().is_empty());
    }

    #[test]
    fn to_i16_clips() {
        assert_eq!(to_i16(2.0), 32767);
        assert_eq!(to_i16(-2.0), -32767);
        assert_eq!(to_i16(0.0), 0);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_wav_16k_mono(b"not a wav").is_err());
    }
}

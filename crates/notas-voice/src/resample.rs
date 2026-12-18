//! Streaming band-limited (windowed-sinc) resampler, any rate → any rate.
//!
//! Small and dependency-free: the cost at 48 kHz → 16 kHz is ~100 MACs per output sample.

use std::f64::consts::PI;

/// Number of zero crossings of the sinc on each side (quality / latency trade-off).
const ZEROS: f64 = 16.0;
/// Phases of the precomputed kernel table (fractional delay resolution).
const PHASES: usize = 256;

pub struct Resampler {
    /// Input samples advanced per output sample (`in_rate / out_rate`).
    step: f64,
    /// Position of the next output sample, in input-sample units relative to `buf[0]`.
    pos: f64,
    /// Taps on each side of the center.
    half: usize,
    /// Kernel table: `table[phase * (2*half) + k]`.
    table: Vec<f32>,
    buf: Vec<f32>,
    passthrough: bool,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        assert!(in_rate > 0 && out_rate > 0);
        let step = in_rate as f64 / out_rate as f64;
        // Cut-off (relative to the input Nyquist): below the output Nyquist when downsampling.
        let cutoff = if out_rate < in_rate {
            0.94 * out_rate as f64 / in_rate as f64
        } else {
            0.97
        };
        let half = (ZEROS / cutoff).ceil() as usize;
        let width = 2 * half;
        let mut table = vec![0f32; (PHASES + 1) * width];
        for phase in 0..=PHASES {
            let frac = phase as f64 / PHASES as f64;
            let mut sum = 0.0;
            let row = &mut table[phase * width..(phase + 1) * width];
            for (k, tap) in row.iter_mut().enumerate() {
                // tap k sits at input offset (k - half + 1) from floor(pos); x = distance to pos.
                let x = (k as f64 - half as f64 + 1.0) - frac;
                let v = cutoff * sinc(cutoff * x) * blackman(x / half as f64);
                *tap = v as f32;
                sum += v;
            }
            // Normalize DC gain to exactly 1.
            for tap in row.iter_mut() {
                *tap /= sum as f32;
            }
        }
        Self {
            step,
            pos: half as f64 - 1.0,
            half,
            table,
            // History of zeros so the first output sample is centred on input sample 0.
            buf: vec![0.0; half - 1],
            passthrough: in_rate == out_rate,
        }
    }

    /// Feeds `input` and appends every output sample that can be produced to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(input);
            return;
        }
        self.buf.extend_from_slice(input);
        let width = 2 * self.half;
        loop {
            let base = self.pos.floor();
            let start = base as usize + 1 - self.half; // index of tap 0
            if start + width > self.buf.len() {
                break;
            }
            let frac = self.pos - base;
            let fp = frac * PHASES as f64;
            let p0 = fp.floor() as usize;
            let t = (fp - p0 as f64) as f32;
            let r0 = &self.table[p0 * width..(p0 + 1) * width];
            let r1 = &self.table[(p0 + 1) * width..(p0 + 2) * width];
            let x = &self.buf[start..start + width];
            let (mut a, mut b) = (0f32, 0f32);
            for i in 0..width {
                a += x[i] * r0[i];
                b += x[i] * r1[i];
            }
            out.push(a + (b - a) * t);
            self.pos += self.step;
        }
        // Drop input that no future output needs.
        let keep_from = (self.pos.floor() as usize + 1).saturating_sub(self.half);
        if keep_from > 0 {
            self.buf.drain(..keep_from);
            self.pos -= keep_from as f64;
        }
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// Blackman window over `u ∈ [-1, 1]`.
fn blackman(u: f64) -> f64 {
    if u.abs() >= 1.0 {
        return 0.0;
    }
    let a = PI * (u + 1.0); // 0..2π
    0.42 - 0.5 * a.cos() + 0.08 * (2.0 * a).cos()
}

/// Averages interleaved channels into mono, appending to `out`.
pub fn downmix(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    if channels <= 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let inv = 1.0 / channels as f32;
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|f| f.iter().sum::<f32>() * inv),
    );
}

/// One-shot conversion of a whole buffer.
pub fn resample_all(input: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
    if in_rate == out_rate {
        return input.to_vec();
    }
    let mut r = Resampler::new(in_rate, out_rate);
    let mut out =
        Vec::with_capacity((input.len() as u64 * out_rate as u64 / in_rate as u64) as usize + 8);
    r.process(input, &mut out);
    // Flush the tail with zeros.
    let tail = vec![0.0; r.half * 2];
    r.process(&tail, &mut out);
    out.truncate((input.len() as u64 * out_rate as u64).div_ceil(in_rate as u64) as usize);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * PI * freq * i as f64 / rate as f64).sin() as f32)
            .collect()
    }

    /// Amplitude of `freq` in `x` (single-bin DFT), ignoring edges.
    fn amplitude(x: &[f32], freq: f64, rate: u32) -> f64 {
        let x = &x[x.len() / 10..x.len() * 9 / 10];
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &v) in x.iter().enumerate() {
            let ph = 2.0 * PI * freq * i as f64 / rate as f64;
            re += v as f64 * ph.cos();
            im += v as f64 * ph.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    #[test]
    fn passband_preserved_48k_and_44k() {
        for in_rate in [48_000, 44_100, 8_000, 22_050] {
            let x = sine(1000.0, in_rate, in_rate as usize);
            // Feed in irregular chunks to exercise the streaming state.
            let mut r = Resampler::new(in_rate, 16_000);
            let mut y = Vec::new();
            for c in x.chunks(337) {
                r.process(c, &mut y);
            }
            let expected = 16_000.0;
            assert!(
                (y.len() as f64 - expected).abs() < 64.0,
                "{in_rate}: len {}",
                y.len()
            );
            let a = amplitude(&y, 1000.0, 16_000);
            assert!((a - 1.0).abs() < 0.01, "{in_rate}: amplitude {a}");
        }
    }

    #[test]
    fn stopband_attenuated() {
        // 12 kHz is above the 8 kHz output Nyquist: must be removed, not aliased to 4 kHz.
        let x = sine(12_000.0, 48_000, 48_000);
        let y = resample_all(&x, 48_000, 16_000);
        let alias = amplitude(&y, 4000.0, 16_000);
        assert!(alias < 0.01, "alias {alias}");
    }

    #[test]
    fn streaming_equals_one_shot() {
        let x = sine(440.0, 44_100, 20_000);
        let a = resample_all(&x, 44_100, 16_000);
        let mut r = Resampler::new(44_100, 16_000);
        let mut b = Vec::new();
        for c in x.chunks(1000) {
            r.process(c, &mut b);
        }
        let n = b.len().min(a.len());
        assert!(n > 7000);
        for i in 0..n {
            assert!((a[i] - b[i]).abs() < 1e-5);
        }
    }

    #[test]
    fn downmix_averages() {
        let mut out = Vec::new();
        downmix(&[1.0, 0.0, 0.5, 0.5, -1.0, 1.0], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5, 0.0]);
    }

    #[test]
    fn passthrough_same_rate() {
        let mut r = Resampler::new(16_000, 16_000);
        let mut out = Vec::new();
        r.process(&[0.1, 0.2], &mut out);
        assert_eq!(out, vec![0.1, 0.2]);
    }
}

//! Transcribe a WAV file: `cargo run -p notas-voice --release --example file -- note.wav`
//! Downloads the models into `models_dir()` first if needed.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: file <audio.wav>"))?;
    let dir = notas_voice::models_dir();
    if !notas_voice::model_status(&dir).ready {
        eprintln!("downloading models into {} ...", dir.display());
        let mut last = 0;
        notas_voice::download_models(
            &dir,
            &mut |done, total| {
                let pct = (done * 100).checked_div(total).unwrap_or(100);
                if pct != last {
                    last = pct;
                    eprint!("\r{pct:3}%  {} / {} MB", done >> 20, total >> 20);
                }
            },
            &AtomicBool::new(false),
        )?;
        eprintln!();
    }
    let bytes = std::fs::read(&path)?;
    let secs = notas_voice::decode_wav_16k_mono(&bytes)?.len() as f64 / 16_000.0;

    let t = Instant::now();
    notas_voice::preload(&dir)?;
    eprintln!("model load: {:.2} s", t.elapsed().as_secs_f64());

    for run in 0..3 {
        let t = Instant::now();
        let text = notas_voice::transcribe_wav(&dir, &bytes)?;
        let el = t.elapsed().as_secs_f64();
        if run == 0 {
            println!("{text}");
        }
        eprintln!(
            "run {run}: audio {secs:.2} s, took {el:.3} s, RTF {:.3}",
            el / secs
        );
    }
    Ok(())
}

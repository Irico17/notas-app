//! Live mic transcription: `cargo run -p notas-voice --release --example live -- [seconds] [device]`
//! Prints partials (overwriting the line) and finals. Saves the recording to live.wav.

use std::io::Write;
use std::time::Duration;

use notas_voice::{LiveOptions, LiveSession, VoiceEvent};

fn main() -> anyhow::Result<()> {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    let device = std::env::args().nth(2);
    let dir = notas_voice::models_dir();
    eprintln!("input devices: {:?}", notas_voice::input_devices());
    notas_voice::preload(&dir)?;
    let session = LiveSession::start(
        &dir,
        LiveOptions {
            device,
            keep_audio: true,
            backup: None,
        },
        Box::new(|ev| {
            let mut out = std::io::stdout().lock();
            match ev {
                VoiceEvent::Level(l) => {
                    let _ = write!(
                        out,
                        "\x1b[s\x1b[1;1H[{:<20}]\x1b[u",
                        "#".repeat((l * 20.0) as usize)
                    );
                }
                VoiceEvent::SpeechStart => {
                    let _ = write!(out, "\r\x1b[2K(speaking...)");
                }
                VoiceEvent::Partial(t) => {
                    let _ = write!(out, "\r\x1b[2K\x1b[90m{t}\x1b[0m");
                }
                VoiceEvent::Final(t) => {
                    let _ = writeln!(out, "\r\x1b[2K{t}");
                }
                VoiceEvent::Error(e) => {
                    let _ = writeln!(out, "\r\x1b[2KERROR: {e}");
                }
                VoiceEvent::Stopped => {
                    let _ = writeln!(out, "\r\x1b[2K[stopped]");
                }
            }
            let _ = out.flush();
        }),
    )?;
    eprintln!("listening for {secs} s ...");
    std::thread::sleep(Duration::from_secs(secs));
    if let Some(wav) = session.stop() {
        std::fs::write("live.wav", &wav)?;
        eprintln!("saved live.wav ({} bytes)", wav.len());
    }
    Ok(())
}

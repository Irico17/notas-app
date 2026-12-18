//! Microphone capture with cpal (WASAPI on Windows, CoreAudio on macOS).

use std::sync::mpsc::Sender;

use anyhow::{anyhow, bail, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::resample::downmix;

pub(crate) enum AudioMsg {
    /// Mono samples at the device rate.
    Samples(Vec<f32>),
    /// Stream error; `fatal` when the device is gone (unplugged, invalidated).
    Error { msg: String, fatal: bool },
}

fn device_name(d: &cpal::Device) -> Option<String> {
    d.description().ok().map(|desc| desc.name().to_string())
}

/// Names of the available input devices (default device first).
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let mut names = Vec::new();
    if let Some(n) = host.default_input_device().as_ref().and_then(device_name) {
        names.push(n);
    }
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            if let Some(n) = device_name(&d) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
    }
    names
}

/// An open input stream. Not `Send` on every platform: keep it on the thread that created it.
pub(crate) struct Capture {
    _stream: cpal::Stream,
    pub rate: u32,
    pub name: String,
}

pub(crate) fn open(device: Option<&str>, tx: Sender<AudioMsg>) -> Result<Capture> {
    let host = cpal::default_host();
    let dev = match device {
        Some(want) => {
            let found = host
                .input_devices()
                .ok()
                .and_then(|mut it| it.find(|d| device_name(d).as_deref() == Some(want)));
            match found {
                Some(d) => d,
                None => {
                    log::warn!("input device {want:?} not found; using the default one");
                    host.default_input_device()
                        .ok_or_else(|| anyhow!("no microphone found"))?
                }
            }
        }
        None => host
            .default_input_device()
            .ok_or_else(|| anyhow!("no microphone found"))?,
    };
    let name = device_name(&dev).unwrap_or_else(|| "microphone".into());
    let supported = dev
        .default_input_config()
        .map_err(|e| anyhow!("microphone {name:?}: {e}"))?;
    let format = supported.sample_format();
    let config = supported.config();
    let channels = config.channels as usize;
    let rate = config.sample_rate;
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&dev, config, channels, tx),
        SampleFormat::I16 => build::<i16>(&dev, config, channels, tx),
        SampleFormat::I32 => build::<i32>(&dev, config, channels, tx),
        SampleFormat::U16 => build::<u16>(&dev, config, channels, tx),
        SampleFormat::U8 => build::<u8>(&dev, config, channels, tx),
        SampleFormat::I8 => build::<i8>(&dev, config, channels, tx),
        SampleFormat::F64 => build::<f64>(&dev, config, channels, tx),
        other => bail!("unsupported sample format {other:?}"),
    }
    .map_err(|e| anyhow!("opening microphone {name:?}: {e}"))?;
    stream
        .play()
        .map_err(|e| anyhow!("starting microphone {name:?}: {e}"))?;
    log::info!("microphone {name:?}: {rate} Hz, {channels} ch, {format:?}");
    Ok(Capture {
        _stream: stream,
        rate,
        name,
    })
}

fn build<T>(
    dev: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    tx: Sender<AudioMsg>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let err_tx = tx.clone();
    let mut tmp: Vec<f32> = Vec::new();
    dev.build_input_stream::<T, _, _>(
        config,
        move |data: &[T], _| {
            // Real-time callback: convert, downmix and hand off. Never blocks (unbounded channel).
            tmp.clear();
            tmp.extend(data.iter().map(|&s| f32::from_sample_(s)));
            let mut mono = Vec::with_capacity(tmp.len() / channels.max(1));
            downmix(&tmp, channels, &mut mono);
            let _ = tx.send(AudioMsg::Samples(mono));
        },
        move |e: cpal::Error| {
            use cpal::ErrorKind as K;
            match e.kind() {
                // Glitches are normal (e.g. at stream start); not worth bothering the user.
                K::Xrun => log::debug!("audio xrun"),
                K::DeviceChanged => log::info!("default input device changed; stream rerouted"),
                kind => {
                    let fatal = matches!(kind, K::DeviceNotAvailable | K::StreamInvalidated);
                    let _ = err_tx.send(AudioMsg::Error {
                        msg: e.to_string(),
                        fatal,
                    });
                }
            }
        },
        None,
    )
}

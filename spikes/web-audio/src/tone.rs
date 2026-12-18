//! Sortie : un sinus joué par cpal, sur le web (backend Web Audio) comme en natif.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use anyhow::{Context as _, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub struct Tone {
    _stream: cpal::Stream,
    /// Écart entre l'appel du callback et la sortie prévue du son, en microsecondes,
    /// tel que cpal le rapporte. Zéro tant que cpal n'a rien rapporté d'exploitable.
    latency_us: Arc<AtomicU32>,
}

impl Tone {
    pub fn latency_ms(&self) -> Option<f32> {
        match self.latency_us.load(Ordering::Relaxed) {
            0 => None,
            us => Some(us as f32 / 1000.0),
        }
    }
}

pub fn play_sine(frequency: f64, seconds: f64) -> Result<Tone> {
    let device = cpal::default_host()
        .default_output_device()
        .context("aucune sortie audio")?;
    let config = device.default_output_config()?.config();
    let rate = config.sample_rate as f64;
    let channels = config.channels as usize;
    let total = (seconds * rate) as u64;
    // Fondu de 10 ms au début et à la fin pour éviter les clics.
    let fade = (0.01 * rate) as u64;
    let latency_us = Arc::new(AtomicU32::new(0));
    let latency = latency_us.clone();
    let mut n: u64 = 0;

    let stream = device.build_output_stream::<f32, _, _>(
        config,
        move |data, info| {
            let ts = info.timestamp();
            if let Some(d) = ts.playback.checked_duration_since(ts.callback) {
                latency.store(d.as_micros() as u32, Ordering::Relaxed);
            }
            for frame in data.chunks_mut(channels) {
                let value = if n < total {
                    let envelope = (n.min(total - n) as f64 / fade as f64).min(1.0);
                    0.3 * envelope * (std::f64::consts::TAU * frequency * n as f64 / rate).sin()
                } else {
                    0.0
                };
                frame.fill(value as f32);
                n += 1;
            }
        },
        |error| log::error!("sortie audio : {error}"),
        None,
    )?;
    stream.play()?;
    Ok(Tone {
        _stream: stream,
        latency_us,
    })
}

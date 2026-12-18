//! Entrée micro. On essaie cpal d'abord ; dans le navigateur, cpal 0.18.2 n'a pas d'entrée
//! (`default_input_device()` renvoie `None`), donc on passe par getUserMedia + AudioWorklet.

use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Échantillons gardés en mémoire : de quoi remplir une fenêtre d'analyse.
const CAPACITY: usize = 8192;

pub struct Mic {
    pub sample_rate: f32,
    /// Chemin utilisé, affiché dans l'interface.
    pub source: &'static str,
    /// Latence d'entrée estimée par le navigateur ou cpal, en ms, si connue.
    pub input_latency_ms: Option<f32>,
    buffer: Arc<Mutex<Capture>>,
    _keep: Box<dyn std::any::Any>,
}

#[derive(Default)]
struct Capture {
    /// Derniers échantillons, pour l'analyse.
    recent: Vec<f32>,
    /// Enregistrement en cours, pour l'exporter en WAV.
    recording: Option<Vec<f32>>,
}

impl Mic {
    /// Copie les `out.len()` derniers échantillons. Faux tant qu'il n'y en a pas assez.
    pub fn latest(&self, out: &mut [f32]) -> bool {
        let capture = self.buffer.lock().unwrap();
        let recent = &capture.recent;
        if recent.len() < out.len() {
            return false;
        }
        out.copy_from_slice(&recent[recent.len() - out.len()..]);
        true
    }

    /// Oublie les échantillons récents, pour que la prochaine analyse ne voie que du son neuf.
    pub fn clear(&self) {
        self.buffer.lock().unwrap().recent.clear();
    }

    pub fn start_recording(&self) {
        self.buffer.lock().unwrap().recording = Some(Vec::new());
    }

    /// Arrête l'enregistrement et le renvoie en WAV mono 16 bits.
    pub fn stop_recording(&self) -> Option<Vec<u8>> {
        let samples = self.buffer.lock().unwrap().recording.take()?;
        Some(wav(&samples, self.sample_rate as u32))
    }
}

fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = 2 * samples.len() as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 1 | (1 << 16), rate, 2 * rate, 2 | (16 << 16)] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

fn push(buffer: &Mutex<Capture>, samples: impl IntoIterator<Item = f32>) {
    let mut capture = buffer.lock().unwrap();
    let Capture { recent, recording } = &mut *capture;
    let start = recent.len();
    recent.extend(samples);
    if let Some(recording) = recording {
        recording.extend_from_slice(&recent[start..]);
    }
    if recent.len() > CAPACITY {
        let excess = recent.len() - CAPACITY;
        recent.drain(..excess);
    }
}

/// Entrée par cpal : marche en natif ; en WebAssembly, échoue avec « aucune entrée ».
pub fn open_cpal() -> Result<Mic> {
    let device = cpal::default_host()
        .default_input_device()
        .context("cpal ne propose aucune entrée audio")?;
    let config = device.default_input_config()?.config();
    let channels = config.channels as usize;
    let buffer = Arc::new(Mutex::new(Capture::default()));
    let writer = buffer.clone();
    let stream = device.build_input_stream::<f32, _, _>(
        config.clone(),
        move |data, _| push(&writer, data.iter().step_by(channels).copied()),
        |error| log::error!("entrée audio : {error}"),
        None,
    )?;
    stream.play()?;
    Ok(Mic {
        sample_rate: config.sample_rate as f32,
        source: "cpal",
        input_latency_ms: None,
        buffer,
        _keep: Box::new(stream),
    })
}

#[cfg(target_family = "wasm")]
pub use web::{open_web, save};

/// Enregistre le fichier à côté du programme.
#[cfg(not(target_family = "wasm"))]
pub fn save(bytes: &[u8], name: &str) -> Result<()> {
    std::fs::write(name, bytes)?;
    Ok(())
}

#[cfg(target_family = "wasm")]
mod web {
    use std::sync::{Arc, Mutex};

    use anyhow::{Result, anyhow};
    use js_sys::{Array, Float32Array, Object, Reflect};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        AudioContext, AudioWorkletNode, Blob, BlobPropertyBag, HtmlAnchorElement, MediaStream,
        MediaStreamConstraints, MessageEvent, Url,
    };

    use super::{Capture, Mic, push};

    /// Le processeur recopie l'entrée par paquets de 512 échantillons (10,7 ms à 48 kHz)
    /// et les envoie au thread principal. Il n'écrit rien en sortie : silence.
    const WORKLET: &str = r#"
class Capture extends AudioWorkletProcessor {
  constructor() { super(); this.buf = new Float32Array(512); this.n = 0; }
  process(inputs) {
    const ch = inputs[0] && inputs[0][0];
    if (ch) {
      for (let i = 0; i < ch.length; i++) {
        this.buf[this.n++] = ch[i];
        if (this.n === this.buf.length) { this.port.postMessage(this.buf.slice()); this.n = 0; }
      }
    }
    return true;
  }
}
registerProcessor('capture', Capture);
"#;

    /// Fait télécharger le fichier par le navigateur (sur iPad : dans Fichiers > Téléchargements).
    pub fn save(bytes: &[u8], name: &str) -> Result<()> {
        let options = BlobPropertyBag::new();
        options.set_type("audio/wav");
        let data = Array::of1(&js_sys::Uint8Array::from(bytes));
        let blob = Blob::new_with_u8_array_sequence_and_options(&data, &options).map_err(js)?;
        let url = Url::create_object_url_with_blob(&blob).map_err(js)?;
        let document = web_sys::window()
            .and_then(|w| w.document())
            .ok_or_else(|| anyhow!("pas de document"))?;
        let link: HtmlAnchorElement = document.create_element("a").map_err(js)?.unchecked_into();
        link.set_href(&url);
        link.set_download(name);
        link.click();
        Ok(())
    }

    struct Keep {
        _context: AudioContext,
        _node: AudioWorkletNode,
        _on_message: Closure<dyn FnMut(MessageEvent)>,
    }

    fn js(error: JsValue) -> anyhow::Error {
        anyhow!("{}", String::from(error.unchecked_into::<Object>().to_string()))
    }

    pub async fn open_web() -> Result<Mic> {
        let window = web_sys::window().ok_or_else(|| anyhow!("pas de fenêtre"))?;
        let devices = window
            .navigator()
            .media_devices()
            .map_err(|_| anyhow!("navigator.mediaDevices absent : la page n'est pas en contexte sécurisé (HTTPS ou localhost)"))?;

        // Pas de traitement vocal : il fausse la hauteur et coupe les notes tenues.
        let audio = Object::new();
        for key in ["echoCancellation", "noiseSuppression", "autoGainControl"] {
            Reflect::set(&audio, &key.into(), &false.into()).map_err(js)?;
        }
        let constraints = MediaStreamConstraints::new();
        constraints.set_audio(&audio);
        let stream: MediaStream = JsFuture::from(
            devices
                .get_user_media_with_constraints(&constraints)
                .map_err(js)?,
        )
        .await
        .map_err(js)?
        .unchecked_into();

        let context = AudioContext::new().map_err(js)?;
        JsFuture::from(context.resume().map_err(js)?)
            .await
            .map_err(js)?;

        let options = BlobPropertyBag::new();
        options.set_type("application/javascript");
        let blob = Blob::new_with_str_sequence_and_options(&Array::of1(&WORKLET.into()), &options)
            .map_err(js)?;
        let url = Url::create_object_url_with_blob(&blob).map_err(js)?;
        JsFuture::from(
            context
                .audio_worklet()
                .map_err(js)?
                .add_module(&url)
                .map_err(js)?,
        )
        .await
        .map_err(js)?;
        Url::revoke_object_url(&url).ok();

        let source = context.create_media_stream_source(&stream).map_err(js)?;
        let node = AudioWorkletNode::new(&context, "capture").map_err(js)?;
        source.connect_with_audio_node(&node).map_err(js)?;
        // Relié à la sortie pour que le navigateur fasse tourner le nœud ; il n'émet que du silence.
        node.connect_with_audio_node(&context.destination())
            .map_err(js)?;

        let buffer = Arc::new(Mutex::new(Capture::default()));
        let writer = buffer.clone();
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            let chunk: Float32Array = event.data().unchecked_into();
            push(&writer, chunk.to_vec());
        });
        let port = node.port().map_err(js)?;
        port.set_onmessage(Some(on_message.as_ref().unchecked_ref()));

        let base_latency = Reflect::get(&context, &"baseLatency".into())
            .ok()
            .and_then(|v| v.as_f64());
        Ok(Mic {
            sample_rate: context.sample_rate(),
            source: "web-sys (getUserMedia + AudioWorklet)",
            input_latency_ms: base_latency.map(|s| (s * 1000.0) as f32),
            buffer,
            _keep: Box::new(Keep {
                _context: context,
                _node: node,
                _on_message: on_message,
            }),
        })
    }
}

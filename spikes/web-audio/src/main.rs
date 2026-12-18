#![cfg_attr(target_family = "wasm", no_main)]

mod mic;
mod pitch;
mod tone;

use std::{collections::VecDeque, time::Duration};

use gpui::{
    App, Context, SharedString, Task, Window, WindowOptions, div, prelude::*, px, rgb,
};
use web_time::Instant;

use mic::Mic;
use pitch::{MIN_CLARITY, MIN_RMS, McLeod, Note, nearest_note};
use tone::Tone;

/// Fenêtre d'analyse : 4096 échantillons, soit 85 ms à 48 kHz. Le do grave du violoncelle
/// (65 Hz, période de 735 échantillons) y tient plus de cinq fois.
const WINDOW: usize = 4096;
const POLL: Duration = Duration::from_millis(30);
/// Analyses gardées pour le taux de détection : 2 s.
const HISTORY: usize = 66;
const RECORD: Duration = Duration::from_secs(10);

struct Reading {
    frequency: f32,
    clarity: f32,
    note: Note,
}

struct Spike {
    tone: Option<Tone>,
    /// Instant du clic sur « Jouer », tant que l'aller-retour n'est pas mesuré.
    tone_started: Option<Instant>,
    /// Délai entre le clic sur « Jouer » et la première détection d'un la par le micro.
    /// Borne haute : inclut le remplissage de la fenêtre d'analyse et l'attente de l'analyse.
    round_trip_ms: Option<f32>,
    mic: Option<Mic>,
    /// Vrai pendant que le navigateur demande l'autorisation du micro.
    mic_opening: bool,
    mic_status: SharedString,
    detector: McLeod,
    samples: Vec<f32>,
    reading: Option<Reading>,
    analysis_ms: f32,
    /// Résultat des dernières analyses : une hauteur retenue ou non.
    history: VecDeque<bool>,
    recording_until: Option<Instant>,
    record_status: SharedString,
    _poll: Task<()>,
}

impl Spike {
    fn new(cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if this.update(cx, |this, cx| this.analyze(cx)).is_err() {
                    return;
                }
            }
        });
        Self {
            tone: None,
            tone_started: None,
            round_trip_ms: None,
            mic: None,
            mic_opening: false,
            mic_status: "micro éteint".into(),
            detector: McLeod::new(WINDOW),
            samples: vec![0.0; WINDOW],
            reading: None,
            analysis_ms: 0.0,
            history: VecDeque::with_capacity(HISTORY),
            recording_until: None,
            record_status: "".into(),
            _poll: poll,
        }
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        self.tone = None;
        let clicked = Instant::now();
        match tone::play_sine(440.0, 2.0) {
            Ok(tone) => {
                self.tone = Some(tone);
                self.tone_started = Some(clicked);
                self.round_trip_ms = None;
                // Sinon un la déjà présent dans la fenêtre serait compté tout de suite.
                if let Some(mic) = &self.mic {
                    mic.clear();
                }
            }
            Err(error) => log::error!("lecture du la : {error:#}"),
        }
        cx.notify();
    }

    fn start_mic(&mut self, cx: &mut Context<Self>) {
        if self.mic.is_some() || self.mic_opening {
            return;
        }
        match mic::open_cpal() {
            Ok(mic) => self.set_mic(mic),
            Err(cpal_error) => {
                log::warn!("{cpal_error:#}");
                self.mic_status = format!("{cpal_error:#} ; essai par web-sys…").into();
                #[cfg(target_family = "wasm")]
                {
                    self.mic_opening = true;
                    cx.spawn(async move |this, cx| {
                        let result = mic::open_web().await;
                        this.update(cx, |this, cx| {
                            this.mic_opening = false;
                            match result {
                                Ok(mic) => this.set_mic(mic),
                                Err(error) => this.mic_status = format!("micro : {error:#}").into(),
                            }
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                }
            }
        }
        cx.notify();
    }

    fn set_mic(&mut self, mic: Mic) {
        self.mic_status = format!("micro : {} à {} Hz", mic.source, mic.sample_rate).into();
        self.mic = Some(mic);
    }

    fn record(&mut self, cx: &mut Context<Self>) {
        let Some(mic) = &self.mic else {
            self.record_status = "active d'abord le micro".into();
            cx.notify();
            return;
        };
        if self.recording_until.is_none() {
            mic.start_recording();
            self.recording_until = Some(Instant::now() + RECORD);
            self.record_status = "enregistrement en cours…".into();
            cx.notify();
        }
    }

    fn finish_recording(&mut self) {
        let (Some(mic), Some(until)) = (&self.mic, self.recording_until) else { return };
        if Instant::now() < until {
            return;
        }
        self.recording_until = None;
        let name = "kuulino-micro.wav";
        self.record_status = match mic.stop_recording().map(|wav| mic::save(&wav, name)) {
            Some(Ok(())) => format!("enregistré : {name}").into(),
            Some(Err(error)) => format!("enregistrement : {error:#}").into(),
            None => "enregistrement vide".into(),
        };
    }

    fn analyze(&mut self, cx: &mut Context<Self>) {
        self.finish_recording();
        // Le la dure 2 s : au-delà, une détection ne viendrait plus de ce clic.
        if self
            .tone_started
            .is_some_and(|t| t.elapsed() > Duration::from_millis(2500))
        {
            self.tone_started = None;
        }
        let Some(mic) = &self.mic else { return };
        if !mic.latest(&mut self.samples) {
            return;
        }
        let started = Instant::now();
        let pitch = self.detector.detect(&self.samples, mic.sample_rate);
        self.analysis_ms = started.elapsed().as_secs_f32() * 1000.0;
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(pitch.is_some());
        self.reading = pitch.map(|p| Reading {
            frequency: p.frequency,
            clarity: p.clarity,
            note: nearest_note(p.frequency),
        });
        if let (Some(started), Some(reading)) = (self.tone_started, &self.reading)
            && (reading.frequency / 440.0).log2().abs() * 1200.0 < 50.0
        {
            self.round_trip_ms = Some(started.elapsed().as_secs_f32() * 1000.0);
            self.tone_started = None;
        }
        cx.notify();
    }
}

fn button(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_md()
        .bg(rgb(0x3a3f4b))
        .hover(|s| s.bg(rgb(0x4a5060)))
        .active(|s| s.bg(rgb(0x5a6274)))
        .cursor_pointer()
        .child(label)
}

impl Render for Spike {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (big, detail, cents_color) = match &self.reading {
            Some(r) => {
                // Froid pour trop bas, chaud pour trop haut, neutre lumineux autour du juste.
                let color = if r.note.cents < -5.0 {
                    0x6fb3ff
                } else if r.note.cents > 5.0 {
                    0xffa45c
                } else {
                    0xf5f5f0
                };
                (
                    format!(
                        "{}{} ({}) {:+.1} cents",
                        r.note.name, r.note.octave, r.note.french, r.note.cents
                    ),
                    format!("{:.2} Hz, netteté {:.2}", r.frequency, r.clarity),
                    color,
                )
            }
            None => {
                let level = self.detector.last_level_db;
                let reason = if self.mic.is_none() {
                    "pas de hauteur nette".into()
                } else if level < 20.0 * MIN_RMS.log10() {
                    format!(
                        "trop faible : {level:.0} dBFS (seuil {:.0})",
                        20.0 * MIN_RMS.log10()
                    )
                } else {
                    format!(
                        "pas assez net : netteté {:.2} (seuil {MIN_CLARITY:.2})",
                        self.detector.last_clarity
                    )
                };
                ("—".into(), reason, 0x808080)
            }
        };
        let detected = self.history.iter().filter(|&&d| d).count();
        let diagnostic = self.mic.as_ref().map(|_| {
            format!(
                "niveau {:.0} dBFS ; hauteur détectée {:.0} % du temps sur les 2 dernières secondes",
                self.detector.last_level_db,
                100.0 * detected as f32 / self.history.len().max(1) as f32
            )
        });

        let fmt_ms = |v: Option<f32>| v.map_or("?".into(), |v| format!("{v:.1} ms"));
        let mut latency = vec![
            format!(
                "sortie (cpal, callback → haut-parleur) : {}",
                fmt_ms(self.tone.as_ref().and_then(|t| t.latency_ms()))
            ),
            format!(
                "aller-retour clic → la détecté au micro (borne haute, fenêtre d'analyse comprise) : {}",
                fmt_ms(self.round_trip_ms)
            ),
        ];
        if let Some(mic) = &self.mic {
            latency.push(format!(
                "entrée (baseLatency) : {} ; fenêtre d'analyse : {:.0} ms ; calcul : {:.2} ms",
                fmt_ms(mic.input_latency_ms),
                WINDOW as f32 / mic.sample_rate * 1000.0,
                self.analysis_ms
            ));
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_8()
            .bg(rgb(0x1c1e24))
            .text_color(rgb(0xe0e0e0))
            .font_family("IBM Plex Sans")
            .child(div().text_xl().child("Spike B : GPUI + audio"))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        button("play", "Jouer un la 440 Hz (2 s)")
                            .on_click(cx.listener(|this, _, _, cx| this.play(cx))),
                    )
                    .child(
                        button("mic", "Activer le micro")
                            .on_click(cx.listener(|this, _, _, cx| this.start_mic(cx))),
                    )
                    .child(
                        button("record", "Enregistrer 10 s")
                            .on_click(cx.listener(|this, _, _, cx| this.record(cx))),
                    ),
            )
            .child(div().text_sm().child(self.mic_status.clone()))
            .when(!self.record_status.is_empty(), |d| {
                d.child(div().text_sm().child(self.record_status.clone()))
            })
            .child(
                div()
                    .text_size(px(40.))
                    .text_color(rgb(cents_color))
                    .child(big),
            )
            .child(div().child(detail))
            .children(diagnostic.map(|d| div().text_sm().child(d)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_sm()
                    .text_color(rgb(0xa0a0a0))
                    .children(latency),
            )
    }
}

fn open(cx: &mut App) {
    #[cfg(target_family = "wasm")]
    {
        let fonts = [
            include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice(),
            include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
        ];
        if let Err(error) = cx
            .text_system()
            .add_fonts(fonts.map(std::borrow::Cow::Borrowed).into())
        {
            log::error!("polices : {error:#}");
        }
    }
    cx.open_window(WindowOptions::default(), |_, cx| cx.new(Spike::new))
        .detach_and_log_err(cx);
    cx.activate(true);
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    gpui_platform::application().run(open);
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    gpui_platform::single_threaded_web().run(open);
}

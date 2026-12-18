//! Détection de hauteur McLeod (MPM), d'après P. McLeod et G. Wyvill,
//! « A Smarter Way to Find Pitch » (ICMC 2005).
//!
//! Implémentation maison plutôt que le crate `pitch-detection` 0.3.0 : celui-ci garde le
//! premier pic de la NSDF au-dessus d'un seuil absolu, ce qui fait sauter à l'octave
//! quand l'harmonique 2 domine (grave du violoncelle). Ici on suit l'article : on garde le
//! premier « maximum clé » qui atteint `K` fois le plus haut d'entre eux.

use std::sync::Arc;

use rustfft::{Fft, FftPlanner, num_complex::Complex32};

/// Fraction du plus haut maximum clé que doit atteindre le pic retenu.
const K: f32 = 0.9;
/// En dessous de cette netteté (valeur de la NSDF au pic), le son n'est pas assez périodique.
pub const MIN_CLARITY: f32 = 0.8;
/// Niveau RMS minimal (−54 dBFS) pour tenter une détection. La netteté rejette déjà le bruit
/// (au plus 0,5 au banc d'essai) ; ce seuil évite seulement d'analyser un quasi-silence.
pub const MIN_RMS: f32 = 0.002;

pub struct Pitch {
    pub frequency: f32,
    pub clarity: f32,
}

pub struct McLeod {
    size: usize,
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    spectrum: Vec<Complex32>,
    scratch: Vec<Complex32>,
    signal: Vec<f32>,
    nsdf: Vec<f32>,
    /// Niveau de la dernière fenêtre analysée, en dB sous la pleine échelle.
    pub last_level_db: f32,
    /// Netteté du meilleur candidat de la dernière analyse, même rejeté (0 si aucun).
    pub last_clarity: f32,
}

impl McLeod {
    /// `size` : nombre d'échantillons analysés. La plus grande période détectable vaut
    /// `size / 2`, soit 23 Hz pour 4096 échantillons à 48 kHz.
    pub fn new(size: usize) -> Self {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(2 * size);
        let ifft = planner.plan_fft_inverse(2 * size);
        let scratch_len = fft
            .get_inplace_scratch_len()
            .max(ifft.get_inplace_scratch_len());
        Self {
            size,
            fft,
            ifft,
            spectrum: vec![Complex32::default(); 2 * size],
            scratch: vec![Complex32::default(); scratch_len],
            signal: vec![0.0; size],
            nsdf: vec![0.0; size / 2],
            last_level_db: f32::NEG_INFINITY,
            last_clarity: 0.0,
        }
    }

    pub fn detect(&mut self, input: &[f32], sample_rate: f32) -> Option<Pitch> {
        assert_eq!(input.len(), self.size);
        let n = self.size;
        let mean = input.iter().sum::<f32>() / n as f32;
        for (s, x) in self.signal.iter_mut().zip(input) {
            *s = x - mean;
        }
        let energy: f32 = self.signal.iter().map(|x| x * x).sum();
        let rms = (energy / n as f32).sqrt();
        self.last_level_db = 20.0 * rms.log10();
        self.last_clarity = 0.0;
        if rms < MIN_RMS {
            return None;
        }

        // Autocorrélation r(τ) par FFT, avec zéros pour éviter le repliement circulaire.
        for (c, &x) in self.spectrum.iter_mut().zip(self.signal.iter()) {
            *c = Complex32::new(x, 0.0);
        }
        self.spectrum[n..].fill(Complex32::default());
        self.fft
            .process_with_scratch(&mut self.spectrum, &mut self.scratch);
        for c in &mut self.spectrum {
            *c = Complex32::new(c.norm_sqr(), 0.0);
        }
        self.ifft
            .process_with_scratch(&mut self.spectrum, &mut self.scratch);

        // NSDF n(τ) = 2 r(τ) / m(τ), avec m(τ) = Σ x_i² + x_{i+τ}² mis à jour pas à pas.
        let mut m = 2.0 * energy;
        for tau in 0..n / 2 {
            if tau > 0 {
                m -= self.signal[tau - 1].powi(2) + self.signal[n - tau].powi(2);
            }
            let r = self.spectrum[tau].re / (2 * n) as f32;
            self.nsdf[tau] = if m > 0.0 { 2.0 * r / m } else { 0.0 };
        }

        // Maxima clés : le plus haut point de chaque zone positive, après le premier
        // passage sous zéro.
        let mut key_maxima: Vec<usize> = Vec::new();
        let mut tau = 1;
        while tau < self.nsdf.len() && self.nsdf[tau] > 0.0 {
            tau += 1;
        }
        let mut current: Option<usize> = None;
        while tau < self.nsdf.len() - 1 {
            let v = self.nsdf[tau];
            if v > 0.0 {
                if current.is_none_or(|c| v > self.nsdf[c]) {
                    current = Some(tau);
                }
            } else if let Some(c) = current.take() {
                key_maxima.push(c);
            }
            tau += 1;
        }
        if let Some(c) = current {
            key_maxima.push(c);
        }

        let highest = key_maxima
            .iter()
            .map(|&t| self.nsdf[t])
            .fold(0.0f32, f32::max);
        let peak = *key_maxima.iter().find(|&&t| self.nsdf[t] >= K * highest)?;

        // Interpolation parabolique autour du pic.
        let (y0, y1, y2) = (self.nsdf[peak - 1], self.nsdf[peak], self.nsdf[peak + 1]);
        let denom = y0 - 2.0 * y1 + y2;
        let (offset, clarity) = if denom.abs() > f32::EPSILON {
            let offset = 0.5 * (y0 - y2) / denom;
            (offset, y1 - 0.25 * (y0 - y2) * offset)
        } else {
            (0.0, y1)
        };
        self.last_clarity = clarity;
        if clarity < MIN_CLARITY {
            return None;
        }
        Some(Pitch {
            frequency: sample_rate / (peak as f32 + offset),
            clarity,
        })
    }
}

/// Note tempérée la plus proche (la à 440 Hz) et écart en cents.
pub struct Note {
    pub name: &'static str,
    pub french: &'static str,
    /// Octave en notation scientifique : C4 est le do central, C2 la corde de do du violoncelle.
    pub octave: i32,
    pub cents: f32,
}

pub fn nearest_note(frequency: f32) -> Note {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    const FRENCH: [&str; 12] = [
        "do", "do#", "ré", "ré#", "mi", "fa", "fa#", "sol", "sol#", "la", "la#", "si",
    ];
    let midi = 69.0 + 12.0 * (frequency / 440.0).log2();
    let nearest = midi.round();
    let index = (nearest as i32).rem_euclid(12) as usize;
    Note {
        name: NAMES[index],
        french: FRENCH[index],
        octave: nearest as i32 / 12 - 1,
        cents: 100.0 * (midi - nearest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// Son harmonique : `amplitudes[h]` est l'amplitude de l'harmonique h + 1.
    fn tone(frequency: f32, amplitudes: &[f32], len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / RATE;
                amplitudes
                    .iter()
                    .enumerate()
                    .map(|(h, a)| {
                        a * (2.0 * std::f32::consts::PI * frequency * (h + 1) as f32 * t
                            + h as f32)
                            .sin()
                    })
                    .sum::<f32>()
                    * 0.2
            })
            .collect()
    }

    fn cents_between(measured: f32, expected: f32) -> f32 {
        1200.0 * (measured / expected).log2()
    }

    #[test]
    fn sine_a4_within_one_cent() {
        let mut detector = McLeod::new(4096);
        let pitch = detector.detect(&tone(440.0, &[1.0], 4096), RATE).unwrap();
        assert!(cents_between(pitch.frequency, 440.0).abs() < 1.0, "{}", pitch.frequency);
        let note = nearest_note(pitch.frequency);
        assert_eq!((note.name, note.octave), ("A", 4));
    }

    #[test]
    fn cello_c2_with_weak_fundamental_has_no_octave_error() {
        // Grave du violoncelle : fondamentale faible, harmoniques 2 et 3 dominantes.
        let c2 = 65.406;
        let mut detector = McLeod::new(4096);
        let signal = tone(c2, &[0.15, 1.0, 0.8, 0.5, 0.35, 0.2], 4096);
        let pitch = detector.detect(&signal, RATE).unwrap();
        assert!(cents_between(pitch.frequency, c2).abs() < 2.0, "{}", pitch.frequency);
        let note = nearest_note(pitch.frequency);
        assert_eq!((note.name, note.octave), ("C", 2));
    }

    #[test]
    fn quiet_cello_c2_is_detected_and_quiet_noise_is_not() {
        let c2 = 65.406;
        let mut detector = McLeod::new(4096);
        let mut signal = tone(c2, &[0.15, 1.0, 0.8, 0.5, 0.35, 0.2], 4096);
        let rms = (signal.iter().map(|x| x * x).sum::<f32>() / 4096.0).sqrt();
        // −50 dBFS : un do joué doucement, capté de loin par un micro de tablette.
        signal.iter_mut().for_each(|x| *x *= 0.00316 / rms);
        let pitch = detector.detect(&signal, RATE).expect("do à −50 dBFS non détecté");
        assert!(cents_between(pitch.frequency, c2).abs() < 2.0, "{}", pitch.frequency);

        // Bruit au même niveau : la netteté doit le rejeter.
        let mut state = 1u32;
        let noise: Vec<f32> = (0..4096)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                0.011 * ((state >> 8) as f32 / (1 << 24) as f32 - 0.5)
            })
            .collect();
        assert!(detector.detect(&noise, RATE).is_none());
        assert!(detector.last_level_db > 20.0 * MIN_RMS.log10());
        assert!(detector.last_clarity < MIN_CLARITY);
    }

    #[test]
    fn note_names_and_cents() {
        let note = nearest_note(442.0);
        assert_eq!((note.name, note.octave), ("A", 4));
        assert!((note.cents - 7.85).abs() < 0.05, "{}", note.cents);
        let note = nearest_note(63.0);
        assert_eq!((note.name, note.octave), ("B", 1));
    }
}

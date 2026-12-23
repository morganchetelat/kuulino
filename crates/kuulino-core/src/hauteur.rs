//! Fréquences, notes et écarts en cents.

/// Écart en cents de `a` vers `b` : positif quand `b` est plus haute.
pub fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (b / a).log2()
}

/// Fréquence décalée de `cents`.
pub fn transposer(hz: f64, cents: f64) -> f64 {
    hz * 2f64.powf(cents / 1200.0)
}

/// Fréquence d'une note MIDI en tempérament égal, avec le la à 440 Hz.
pub fn midi_hz(midi: u8) -> f64 {
    440.0 * 2f64.powf((midi as f64 - 69.0) / 12.0)
}

/// Une note qu'un exercice demande de jouer. L'app la transmet au moteur audio.
/// `debut_s` se compte depuis le début de la séquence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteJouee {
    pub hz: f64,
    pub debut_s: f64,
    pub duree_s: f64,
}

/// Un accord majeur égrené en montant depuis `hz`, en rapports justes.
pub fn arpege(hz: f64) -> [NoteJouee; 4] {
    let mut debut_s = 0.0;
    [1.0, 5.0 / 4.0, 3.0 / 2.0, 2.0].map(|rapport| {
        let note = NoteJouee {
            hz: hz * rapport,
            debut_s,
            duree_s: 1.0 - debut_s,
        };
        debut_s += 0.09;
        note
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecarts_connus() {
        assert!((midi_hz(48) - 130.8128).abs() < 1e-3, "do 3");
        assert!((cents(440.0, 880.0) - 1200.0).abs() < 1e-9);
        assert!(
            (cents(442.0, 440.0) + 7.85).abs() < 0.01,
            "plus bas, donc négatif"
        );
        assert!((transposer(440.0, -7.85) - 438.01).abs() < 0.01);
    }
}

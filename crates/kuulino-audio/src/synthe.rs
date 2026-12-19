//! Synthèse additive d'un timbre inspiré du violoncelle, sans allocation : un nombre fixe
//! de voix, des notes datées en échantillons.

use std::f64::consts::TAU;

/// Amplitude relative des harmoniques. L'harmonique 2 presque aussi forte que la
/// fondamentale et une décroissance lente donnent un son d'archet plutôt qu'un sifflet.
/// Pas de vibrato : il brouillerait la hauteur à juger.
const HARMONIQUES: [f64; 10] = [1.0, 0.85, 0.6, 0.45, 0.35, 0.25, 0.18, 0.12, 0.08, 0.05];
const VOIX: usize = 8;
const ATTAQUE_S: f64 = 0.03;
const RELACHE_S: f64 = 0.08;
const VOLUME: f64 = 0.25;

pub enum Commande {
    /// Note de l'échantillon `debut` (inclus) à `fin` (exclu).
    Note { debut: u64, fin: u64, hz: f64 },
    /// Termine toutes les notes par un fondu de relâche.
    Silence,
}

#[derive(Clone, Copy, Default)]
struct Voix {
    active: bool,
    debut: u64,
    fin: u64,
    /// Avance de la phase de la fondamentale par échantillon, en tours.
    pas: f64,
    phase: f64,
    harmoniques: usize,
}

pub struct Synthe {
    taux: f64,
    voix: [Voix; VOIX],
    trame: u64,
    attaque: f64,
    relache: f64,
    gain: f64,
}

impl Synthe {
    pub fn new(taux: f64) -> Self {
        Self {
            taux,
            voix: [Voix::default(); VOIX],
            trame: 0,
            attaque: ATTAQUE_S * taux,
            relache: RELACHE_S * taux,
            gain: VOLUME / HARMONIQUES.iter().sum::<f64>(),
        }
    }

    /// Premier échantillon du prochain tampon.
    pub fn trame(&self) -> u64 {
        self.trame
    }

    pub fn commande(&mut self, commande: Commande) {
        match commande {
            Commande::Note { debut, fin, hz } => {
                // Faute de voix libre, la note est perdue plutôt que d'en couper une.
                let Some(voix) = self.voix.iter_mut().find(|v| !v.active) else {
                    return;
                };
                *voix = Voix {
                    active: true,
                    debut,
                    fin,
                    pas: hz / self.taux,
                    phase: 0.0,
                    harmoniques: HARMONIQUES
                        .len()
                        .min((self.taux / 2.0 / hz).floor() as usize),
                };
            }
            Commande::Silence => {
                let fin = self.trame + self.relache as u64;
                for voix in self.voix.iter_mut().filter(|v| v.active) {
                    if voix.debut >= self.trame {
                        voix.active = false;
                    } else {
                        voix.fin = voix.fin.min(fin);
                    }
                }
            }
        }
    }

    pub fn remplir(&mut self, sortie: &mut [f32], canaux: usize) {
        for trame in sortie.chunks_mut(canaux) {
            let t = self.trame;
            let mut valeur = 0.0;
            for voix in self.voix.iter_mut().filter(|v| v.active) {
                if t >= voix.fin {
                    voix.active = false;
                    continue;
                }
                if t < voix.debut {
                    continue;
                }
                let enveloppe = ((t - voix.debut) as f64 / self.attaque)
                    .min((voix.fin - t) as f64 / self.relache)
                    .min(1.0);
                let mut onde = 0.0;
                for (rang, amplitude) in HARMONIQUES[..voix.harmoniques].iter().enumerate() {
                    onde += amplitude * (TAU * (rang + 1) as f64 * voix.phase).sin();
                }
                valeur += enveloppe * onde;
                voix.phase = (voix.phase + voix.pas).fract();
            }
            trame.fill((valeur * self.gain) as f32);
            self.trame += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rend `trames` échantillons mono, en tampons de 256 comme un vrai callback.
    fn rendre(synthe: &mut Synthe, trames: usize) -> Vec<f32> {
        let mut sortie = vec![0.0; trames];
        for tampon in sortie.chunks_mut(256) {
            synthe.remplir(tampon, 1);
        }
        sortie
    }

    #[test]
    fn la_note_commence_et_finit_a_l_echantillon_prevu() {
        for taux in [44_100.0, 48_000.0] {
            let mut synthe = Synthe::new(taux);
            // Début au milieu d'un tampon, pour vérifier qu'il ne s'aligne pas dessus.
            synthe.commande(Commande::Note {
                debut: 1000,
                fin: 5000,
                hz: 220.0,
            });
            let sortie = rendre(&mut synthe, 6000);
            let sonores: Vec<usize> = (0..sortie.len()).filter(|&i| sortie[i] != 0.0).collect();
            // L'enveloppe et la phase valent zéro au premier échantillon de la note.
            assert_eq!(sonores.first(), Some(&1001), "à {taux} Hz");
            assert_eq!(sonores.last(), Some(&4999), "à {taux} Hz");
        }
    }

    #[test]
    fn la_hauteur_est_celle_demandee() {
        for taux in [44_100.0, 48_000.0] {
            // Une période de 100 échantillons exactement.
            let hz = taux / 100.0;
            let mut synthe = Synthe::new(taux);
            synthe.commande(Commande::Note {
                debut: 0,
                fin: 20_000,
                hz,
            });
            let sortie = rendre(&mut synthe, 20_000);
            for t in 5_000..15_000 {
                assert!(
                    (sortie[t] - sortie[t + 100]).abs() < 1e-4,
                    "période à {taux} Hz"
                );
            }
            // Contrôle : avec une période fausse, le test échouerait.
            assert!((5_000..5_100).any(|t| (sortie[t] - sortie[t + 101]).abs() > 1e-2));
        }
    }

    #[test]
    fn le_silence_coupe_avec_un_fondu() {
        let mut synthe = Synthe::new(48_000.0);
        synthe.commande(Commande::Note {
            debut: 0,
            fin: 48_000,
            hz: 220.0,
        });
        synthe.commande(Commande::Note {
            debut: 30_000,
            fin: 40_000,
            hz: 330.0,
        });
        rendre(&mut synthe, 9_984);
        synthe.commande(Commande::Silence);
        let sortie = rendre(&mut synthe, 38_016);
        let relache = (RELACHE_S * 48_000.0) as usize;
        assert!(
            sortie[..relache / 2].iter().any(|s| s.abs() > 0.01),
            "fondu progressif"
        );
        assert!(
            sortie[relache..].iter().all(|&s| s == 0.0),
            "la note à venir est annulée"
        );
    }
}

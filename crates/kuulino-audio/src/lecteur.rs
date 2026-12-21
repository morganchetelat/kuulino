//! Lecture d'échantillons d'harmonium, sans allocation : un nombre fixe de voix, des notes
//! datées en échantillons, puis une petite salle.
//!
//! Chaque échantillon est l'attaque d'une anche suivie d'une boucle de quelques périodes.
//! Le son tenu est donc parfaitement stable, sans vibrato ni trémolo, qui brouilleraient
//! la hauteur et les battements.

use crate::salle::Salle;

const VOIX: usize = 8;
/// Juste assez pour éviter un clic : l'échantillon apporte sa propre attaque d'anche.
const ATTAQUE_S: f64 = 0.02;
const RELACHE_S: f64 = 0.3;
const VOLUME: f64 = 0.35;
/// Part de la salle dans le mélange.
const SALLE: f64 = 0.22;

/// Rang donné aux notes qui ne doivent plus changer de hauteur.
const SANS_RANG: usize = usize::MAX;

/// Un échantillon stéréo de l'harmonium (« Reed Organ ») de la banque FluidR3 GM, de Frank
/// Wen, sous licence MIT (voir `assets/harmonium/LICENCE`). PCM 16 bits, gauche et droite
/// entrelacés.
struct Fichier {
    octets: &'static [u8],
    taux: f64,
    /// Boucle jouée tant que la note tient, en trames, fin exclue.
    boucle: (usize, usize),
    /// Note MIDI enregistrée.
    racine: u8,
    /// Notes MIDI jouées avec cet échantillon.
    touches: (u8, u8),
}

const FICHIERS: [Fichier; 4] = [
    Fichier {
        octets: include_bytes!("../assets/harmonium/54.raw"),
        taux: 26000.0,
        boucle: (3092, 3373),
        racine: 54,
        touches: (0, 54),
    },
    Fichier {
        octets: include_bytes!("../assets/harmonium/60.raw"),
        taux: 24000.0,
        boucle: (1970, 2062),
        racine: 60,
        touches: (55, 60),
    },
    Fichier {
        octets: include_bytes!("../assets/harmonium/66.raw"),
        taux: 38000.0,
        boucle: (3011, 3216),
        racine: 66,
        touches: (61, 66),
    },
    Fichier {
        octets: include_bytes!("../assets/harmonium/72.raw"),
        taux: 40000.0,
        boucle: (2831, 3137),
        racine: 72,
        touches: (67, 127),
    },
];

struct Echantillon {
    gauche: Vec<f64>,
    droite: Vec<f64>,
    taux: f64,
    boucle: (usize, usize),
    /// Hauteur réelle du son bouclé. La boucle compte un nombre entier de trames : sa
    /// hauteur s'écarte de la note enregistrée de quelques cents (5 pour le do 4).
    hz: f64,
    touches: (u8, u8),
}

impl Echantillon {
    fn charger(fichier: &Fichier) -> Self {
        let valeurs: Vec<f64> = fichier
            .octets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&o| f64::from(i16::from_le_bytes(o)) / 32768.0)
            .collect();
        let (debut, fin) = fichier.boucle;
        let longueur = (fin - debut) as f64;
        let nominal = 440.0 * 2f64.powf((f64::from(fichier.racine) - 69.0) / 12.0);
        let periodes = (longueur * nominal / fichier.taux).round().max(1.0);
        Self {
            gauche: valeurs.iter().step_by(2).copied().collect(),
            droite: valeurs.iter().skip(1).step_by(2).copied().collect(),
            taux: fichier.taux,
            boucle: fichier.boucle,
            hz: fichier.taux * periodes / longueur,
            touches: fichier.touches,
        }
    }

    /// Valeur gauche et droite à la position `pos`, en trames, par interpolation cubique
    /// (Catmull-Rom) qui suit la boucle.
    fn lire(&self, pos: f64) -> (f64, f64) {
        let i = pos as usize;
        let f = pos - i as f64;
        let (debut, fin) = self.boucle;
        let indice = |j: usize| if j >= fin { j - (fin - debut) } else { j };
        let k = [i.saturating_sub(1), i, indice(i + 1), indice(i + 2)];
        let cubique = |x: &[f64]| {
            let (p0, p1, p2, p3) = (x[k[0]], x[k[1]], x[k[2]], x[k[3]]);
            p1 + 0.5
                * f
                * (p2 - p0
                    + f * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + f * (3.0 * (p1 - p2) + p3 - p0)))
        };
        (cubique(&self.gauche), cubique(&self.droite))
    }
}

pub enum Commande {
    /// Note de l'échantillon `debut` (inclus) à `fin` (exclu). `rang` est sa place dans la
    /// séquence, pour changer sa hauteur ensuite.
    Note {
        debut: u64,
        fin: u64,
        hz: f64,
        /// Note MIDI, éventuellement fractionnaire, qui choisit l'échantillon.
        touche: f64,
        rang: usize,
    },
    /// Change la hauteur de la note `rang` de la séquence en cours, sans couper le son.
    Hauteur { rang: usize, hz: f64 },
    /// Termine toutes les notes par un fondu de relâche.
    Silence,
}

#[derive(Clone, Copy, Default)]
struct Voix {
    active: bool,
    debut: u64,
    fin: u64,
    rang: usize,
    echantillon: usize,
    /// Position dans l'échantillon, en trames, et avance par échantillon de sortie.
    pos: f64,
    pas: f64,
}

pub struct Lecteur {
    taux: f64,
    echantillons: Vec<Echantillon>,
    voix: [Voix; VOIX],
    trame: u64,
    attaque: f64,
    relache: f64,
    /// Une salle par oreille, aux retards légèrement différents. Absente dans les tests
    /// qui mesurent les notes elles-mêmes.
    salle: Option<[Salle; 2]>,
}

impl Lecteur {
    pub fn new(taux: f64) -> Self {
        Self::construire(taux, true)
    }

    fn construire(taux: f64, salle: bool) -> Self {
        Self {
            taux,
            echantillons: FICHIERS.iter().map(Echantillon::charger).collect(),
            voix: [Voix::default(); VOIX],
            trame: 0,
            attaque: ATTAQUE_S * taux,
            relache: RELACHE_S * taux,
            salle: salle.then(|| [Salle::new(taux, 0), Salle::new(taux, 23)]),
        }
    }

    /// Premier échantillon du prochain tampon.
    pub fn trame(&self) -> u64 {
        self.trame
    }

    pub fn commande(&mut self, commande: Commande) {
        match commande {
            Commande::Note {
                debut,
                fin,
                hz,
                touche,
                rang,
            } => {
                let touche = touche.round().clamp(0.0, 127.0) as u8;
                let echantillon = self
                    .echantillons
                    .iter()
                    .position(|e| (e.touches.0..=e.touches.1).contains(&touche))
                    .unwrap_or(0);
                // Faute de voix libre, la note est perdue plutôt que d'en couper une.
                let Some(voix) = self.voix.iter_mut().find(|v| !v.active) else {
                    return;
                };
                *voix = Voix {
                    active: true,
                    debut,
                    fin,
                    rang,
                    echantillon,
                    ..Voix::default()
                };
                voix.pas = pas(&self.echantillons[echantillon], hz, self.taux);
            }
            Commande::Hauteur { rang, hz } => {
                for voix in self.voix.iter_mut().filter(|v| v.active && v.rang == rang) {
                    // Même échantillon, lu plus ou moins vite : pas de saut dans le son.
                    voix.pas = pas(&self.echantillons[voix.echantillon], hz, self.taux);
                }
            }
            Commande::Silence => {
                let fin = self.trame + self.relache as u64;
                for voix in self.voix.iter_mut().filter(|v| v.active) {
                    voix.rang = SANS_RANG;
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
            let (mut g, mut d) = (0.0, 0.0);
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
                let echantillon = &self.echantillons[voix.echantillon];
                let (vg, vd) = echantillon.lire(voix.pos);
                g += enveloppe * vg;
                d += enveloppe * vd;
                voix.pos += voix.pas;
                let (debut, fin) = echantillon.boucle;
                if voix.pos >= fin as f64 {
                    voix.pos -= (fin - debut) as f64;
                }
            }
            (g, d) = (g * VOLUME, d * VOLUME);
            if let Some([sg, sd]) = &mut self.salle {
                let entree = g + d;
                g = g * (1.0 - SALLE) + sg.traiter(entree) * SALLE;
                d = d * (1.0 - SALLE) + sd.traiter(entree) * SALLE;
            }
            match trame {
                [mono] => *mono = ((g + d) / 2.0) as f32,
                [gauche, droite, autres @ ..] => {
                    *gauche = g as f32;
                    *droite = d as f32;
                    autres.fill(((g + d) / 2.0) as f32);
                }
                [] => {}
            }
            self.trame += 1;
        }
    }
}

/// Note MIDI de `hz`, avec sa partie fractionnaire.
pub fn touche(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Avance dans l'échantillon par échantillon de sortie pour jouer `hz`.
fn pas(echantillon: &Echantillon, hz: f64, taux: f64) -> f64 {
    hz / echantillon.hz * echantillon.taux / taux
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rend `trames` échantillons mono, sans salle, en tampons de 256 comme un vrai callback.
    fn rendre(lecteur: &mut Lecteur, trames: usize) -> Vec<f32> {
        let mut sortie = vec![0.0; trames];
        for tampon in sortie.chunks_mut(256) {
            lecteur.remplir(tampon, 1);
        }
        sortie
    }

    /// Fréquence mesurée sur `sortie[debut..]`, à partir du retard de 20 périodes qui
    /// ressemble le plus au signal, affiné par interpolation parabolique.
    fn frequence(sortie: &[f32], debut: usize, attendue: f64, taux: f64) -> f64 {
        let fenetre = 6_000;
        let x = &sortie[debut..];
        let correlation = |retard: usize| -> f64 {
            (0..fenetre)
                .map(|j| f64::from(x[j]) * f64::from(x[j + retard]))
                .sum()
        };
        let prevu = 20.0 * taux / attendue;
        let (bas, haut) = ((prevu * 0.98) as usize, (prevu * 1.02) as usize);
        let meilleur = (bas..=haut)
            .max_by(|&a, &b| correlation(a).total_cmp(&correlation(b)))
            .unwrap();
        let (a, b, c) = (
            correlation(meilleur - 1),
            correlation(meilleur),
            correlation(meilleur + 1),
        );
        let retard = meilleur as f64 + 0.5 * (a - c) / (a - 2.0 * b + c);
        20.0 * taux / retard
    }

    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * (b / a).log2()
    }

    #[test]
    fn la_note_commence_et_finit_a_l_echantillon_prevu() {
        for taux in [44_100.0, 48_000.0] {
            let mut lecteur = Lecteur::construire(taux, false);
            // Début au milieu d'un tampon, pour vérifier qu'il ne s'aligne pas dessus.
            lecteur.commande(Commande::Note {
                debut: 1000,
                fin: 20_000,
                hz: 220.0,
                touche: touche(220.0),
                rang: 0,
            });
            let sortie = rendre(&mut lecteur, 22_000);
            assert!(sortie[..=1000].iter().all(|&s| s == 0.0), "à {taux} Hz");
            assert!(sortie[20_000..].iter().all(|&s| s == 0.0), "à {taux} Hz");
            assert!(
                sortie[5_000..6_000].iter().any(|s| s.abs() > 0.01),
                "à {taux} Hz"
            );
        }
    }

    /// La hauteur jouée est celle demandée, à 0,2 cent près, dans chaque échantillon. Le
    /// si de la sixte juste sur ré tombe dans l'échantillon dont la boucle est 5 cents
    /// sous sa note enregistrée.
    #[test]
    fn la_hauteur_est_celle_demandee() {
        for taux in [44_100.0, 48_000.0] {
            for hz in [65.41, 146.83, 244.72, 330.0, 392.0] {
                let mut lecteur = Lecteur::construire(taux, false);
                lecteur.commande(Commande::Note {
                    debut: 0,
                    fin: 100_000,
                    hz,
                    touche: touche(hz),
                    rang: 0,
                });
                let sortie = rendre(&mut lecteur, 60_000);
                let mesure = frequence(&sortie, 20_000, hz, taux);
                assert!(
                    cents(hz, mesure).abs() < 0.2,
                    "{hz} Hz à {taux} : {mesure:.3} Hz"
                );
            }
        }
    }

    /// Seule la note du rang visé change de hauteur, sans s'arrêter ni cliquer.
    #[test]
    fn la_hauteur_change_en_cours_de_note() {
        let taux = 48_000.0;
        let mut lecteur = Lecteur::construire(taux, false);
        lecteur.commande(Commande::Note {
            debut: 0,
            fin: 200_000,
            hz: 244.72,
            touche: touche(244.72),
            rang: 1,
        });
        rendre(&mut lecteur, 1_024);
        lecteur.commande(Commande::Hauteur { rang: 0, hz: 250.0 });
        let avant = rendre(&mut lecteur, 40_000);
        let mesure = frequence(&avant, 20_000, 244.72, taux);
        assert!(
            cents(244.72, mesure).abs() < 0.2,
            "l'autre rang ne la touche pas"
        );
        lecteur.commande(Commande::Hauteur { rang: 1, hz: 246.0 });
        let apres = rendre(&mut lecteur, 40_000);
        // Sans clic : pas de saut d'un échantillon au suivant plus grand qu'en régime tenu.
        let saut = |x: &[f32]| {
            x.windows(2)
                .map(|p| (p[1] - p[0]).abs())
                .fold(0.0, f32::max)
        };
        assert!(
            saut(&apres[..2_000]) < 1.1 * saut(&avant[avant.len() - 2_000..]),
            "clic au changement de hauteur"
        );
        let mesure = frequence(&apres, 10_000, 246.0, taux);
        assert!(cents(246.0, mesure).abs() < 0.2, "{mesure:.3} Hz");
    }

    #[test]
    fn le_silence_coupe_avec_un_fondu() {
        let mut lecteur = Lecteur::construire(48_000.0, false);
        lecteur.commande(Commande::Note {
            debut: 0,
            fin: 48_000,
            hz: 220.0,
            touche: touche(220.0),
            rang: 0,
        });
        lecteur.commande(Commande::Note {
            debut: 30_000,
            fin: 40_000,
            hz: 330.0,
            touche: touche(330.0),
            rang: 1,
        });
        rendre(&mut lecteur, 9_984);
        lecteur.commande(Commande::Silence);
        let sortie = rendre(&mut lecteur, 38_016);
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

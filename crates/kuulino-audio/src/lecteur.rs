//! Lecture d'échantillons d'instruments, sans allocation : un nombre fixe de voix, des notes
//! datées en échantillons, puis une petite salle.
//!
//! L'harmonium est l'attaque d'une anche suivie d'une boucle de quelques périodes. Le son
//! tenu est donc parfaitement stable, sans vibrato ni trémolo, qui brouilleraient la hauteur
//! et les battements. Les autres instruments sont joués une fois et s'éteignent d'eux-mêmes.

use crate::{Instrument, salle::Salle};

const VOIX: usize = 16;
/// Juste assez pour éviter un clic : l'échantillon apporte sa propre attaque d'anche.
const ATTAQUE_TENUE_S: f64 = 0.02;
/// Une corde frappée ou pincée perdrait son attaque dans un fondu plus long.
const ATTAQUE_FRAPPEE_S: f64 = 0.002;
const RELACHE_S: f64 = 0.3;
const VOLUME: f64 = 0.35;
/// Ramène les notes frappées ou pincées au niveau de l'harmonium, enregistré plus fort.
const GAIN_FRAPPE: f64 = 2.2;
/// Part de la salle dans le mélange.
const SALLE: f64 = 0.22;

/// Rang donné aux notes qui ne doivent plus changer de hauteur.
const SANS_RANG: usize = usize::MAX;

/// Un échantillon, en PCM 16 bits. L'origine et la licence de chaque instrument sont dans
/// `assets/<instrument>/LICENCE`.
struct Fichier {
    instrument: Instrument,
    octets: &'static [u8],
    /// En stéréo, gauche et droite sont entrelacées.
    canaux: usize,
    taux: f64,
    son: Son,
    /// Notes MIDI jouées avec cet échantillon.
    touches: (u8, u8),
}

enum Son {
    /// Boucle jouée tant que la note tient, en trames, fin exclue, et note MIDI enregistrée.
    Boucle(usize, usize, u8),
    /// Joué une fois jusqu'au bout. Hauteur perçue, en Hz, mesurée sur 20 périodes : elle
    /// suit les harmoniques un peu étirés des cordes, pas le seul fondamental.
    Frappe(f64),
}

const fn harmonium(
    octets: &'static [u8],
    taux: f64,
    boucle: (usize, usize),
    racine: u8,
    touches: (u8, u8),
) -> Fichier {
    Fichier {
        instrument: Instrument::Harmonium,
        octets,
        canaux: 2,
        taux,
        son: Son::Boucle(boucle.0, boucle.1, racine),
        touches,
    }
}

const fn frappe(
    instrument: Instrument,
    octets: &'static [u8],
    canaux: usize,
    hz: f64,
    touches: (u8, u8),
) -> Fichier {
    Fichier {
        instrument,
        octets,
        canaux,
        taux: 32000.0,
        son: Son::Frappe(hz),
        touches,
    }
}

macro_rules! octets {
    ($fichier:literal) => {
        include_bytes!(concat!("../assets/", $fichier, ".raw"))
    };
}

#[rustfmt::skip]
const FICHIERS: [Fichier; 22] = [
    harmonium(octets!("harmonium/54"), 26000.0, (3092, 3373), 54, (0, 54)),
    harmonium(octets!("harmonium/60"), 24000.0, (1970, 2062), 60, (55, 60)),
    harmonium(octets!("harmonium/66"), 38000.0, (3011, 3216), 66, (61, 66)),
    harmonium(octets!("harmonium/72"), 40000.0, (2831, 3137), 72, (67, 127)),
    frappe(Instrument::Piano, octets!("piano/45"), 2, 109.956, (0, 48)),
    frappe(Instrument::Piano, octets!("piano/51"), 2, 155.362, (49, 54)),
    frappe(Instrument::Piano, octets!("piano/57"), 2, 220.145, (55, 60)),
    frappe(Instrument::Piano, octets!("piano/63"), 2, 311.675, (61, 66)),
    frappe(Instrument::Piano, octets!("piano/69"), 2, 440.890, (67, 72)),
    frappe(Instrument::Piano, octets!("piano/75"), 2, 623.591, (73, 127)),
    frappe(Instrument::Guitare, octets!("guitare/45"), 1, 110.071, (0, 48)),
    frappe(Instrument::Guitare, octets!("guitare/51"), 1, 155.574, (49, 54)),
    frappe(Instrument::Guitare, octets!("guitare/57"), 1, 219.920, (55, 60)),
    frappe(Instrument::Guitare, octets!("guitare/63"), 1, 310.890, (61, 66)),
    frappe(Instrument::Guitare, octets!("guitare/69"), 1, 439.847, (67, 72)),
    frappe(Instrument::Guitare, octets!("guitare/75"), 1, 622.039, (73, 127)),
    frappe(Instrument::Rhodes, octets!("rhodes/45"), 1, 110.078, (0, 48)),
    frappe(Instrument::Rhodes, octets!("rhodes/51"), 1, 155.355, (49, 54)),
    frappe(Instrument::Rhodes, octets!("rhodes/57"), 1, 220.302, (55, 60)),
    frappe(Instrument::Rhodes, octets!("rhodes/63"), 1, 311.631, (61, 66)),
    frappe(Instrument::Rhodes, octets!("rhodes/69"), 1, 439.756, (67, 72)),
    frappe(Instrument::Rhodes, octets!("rhodes/75"), 1, 622.056, (73, 127)),
];

struct Echantillon {
    instrument: Instrument,
    gauche: Vec<f64>,
    droite: Vec<f64>,
    taux: f64,
    boucle: Option<(usize, usize)>,
    /// Hauteur réelle du son. Une boucle compte un nombre entier de trames : sa hauteur
    /// s'écarte de la note enregistrée de quelques cents (5 pour le do 4).
    hz: f64,
    touches: (u8, u8),
}

impl Echantillon {
    fn charger(fichier: &Fichier) -> Self {
        let (boucle, hz, gain) = match fichier.son {
            Son::Boucle(debut, fin, racine) => {
                let longueur = (fin - debut) as f64;
                let nominal = 440.0 * 2f64.powf((f64::from(racine) - 69.0) / 12.0);
                let periodes = (longueur * nominal / fichier.taux).round().max(1.0);
                let hz = fichier.taux * periodes / longueur;
                (Some((debut, fin)), hz, 1.0)
            }
            Son::Frappe(hz) => (None, hz, GAIN_FRAPPE),
        };
        let valeurs: Vec<f64> = fichier
            .octets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&o| gain * f64::from(i16::from_le_bytes(o)) / 32768.0)
            .collect();
        let canal = |rang: usize| -> Vec<f64> {
            valeurs
                .iter()
                .skip(rang)
                .step_by(fichier.canaux)
                .copied()
                .collect()
        };
        Self {
            instrument: fichier.instrument,
            gauche: canal(0),
            droite: canal(fichier.canaux - 1),
            taux: fichier.taux,
            boucle,
            hz,
            touches: fichier.touches,
        }
    }

    /// Valeur gauche et droite à la position `pos`, en trames, par interpolation cubique
    /// (Catmull-Rom) qui suit la boucle. Une note frappée est muette passé sa fin.
    fn lire(&self, pos: f64) -> (f64, f64) {
        let i = pos as usize;
        let f = pos - i as f64;
        let indice = |j: usize| match self.boucle {
            Some((debut, fin)) if j >= fin => j - (fin - debut),
            _ => j,
        };
        let k = [i.saturating_sub(1), i, indice(i + 1), indice(i + 2)];
        let cubique = |x: &[f64]| {
            let [p0, p1, p2, p3] = k.map(|j| x.get(j).copied().unwrap_or(0.0));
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
        instrument: Instrument,
        debut: u64,
        fin: u64,
        hz: f64,
        volume: f64,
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
    volume: f64,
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
                instrument,
                debut,
                fin,
                hz,
                volume,
                touche,
                rang,
            } => {
                let touche = touche.round().clamp(0.0, 127.0) as u8;
                let echantillon = self
                    .echantillons
                    .iter()
                    .position(|e| {
                        e.instrument == instrument && (e.touches.0..=e.touches.1).contains(&touche)
                    })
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
                    volume,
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
                let echantillon = &self.echantillons[voix.echantillon];
                let attaque_s = match echantillon.boucle {
                    Some(_) => ATTAQUE_TENUE_S,
                    None => ATTAQUE_FRAPPEE_S,
                };
                let enveloppe = ((t - voix.debut) as f64 / (attaque_s * self.taux))
                    .min((voix.fin - t) as f64 / self.relache)
                    .min(1.0);
                let enveloppe = enveloppe * voix.volume;
                let (vg, vd) = echantillon.lire(voix.pos);
                g += enveloppe * vg;
                d += enveloppe * vd;
                voix.pos += voix.pas;
                if let Some((debut, fin)) = echantillon.boucle
                    && voix.pos >= fin as f64
                {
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
                instrument: Instrument::Harmonium,
                debut: 1000,
                fin: 20_000,
                hz: 220.0,
                volume: 1.0,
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

    /// La hauteur jouée est celle demandée, dans chaque échantillon de chaque instrument :
    /// à 0,2 cent près pour l'harmonium, qui sert à entendre les battements, et à 4 cents
    /// près pour les notes qui s'éteignent, dont la hauteur bouge un peu d'elle-même.
    /// Le si de la sixte juste sur ré tombe dans l'échantillon d'harmonium dont la boucle
    /// est 5 cents sous sa note enregistrée.
    #[test]
    fn la_hauteur_est_celle_demandee() {
        for instrument in Instrument::TOUS {
            let tolerance = match instrument {
                Instrument::Harmonium => 0.2,
                _ => 4.0,
            };
            for taux in [44_100.0, 48_000.0] {
                for hz in [98.0, 146.83, 244.72, 330.0, 392.0, 622.25] {
                    let mut lecteur = Lecteur::construire(taux, false);
                    lecteur.commande(Commande::Note {
                        instrument,
                        debut: 0,
                        fin: 100_000,
                        hz,
                        volume: 1.0,
                        touche: touche(hz),
                        rang: 0,
                    });
                    let sortie = rendre(&mut lecteur, 60_000);
                    let mesure = frequence(&sortie, 20_000, hz, taux);
                    assert!(
                        cents(hz, mesure).abs() < tolerance,
                        "{instrument:?}, {hz} Hz à {taux} : {mesure:.3} Hz"
                    );
                }
            }
        }
    }

    /// Une note demandée plus longue que l'enregistrement se tait, sans lire au-delà.
    #[test]
    fn une_note_frappee_s_eteint_d_elle_meme() {
        let taux = 48_000.0;
        let mut lecteur = Lecteur::construire(taux, false);
        lecteur.commande(Commande::Note {
            instrument: Instrument::Piano,
            debut: 0,
            fin: 10 * taux as u64,
            hz: 220.0,
            volume: 1.0,
            touche: touche(220.0),
            rang: 0,
        });
        let sortie = rendre(&mut lecteur, 4 * taux as usize);
        assert!(sortie[..4_800].iter().any(|s| s.abs() > 0.05));
        assert!(sortie[3 * taux as usize..].iter().all(|&s| s == 0.0));
    }

    /// Seule la note du rang visé change de hauteur, sans s'arrêter ni cliquer.
    #[test]
    fn la_hauteur_change_en_cours_de_note() {
        let taux = 48_000.0;
        let mut lecteur = Lecteur::construire(taux, false);
        lecteur.commande(Commande::Note {
            instrument: Instrument::Harmonium,
            debut: 0,
            fin: 200_000,
            hz: 244.72,
            volume: 1.0,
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
            instrument: Instrument::Harmonium,
            debut: 0,
            fin: 48_000,
            hz: 220.0,
            volume: 1.0,
            touche: touche(220.0),
            rang: 0,
        });
        lecteur.commande(Commande::Note {
            instrument: Instrument::Harmonium,
            debut: 30_000,
            fin: 40_000,
            hz: 330.0,
            volume: 1.0,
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

//! « Accord juste » : la corde à vide sonne, puis la note du doigt s'ajoute, fausse.
//! On la monte ou la descend jusqu'à ce que l'accord sonne juste, comme un doigt qui glisse
//! sur la corde. L'erreur restante, en cents, mesure l'oreille.
//!
//! Un accord est juste quand ses notes suivent un rapport simple de fréquences : 5/3 pour
//! une sixte majeure. Les harmoniques communes se superposent alors et les battements
//! disparaissent. Ce n'est pas le tempérament égal de l'accordeur, 15,6 cents plus haut
//! pour la sixte majeure.

use kuulino_core::{
    hauteur::{NoteJouee, cents, midi_hz, transposer},
    journal::{Journal, seances},
};
use serde::{Deserialize, Serialize};

use crate::{alea::Alea, mediane};

pub const ID: &str = "accord_juste";
pub const VERSION: u32 = 1;
/// Au-delà, l'accord bat nettement : environ 2 battements par seconde pour la sixte ré-si.
pub const TOLERANCE_CENTS: f64 = 5.0;
/// En dessous, la médiane des réglages d'une séance ne penche pas nettement d'un côté.
const TENDANCE_NETTE_CENTS: f64 = 2.0;
/// Rang de la note du doigt dans `Question::notes` et `Question::coup` : celle dont le
/// curseur change la hauteur.
pub const NOTE_DU_DOIGT: usize = 1;
/// La note du doigt entre après la corde à vide, comme dans l'exercice au violoncelle.
const ENTREE_S: f64 = 1.2;
/// Durée d'un coup d'archet sur l'accord entier. Un accord tenu sans fin fatigue
/// l'oreille : le son s'arrête, et bouger le curseur relance un coup.
const COUP_S: f64 = 6.0;
/// Décalage de départ de la note du doigt, en cents, d'un côté ou de l'autre.
const DEPART: (f64, f64) = (10.0, 40.0);
/// Étendue du curseur, centrée sur le départ : la position du curseur ne dit pas où est
/// l'accord juste.
const ETENDUE_CENTS: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intervalle {
    pub id: &'static str,
    /// Rapport juste, note haute sur note basse.
    pub rapport: (u32, u32),
    /// Le même intervalle en tempérament égal.
    pub demi_tons: u8,
}

pub const SIXTE_MAJEURE: Intervalle = Intervalle {
    id: "sixte_majeure",
    rapport: (5, 3),
    demi_tons: 9,
};

/// Une double corde : une corde à vide et une note jouée au premier doigt sur la corde
/// voisine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accord {
    pub basse: &'static str,
    pub haute: &'static str,
    /// Corde où le doigt joue la note haute.
    pub corde: &'static str,
    pub basse_midi: u8,
    pub intervalle: Intervalle,
}

/// Les sixtes majeures sur les cordes à vide, ré et si en premier : l'exercice donné par
/// le professeur. Les autres varient le registre.
pub const ACCORDS: [Accord; 3] = [
    Accord {
        basse: "ré",
        haute: "si",
        corde: "la",
        basse_midi: 50,
        intervalle: SIXTE_MAJEURE,
    },
    Accord {
        basse: "sol",
        haute: "mi",
        corde: "ré",
        basse_midi: 43,
        intervalle: SIXTE_MAJEURE,
    },
    Accord {
        basse: "do",
        haute: "la",
        corde: "sol",
        basse_midi: 36,
        intervalle: SIXTE_MAJEURE,
    },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Question {
    pub accord: Accord,
    pub basse_hz: f64,
    /// La note haute qui rend l'accord juste.
    pub juste_hz: f64,
    /// Décalage de la note haute au départ, en cents par rapport à l'accord juste.
    pub depart_cents: f64,
}

impl Question {
    /// Bornes du curseur, en cents par rapport à l'accord juste.
    pub fn etendue(&self) -> (f64, f64) {
        (
            self.depart_cents - ETENDUE_CENTS / 2.0,
            self.depart_cents + ETENDUE_CENTS / 2.0,
        )
    }

    /// Où tombe la note de l'accordeur (tempérament égal), en cents par rapport à
    /// l'accord juste.
    pub fn egal_cents(&self) -> f64 {
        let egal_hz = midi_hz(self.accord.basse_midi + self.accord.intervalle.demi_tons);
        cents(self.juste_hz, egal_hz)
    }

    pub fn haute_hz(&self, decalage_cents: f64) -> f64 {
        transposer(self.juste_hz, decalage_cents)
    }

    /// La corde à vide, puis la note du doigt avec `decalage_cents`, le temps d'un coup
    /// d'archet.
    pub fn notes(&self, decalage_cents: f64) -> [NoteJouee; 2] {
        self.archet(ENTREE_S, decalage_cents)
    }

    /// Un nouveau coup d'archet sur les deux cordes ensemble, sans réentendre la corde
    /// à vide seule.
    pub fn coup(&self, decalage_cents: f64) -> [NoteJouee; 2] {
        self.archet(0.0, decalage_cents)
    }

    fn archet(&self, entree_s: f64, decalage_cents: f64) -> [NoteJouee; 2] {
        [
            NoteJouee {
                hz: self.basse_hz,
                debut_s: 0.0,
                duree_s: entree_s + COUP_S,
            },
            NoteJouee {
                hz: self.haute_hz(decalage_cents),
                debut_s: entree_s,
                duree_s: COUP_S,
            },
        ]
    }
}

/// Où tombe un réglage par rapport à l'accord juste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Justesse {
    /// À `TOLERANCE_CENTS` près.
    Juste,
    TropHaut,
    TropBas,
}

impl Justesse {
    pub fn de(decalage_cents: f64) -> Self {
        if decalage_cents.abs() <= TOLERANCE_CENTS {
            Self::Juste
        } else if decalage_cents > 0.0 {
            Self::TropHaut
        } else {
            Self::TropBas
        }
    }
}

pub struct AccordJuste {
    alea: Alea,
}

impl AccordJuste {
    pub fn new(graine: u64) -> Self {
        Self {
            alea: Alea::new(graine),
        }
    }

    pub fn question(&mut self) -> Question {
        let accord = ACCORDS[usize::from(self.alea.entre(0, ACCORDS.len() as u8 - 1))];
        let basse_hz = midi_hz(accord.basse_midi);
        let (haut, bas) = accord.intervalle.rapport;
        let ecart = self.alea.reel(DEPART.0, DEPART.1);
        Question {
            accord,
            basse_hz,
            juste_hz: basse_hz * f64::from(haut) / f64::from(bas),
            depart_cents: if self.alea.pile() { ecart } else { -ecart },
        }
    }
}

/// Ce que le journal garde d'un essai, en plus des champs communs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub intervalle: String,
    pub rapport: (u32, u32),
    pub basse_hz: f64,
    pub juste_hz: f64,
    pub depart_cents: f64,
    /// Décalage de la note haute à la réponse, par rapport à l'accord juste : positif
    /// quand elle est trop haute.
    pub reponse_cents: f64,
    pub timbre: String,
    /// Depuis l'entrée de la note haute à la dernière écoute.
    pub temps_reponse_ms: u32,
    /// Écoutes de la corde à vide puis de la note du doigt : 1 au départ, plus une par
    /// réécoute demandée (R). Les coups d'archet relancés en bougeant le curseur ne
    /// comptent pas.
    pub ecoutes: u32,
}

/// Résumé d'une séance, recalculé à partir du journal.
#[derive(Clone, Debug, PartialEq)]
pub struct Bilan {
    pub seance: String,
    /// Date du premier essai.
    pub date: String,
    pub essais: usize,
    /// Accords réglés à `TOLERANCE_CENTS` près.
    pub justes: usize,
    /// Médiane des erreurs, sans leur signe, en cents.
    pub erreur: f64,
    /// Médiane des erreurs avec leur signe : positive quand les réglages tirent vers le haut.
    pub tendance: f64,
}

impl Bilan {
    /// La tendance, quand elle penche nettement vers le haut ou le bas.
    pub fn tendance_nette(&self) -> Option<f64> {
        (self.tendance.abs() >= TENDANCE_NETTE_CENTS).then_some(self.tendance)
    }
}

/// Bilans des séances d'« Accord juste », de la plus ancienne à la plus récente.
pub fn bilans(journal: &Journal) -> Vec<Bilan> {
    seances::<Details>(journal, ID, VERSION)
        .into_iter()
        .map(|seance| {
            let erreurs: Vec<f64> = seance.details.iter().map(|d| d.reponse_cents).collect();
            let absolues: Vec<f64> = erreurs.iter().map(|e| e.abs()).collect();
            Bilan {
                essais: erreurs.len(),
                justes: erreurs
                    .iter()
                    .filter(|&&e| Justesse::de(e) == Justesse::Juste)
                    .count(),
                erreur: mediane(&absolues).unwrap_or(0.0),
                tendance: mediane(&erreurs).unwrap_or(0.0),
                seance: seance.id,
                date: seance.date,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use kuulino_core::journal::{Essai, FORMAT, date_iso};

    use super::*;

    #[test]
    fn la_sixte_juste_est_sous_celle_de_l_accordeur() {
        let mut exercice = AccordJuste::new(3);
        let mut basses = std::collections::HashSet::new();
        for _ in 0..200 {
            let q = exercice.question();
            basses.insert(q.accord.basse_midi);
            // 1200 × log2(5/3) = 884,36 cents, contre 900 en tempérament égal.
            assert!((cents(q.basse_hz, q.juste_hz) - 884.359).abs() < 1e-3);
            assert!((q.egal_cents() - 15.641).abs() < 1e-3);
            let notes = q.notes(q.depart_cents);
            assert_eq!(notes[NOTE_DU_DOIGT].hz, q.haute_hz(q.depart_cents));
            let [basse, haute] = notes;
            assert_eq!(basse.hz, q.basse_hz);
            assert!((cents(q.juste_hz, haute.hz) - q.depart_cents).abs() < 1e-9);
            assert!(haute.debut_s > 0.0, "la corde à vide d'abord");
            assert_eq!(basse.debut_s + basse.duree_s, haute.debut_s + haute.duree_s);
            let [basse, haute] = q.coup(-3.0);
            assert_eq!(
                (basse.debut_s, haute.debut_s),
                (0.0, 0.0),
                "les deux cordes ensemble"
            );
            assert!((cents(q.juste_hz, haute.hz) + 3.0).abs() < 1e-9);
            assert!((10.0..40.0).contains(&q.depart_cents.abs()));
            // Le juste est dans le curseur, à 10 cents au moins de chaque bord.
            let (bas, haut) = q.etendue();
            assert!(bas <= -10.0 && haut >= 10.0, "{bas} à {haut}");
        }
        assert_eq!(basses.len(), ACCORDS.len());
    }

    #[test]
    fn le_bilan_relit_les_erreurs_de_la_seance() {
        let erreurs = [12.0, -3.0, 4.5, -8.0, 2.0];
        let mut journal = Journal::default();
        for (i, erreur) in erreurs.iter().enumerate() {
            let details = Details {
                intervalle: SIXTE_MAJEURE.id.into(),
                rapport: SIXTE_MAJEURE.rapport,
                basse_hz: 146.83,
                juste_hz: 244.72,
                depart_cents: 20.0,
                reponse_cents: *erreur,
                timbre: "test".into(),
                temps_reponse_ms: 9000,
                ecoutes: 1,
            };
            journal.ajouter(Essai {
                format: FORMAT,
                id: format!("s-{i}"),
                appareil: "test".into(),
                seance: "s".into(),
                ordre: i as u32 + 1,
                date: date_iso(1_000 * i as u64),
                exercice: ID.into(),
                version_exercice: VERSION,
                details: serde_json::to_value(details).unwrap(),
            });
        }
        let bilans = bilans(&journal);
        assert_eq!(bilans.len(), 1);
        let bilan = &bilans[0];
        assert_eq!(bilan.essais, 5);
        assert_eq!(bilan.justes, 3, "−3, 4,5 et 2 à 5 cents près");
        assert_eq!(bilan.erreur, 4.5, "médiane de 2, 3, 4,5, 8, 12");
        assert_eq!(bilan.tendance, 2.0, "médiane de −8, −3, 2, 4,5, 12");
        assert_eq!(bilan.tendance_nette(), Some(2.0));
    }

    #[test]
    fn la_justesse_tolere_5_cents_de_chaque_cote() {
        assert_eq!(Justesse::de(-5.0), Justesse::Juste);
        assert_eq!(Justesse::de(5.0), Justesse::Juste);
        assert_eq!(Justesse::de(5.1), Justesse::TropHaut);
        assert_eq!(Justesse::de(-5.1), Justesse::TropBas);
    }
}

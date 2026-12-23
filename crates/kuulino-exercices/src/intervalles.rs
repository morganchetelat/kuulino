//! « Intervalles » : deux notes l'une après l'autre, en montant ; quel est leur intervalle ?
//! On commence avec trois intervalles très différents, et un nouveau s'ajoute quand ceux
//! d'avant sont bien reconnus.

use kuulino_core::{
    hauteur::{NoteJouee, midi_hz},
    journal::{Journal, seances},
};
use serde::{Deserialize, Serialize};

use crate::alea::Alea;

pub const ID: &str = "intervalles";
/// À augmenter si les détails ou la règle du parcours changent.
pub const VERSION: u32 = 1;
const NOTE_S: f64 = 0.9;
/// Les deux notes, puis les deux ensemble une fois la réponse donnée.
const ENSEMBLE_S: f64 = 1.6;
/// Note basse, en MIDI, du do 3 au do 4 : avec l'octave, la note haute reste dans le
/// registre des échantillons.
pub const BASSES: (u8, u8) = (48, 60);
/// Intervalles connus au départ.
const DEPART: usize = 3;
/// Un intervalle s'ajoute dès que `REUSSITES` des `FENETRE` dernières réponses sont bonnes.
const FENETRE: usize = 12;
const REUSSITES: usize = 10;

#[derive(Debug, PartialEq)]
pub struct Intervalle {
    pub demi_tons: u8,
    pub nom: &'static str,
    /// Ce qu'il faut en retenir, montré après la réponse.
    pub theorie: &'static str,
}

/// Dans l'ordre où ils s'ajoutent : d'abord les plus faciles à distinguer.
pub const INTERVALLES: [Intervalle; 12] = [
    Intervalle {
        demi_tons: 12,
        nom: "Octave",
        theorie: "La même note, plus haut : do et le do suivant.",
    },
    Intervalle {
        demi_tons: 7,
        nom: "Quinte juste",
        theorie: "L'écart entre deux cordes voisines du violoncelle : do-sol, sol-ré, ré-la.",
    },
    Intervalle {
        demi_tons: 4,
        nom: "Tierce majeure",
        theorie: "Elle donne à l'accord majeur sa couleur claire : do-mi dans do-mi-sol.",
    },
    Intervalle {
        demi_tons: 3,
        nom: "Tierce mineure",
        theorie: "Elle donne à l'accord mineur sa couleur sombre : la-do dans la-do-mi.",
    },
    Intervalle {
        demi_tons: 5,
        nom: "Quarte juste",
        theorie: "La quinte renversée : do-sol monte d'une quinte, sol-do d'une quarte.",
    },
    Intervalle {
        demi_tons: 2,
        nom: "Seconde majeure",
        theorie: "Un ton : do-ré, le premier pas de la gamme majeure.",
    },
    Intervalle {
        demi_tons: 9,
        nom: "Sixte majeure",
        theorie: "Ré-si, l'intervalle que tu règles dans « Accord juste ».",
    },
    Intervalle {
        demi_tons: 10,
        nom: "Septième mineure",
        theorie: "Sol-fa, la tension de l'accord de septième sol-si-ré-fa.",
    },
    Intervalle {
        demi_tons: 1,
        nom: "Seconde mineure",
        theorie: "Un demi-ton, le plus petit pas du clavier : mi-fa ou si-do.",
    },
    Intervalle {
        demi_tons: 8,
        nom: "Sixte mineure",
        theorie: "La tierce majeure renversée : do-mi devient mi-do.",
    },
    Intervalle {
        demi_tons: 11,
        nom: "Septième majeure",
        theorie: "Do-si, à un demi-ton de l'octave.",
    },
    Intervalle {
        demi_tons: 6,
        nom: "Triton",
        theorie: "Trois tons, la moitié de l'octave : fa-si.",
    },
];

/// Les intervalles déjà ouverts et les dernières réponses, qui décident du suivant. Il ne
/// dépend que de la suite des réponses : rejouer le journal redonne le même.
#[derive(Clone, Debug, PartialEq)]
pub struct Parcours {
    ouverts: usize,
    /// Demi-tons joués et réussite, depuis le dernier intervalle ajouté.
    recentes: Vec<(u8, bool)>,
}

impl Default for Parcours {
    fn default() -> Self {
        Self {
            ouverts: DEPART,
            recentes: Vec::new(),
        }
    }
}

impl Parcours {
    /// Le parcours à la fin de toutes les séances du journal.
    pub fn relire(journal: &Journal) -> Self {
        let mut parcours = Self::default();
        for seance in seances::<Details>(journal, ID, VERSION) {
            for d in seance.details {
                parcours.repondre(d.demi_tons, d.reponse == d.demi_tons);
            }
        }
        parcours
    }

    pub fn ouverts(&self) -> &'static [Intervalle] {
        &INTERVALLES[..self.ouverts]
    }

    /// Compte une réponse. Renvoie l'intervalle qu'elle vient d'ouvrir, s'il y en a un.
    fn repondre(&mut self, demi_tons: u8, bonne: bool) -> Option<&'static Intervalle> {
        self.recentes.push((demi_tons, bonne));
        let debut = self.recentes.len().saturating_sub(FENETRE);
        self.recentes.drain(..debut);
        let reussites = self.recentes.iter().filter(|(_, bonne)| *bonne).count();
        if self.recentes.len() < FENETRE
            || reussites < REUSSITES
            || self.ouverts == INTERVALLES.len()
        {
            return None;
        }
        self.recentes.clear();
        self.ouverts += 1;
        self.ouverts().last()
    }

    /// Chances de tirer un intervalle : chaque erreur récente le fait revenir plus souvent.
    fn poids(&self, demi_tons: u8) -> u8 {
        let erreurs = self
            .recentes
            .iter()
            .filter(|&&(d, bonne)| d == demi_tons && !bonne)
            .count();
        2 + erreurs as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Question {
    pub basse_midi: u8,
    pub intervalle: &'static Intervalle,
}

impl Question {
    pub fn haute_midi(&self) -> u8 {
        self.basse_midi + self.intervalle.demi_tons
    }

    /// La note basse, puis la haute.
    pub fn notes(&self) -> [NoteJouee; 2] {
        intervalle_joue(self.basse_midi, self.intervalle.demi_tons)
    }

    /// Les notes l'une après l'autre, puis ensemble.
    pub fn notes_et_accord(&self) -> [NoteJouee; 4] {
        let [basse, haute] = self.notes();
        let ensemble = |note: NoteJouee| NoteJouee {
            debut_s: 2.0 * NOTE_S,
            duree_s: ENSEMBLE_S,
            ..note
        };
        [basse, haute, ensemble(basse), ensemble(haute)]
    }
}

/// Un intervalle en montant depuis `basse_midi`.
pub fn intervalle_joue(basse_midi: u8, demi_tons: u8) -> [NoteJouee; 2] {
    [(basse_midi, 0.0), (basse_midi + demi_tons, NOTE_S)].map(|(midi, debut_s)| NoteJouee {
        hz: midi_hz(midi),
        debut_s,
        duree_s: NOTE_S,
    })
}

pub struct Intervalles {
    alea: Alea,
    parcours: Parcours,
    derniere_basse: Option<u8>,
}

impl Intervalles {
    pub fn new(graine: u64, parcours: Parcours) -> Self {
        Self {
            alea: Alea::new(graine),
            parcours,
            derniere_basse: None,
        }
    }

    pub fn question(&mut self) -> Question {
        let ouverts = self.parcours.ouverts();
        let total: u8 = ouverts
            .iter()
            .map(|i| self.parcours.poids(i.demi_tons))
            .sum();
        let mut tire = self.alea.entre(1, total);
        let intervalle = ouverts
            .iter()
            .find(|i| {
                let poids = self.parcours.poids(i.demi_tons);
                let trouve = tire <= poids;
                tire = tire.saturating_sub(poids);
                trouve
            })
            .expect("le tirage ne dépasse pas la somme des poids");
        // Jamais deux fois de suite la même note basse : la note haute suffirait à répondre.
        let mut basse_midi = self.alea.entre(BASSES.0, BASSES.1);
        while Some(basse_midi) == self.derniere_basse {
            basse_midi = self.alea.entre(BASSES.0, BASSES.1);
        }
        self.derniere_basse = Some(basse_midi);
        Question {
            basse_midi,
            intervalle,
        }
    }

    /// Les réponses possibles, de l'intervalle le plus petit au plus grand.
    pub fn choix(&self) -> Vec<&'static Intervalle> {
        let mut choix: Vec<_> = self.parcours.ouverts().iter().collect();
        choix.sort_by_key(|i| i.demi_tons);
        choix
    }

    /// Compte la réponse. Renvoie l'intervalle qu'elle vient d'ouvrir, s'il y en a un.
    pub fn repondre(&mut self, question: &Question, reponse: u8) -> Option<&'static Intervalle> {
        let demi_tons = question.intervalle.demi_tons;
        self.parcours.repondre(demi_tons, reponse == demi_tons)
    }
}

/// Ce que le journal garde d'un essai, en plus des champs communs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub basse_midi: u8,
    /// L'intervalle joué et celui de la réponse, en demi-tons.
    pub demi_tons: u8,
    pub reponse: u8,
    /// Intervalles proposés, en demi-tons.
    pub choix: Vec<u8>,
    pub timbre: String,
    /// Depuis la fin de la dernière écoute.
    pub temps_reponse_ms: u32,
    /// 1 si les notes n'ont été jouées qu'une fois.
    pub ecoutes: u32,
}

/// Résumé d'une séance, recalculé à partir du journal.
#[derive(Clone, Debug, PartialEq)]
pub struct Bilan {
    pub seance: String,
    pub essais: usize,
    pub bonnes: usize,
    /// La confusion la plus fréquente : intervalle joué, réponse donnée. Absente tant qu'elle
    /// n'est pas arrivée au moins deux fois.
    pub confusion: Option<(&'static Intervalle, &'static Intervalle)>,
}

/// Bilans des séances d'« Intervalles », de la plus ancienne à la plus récente.
pub fn bilans(journal: &Journal) -> Vec<Bilan> {
    seances::<Details>(journal, ID, VERSION)
        .into_iter()
        .map(|seance| Bilan {
            essais: seance.details.len(),
            bonnes: seance
                .details
                .iter()
                .filter(|d| d.reponse == d.demi_tons)
                .count(),
            confusion: confusion(&seance.details),
            seance: seance.id,
        })
        .collect()
}

fn confusion(details: &[Details]) -> Option<(&'static Intervalle, &'static Intervalle)> {
    let mut comptes: Vec<((u8, u8), usize)> = Vec::new();
    for d in details.iter().filter(|d| d.reponse != d.demi_tons) {
        let paire = (d.demi_tons, d.reponse);
        match comptes.iter_mut().find(|(p, _)| *p == paire) {
            Some((_, n)) => *n += 1,
            None => comptes.push((paire, 1)),
        }
    }
    let ((joue, reponse), _) = comptes
        .into_iter()
        .filter(|&(_, n)| n >= 2)
        .max_by_key(|&(_, n)| n)?;
    let trouver = |demi_tons| INTERVALLES.iter().find(|i| i.demi_tons == demi_tons);
    Some((trouver(joue)?, trouver(reponse)?))
}

#[cfg(test)]
mod tests {
    use kuulino_core::{
        hauteur::cents,
        journal::{Essai, FORMAT, date_iso},
    };

    use super::*;

    fn journal(seance: &str, reponses: &[(u8, u8)], journal: &mut Journal) {
        for (i, &(demi_tons, reponse)) in reponses.iter().enumerate() {
            let details = Details {
                basse_midi: 50,
                demi_tons,
                reponse,
                choix: vec![4, 7, 12],
                timbre: "test".into(),
                temps_reponse_ms: 900,
                ecoutes: 1,
            };
            journal.ajouter(Essai {
                format: FORMAT,
                id: format!("{seance}-{i}"),
                appareil: "test".into(),
                seance: seance.into(),
                ordre: i as u32 + 1,
                date: date_iso(1_000 * i as u64),
                exercice: ID.into(),
                version_exercice: VERSION,
                details: serde_json::to_value(details).unwrap(),
            });
        }
    }

    #[test]
    fn les_notes_forment_l_intervalle_annonce() {
        let tous = Parcours {
            ouverts: INTERVALLES.len(),
            recentes: Vec::new(),
        };
        let mut exercice = Intervalles::new(5, tous);
        let mut vus = std::collections::HashSet::new();
        let mut basse_d_avant = None;
        for _ in 0..500 {
            let q = exercice.question();
            vus.insert(q.intervalle.demi_tons);
            assert_ne!(basse_d_avant, Some(q.basse_midi));
            basse_d_avant = Some(q.basse_midi);
            let [basse, haute] = q.notes();
            let attendu = 100.0 * f64::from(q.intervalle.demi_tons);
            assert!((cents(basse.hz, haute.hz) - attendu).abs() < 1e-6);
            assert!(haute.debut_s >= basse.debut_s + basse.duree_s);
        }
        assert_eq!(vus.len(), 12, "chaque intervalle sort");
    }

    /// 9 bonnes réponses sur 12 ne suffisent pas, 10 suffisent, et il en faut 12 nouvelles
    /// pour l'intervalle d'après.
    #[test]
    fn un_intervalle_s_ouvre_a_dix_bonnes_sur_douze() {
        let mut parcours = Parcours::default();
        for bonne in [false, false, false] {
            assert_eq!(parcours.repondre(7, bonne), None);
        }
        for _ in 0..9 {
            assert_eq!(parcours.repondre(7, true), None);
        }
        let ouvert = parcours.repondre(7, true).expect("10 sur 12");
        assert_eq!(ouvert.nom, "Tierce mineure");
        assert_eq!(parcours.ouverts().len(), 4);
        for _ in 0..11 {
            assert_eq!(parcours.repondre(3, true), None);
        }
        assert_eq!(parcours.repondre(3, true).unwrap().nom, "Quarte juste");
    }

    #[test]
    fn un_intervalle_rate_revient_plus_souvent() {
        let mut parcours = Parcours::default();
        for _ in 0..4 {
            parcours.repondre(4, false);
        }
        let mut exercice = Intervalles::new(11, parcours);
        let tierces = (0..3000)
            .filter(|_| exercice.question().intervalle.demi_tons == 4)
            .count();
        // Poids 6 contre 2 et 2 : 60 % des questions, au lieu d'un tiers.
        assert!((1650..1950).contains(&tierces), "{tierces} sur 3000");
    }

    #[test]
    fn le_parcours_et_le_bilan_se_relisent_du_journal() {
        let mut j = Journal::default();
        // Le parcours continue d'une séance à l'autre.
        journal("a", &[(7, 7); 6], &mut j);
        assert_eq!(Parcours::relire(&j).ouverts().len(), 3);
        journal(
            "b",
            &[(7, 7), (4, 7), (12, 12), (4, 7), (7, 7), (12, 12), (7, 12)],
            &mut j,
        );
        assert_eq!(Parcours::relire(&j).ouverts().len(), 4);
        let bilans = bilans(&j);
        let b = bilans.iter().find(|b| b.seance == "b").unwrap();
        assert_eq!((b.essais, b.bonnes), (7, 4));
        let (joue, reponse) = b.confusion.unwrap();
        assert_eq!((joue.demi_tons, reponse.demi_tons), (4, 7));
        assert_eq!(
            bilans.iter().find(|b| b.seance == "a").unwrap().confusion,
            None
        );
    }
}

//! « Haut ou bas » : deux notes proches l'une après l'autre ; laquelle est la plus haute ?
//! L'écart s'adapte en escalier pour mesurer le seuil en cents.

use kuulino_core::{
    escalier::Escalier,
    hauteur::{NoteJouee, midi_hz, transposer},
    journal::{Journal, seances},
};
use serde::{Deserialize, Serialize};

use crate::{alea::Alea, mediane};

pub const ID: &str = "haut_ou_bas";
/// À augmenter si les détails ou la règle de l'escalier changent.
/// Version 2 : la réponse désigne la note la plus haute, et non plus le sens de la seconde.
pub const VERSION: u32 = 2;
const NOTE_S: f64 = 0.8;
const SILENCE_S: f64 = 0.4;
/// Notes de référence, en MIDI : du sol grave (G2) au sol (G4), le registre courant du
/// violoncelle.
const REGISTRE: (u8, u8) = (43, 67);
/// Au-delà, une série de questions où la même note est la plus haute paraît truquée.
/// Un tirage à pile ou face pur en produit une de six ou plus une séance sur deux.
const SERIE_MAX: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotePlusHaute {
    Premiere,
    Seconde,
}

impl NotePlusHaute {
    fn autre(self) -> Self {
        match self {
            Self::Premiere => Self::Seconde,
            Self::Seconde => Self::Premiere,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Question {
    pub reference_hz: f64,
    pub seconde_hz: f64,
    /// Écart de la seconde note par rapport à la première : positif si elle est plus haute.
    pub ecart_cents: f64,
}

impl Question {
    pub fn plus_haute(&self) -> NotePlusHaute {
        if self.ecart_cents > 0.0 {
            NotePlusHaute::Seconde
        } else {
            NotePlusHaute::Premiere
        }
    }

    /// Les deux notes, séparées par un silence.
    pub fn notes(&self) -> [NoteJouee; 2] {
        [
            NoteJouee {
                hz: self.reference_hz,
                debut_s: 0.0,
                duree_s: NOTE_S,
            },
            NoteJouee {
                hz: self.seconde_hz,
                debut_s: NOTE_S + SILENCE_S,
                duree_s: NOTE_S,
            },
        ]
    }

    pub fn duree_s(&self) -> f64 {
        2.0 * NOTE_S + SILENCE_S
    }
}

/// Ce que le journal garde d'un essai, en plus des champs communs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub reference_hz: f64,
    pub seconde_hz: f64,
    pub ecart_cents: f64,
    pub timbre: String,
    pub reponse: NotePlusHaute,
    pub bonne: bool,
    /// Depuis la fin de la dernière écoute.
    pub temps_reponse_ms: u32,
    /// 1 si les notes n'ont été jouées qu'une fois.
    pub ecoutes: u32,
}

pub struct HautOuBas {
    escalier: Escalier,
    alea: Alea,
    /// Note la plus haute des dernières questions, et combien de fois de suite.
    serie: Option<(NotePlusHaute, u8)>,
}

impl HautOuBas {
    /// Chaque séance repart de l'écart de départ : son seuil se recalcule donc à partir
    /// de ses seules réponses.
    pub fn new(graine: u64) -> Self {
        Self {
            escalier: Escalier::default(),
            alea: Alea::new(graine),
            serie: None,
        }
    }

    pub fn question(&mut self) -> Question {
        let reference_hz = midi_hz(self.alea.entre(REGISTRE.0, REGISTRE.1));
        let tiree = if self.alea.pile() {
            NotePlusHaute::Seconde
        } else {
            NotePlusHaute::Premiere
        };
        let plus_haute = match self.serie {
            Some((note, n)) if note == tiree && n >= SERIE_MAX => tiree.autre(),
            _ => tiree,
        };
        self.serie = match self.serie {
            Some((note, n)) if note == plus_haute => Some((note, n + 1)),
            _ => Some((plus_haute, 1)),
        };
        let ecart = self.escalier.ecart();
        let ecart_cents = match plus_haute {
            NotePlusHaute::Seconde => ecart,
            NotePlusHaute::Premiere => -ecart,
        };
        Question {
            reference_hz,
            seconde_hz: transposer(reference_hz, ecart_cents),
            ecart_cents,
        }
    }

    /// Évalue la réponse et ajuste l'écart suivant. Renvoie vrai si elle est bonne.
    pub fn evaluer(&mut self, question: &Question, reponse: NotePlusHaute) -> bool {
        let bonne = reponse == question.plus_haute();
        self.escalier.repondre(bonne);
        bonne
    }

    pub fn ecart(&self) -> f64 {
        self.escalier.ecart()
    }

    pub fn seuil(&self) -> Option<f64> {
        self.escalier.seuil()
    }
}

/// Résumé d'une séance, recalculé à partir du journal.
#[derive(Clone, Debug, PartialEq)]
pub struct Bilan {
    pub seance: String,
    /// Date du premier essai.
    pub date: String,
    /// Le son de la séance : il ne change pas en cours de route.
    pub timbre: String,
    pub essais: usize,
    pub bonnes: usize,
    pub seuil: Option<f64>,
}

/// Bilans des séances de « Haut ou bas », de la plus ancienne à la plus récente.
pub fn bilans(journal: &Journal) -> Vec<Bilan> {
    seances::<Details>(journal, ID, VERSION)
        .into_iter()
        .map(|seance| {
            let escalier = Escalier::rejouer(seance.details.iter().map(|d| d.bonne));
            Bilan {
                essais: seance.details.len(),
                bonnes: seance.details.iter().filter(|d| d.bonne).count(),
                seuil: escalier.seuil(),
                timbre: seance
                    .details
                    .first()
                    .map_or(String::new(), |d| d.timbre.clone()),
                seance: seance.id,
                date: seance.date,
            }
        })
        .collect()
}

/// Les bilans des séances jouées avec ce timbre. Le seuil dépend du son : comparer deux
/// instruments ferait passer un changement de son pour un progrès.
pub fn avec_timbre(bilans: &[Bilan], timbre: &str) -> Vec<Bilan> {
    bilans
        .iter()
        .filter(|b| b.timbre == timbre)
        .cloned()
        .collect()
}

/// Où en est le seuil à la fin d'une séance, par rapport aux séances d'avant.
#[derive(Clone, Debug, PartialEq)]
pub struct Progression {
    /// Seuils estimés jusqu'à cette séance comprise, du plus ancien au plus récent.
    /// Les séances trop courtes pour estimer un seuil n'y figurent pas.
    pub seuils: Vec<f64>,
    /// Seuil de cette séance.
    pub seuil: Option<f64>,
    /// Médiane des trois derniers seuils d'avant cette séance : une séance isolée, bonne ou
    /// mauvaise, ne la déplace pas.
    pub recent: Option<f64>,
}

impl Progression {
    /// Progression à la fin de la séance `seance`, ou à la dernière séance si `seance` est
    /// absente ou inconnue.
    pub fn a(bilans: &[Bilan], seance: Option<&str>) -> Self {
        let fin = seance
            .and_then(|id| bilans.iter().position(|b| b.seance == id))
            .map_or(bilans.len(), |i| i + 1);
        let jusqu_ici = &bilans[..fin];
        let seuil = jusqu_ici.last().and_then(|b| b.seuil);
        let avant: Vec<f64> = jusqu_ici[..fin.saturating_sub(1)]
            .iter()
            .filter_map(|b| b.seuil)
            .collect();
        let recent = mediane(&avant[avant.len().saturating_sub(3)..]);
        Self {
            seuils: jusqu_ici.iter().filter_map(|b| b.seuil).collect(),
            seuil,
            recent,
        }
    }

    /// Premier seuil mesuré.
    pub fn depart(&self) -> Option<f64> {
        self.seuils.first().copied()
    }
}

#[cfg(test)]
mod tests {
    use kuulino_core::{
        hauteur::cents,
        journal::{Essai, FORMAT, date_iso},
    };

    use super::*;

    #[test]
    fn la_bonne_reponse_est_la_note_la_plus_haute() {
        let mut exercice = HautOuBas::new(7);
        for _ in 0..40 {
            let q = exercice.question();
            assert!((cents(q.reference_hz, q.seconde_hz) - q.ecart_cents).abs() < 1e-9);
            let [premiere, seconde] = q.notes();
            let attendue = if seconde.hz > premiere.hz {
                NotePlusHaute::Seconde
            } else {
                NotePlusHaute::Premiere
            };
            assert_eq!(q.plus_haute(), attendue);
            assert!(
                seconde.debut_s > premiere.debut_s + premiere.duree_s,
                "silence entre les notes"
            );
            assert!(seconde.debut_s + seconde.duree_s <= q.duree_s() + 1e-9);
        }
    }

    /// Jamais plus de trois fois de suite la même note, sans tomber dans une simple
    /// alternance ni favoriser une des deux notes.
    #[test]
    fn les_series_sont_limitees_sans_devenir_previsibles() {
        let mut exercice = HautOuBas::new(1_766_140_254_051);
        let suite: Vec<_> = (0..4000)
            .map(|_| exercice.question().plus_haute())
            .collect();
        let mut series = vec![1usize];
        for paire in suite.windows(2) {
            if paire[0] == paire[1] {
                *series.last_mut().unwrap() += 1;
            } else {
                series.push(1);
            }
        }
        assert_eq!(series.iter().max(), Some(&3));
        assert!(series.iter().filter(|&&n| n == 3).count() > 100);
        let secondes = suite
            .iter()
            .filter(|&&n| n == NotePlusHaute::Seconde)
            .count();
        assert!((1900..2100).contains(&secondes), "{secondes} sur 4000");
    }

    /// Une séance jouée en direct et sa relecture depuis le journal donnent le même seuil.
    #[test]
    fn le_bilan_relu_redonne_le_seuil_de_la_seance() {
        let mut exercice = HautOuBas::new(42);
        let mut journal = Journal::default();
        // Écrit dans le désordre : le bilan doit trier par rang.
        let mut lignes = Vec::new();
        for ordre in 1..=150 {
            let q = exercice.question();
            // Un auditeur qui entend au-delà de 9 cents.
            let reponse = if q.ecart_cents.abs() > 9.0 {
                q.plus_haute()
            } else {
                q.plus_haute().autre()
            };
            let bonne = exercice.evaluer(&q, reponse);
            let details = Details {
                reference_hz: q.reference_hz,
                seconde_hz: q.seconde_hz,
                ecart_cents: q.ecart_cents,
                timbre: "test".into(),
                reponse,
                bonne,
                temps_reponse_ms: 800,
                ecoutes: 1,
            };
            lignes.push(
                Essai {
                    format: FORMAT,
                    id: format!("s1-{ordre}"),
                    appareil: "test".into(),
                    seance: "s1".into(),
                    ordre,
                    date: date_iso(1_000_000 + u64::from(ordre) * 5000),
                    exercice: ID.into(),
                    version_exercice: VERSION,
                    details: serde_json::to_value(details).unwrap(),
                }
                .ligne(),
            );
        }
        lignes.reverse();
        journal.lire(&lignes.concat());

        let bilans = bilans(&journal);
        assert_eq!(bilans.len(), 1);
        assert_eq!(bilans[0].essais, 150);
        assert_eq!(bilans[0].date, date_iso(1_005_000));
        assert_eq!(bilans[0].timbre, "test");
        let seuil = exercice.seuil().expect("seuil après 150 essais");
        assert_eq!(bilans[0].seuil, Some(seuil));
        assert!((7.0..12.0).contains(&seuil), "seuil {seuil}");
    }

    /// Passer de l'harmonium au piano ne compte ni comme un progrès ni comme un recul.
    #[test]
    fn la_progression_se_suit_par_timbre() {
        let bilan = |seance: &str, timbre: &str, seuil: f64| Bilan {
            seance: seance.into(),
            date: String::new(),
            timbre: timbre.into(),
            essais: 60,
            bonnes: 45,
            seuil: Some(seuil),
        };
        let bilans = [
            bilan("a", "harmonium", 12.0),
            bilan("b", "piano", 6.0),
            bilan("c", "harmonium", 11.0),
            bilan("d", "piano", 5.0),
        ];
        let piano = Progression::a(&avec_timbre(&bilans, "piano"), Some("d"));
        assert_eq!(piano.seuils, [6.0, 5.0]);
        assert_eq!(piano.recent, Some(6.0));
        assert_eq!(piano.depart(), Some(6.0));
        assert!(avec_timbre(&bilans, "guitare").is_empty());
    }

    /// La référence est la médiane des trois seuils d'avant, sans les séances trop courtes
    /// ni celles qui suivent la séance regardée.
    #[test]
    fn la_progression_compare_aux_trois_seuils_precedents() {
        let bilan = |seance: &str, seuil: Option<f64>| Bilan {
            seance: seance.into(),
            date: String::new(),
            timbre: String::new(),
            essais: 60,
            bonnes: 45,
            seuil,
        };
        let bilans = [
            bilan("a", Some(10.6)),
            bilan("b", Some(7.0)),
            bilan("c", None),
            bilan("d", Some(9.0)),
            bilan("e", Some(8.5)),
            bilan("f", Some(9.5)),
            bilan("g", Some(5.0)),
        ];

        let f = Progression::a(&bilans, Some("f"));
        assert_eq!(f.seuils, [10.6, 7.0, 9.0, 8.5, 9.5]);
        assert_eq!(f.seuil, Some(9.5));
        assert_eq!(
            f.recent,
            Some(8.5),
            "médiane de 7, 9 et 8,5 : ni leur moyenne, ni avec la séance elle-même"
        );
        assert_eq!(f.depart(), Some(10.6));

        let c = Progression::a(&bilans, Some("c"));
        assert_eq!(c.seuil, None);
        assert_eq!(c.recent, Some(8.8), "moyenne des deux seuils d'avant");

        let premiere = Progression::a(&bilans, Some("a"));
        assert_eq!(premiere.recent, None);
        assert_eq!(Progression::a(&bilans, None).seuil, Some(5.0));
        assert_eq!(Progression::a(&bilans, Some("inconnue")).seuil, Some(5.0));
        let vide = Progression::a(&[], None);
        assert_eq!(
            (vide.seuils.len(), vide.seuil, vide.recent),
            (0, None, None)
        );
    }
}

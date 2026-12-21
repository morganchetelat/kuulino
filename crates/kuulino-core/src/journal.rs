//! Journal des essais : une ligne JSON par essai terminé, un fichier par appareil.
//! Les seuils et les bilans se recalculent à partir de ce journal.

use std::collections::HashSet;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Version du format d'une ligne. À augmenter si un champ commun change de sens.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Essai {
    pub format: u32,
    /// Unique sur tous les appareils : sert à ignorer un essai déjà importé.
    pub id: String,
    pub appareil: String,
    pub seance: String,
    /// Rang de l'essai dans sa séance, à partir de 1.
    pub ordre: u32,
    /// Date UTC au format ISO 8601, à la milliseconde.
    pub date: String,
    pub exercice: String,
    pub version_exercice: u32,
    /// Champs propres à l'exercice, décrits par sa version.
    pub details: serde_json::Value,
}

impl Essai {
    /// La ligne à ajouter au fichier, retour à la ligne compris.
    pub fn ligne(&self) -> String {
        let mut ligne = serde_json::to_string(self).expect("un essai se sérialise toujours");
        ligne.push('\n');
        ligne
    }
}

/// Les essais connus, sans doublon, dans l'ordre de lecture.
#[derive(Default)]
pub struct Journal {
    pub essais: Vec<Essai>,
    ids: HashSet<String>,
    /// Lignes ignorées parce qu'illisibles, par exemple une dernière ligne tronquée
    /// par une coupure pendant l'écriture.
    pub lignes_illisibles: usize,
}

impl Journal {
    /// Ajoute les essais d'un fichier JSONL.
    pub fn lire(&mut self, texte: &str) {
        for ligne in texte.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Essai>(ligne) {
                Ok(essai) => {
                    self.ajouter(essai);
                }
                Err(_) => self.lignes_illisibles += 1,
            }
        }
    }

    /// Ajoute un essai s'il est nouveau. Renvoie faux s'il était déjà connu.
    pub fn ajouter(&mut self, essai: Essai) -> bool {
        if !self.ids.insert(essai.id.clone()) {
            return false;
        }
        self.essais.push(essai);
        true
    }
}

/// Les essais d'une séance pour un exercice, lus depuis le journal.
pub struct SeanceLue<D> {
    pub id: String,
    /// Date du premier essai.
    pub date: String,
    /// Détails des essais, dans l'ordre où ils ont été joués.
    pub details: Vec<D>,
}

/// Les séances d'un exercice dans une version donnée, de la plus ancienne à la plus
/// récente. Les essais aux détails illisibles sont ignorés.
pub fn seances<D: DeserializeOwned>(
    journal: &Journal,
    exercice: &str,
    version: u32,
) -> Vec<SeanceLue<D>> {
    let mut seances: Vec<SeanceLue<(u32, D)>> = Vec::new();
    for essai in &journal.essais {
        if essai.exercice != exercice || essai.version_exercice != version {
            continue;
        }
        let Ok(details) = serde_json::from_value::<D>(essai.details.clone()) else {
            continue;
        };
        let lu = (essai.ordre, details);
        match seances.iter_mut().find(|s| s.id == essai.seance) {
            Some(seance) => {
                if essai.date < seance.date {
                    seance.date.clone_from(&essai.date);
                }
                seance.details.push(lu);
            }
            None => seances.push(SeanceLue {
                id: essai.seance.clone(),
                date: essai.date.clone(),
                details: vec![lu],
            }),
        }
    }
    seances.sort_by(|a, b| a.date.cmp(&b.date));
    seances
        .into_iter()
        .map(|mut seance| {
            seance.details.sort_by_key(|(ordre, _)| *ordre);
            SeanceLue {
                id: seance.id,
                date: seance.date,
                details: seance.details.into_iter().map(|(_, d)| d).collect(),
            }
        })
        .collect()
}

/// Date UTC au format ISO 8601 à partir de millisecondes depuis 1970.
pub fn date_iso(ms: u64) -> String {
    let jours = (ms / 86_400_000) as i64;
    let ms_du_jour = ms % 86_400_000;
    // Algorithme « civil_from_days » de Howard Hinnant.
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jour_de_l_ere = z.rem_euclid(146_097);
    let annee_de_l_ere = (jour_de_l_ere - jour_de_l_ere / 1460 + jour_de_l_ere / 36_524
        - jour_de_l_ere / 146_096)
        / 365;
    let jour_de_l_annee =
        jour_de_l_ere - (365 * annee_de_l_ere + annee_de_l_ere / 4 - annee_de_l_ere / 100);
    let mp = (5 * jour_de_l_annee + 2) / 153;
    let jour = jour_de_l_annee - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let annee = annee_de_l_ere + ere * 400 + i64::from(mois <= 2);
    format!(
        "{annee:04}-{mois:02}-{jour:02}T{:02}:{:02}:{:02}.{:03}Z",
        ms_du_jour / 3_600_000,
        ms_du_jour / 60_000 % 60,
        ms_du_jour / 1000 % 60,
        ms_du_jour % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn essai(id: &str) -> Essai {
        Essai {
            format: FORMAT,
            id: id.into(),
            appareil: "mac".into(),
            seance: "mac:1".into(),
            ordre: 1,
            date: date_iso(0),
            exercice: "haut_ou_bas".into(),
            version_exercice: 1,
            details: serde_json::json!({ "ecart_cents": -12.5 }),
        }
    }

    #[test]
    fn relit_ce_qu_il_ecrit_et_ignore_les_doublons() {
        let texte = [essai("a"), essai("b"), essai("a")]
            .map(|e| e.ligne())
            .concat();
        let mut journal = Journal::default();
        journal.lire(&texte);
        journal.lire(&essai("b").ligne());
        assert_eq!(journal.essais, vec![essai("a"), essai("b")]);
    }

    #[test]
    fn ignore_une_derniere_ligne_tronquee() {
        let ligne_c = essai("c").ligne();
        let texte = essai("a").ligne() + &ligne_c[..ligne_c.len() / 2];
        let mut journal = Journal::default();
        journal.lire(&texte);
        assert_eq!(journal.essais.len(), 1);
        assert_eq!(journal.lignes_illisibles, 1);
    }

    #[test]
    fn dates_iso() {
        // Valeurs vérifiées avec le module datetime de Python.
        assert_eq!(date_iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(date_iso(1_766_140_254_051), "2025-12-19T10:30:54.051Z");
        assert_eq!(date_iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(date_iso(4_102_444_799_999), "2099-12-31T23:59:59.999Z");
    }
}

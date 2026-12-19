//! Difficulté adaptative en escalier : deux bonnes réponses d'affilée rendent l'écart plus
//! petit, une erreur le rend plus grand (règle de Levitt, 1971). L'écart converge vers
//! celui que l'on reconnaît 70,7 % du temps.
//!
//! L'escalier ne dépend que de la suite des réponses : rejouer les réponses d'une séance
//! redonne le même seuil.

/// Écart de départ, en cents : un quart de demi-ton se reconnaît sans peine.
pub const DEPART: f64 = 50.0;
const MIN: f64 = 1.0;
const MAX: f64 = 100.0;
/// Pas multiplicatif tant qu'on cherche la zone du seuil, puis pas fin.
const PAS_GRAND: f64 = 1.5;
const PAS_FIN: f64 = 1.189_207_115; // 2^(1/4)
/// Inversions faites au grand pas, ignorées dans le calcul du seuil.
const INVERSIONS_D_APPROCHE: usize = 4;
/// Inversions au pas fin nécessaires pour annoncer un seuil, et nombre gardé.
const INVERSIONS_MIN: usize = 4;
const INVERSIONS_GARDEES: usize = 8;

#[derive(Clone, Debug)]
pub struct Escalier {
    ecart: f64,
    bonnes_d_affilee: u8,
    /// Sens du dernier pas : `true` quand l'écart a diminué.
    dernier_pas_descend: Option<bool>,
    inversions: Vec<f64>,
}

impl Default for Escalier {
    fn default() -> Self {
        Self {
            ecart: DEPART,
            bonnes_d_affilee: 0,
            dernier_pas_descend: None,
            inversions: Vec::new(),
        }
    }
}

impl Escalier {
    /// Rejoue une suite de réponses (vrai pour une bonne réponse) depuis le départ.
    pub fn rejouer(reponses: impl IntoIterator<Item = bool>) -> Self {
        let mut escalier = Self::default();
        for bonne in reponses {
            escalier.repondre(bonne);
        }
        escalier
    }

    /// Écart à présenter à la prochaine question, en cents.
    pub fn ecart(&self) -> f64 {
        self.ecart
    }

    pub fn repondre(&mut self, bonne: bool) {
        let descend = if bonne {
            self.bonnes_d_affilee += 1;
            if self.bonnes_d_affilee < 2 {
                return;
            }
            self.bonnes_d_affilee = 0;
            true
        } else {
            self.bonnes_d_affilee = 0;
            false
        };
        if self.dernier_pas_descend.is_some_and(|d| d != descend) {
            self.inversions.push(self.ecart);
        }
        self.dernier_pas_descend = Some(descend);
        let pas = if self.inversions.len() < INVERSIONS_D_APPROCHE {
            PAS_GRAND
        } else {
            PAS_FIN
        };
        let ecart = if descend {
            self.ecart / pas
        } else {
            self.ecart * pas
        };
        self.ecart = ecart.clamp(MIN, MAX);
    }

    /// Seuil estimé en cents : moyenne géométrique des dernières inversions au pas fin.
    /// `None` tant qu'il n'y en a pas assez.
    pub fn seuil(&self) -> Option<f64> {
        let fines = self.inversions.get(INVERSIONS_D_APPROCHE..)?;
        if fines.len() < INVERSIONS_MIN {
            return None;
        }
        let gardees = &fines[fines.len().saturating_sub(INVERSIONS_GARDEES)..];
        let somme: f64 = gardees.iter().map(|e| e.ln()).sum();
        Some((somme / gardees.len() as f64).exp())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un auditeur qui entend tout écart supérieur à `seuil` et se trompe en dessous.
    fn auditeur(seuil: f64, questions: usize) -> Escalier {
        let mut escalier = Escalier::default();
        for _ in 0..questions {
            let bonne = escalier.ecart() > seuil;
            escalier.repondre(bonne);
        }
        escalier
    }

    #[test]
    fn converge_vers_le_seuil_de_l_auditeur() {
        for vrai in [3.0, 12.0, 40.0] {
            let seuil = auditeur(vrai, 120).seuil().expect("assez d'inversions");
            assert!(
                seuil > vrai / PAS_FIN && seuil < vrai * PAS_FIN,
                "seuil {seuil:.2} pour un auditeur à {vrai}"
            );
        }
    }

    #[test]
    fn une_seule_bonne_reponse_ne_change_pas_l_ecart() {
        let mut escalier = Escalier::default();
        escalier.repondre(true);
        assert_eq!(escalier.ecart(), DEPART);
        escalier.repondre(true);
        assert!(escalier.ecart() < DEPART);
        let avant = escalier.ecart();
        escalier.repondre(false);
        assert!(escalier.ecart() > avant);
    }

    #[test]
    fn l_ecart_reste_borne() {
        assert_eq!(Escalier::rejouer([false; 30]).ecart(), MAX);
        assert_eq!(Escalier::rejouer([true; 200]).ecart(), MIN);
    }

    #[test]
    fn pas_de_seuil_avant_assez_d_inversions() {
        assert_eq!(Escalier::rejouer([true, true, false, true]).seuil(), None);
    }
}

//! Ce qui est commun aux séances de tous les exercices : leur horloge, leurs essais et leur
//! écriture dans le journal.

use std::time::Duration;

use gpui::SharedString;
use kuulino_core::journal::{Essai, FORMAT, Journal, date_iso};
use serde::Serialize;
use web_time::{Instant, SystemTime, UNIX_EPOCH};

use crate::stockage::Stockage;

const DUREE: Duration = Duration::from_secs(10 * 60);

pub struct Seance {
    pub id: String,
    appareil: String,
    debut: Instant,
    /// Début de la pause en cours. Le temps passé en pause ne compte pas dans la séance.
    pause: Option<Instant>,
    /// Essais répondus.
    pub essais: u32,
    /// Écoutes de la question en cours.
    pub ecoutes: u32,
}

impl Seance {
    pub fn new(appareil: &str, maintenant_ms: u64) -> Self {
        Self {
            id: format!("{appareil}:{maintenant_ms}"),
            appareil: appareil.into(),
            debut: Instant::now(),
            pause: None,
            essais: 0,
            ecoutes: 0,
        }
    }

    /// Temps de séance écoulé, sans les pauses.
    fn ecoule(&self) -> Duration {
        self.pause
            .unwrap_or_else(Instant::now)
            .duration_since(self.debut)
    }

    pub fn finie(&self) -> bool {
        self.ecoule() >= DUREE
    }

    pub fn en_pause(&self) -> bool {
        self.pause.is_some()
    }

    /// Met en pause ou reprend. Renvoie vrai quand la séance vient de se mettre en pause.
    pub fn basculer_pause(&mut self) -> bool {
        match self.pause.take() {
            Some(depuis) => {
                self.debut += depuis.elapsed();
                false
            }
            None => {
                self.pause = Some(Instant::now());
                true
            }
        }
    }

    /// Part de la séance écoulée, en pour cent.
    pub fn avancement(&self) -> f32 {
        (100. * self.ecoule().as_secs_f32() / DUREE.as_secs_f32()).min(100.)
    }

    /// « 3 min sur 10 ».
    pub fn temps(&self) -> String {
        let minutes = self.ecoule().as_secs() / 60;
        format!("{minutes} min sur {}", DUREE.as_secs() / 60)
    }

    /// Compte un essai répondu et le prépare pour le journal.
    pub fn essai(&mut self, exercice: &str, version: u32, details: impl Serialize) -> Essai {
        self.essais += 1;
        Essai {
            format: FORMAT,
            id: format!("{}-{}", self.id, self.essais),
            appareil: self.appareil.clone(),
            seance: self.id.clone(),
            ordre: self.essais,
            date: date_iso(maintenant_ms()),
            exercice: exercice.into(),
            version_exercice: version,
            details: serde_json::to_value(details).expect("les détails se sérialisent"),
        }
    }
}

/// Le journal et son stockage. Un essai impossible à écrire attend d'être réessayé tel quel.
pub struct Carnet {
    pub stockage: Stockage,
    pub journal: Journal,
    en_attente: Option<Essai>,
    /// Échec d'écriture, jusqu'au prochain enregistrement réussi.
    pub erreur: Option<SharedString>,
}

impl Carnet {
    pub fn new(stockage: Stockage, journal: Journal) -> Self {
        Self {
            stockage,
            journal,
            en_attente: None,
            erreur: None,
        }
    }

    pub fn enregistrer(&mut self, essai: Essai) {
        match self.stockage.enregistrer(&essai) {
            Ok(()) => {
                self.journal.ajouter(essai);
                self.erreur = None;
            }
            Err(erreur) => {
                self.erreur = Some(
                    format!("Essai non enregistré : {erreur:#}. Entrée pour réessayer.").into(),
                );
                self.en_attente = Some(essai);
            }
        }
    }

    /// Réessaie d'écrire l'essai en attente. Renvoie vrai quand plus rien n'attend.
    pub fn a_jour(&mut self) -> bool {
        if let Some(essai) = self.en_attente.take() {
            self.enregistrer(essai);
        }
        self.en_attente.is_none()
    }
}

pub fn maintenant_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

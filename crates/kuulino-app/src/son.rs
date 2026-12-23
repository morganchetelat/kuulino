//! Le son de la séance : le moteur audio, ouvert pour une séance, et son dernier échec.

use std::time::Duration;

use gpui::SharedString;
use kuulino_audio::{Instrument, Moteur, Note};
use kuulino_core::hauteur::{NoteJouee, arpege};
use web_time::Instant;

#[derive(Default)]
pub struct Son {
    moteur: Option<Moteur>,
    /// Fin des notes jouées en dernier, tant qu'on ne les a pas coupées.
    fin: Option<Instant>,
    /// Échec du son, jusqu'au prochain appel au son réussi.
    pub erreur: Option<SharedString>,
}

impl Son {
    /// Ouvre la sortie audio si elle ne l'est pas. Renvoie faux en cas d'échec.
    pub fn ouvrir(&mut self) -> bool {
        if self.moteur.is_none() {
            self.moteur = self.suivre(Moteur::ouvrir(), "Pas de son");
        }
        self.moteur.is_some()
    }

    /// Libère la sortie audio entre deux séances ; `ouvrir` la reprend.
    pub fn fermer(&mut self) {
        self.moteur = None;
        self.fin = None;
    }

    /// Joue les notes et renvoie le délai jusqu'à la fin de la dernière, ou rien en cas
    /// d'échec.
    pub fn jouer(&mut self, instrument: Instrument, notes: &[NoteJouee]) -> Option<Duration> {
        self.jouer_a(instrument, 1., notes)
    }

    /// Égrène un accord majeur depuis `hz`, plus doucement que les questions.
    pub fn arpege(&mut self, instrument: Instrument, hz: f64) -> Option<Duration> {
        self.jouer_a(instrument, 0.5, &arpege(hz))
    }

    fn jouer_a(
        &mut self,
        instrument: Instrument,
        volume: f64,
        notes: &[NoteJouee],
    ) -> Option<Duration> {
        let notes: Vec<Note> = notes
            .iter()
            .map(|n| Note {
                hz: n.hz,
                debut_s: n.debut_s,
                duree_s: n.duree_s,
            })
            .collect();
        let resultat = self.moteur.as_mut()?.jouer(instrument, volume, &notes);
        let duree = self.suivre(resultat, "Lecture impossible")?;
        self.fin = Some(Instant::now() + duree);
        Some(duree)
    }

    /// Vrai si les dernières notes jouées sonnent encore au moins `marge`.
    pub fn sonne_encore(&self, marge: Duration) -> bool {
        self.fin.is_some_and(|fin| Instant::now() + marge < fin)
    }

    /// Change la hauteur de la note `rang` des dernières notes jouées, même si elle sonne.
    pub fn changer_hauteur(&mut self, rang: usize, hz: f64) {
        if let Some(moteur) = &mut self.moteur {
            let resultat = moteur.changer_hauteur(rang, hz);
            self.suivre(resultat, "Réglage non joué");
        }
    }

    pub fn couper(&mut self) {
        self.fin = None;
        if let Some(moteur) = &mut self.moteur {
            let resultat = moteur.couper();
            self.suivre(resultat, "Son non coupé");
        }
    }

    /// Retient l'échec d'un appel au son, ou l'efface quand le son remarche.
    fn suivre<T>(&mut self, resultat: anyhow::Result<T>, echec: &str) -> Option<T> {
        match resultat {
            Ok(valeur) => {
                self.erreur = None;
                Some(valeur)
            }
            Err(erreur) => {
                self.erreur = Some(format!("{echec} : {erreur:#}").into());
                None
            }
        }
    }
}

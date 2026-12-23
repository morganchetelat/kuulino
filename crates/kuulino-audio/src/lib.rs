//! Moteur audio de Kuulino : joue des notes à l'échantillon près dans un flux cpal ouvert
//! pour toute la séance.
//!
//! Le callback audio n'alloue pas, ne prend aucun verrou et n'attend jamais l'interface.
//! L'interface lui envoie des commandes par une file sans verrou (rtrb), datées en
//! échantillons sur l'horloge du flux.

mod lecteur;
mod salle;

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use lecteur::{Commande, Lecteur, touche};

/// L'instrument qui joue une séquence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Piano,
    Guitare,
    /// Piano électrique.
    Rhodes,
    /// Le seul dont les notes tiennent : il en faut un pour entendre un accord frotter.
    Harmonium,
}

impl Instrument {
    pub const TOUS: [Self; 4] = [Self::Piano, Self::Guitare, Self::Rhodes, Self::Harmonium];

    /// Identifiant du timbre, gardé dans le journal avec chaque essai.
    pub fn timbre(self) -> &'static str {
        match self {
            Self::Piano => "piano_salamander_1",
            Self::Guitare => "guitare_fluidr3_1",
            Self::Rhodes => "rhodes_fluidr3_1",
            Self::Harmonium => "harmonium_fluidr3_1",
        }
    }
}

/// Délai entre l'envoi d'une séquence et sa première note. Il doit dépasser la durée d'un
/// tampon audio pour que toutes les notes arrivent à temps.
const MARGE_S: f64 = 0.12;
const CAPACITE: usize = 64;

/// Une note d'une séquence ; `debut_s` se compte depuis le début de la séquence.
#[derive(Clone, Copy, Debug)]
pub struct Note {
    pub hz: f64,
    pub debut_s: f64,
    pub duree_s: f64,
}

pub struct Moteur {
    _flux: cpal::Stream,
    file: rtrb::Producer<Commande>,
    /// Premier échantillon du prochain tampon que le callback remplira.
    horloge: Arc<AtomicU64>,
    taux: f64,
}

impl Moteur {
    /// Ouvre la sortie audio par défaut. Dans un navigateur, à appeler depuis un clic ou
    /// une touche, sinon le navigateur bloque le son.
    pub fn ouvrir() -> Result<Self> {
        let sortie = cpal::default_host()
            .default_output_device()
            .context("aucune sortie audio")?;
        let config = sortie.default_output_config()?.config();
        let taux = config.sample_rate as f64;
        let canaux = config.channels as usize;
        let (file, mut recepteur) = rtrb::RingBuffer::new(CAPACITE);
        let horloge = Arc::new(AtomicU64::new(0));
        let horloge_callback = horloge.clone();
        let mut lecteur = Lecteur::new(taux);

        let flux = sortie.build_output_stream::<f32, _, _>(
            config,
            move |tampon, _| {
                while let Ok(commande) = recepteur.pop() {
                    lecteur.commande(commande);
                }
                lecteur.remplir(tampon, canaux);
                horloge_callback.store(lecteur.trame(), Ordering::Release);
            },
            |erreur| log::error!("sortie audio : {erreur}"),
            None,
        )?;
        flux.play()?;
        Ok(Self {
            _flux: flux,
            file,
            horloge,
            taux,
        })
    }

    /// Coupe ce qui joue encore, puis joue la séquence à `volume` (1 pour le niveau normal).
    /// Renvoie le délai jusqu'à la fin de sa dernière note.
    pub fn jouer(
        &mut self,
        instrument: Instrument,
        volume: f64,
        notes: &[Note],
    ) -> Result<Duration> {
        if self.file.slots() < notes.len() + 1 {
            return Err(anyhow!("file audio pleine"));
        }
        let depart = self.horloge.load(Ordering::Acquire) + self.trames(MARGE_S);
        self.envoyer(Commande::Silence);
        for ((rang, note), touche) in notes.iter().enumerate().zip(touches(notes)) {
            let debut = depart + self.trames(note.debut_s);
            self.envoyer(Commande::Note {
                instrument,
                debut,
                fin: debut + self.trames(note.duree_s),
                hz: note.hz,
                volume,
                touche,
                rang,
            });
        }
        let fin_s = notes
            .iter()
            .map(|n| n.debut_s + n.duree_s)
            .fold(0.0, f64::max);
        Ok(Duration::from_secs_f64(MARGE_S + fin_s))
    }

    /// Coupe ce qui joue, par un fondu.
    pub fn couper(&mut self) -> Result<()> {
        self.file
            .push(Commande::Silence)
            .map_err(|_| anyhow!("file audio pleine"))
    }

    /// Change la hauteur de la note `rang` de la dernière séquence, même si elle sonne déjà.
    pub fn changer_hauteur(&mut self, rang: usize, hz: f64) -> Result<()> {
        self.file
            .push(Commande::Hauteur { rang, hz })
            .map_err(|_| anyhow!("file audio pleine"))
    }

    fn envoyer(&mut self, commande: Commande) {
        self.file
            .push(commande)
            .expect("place vérifiée avant l'envoi");
    }

    fn trames(&self, secondes: f64) -> u64 {
        (secondes * self.taux).round() as u64
    }
}

/// La note MIDI qui choisit l'échantillon de chaque note. Une note à un demi-ton au plus
/// d'une note précédente prend le même échantillon : sinon, de part et d'autre d'une
/// limite entre échantillons, le changement de timbre trahirait la plus haute.
fn touches(notes: &[Note]) -> Vec<f64> {
    let mut choisies: Vec<(f64, f64)> = Vec::with_capacity(notes.len());
    for note in notes {
        let midi = touche(note.hz);
        let choisie = choisies
            .iter()
            .find(|(autre, _)| (midi - autre).abs() <= 1.0)
            .map_or(midi, |&(_, choisie)| choisie);
        choisies.push((midi, choisie));
    }
    choisies.into_iter().map(|(_, choisie)| choisie).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(midi: f64) -> Note {
        Note {
            hz: 440.0 * 2f64.powf((midi - 69.0) / 12.0),
            debut_s: 0.0,
            duree_s: 1.0,
        }
    }

    #[test]
    fn deux_notes_proches_partagent_leur_echantillon() {
        // 54 et 54,75 : de part et d'autre de la limite entre les échantillons 54 et 60.
        let t = touches(&[note(54.0), note(54.75)]);
        assert!(
            (t[0] - 54.0).abs() < 1e-9 && (t[1] - 54.0).abs() < 1e-9,
            "{t:?}"
        );
        // La sixte ré-si garde un échantillon par note.
        let t = touches(&[note(50.0), note(58.84)]);
        assert!((t[1] - 58.84).abs() < 1e-9, "{t:?}");
    }
}

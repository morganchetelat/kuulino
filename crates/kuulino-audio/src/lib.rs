//! Moteur audio de Kuulino : joue des notes à l'échantillon près dans un flux cpal ouvert
//! pour toute la séance.
//!
//! Le callback audio n'alloue pas, ne prend aucun verrou et n'attend jamais l'interface.
//! L'interface lui envoie des commandes par une file sans verrou (rtrb), datées en
//! échantillons sur l'horloge du flux.

mod synthe;

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use synthe::{Commande, Synthe};

/// Identifiant du timbre, gardé dans le journal avec chaque essai.
pub const TIMBRE: &str = "synthese_violoncelle_1";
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
        let (file, mut lecteur) = rtrb::RingBuffer::new(CAPACITE);
        let horloge = Arc::new(AtomicU64::new(0));
        let horloge_callback = horloge.clone();
        let mut synthe = Synthe::new(taux);

        let flux = sortie.build_output_stream::<f32, _, _>(
            config,
            move |tampon, _| {
                while let Ok(commande) = lecteur.pop() {
                    synthe.commande(commande);
                }
                synthe.remplir(tampon, canaux);
                horloge_callback.store(synthe.trame(), Ordering::Release);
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

    /// Coupe ce qui joue encore, puis joue la séquence. Renvoie le délai jusqu'à la fin de
    /// sa dernière note.
    pub fn jouer(&mut self, notes: &[Note]) -> Result<Duration> {
        if self.file.slots() < notes.len() + 1 {
            return Err(anyhow!("file audio pleine"));
        }
        let depart = self.horloge.load(Ordering::Acquire) + self.trames(MARGE_S);
        self.envoyer(Commande::Silence);
        for note in notes {
            let debut = depart + self.trames(note.debut_s);
            self.envoyer(Commande::Note {
                debut,
                fin: debut + self.trames(note.duree_s),
                hz: note.hz,
            });
        }
        let fin_s = notes
            .iter()
            .map(|n| n.debut_s + n.duree_s)
            .fold(0.0, f64::max);
        Ok(Duration::from_secs_f64(MARGE_S + fin_s))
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

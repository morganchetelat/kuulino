//! Écriture et lecture du journal. En natif, chaque appareil ajoute ses essais à son propre
//! fichier `journal/<appareil>.jsonl` et lit tous les fichiers du dossier. Dans le
//! navigateur, le journal reste en mémoire pour l'instant.

use anyhow::Result;
use kuulino_core::journal::{Essai, Journal};

pub struct Stockage {
    pub appareil: String,
    #[cfg(not(target_family = "wasm"))]
    fichier: Option<std::path::PathBuf>,
}

#[cfg(target_family = "wasm")]
impl Stockage {
    pub fn ouvrir() -> (Self, Journal, Option<String>) {
        let stockage = Self {
            appareil: "navigateur".into(),
        };
        let avertissement = "Dans le navigateur, l'historique s'efface en fermant la page.";
        (stockage, Journal::default(), Some(avertissement.into()))
    }

    pub fn enregistrer(&mut self, _essai: &Essai) -> Result<()> {
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
impl Stockage {
    /// Ouvre le journal. N'échoue jamais : un problème devient un avertissement à afficher,
    /// et l'enregistrement des essais échouera ensuite avec son propre message.
    pub fn ouvrir() -> (Self, Journal, Option<String>) {
        let mut journal = Journal::default();
        let (stockage, mut avertissement) =
            match natif::dossier().and_then(|dossier| Self::ouvrir_dans(&dossier, &mut journal)) {
                Ok((stockage, illisibles)) => {
                    let avertissement = (!illisibles.is_empty()).then(|| {
                        format!(
                            "Fichier(s) de journal ignoré(s) : {}",
                            illisibles.join(" ; ")
                        )
                    });
                    (stockage, avertissement)
                }
                Err(erreur) => {
                    let stockage = Self {
                        appareil: "inconnu".into(),
                        fichier: None,
                    };
                    (stockage, Some(format!("Journal inaccessible : {erreur:#}")))
                }
            };
        if journal.lignes_illisibles > 0 {
            avertissement.get_or_insert_with(|| {
                format!(
                    "{} ligne(s) illisible(s) ignorée(s) dans le journal.",
                    journal.lignes_illisibles
                )
            });
        }
        (stockage, journal, avertissement)
    }

    /// Renvoie aussi les fichiers d'autres appareils impossibles à lire : ils sont ignorés,
    /// pour que l'appareil puisse toujours enregistrer ses propres essais.
    fn ouvrir_dans(
        dossier: &std::path::Path,
        journal: &mut Journal,
    ) -> Result<(Self, Vec<String>)> {
        use std::fs;

        let journaux = dossier.join("journal");
        fs::create_dir_all(&journaux)?;
        let fichier_appareil = dossier.join("appareil");
        let appareil = match fs::read_to_string(&fichier_appareil) {
            Ok(id) if !id.trim().is_empty() => id.trim().to_owned(),
            _ => {
                let id = uuid::Uuid::new_v4().to_string();
                fs::write(&fichier_appareil, &id)?;
                id
            }
        };
        let mut fichiers: Vec<_> = fs::read_dir(&journaux)?
            .filter_map(|entree| Some(entree.ok()?.path()))
            .filter(|chemin| chemin.extension().is_some_and(|e| e == "jsonl"))
            .collect();
        fichiers.sort();
        let mut illisibles = Vec::new();
        for chemin in fichiers {
            match fs::read(&chemin) {
                // Des octets invalides ne gâchent que leur ligne, comptée comme illisible.
                Ok(octets) => journal.lire(&String::from_utf8_lossy(&octets)),
                Err(erreur) => illisibles.push(format!("{} ({erreur})", chemin.display())),
            }
        }
        let stockage = Self {
            fichier: Some(journaux.join(format!("{appareil}.jsonl"))),
            appareil,
        };
        Ok((stockage, illisibles))
    }

    pub fn enregistrer(&mut self, essai: &Essai) -> Result<()> {
        use std::{
            fs::OpenOptions,
            io::{Read, Seek, SeekFrom, Write},
        };

        let fichier = self
            .fichier
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("pas de fichier de journal"))?;
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(fichier)?;
        let mut ligne = essai.ligne();
        // Une coupure a pu laisser une ligne inachevée : on la termine pour ne pas coller
        // l'essai dessus. Elle sera ignorée à la lecture.
        if f.metadata()?.len() > 0 {
            let mut dernier = [0];
            f.seek(SeekFrom::End(-1))?;
            f.read_exact(&mut dernier)?;
            if dernier[0] != b'\n' {
                ligne.insert(0, '\n');
            }
        }
        f.write_all(ligne.as_bytes())?;
        f.sync_data()?;
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
mod natif {
    use std::{env, path::PathBuf};

    use anyhow::{Context as _, Result};

    /// `KUULINO_DONNEES` remplace le dossier par défaut, pour essayer l'app sans toucher
    /// au vrai journal.
    pub fn dossier() -> Result<PathBuf> {
        if let Some(dossier) = env::var_os("KUULINO_DONNEES") {
            return Ok(dossier.into());
        }
        let home = PathBuf::from(env::var_os("HOME").context("HOME n'est pas défini")?);
        if cfg!(target_os = "macos") {
            return Ok(home.join("Library/Application Support/Kuulino"));
        }
        Ok(env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local/share"), PathBuf::from)
            .join("kuulino"))
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use kuulino_core::journal::{FORMAT, date_iso};

    use super::*;

    fn essai(id: &str) -> Essai {
        Essai {
            format: FORMAT,
            id: id.into(),
            appareil: "test".into(),
            seance: "s".into(),
            ordre: 1,
            date: date_iso(0),
            exercice: "haut_ou_bas".into(),
            version_exercice: 1,
            details: serde_json::json!({}),
        }
    }

    #[test]
    fn un_essai_ecrit_apres_une_coupure_se_relit() {
        let dossier = std::env::temp_dir().join(format!("kuulino-test-{}", uuid::Uuid::new_v4()));
        let (mut stockage, _) = Stockage::ouvrir_dans(&dossier, &mut Journal::default()).unwrap();
        stockage.enregistrer(&essai("a")).unwrap();
        // Coupure simulée : la moitié d'une ligne, sans retour à la ligne.
        let fichier = stockage.fichier.clone().unwrap();
        let ligne_b = essai("b").ligne();
        let mut texte = std::fs::read_to_string(&fichier).unwrap();
        texte.push_str(&ligne_b[..ligne_b.len() / 2]);
        std::fs::write(&fichier, texte).unwrap();
        stockage.enregistrer(&essai("c")).unwrap();

        // Un autre appareil a laissé une ligne valide suivie d'octets invalides, et un dossier
        // porte un nom de journal : ni l'un ni l'autre ne doit empêcher d'enregistrer.
        let journaux = dossier.join("journal");
        let mut autre = essai("d").ligne().into_bytes();
        autre.extend_from_slice(&[0xff, 0xfe, b'\n']);
        std::fs::write(journaux.join("autre.jsonl"), autre).unwrap();
        std::fs::create_dir(journaux.join("dossier.jsonl")).unwrap();

        // Au redémarrage, l'appareil garde son identifiant et retrouve ses essais.
        let mut journal = Journal::default();
        let (mut relu, illisibles) = Stockage::ouvrir_dans(&dossier, &mut journal).unwrap();
        let mut ids: Vec<_> = journal.essais.iter().map(|e| e.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["a", "c", "d"]);
        assert_eq!(journal.lignes_illisibles, 2);
        assert_eq!(illisibles.len(), 1, "{illisibles:?}");
        assert_eq!(relu.appareil, stockage.appareil);
        relu.enregistrer(&essai("e")).unwrap();
        std::fs::remove_dir_all(dossier).unwrap();
    }
}

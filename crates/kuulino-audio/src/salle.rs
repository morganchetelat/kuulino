//! Petite salle, d'après la réverbération Freeverb de Jezar (domaine public) : huit filtres
//! en peigne amortis en parallèle, puis quatre passe-tout en série. Les tampons sont alloués
//! une fois pour toutes ; `traiter` n'alloue rien.

/// Retards de Freeverb, en trames à 44,1 kHz.
const PEIGNES: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const PASSE_TOUT: [usize; 4] = [556, 441, 341, 225];
const RETOUR: f64 = 0.78;
const AMORTI: f64 = 0.35;
const ENTREE: f64 = 0.015;
/// Ramène la sortie au niveau du son direct.
const SORTIE: f64 = 3.0;

pub struct Salle {
    peignes: Vec<(Vec<f64>, usize, f64)>,
    passe_tout: Vec<(Vec<f64>, usize)>,
}

impl Salle {
    /// `ecart` décale les retards, en trames, pour que les deux oreilles diffèrent.
    pub fn new(taux: f64, ecart: usize) -> Self {
        let longueur = |l: usize| ((l + ecart) as f64 * taux / 44_100.0).round() as usize;
        Self {
            peignes: PEIGNES
                .iter()
                .map(|&l| (vec![0.0; longueur(l)], 0, 0.0))
                .collect(),
            passe_tout: PASSE_TOUT
                .iter()
                .map(|&l| (vec![0.0; longueur(l)], 0))
                .collect(),
        }
    }

    pub fn traiter(&mut self, x: f64) -> f64 {
        let mut sortie = 0.0;
        for (tampon, i, filtre) in &mut self.peignes {
            let y = tampon[*i];
            *filtre = sans_denormal(y * (1.0 - AMORTI) + *filtre * AMORTI);
            tampon[*i] = sans_denormal(x * ENTREE + *filtre * RETOUR);
            *i = (*i + 1) % tampon.len();
            sortie += y;
        }
        for (tampon, i) in &mut self.passe_tout {
            let b = tampon[*i];
            tampon[*i] = sans_denormal(sortie + b * 0.5);
            sortie = b - sortie;
            *i = (*i + 1) % tampon.len();
        }
        sortie * SORTIE
    }
}

/// Ramène à zéro une queue de réverbération inaudible : les nombres dénormaux qu'elle
/// produirait en s'éteignant ralentissent fortement certains processeurs.
fn sans_denormal(x: f64) -> f64 {
    if x.abs() < 1e-20 { 0.0 } else { x }
}

/// Générateur pseudo-aléatoire SplitMix64 : assez bon pour tirer des notes, et
/// reproductible à partir d'une graine dans les tests.
pub struct Alea(u64);

impl Alea {
    pub fn new(graine: u64) -> Self {
        Self(graine)
    }

    pub fn suivant(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Entier dans `debut..=fin`.
    pub fn entre(&mut self, debut: u8, fin: u8) -> u8 {
        debut + (self.suivant() % (u64::from(fin - debut) + 1)) as u8
    }

    /// Réel dans `debut..fin`.
    pub fn reel(&mut self, debut: f64, fin: f64) -> f64 {
        debut + (fin - debut) * (self.suivant() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn pile(&mut self) -> bool {
        self.suivant() & 1 == 1
    }
}

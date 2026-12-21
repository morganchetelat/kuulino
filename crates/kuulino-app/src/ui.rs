//! Couleurs, éléments communs aux écrans et mise en forme des nombres.

use gpui::{Div, FontWeight, Stateful, div, prelude::*, px, rgb};

// Jamais de rouge ni de vert : une erreur n'est pas une faute.
pub const FOND: u32 = 0x1c1e24;
pub const PANNEAU: u32 = 0x262a33;
pub const PANNEAU_SURVOL: u32 = 0x323743;
pub const BORDURE: u32 = 0x5a6274;
pub const BOUTON: u32 = 0x3a3f4b;
pub const TEXTE: u32 = 0xe0e0e0;
pub const DISCRET: u32 = 0x8a8f9a;
pub const CHAUD: u32 = 0xffa45c;
pub const FROID: u32 = 0x6cb4ff;
/// Neutre lumineux : ce qui marque un progrès. Le chaud et le froid disent trop haut ou trop bas.
pub const LUMINEUX: u32 = 0xfff1cc;

/// Largeur utile d'une carte de l'accueil.
pub const LARGEUR_COURBE_CARTE: f32 = 344.;

/// Un exercice sur l'accueil : son nom, ce qu'on y fait, puis ce que la carte ajoute.
pub fn carte(nom: &'static str, description: &'static str) -> Div {
    div()
        .w(px(LARGEUR_COURBE_CARTE + 48.))
        .h(px(380.))
        .flex()
        .flex_col()
        .gap_4()
        .p_6()
        .rounded_lg()
        .bg(rgb(PANNEAU))
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(nom),
        )
        .child(div().text_color(rgb(DISCRET)).child(description))
}

pub fn bouton(id: &'static str, texte: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_md()
        .bg(rgb(BOUTON))
        .hover(|s| s.bg(rgb(0x4a5060)))
        .active(|s| s.bg(rgb(BORDURE)))
        .cursor_pointer()
        .child(texte)
}

pub fn statistique(valeur: String, libelle: &'static str) -> Div {
    div()
        .flex()
        .gap_1()
        .child(div().text_color(rgb(TEXTE)).child(valeur))
        .child(libelle)
}

/// Nombre à virgule, à la française.
pub fn decimal(valeur: f64, chiffres: usize) -> String {
    format!("{valeur:.chiffres$}").replace('.', ",")
}

/// Nombre signé à la française : « +7,4 », « −3,0 ».
pub fn signe(valeur: f64) -> String {
    let signe = if valeur < 0. { "−" } else { "+" };
    format!("{signe}{}", decimal(valeur.abs(), 1))
}

/// « 2026-12-19T10:30:54.051Z » devient « 19.12.2026 ».
pub fn date_courte(iso: &str) -> String {
    match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) {
        (Some(annee), Some(mois), Some(jour)) => format!("{jour}.{mois}.{annee}"),
        _ => iso.into(),
    }
}

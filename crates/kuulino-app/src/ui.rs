//! Couleurs, thème du kit, éléments communs aux écrans et mise en forme des nombres.

use std::rc::Rc;

use gpui::{App, ClickEvent, Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use gpui_kit::{
    assets::{IconName, icon_assets},
    component::{
        Selectable as _, Theme, ThemeConfig,
        button::{Button, ButtonVariants},
    },
};
use serde_json::json;

use crate::Kuulino;

// Jamais de rouge ni de vert : une erreur n'est pas une faute.
pub const FOND: u32 = 0x16151c;
pub const PANNEAU: u32 = 0x211f2a;
pub const PANNEAU_SURVOL: u32 = 0x2b2836;
pub const PANNEAU_APPUI: u32 = 0x353143;
pub const BORDURE: u32 = 0x3b3749;
/// Graduations, règles et cordes au repos.
pub const TRAIT: u32 = 0x6a6479;
pub const TEXTE: u32 = 0xf4f0e8;
pub const DISCRET: u32 = 0xa8a2b5;
pub const CHAUD: u32 = 0xff9457;
pub const FROID: u32 = 0x6fb7ff;
/// Neutre lumineux : ce qui marque un progrès ou l'action principale. Le chaud et le froid
/// disent trop haut ou trop bas.
pub const LUMINEUX: u32 = 0xfff1cc;

/// Largeur d'une carte de l'accueil, et de la courbe qu'elle contient.
pub const LARGEUR_CARTE: f32 = 282.;
pub const LARGEUR_COURBE_CARTE: f32 = LARGEUR_CARTE - 48.;

// Les icônes sont embarquées : dans le navigateur, le kit irait sinon les chercher en ligne.
icon_assets!(
    pub Icones,
    [ArrowRight, Check, Guitar, KeyboardMusic, Pause, Piano, Play, RotateCcw, VolumeOff, Wind, X]
);

/// Donne au kit la palette et la police de l'app.
pub fn appliquer_theme(cx: &mut App) {
    let hex = |couleur: u32| format!("#{couleur:06x}");
    let config: ThemeConfig = serde_json::from_value(json!({
        "name": "Kuulino",
        "mode": "dark",
        "font.family": "IBM Plex Sans",
        "mono_font.family": "IBM Plex Sans",
        "radius": 10,
        "radius.lg": 16,
        "shadow": false,
        "colors": {
            "background": hex(FOND),
            "foreground": hex(TEXTE),
            "border": hex(BORDURE),
            "input.border": hex(BORDURE),
            "muted.background": hex(PANNEAU),
            "muted.foreground": hex(DISCRET),
            "accent.background": hex(PANNEAU_SURVOL),
            "accent.foreground": hex(TEXTE),
            "popover.background": hex(PANNEAU_SURVOL),
            "popover.foreground": hex(TEXTE),
            "primary.background": hex(LUMINEUX),
            "primary.hover.background": hex(0xffffff),
            "primary.active.background": hex(0xe8d9b0),
            "primary.foreground": hex(FOND),
            "secondary.background": hex(PANNEAU),
            "secondary.hover.background": hex(PANNEAU_SURVOL),
            "secondary.active.background": hex(PANNEAU_APPUI),
            "secondary.foreground": hex(TEXTE),
            "button.background": hex(PANNEAU),
            "button.hover.background": hex(PANNEAU_SURVOL),
            "button.active.background": hex(PANNEAU_APPUI),
            "button.foreground": hex(TEXTE),
            "progress.bar.background": hex(LUMINEUX),
            "ring": hex(LUMINEUX),
        },
    }))
    .expect("le thème se lit");
    Theme::update(cx, |theme| theme.apply_config(&Rc::new(config)));
}

/// Un exercice sur l'accueil : son dessin, son nom, puis ce que la carte ajoute.
pub fn carte(dessin: impl IntoElement, nom: &'static str) -> Div {
    div()
        .w(px(LARGEUR_CARTE))
        .flex()
        .flex_col()
        .gap_3()
        .p_6()
        .rounded(px(20.))
        .bg(rgb(PANNEAU))
        .child(dessin)
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(nom),
        )
}

/// L'action d'un clic. Le clic donne le focus au bouton ; on le rend à la fenêtre, sans quoi
/// la prochaine Entrée appuierait à nouveau sur ce bouton au lieu de passer à la suite.
pub fn au_clic(
    cx: &mut Context<Kuulino>,
    action: impl Fn(&mut Kuulino, &mut Context<Kuulino>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |this, _, window, cx| {
        this.focus.focus(window, cx);
        action(this, cx);
    })
}

/// Un bouton de l'écran, avec sa touche en infobulle.
pub fn bouton(
    id: &'static str,
    texte: &'static str,
    touche: &'static str,
    cx: &mut Context<Kuulino>,
    action: impl Fn(&mut Kuulino, &mut Context<Kuulino>) + 'static,
) -> Button {
    Button::new(id)
        .label(texte)
        .tooltip(touche)
        .h(px(44.))
        .px_5()
        .text_size(px(16.))
        .on_click(au_clic(cx, action))
}

/// L'action principale de l'écran.
pub fn bouton_principal(
    id: &'static str,
    texte: &'static str,
    touche: &'static str,
    cx: &mut Context<Kuulino>,
    action: impl Fn(&mut Kuulino, &mut Context<Kuulino>) + 'static,
) -> Button {
    bouton(id, texte, touche, cx, action)
        .primary()
        .font_weight(FontWeight::SEMIBOLD)
}

/// Marque le bouton choisi parmi plusieurs d'un contour lumineux : le fond seul se confondrait
/// avec le survol.
pub fn choisi(bouton: Button, choisi: bool) -> Button {
    bouton
        .selected(choisi)
        .when(choisi, |b| b.border_color(rgb(LUMINEUX)))
}

/// Un bouton de l'en-tête d'une séance : une icône, son nom et sa touche en infobulle.
pub fn bouton_icone(
    id: &'static str,
    icone: IconName,
    nom: &'static str,
    cx: &mut Context<Kuulino>,
    action: impl Fn(&mut Kuulino, &mut Context<Kuulino>) + 'static,
) -> Button {
    Button::new(id)
        .ghost()
        .icon(icone)
        .tooltip(nom)
        .size(px(40.))
        .on_click(au_clic(cx, action))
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

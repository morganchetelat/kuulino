//! Le seuil sur un cadran façon accordeur, et sa courbe séance après séance.

use std::{f64::consts::PI, time::Duration};

use gpui::{
    Animation, AnimationExt as _, Background, Bounds, Div, ElementId, HighlightStyle, LineCap,
    LineJoin, PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions, StyledText, Window,
    canvas, div, ease_out_quint, linear_color_stop, linear_gradient, point, prelude::*, px, quad,
    rgb, size,
};
use kuulino_exercices::haut_ou_bas::Progression;

use crate::ui::{BORDURE, DISCRET, LUMINEUX, PANNEAU, TRAIT, decimal};

/// Rayon du cadran, en pixels. Les graduations vont de 50 cents (à gauche) à 1 cent,
/// presque toute la plage de l'escalier : le seuil ne sort jamais du cadran.
const RAYON: f32 = 140.;
const LARGEUR: f32 = 2. * (RAYON + 30.);
const CENTRE_Y: f32 = RAYON + 26.;
const HAUTEUR: f32 = CENTRE_Y + 22.;
const LARGE: f64 = 50.;
const FIN: f64 = 1.;
const GRADUATIONS: [f64; 12] = [50., 30., 20., 10., 9., 8., 7., 6., 5., 3., 2., 1.];
/// Part de l'arc donnée à chaque zone, de gauche à droite. L'échelle est logarithmique dans
/// chaque zone, mais 5 à 10 cents, là où se joue la progression, prend plus de la moitié de
/// l'arc ; les extrêmes sont tassés sur les bords.
const ZONES: [(f64, f64); 4] = [(LARGE, 0.), (10., 0.22), (5., 0.78), (FIN, 1.)];

/// Le cadran d'une fin de séance. L'aiguille part du niveau des dernières séances et va
/// jusqu'au seuil du jour ; `id` distingue les séances pour rejouer l'animation.
pub fn cadran(id: impl Into<ElementId>, progression: &Progression) -> impl IntoElement {
    let seuil = progression.seuil;
    let depart = progression
        .depart()
        .filter(|_| progression.seuils.len() > 1);
    let depuis = progression.recent.unwrap_or(LARGE);
    div().with_animation(
        id,
        Animation::new(Duration::from_millis(1400)).with_easing(ease_out_quint()),
        move |d, k| {
            // Interpolation sur l'échelle logarithmique du cadran.
            let aiguille =
                seuil.map(|s| (depuis.ln() + (s.ln() - depuis.ln()) * f64::from(k)).exp());
            d.child(cadran_a(seuil, depart, aiguille))
        },
    )
}

fn cadran_a(seuil: Option<f64>, depart: Option<f64>, aiguille: Option<f64>) -> Div {
    let etiquettes = GRADUATIONS.map(|v| {
        let p = position(point(px(0.), px(0.)), v, RAYON + 16.);
        div()
            .absolute()
            .left(p.x - px(15.))
            .top(p.y - px(9.))
            .w(px(30.))
            .text_center()
            .text_xs()
            .text_color(rgb(DISCRET))
            .child(format!("{v}"))
    });
    let chiffre = aiguille.map_or("—".into(), |v| decimal(v, 1));
    let unite = aiguille.map(|_| div().text_sm().text_color(rgb(DISCRET)).child("cents"));
    div()
        .relative()
        .w(px(LARGEUR))
        .h(px(HAUTEUR))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    peindre_cadran(bounds, depart, seuil, aiguille, window)
                },
            )
            .absolute()
            .size_full(),
        )
        .children(etiquettes)
        .child(
            div()
                .absolute()
                .top(px(CENTRE_Y - 100.))
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .child(div().text_size(px(56.)).child(chiffre))
                .children(unite),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .w_full()
                .px(px(32.))
                .flex()
                .justify_between()
                .text_xs()
                .text_color(rgb(DISCRET))
                .child("large")
                .child("fin"),
        )
}

/// Point du cadran pour un écart en cents, à `rayon` du centre.
/// Position d'un écart sur l'arc, de 0 (à gauche) à 1 (à droite).
fn fraction(cents: f64) -> f64 {
    let cents = cents.clamp(FIN, LARGE);
    ZONES.windows(2).find(|z| cents >= z[1].0).map_or(1., |z| {
        let ((haut, a), (bas, b)) = (z[0], z[1]);
        a + (b - a) * (haut.ln() - cents.ln()) / (haut.ln() - bas.ln())
    })
}

fn position(origine: Point<Pixels>, cents: f64, rayon: f32) -> Point<Pixels> {
    let t = fraction(cents);
    let angle = PI * (1. - t);
    point(
        origine.x + px(LARGEUR / 2. + rayon * angle.cos() as f32),
        origine.y + px(CENTRE_Y - rayon * angle.sin() as f32),
    )
}

fn peindre_cadran(
    bounds: Bounds<Pixels>,
    depart: Option<f64>,
    seuil: Option<f64>,
    aiguille: Option<f64>,
    window: &mut Window,
) {
    let o = bounds.origin;
    // Graduations fines, puis principales.
    let mut v = FIN;
    while v <= LARGE {
        trait_droit(
            window,
            position(o, v, RAYON),
            position(o, v, RAYON - 5.),
            1.,
            rgb(BORDURE),
        );
        v += if v < 5. {
            1.
        } else if v < 10. {
            0.5
        } else if v < 20. {
            2.
        } else {
            10.
        };
    }
    for v in GRADUATIONS {
        trait_droit(
            window,
            position(o, v, RAYON),
            position(o, v, RAYON - 12.),
            1.5,
            rgb(TRAIT),
        );
    }

    // Le chemin parcouru depuis la première séance, en arc lumineux.
    if let (Some(depart), Some(seuil)) = (depart, seuil) {
        if depart > seuil {
            let r = RAYON - 24.;
            let arc: Vec<_> = (0..=40)
                .map(|i| {
                    let k = f64::from(i) / 40.;
                    position(o, (depart.ln() + (seuil.ln() - depart.ln()) * k).exp(), r)
                })
                .collect();
            for (largeur, alpha) in [(14., 0.05), (10., 0.1)] {
                trait_continu(window, &arc, largeur, rgb(LUMINEUX).alpha(alpha).into());
            }
            let degrade = linear_gradient(
                90.,
                linear_color_stop(rgb(DISCRET).alpha(0.35), 0.),
                linear_color_stop(rgb(LUMINEUX), 1.),
            );
            trait_continu(window, &arc, 6., degrade);
        }
        let p = position(o, depart, RAYON - 24.);
        rond(window, p, 4., rgb(DISCRET), None);
    }

    if let Some(v) = aiguille {
        let pied = position(o, v, RAYON - 44.);
        let pointe = position(o, v, RAYON - 2.);
        for (largeur, alpha) in [(11., 0.06), (7., 0.14)] {
            trait_droit(window, pied, pointe, largeur, rgb(LUMINEUX).alpha(alpha));
        }
        trait_droit(window, pied, pointe, 3., rgb(LUMINEUX));
    }
}

/// La courbe d'une mesure en cents, une séance par point, la dernière mise en lumière.
pub fn courbe(
    seuils: &[f64],
    premiere: String,
    derniere: String,
    largeur: f32,
    hauteur: f32,
) -> Div {
    let seuils = seuils.to_vec();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(largeur))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| peindre_courbe(bounds, &seuils, window),
            )
            .w(px(largeur))
            .h(px(hauteur)),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(rgb(DISCRET))
                .child(premiere)
                .child(derniere),
        )
}

fn peindre_courbe(bounds: Bounds<Pixels>, seuils: &[f64], window: &mut Window) {
    if seuils.len() < 2 {
        return;
    }
    let marge = px(8.);
    let haut = bounds.top() + marge;
    let bas = bounds.bottom();
    let min = seuils.iter().copied().fold(f64::INFINITY, f64::min) / 1.15;
    let max = seuils.iter().copied().fold(0., f64::max) * 1.15;
    let pas = (bounds.size.width - marge * 2.) / (seuils.len() - 1) as f32;
    let points: Vec<_> = seuils
        .iter()
        .enumerate()
        .map(|(i, s)| {
            // Échelle logarithmique : de 10 à 8 cents compte autant que de 5 à 4.
            let t = ((max.ln() - s.ln()) / (max.ln() - min.ln())) as f32;
            point(
                bounds.left() + marge + pas * i as f32,
                haut + (bas - haut - marge) * t,
            )
        })
        .collect();

    // Courbe lissée (Catmull-Rom) qui passe par chaque séance.
    let lisse = |chemin: &mut PathBuilder| {
        chemin.move_to(points[0]);
        for i in 0..points.len() - 1 {
            let p0 = points[i.saturating_sub(1)];
            let (p1, p2) = (points[i], points[i + 1]);
            let p3 = points[(i + 2).min(points.len() - 1)];
            chemin.cubic_bezier_to(
                p2,
                p1 + point((p2.x - p0.x) / 6., (p2.y - p0.y) / 6.),
                p2 - point((p3.x - p1.x) / 6., (p3.y - p1.y) / 6.),
            );
        }
    };
    let mut aire = PathBuilder::fill();
    lisse(&mut aire);
    aire.line_to(point(points[points.len() - 1].x, bas));
    aire.line_to(point(points[0].x, bas));
    aire.close();
    if let Ok(aire) = aire.build() {
        let degrade = linear_gradient(
            180.,
            linear_color_stop(rgb(LUMINEUX).alpha(0.14), 0.),
            linear_color_stop(rgb(LUMINEUX).alpha(0.), 1.),
        );
        window.paint_path(aire, degrade);
    }
    let mut ligne = trace(2.);
    lisse(&mut ligne);
    if let Ok(ligne) = ligne.build() {
        window.paint_path(ligne, rgb(0xc9ccd3));
    }

    let (derniere, precedentes) = points.split_last().expect("au moins deux points");
    for &p in precedentes {
        rond(window, p, 3.5, rgb(PANNEAU), Some(rgb(DISCRET)));
    }
    for (r, alpha) in [(10., 0.06), (8., 0.14)] {
        rond(window, *derniere, r, rgb(LUMINEUX).alpha(alpha), None);
    }
    rond(window, *derniere, 5.5, rgb(LUMINEUX), None);
}

/// La phrase sous le cadran, avec le gain mis en lumière.
pub fn phrase(progression: &Progression) -> StyledText {
    let Some(seuil) = progression.seuil else {
        return StyledText::new(
            "Séance trop courte pour estimer ton seuil (il faut 40 à 60 essais).",
        );
    };
    let Some(recent) = progression.recent else {
        return StyledText::new("Ta mesure de départ. On la suivra séance après séance.");
    };
    let gain = progression.depart().map_or(0., |d| d - seuil);
    let gain_texte = format!("{} cents", decimal(gain, 1));
    let gagne = gain >= 0.1;
    let recent_texte = decimal(recent, 1);
    let ecart = seuil - recent;
    let debut = if ecart <= -0.05 {
        if gagne {
            let texte = format!("{gain_texte} gagnés depuis ta première séance avec ce son.");
            return en_lumiere(texte, 0..gain_texte.len());
        }
        format!("Mieux que tes dernières séances ({recent_texte}).")
    } else if ecart < 0.05 {
        format!("Comme tes dernières séances ({recent_texte}).")
    } else if gagne {
        format!("Au-dessus de tes dernières séances ({recent_texte}), ça arrive.")
    } else {
        format!(
            "Au-dessus de tes dernières séances ({recent_texte}), ça arrive d'une séance à l'autre."
        )
    };
    if !gagne {
        return StyledText::new(debut);
    }
    let debut = format!("{debut} Depuis le début : ");
    let n = debut.len();
    en_lumiere(
        format!("{debut}{gain_texte} gagnés."),
        n..n + gain_texte.len(),
    )
}

/// Le texte, avec la plage d'octets `plage` en couleur lumineuse.
fn en_lumiere(texte: String, plage: std::ops::Range<usize>) -> StyledText {
    let style = HighlightStyle {
        color: Some(rgb(LUMINEUX).into()),
        ..Default::default()
    };
    StyledText::new(texte).with_highlights([(plage, style)])
}

fn trace(largeur: f32) -> PathBuilder {
    PathBuilder::stroke(px(largeur)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: largeur,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }))
}

fn trait_droit(
    window: &mut Window,
    a: Point<Pixels>,
    b: Point<Pixels>,
    largeur: f32,
    couleur: Rgba,
) {
    trait_continu(window, &[a, b], largeur, couleur.into());
}

pub fn trait_continu(
    window: &mut Window,
    points: &[Point<Pixels>],
    largeur: f32,
    fond: Background,
) {
    let mut chemin = trace(largeur);
    chemin.move_to(points[0]);
    for &p in &points[1..] {
        chemin.line_to(p);
    }
    if let Ok(chemin) = chemin.build() {
        window.paint_path(chemin, fond);
    }
}

fn rond(window: &mut Window, centre: Point<Pixels>, rayon: f32, fond: Rgba, bord: Option<Rgba>) {
    let r = px(rayon);
    window.paint_quad(quad(
        Bounds::new(centre - point(r, r), size(r * 2., r * 2.)),
        r,
        fond,
        px(if bord.is_some() { 1.5 } else { 0. }),
        bord.unwrap_or(fond),
        Default::default(),
    ));
}

//! Des cordes qui vibrent : le dessin des cartes de l'accueil et des notes qu'on écoute.

use std::f32::consts::{PI, TAU};

use gpui::{IntoElement, PathBuilder, Pixels, Point, Rgba, Styled, canvas, point, px};

use crate::progres::trait_continu;

/// Vibrations dessinées par seconde. Bien trop lent pour une vraie corde, et le même pour
/// toutes les notes : le dessin ne dit pas laquelle est la plus haute.
const OSCILLATIONS: f32 = 7.;
const POINTS: usize = 64;

/// Une corde tendue sur toute la largeur. `amplitude` est en pixels et `instant` en secondes.
/// Le halo montre toute l'étendue de la vibration, la ligne sa position à cet instant.
pub fn corde(couleur: Rgba, amplitude: f32, instant: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let milieu = bounds.center().y;
            let ligne = |hauteur: f32| -> Vec<Point<Pixels>> {
                (0..=POINTS)
                    .map(|i| {
                        let x = i as f32 / POINTS as f32;
                        let ventre = (PI * x).sin();
                        point(
                            bounds.left() + bounds.size.width * x,
                            milieu + px(hauteur * ventre),
                        )
                    })
                    .collect()
            };
            if amplitude > 0.5 {
                let mut halo = PathBuilder::fill();
                let (haut, bas) = (ligne(-amplitude), ligne(amplitude));
                halo.move_to(haut[0]);
                for &p in haut[1..].iter().chain(bas.iter().rev()) {
                    halo.line_to(p);
                }
                halo.close();
                if let Ok(halo) = halo.build() {
                    window.paint_path(halo, couleur.alpha(0.14));
                }
            }
            let position = amplitude * (TAU * OSCILLATIONS * instant).cos();
            trait_continu(window, &ligne(position), 2.5, couleur.into());
        },
    )
    .size_full()
}

/// Deux notes jouées ensemble : à gauche elles frottent et le son enfle et retombe, à droite
/// elles sont accordées et le son est lisse.
pub fn frottement(couleur: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            const BARRES: usize = 72;
            let pas = bounds.size.width / BARRES as f32;
            for i in 0..BARRES {
                let x = (i as f32 + 0.5) / BARRES as f32;
                // Les battements ralentissent en approchant du juste, puis disparaissent.
                let calme = ((x - 0.55) / 0.2).clamp(0., 1.);
                let bat = (PI * 9. * x * (1. - 0.45 * x)).cos().abs();
                let niveau = (bat + (0.62 - bat) * calme).max(0.05);
                let demi = bounds.size.height * 0.5 * niveau;
                let centre = point(bounds.left() + pas * (i as f32 + 0.5), bounds.center().y);
                trait_continu(
                    window,
                    &[centre - point(px(0.), demi), centre + point(px(0.), demi)],
                    2.5,
                    couleur.alpha(0.35 + 0.65 * calme).into(),
                );
            }
        },
    )
    .size_full()
}

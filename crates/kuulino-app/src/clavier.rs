//! Un clavier de piano dessiné, avec quelques touches allumées.

use gpui::{Div, div, prelude::*, px, rgb};

use crate::ui::{FOND, PANNEAU};

const BLANCHE: u32 = 0xd8d2c6;

fn est_noire(midi: u8) -> bool {
    matches!(midi % 12, 1 | 3 | 6 | 8 | 10)
}

/// Les touches de `plage`, bornes comprises et toutes deux blanches. `allumees` donne la note
/// MIDI et la couleur de chaque touche allumée.
pub fn clavier(plage: (u8, u8), (largeur, hauteur): (f32, f32), allumees: &[(u8, u32)]) -> Div {
    let couleur = |midi: u8, repos: u32| {
        let allumee = allumees.iter().rev().find(|(note, _)| *note == midi);
        rgb(allumee.map_or(repos, |&(_, couleur)| couleur))
    };
    let blanches = (plage.0..=plage.1).filter(|&m| !est_noire(m)).count();
    let pas = largeur / blanches as f32;
    // Nombre de touches blanches à gauche de la note.
    let rang = |midi: u8| (plage.0..midi).filter(|&m| !est_noire(m)).count() as f32;
    let blanche = |midi: u8| {
        div()
            .absolute()
            .left(px(pas * rang(midi) + 1.))
            .w(px(pas - 2.))
            .h_full()
            .rounded_b(px(6.))
            .bg(couleur(midi, BLANCHE))
    };
    let noire = |midi: u8| {
        let l = pas * 0.6;
        div()
            .absolute()
            .left(px(pas * rang(midi) - l / 2.))
            .w(px(l))
            .h(px(hauteur * 0.62))
            .rounded_b(px(4.))
            .border_2()
            .border_t_0()
            .border_color(rgb(PANNEAU))
            .bg(couleur(midi, FOND))
    };
    // Les noires après les blanches, pour passer devant.
    div()
        .relative()
        .w(px(largeur))
        .h(px(hauteur))
        .children((plage.0..=plage.1).filter(|&m| !est_noire(m)).map(blanche))
        .children((plage.0..=plage.1).filter(|&m| est_noire(m)).map(noire))
}

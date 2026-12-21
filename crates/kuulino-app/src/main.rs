#![cfg_attr(target_family = "wasm", no_main)]

//! Le cadre de l'app : l'accueil, l'en-tête et le pied, la pause et les touches communes
//! aux séances. Chaque exercice a son module, avec son état, ses touches et ses écrans.

mod accord;
mod haut_ou_bas;
mod progres;
mod seance;
mod son;
mod stockage;
mod ui;

use std::borrow::Cow;

use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent,
    SharedString, Stateful, TitlebarOptions, Window, WindowOptions, div, prelude::*, px, rgb,
};
use kuulino_exercices::{accord_juste, haut_ou_bas as hob};

use seance::{Carnet, Seance, maintenant_ms};
use son::Son;
use stockage::Stockage;
use ui::{CHAUD, DISCRET, FOND, PANNEAU, TEXTE, bouton};

#[derive(Clone, Copy)]
enum Sorte {
    HautOuBas,
    Accord,
}

impl Sorte {
    fn nom(self) -> &'static str {
        match self {
            Self::HautOuBas => "Haut ou bas",
            Self::Accord => "Accord juste",
        }
    }
}

enum Ecran {
    Accueil,
    Seance(Seance, Exercice),
    BilanHautOuBas(hob::Bilan),
    BilanAccord(accord_juste::Bilan),
}

enum Exercice {
    HautOuBas(haut_ou_bas::EnCours),
    Accord(accord::EnCours),
}

struct Kuulino {
    focus: FocusHandle,
    carnet: Carnet,
    son: Son,
    avertissement: Option<SharedString>,
    /// Bilans des séances, recalculés à l'ouverture et à chaque fin de séance.
    bilans: Vec<hob::Bilan>,
    bilans_accord: Vec<accord_juste::Bilan>,
    ecran: Ecran,
}

impl Kuulino {
    fn new(focus: FocusHandle) -> Self {
        let (stockage, journal, avertissement) = Stockage::ouvrir();
        Self {
            focus,
            bilans: hob::bilans(&journal),
            bilans_accord: accord_juste::bilans(&journal),
            carnet: Carnet::new(stockage, journal),
            son: Son::default(),
            avertissement: avertissement.map(Into::into),
            ecran: Ecran::Accueil,
        }
    }

    fn commencer(&mut self, sorte: Sorte, cx: &mut Context<Self>) {
        if !self.son.ouvrir() {
            cx.notify();
            return;
        }
        let maintenant = maintenant_ms();
        let seance = Seance::new(&self.carnet.stockage.appareil, maintenant);
        let exercice = match sorte {
            Sorte::HautOuBas => Exercice::HautOuBas(haut_ou_bas::EnCours::new(maintenant)),
            Sorte::Accord => Exercice::Accord(accord::EnCours::new(maintenant)),
        };
        self.ecran = Ecran::Seance(seance, exercice);
        self.ecouter(true, cx);
    }

    /// Joue la question en cours. `compter` est faux quand on la rejoue après une pause.
    fn ecouter(&mut self, compter: bool, cx: &mut Context<Self>) {
        match &self.ecran {
            Ecran::Seance(_, Exercice::HautOuBas(_)) => self.haut_ou_bas_ecouter(compter, cx),
            Ecran::Seance(_, Exercice::Accord(_)) => self.accord_ecouter(compter, cx),
            _ => {}
        }
    }

    fn reecouter(&mut self, cx: &mut Context<Self>) {
        match &self.ecran {
            Ecran::Seance(_, Exercice::HautOuBas(_)) => self.haut_ou_bas_ecouter(true, cx),
            Ecran::Seance(_, Exercice::Accord(_)) => self.accord_reecouter(cx),
            _ => {}
        }
    }

    /// Passe à la question suivante, une fois l'essai en cours enregistré.
    fn continuer(&mut self, cx: &mut Context<Self>) {
        if !self.carnet.a_jour() {
            cx.notify();
            return;
        }
        let Ecran::Seance(seance, exercice) = &mut self.ecran else {
            return;
        };
        if seance.finie() {
            self.terminer(cx);
            return;
        }
        seance.ecoutes = 0;
        match exercice {
            Exercice::HautOuBas(courant) => courant.suivante(),
            Exercice::Accord(courant) => courant.suivante(),
        }
        self.ecouter(true, cx);
    }

    /// Met la séance en pause en coupant le son, ou la reprend en rejouant la question.
    fn basculer_pause(&mut self, cx: &mut Context<Self>) {
        let Ecran::Seance(seance, exercice) = &mut self.ecran else {
            return;
        };
        if seance.basculer_pause() {
            match exercice {
                Exercice::HautOuBas(courant) => courant.suspendre(),
                Exercice::Accord(courant) => courant.suspendre(),
            }
            self.couper_son(cx);
            return;
        }
        match exercice {
            Exercice::HautOuBas(_) => self.haut_ou_bas_reprendre(cx),
            Exercice::Accord(_) => self.accord_reprendre(cx),
        }
        cx.notify();
    }

    /// Coupe le son en cours sans arrêter la séance. Réécouter ou régler le relance.
    fn couper_son(&mut self, cx: &mut Context<Self>) {
        self.son.couper();
        cx.notify();
    }

    fn en_pause(&self) -> bool {
        matches!(&self.ecran, Ecran::Seance(seance, _) if seance.en_pause())
    }

    /// Termine la séance, sauf si un essai reste impossible à enregistrer : la séance reste
    /// alors ouverte pour qu'il ne se perde pas.
    fn terminer(&mut self, cx: &mut Context<Self>) {
        if !self.carnet.a_jour() {
            cx.notify();
            return;
        }
        let (seance, exercice) = match std::mem::replace(&mut self.ecran, Ecran::Accueil) {
            Ecran::Seance(seance, exercice) => (seance, exercice),
            autre => {
                self.ecran = autre;
                return;
            }
        };
        self.son.fermer();
        self.bilans = hob::bilans(&self.carnet.journal);
        self.bilans_accord = accord_juste::bilans(&self.carnet.journal);
        self.ecran = match exercice {
            Exercice::HautOuBas(_) => self
                .bilans
                .iter()
                .find(|bilan| bilan.seance == seance.id)
                .cloned()
                .map_or(Ecran::Accueil, Ecran::BilanHautOuBas),
            Exercice::Accord(_) => self
                .bilans_accord
                .iter()
                .find(|bilan| bilan.seance == seance.id)
                .cloned()
                .map_or(Ecran::Accueil, Ecran::BilanAccord),
        };
        cx.notify();
    }

    fn touche(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        // Cmd-1 ou Ctrl-R sont des raccourcis du système, pas des réponses.
        if event.keystroke.modifiers.modified() {
            return;
        }
        let touche = event.keystroke.key.as_str();
        let en_pause = self.en_pause();
        match (&self.ecran, touche) {
            (Ecran::Seance(..), "p") => self.basculer_pause(cx),
            (Ecran::Seance(..), "escape") => self.terminer(cx),
            _ if en_pause => return,
            (Ecran::Accueil, "1") => self.commencer(Sorte::HautOuBas, cx),
            (Ecran::Accueil, "2") => self.commencer(Sorte::Accord, cx),
            (Ecran::BilanHautOuBas(_), "enter" | "space") => self.commencer(Sorte::HautOuBas, cx),
            (Ecran::BilanAccord(_), "enter" | "space") => self.commencer(Sorte::Accord, cx),
            (Ecran::BilanHautOuBas(_) | Ecran::BilanAccord(_), "escape") => {
                self.ecran = Ecran::Accueil;
                cx.notify();
            }
            (Ecran::Seance(..), "r") => self.reecouter(cx),
            (Ecran::Seance(..), "s") => self.couper_son(cx),
            (Ecran::Seance(_, Exercice::HautOuBas(_)), _) => {
                if !self.haut_ou_bas_touche(touche, cx) {
                    return;
                }
            }
            (Ecran::Seance(_, Exercice::Accord(_)), _) => {
                if !self.accord_touche(touche, cx) {
                    return;
                }
            }
            _ => return,
        }
        // Dans le navigateur, une Entrée laissée au navigateur revient en seconde Entrée,
        // qui passerait l'accord tout juste validé.
        cx.stop_propagation();
    }

    fn entete(&self) -> Div {
        let (sorte, progression) = match &self.ecran {
            Ecran::Accueil => (None, None),
            Ecran::Seance(seance, Exercice::HautOuBas(courant)) => {
                (Some(Sorte::HautOuBas), Some(courant.entete(seance)))
            }
            Ecran::Seance(seance, Exercice::Accord(courant)) => {
                (Some(Sorte::Accord), Some(courant.entete(seance)))
            }
            Ecran::BilanHautOuBas(_) => (Some(Sorte::HautOuBas), None),
            Ecran::BilanAccord(_) => (Some(Sorte::Accord), None),
        };
        let progression = progression.map(|p| match self.en_pause() {
            true => p + " · en pause",
            false => p,
        });
        div()
            .flex()
            .justify_between()
            .px_6()
            .py_3()
            .bg(rgb(PANNEAU))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Kuulino"))
                    .children(sorte.map(|s| div().text_color(rgb(DISCRET)).child(s.nom()))),
            )
            .children(progression.map(|p| div().text_color(rgb(DISCRET)).child(p)))
    }

    fn pied(&self) -> Div {
        let aide = match &self.ecran {
            _ if self.en_pause() => "P : reprendre   Échap : terminer",
            Ecran::Accueil => "1 : haut ou bas   2 : accord juste",
            Ecran::BilanHautOuBas(_) | Ecran::BilanAccord(_) => {
                "Entrée : nouvelle séance   Échap : accueil"
            }
            Ecran::Seance(_, Exercice::HautOuBas(courant)) => courant.aide(),
            Ecran::Seance(_, Exercice::Accord(courant)) => courant.aide(),
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_6()
            .py_3()
            .text_sm()
            .children(
                [&self.carnet.erreur, &self.son.erreur]
                    .into_iter()
                    .flatten()
                    .map(|e| div().text_color(rgb(CHAUD)).child(e.clone())),
            )
            .children(
                self.avertissement
                    .clone()
                    .map(|a| div().text_color(rgb(DISCRET)).child(a)),
            )
            .child(div().text_color(rgb(DISCRET)).child(aide))
    }

    fn pause_vue(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .child(
                div()
                    .text_size(px(32.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("En pause"),
            )
            .child(
                div()
                    .text_color(rgb(DISCRET))
                    .child("Le son est coupé et le temps de la séance est arrêté."),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .pt_2()
                    .child(
                        bouton("reprendre", "Reprendre (P)")
                            .on_click(cx.listener(|this, _, _, cx| this.basculer_pause(cx))),
                    )
                    .child(bouton_terminer(cx)),
            )
    }
}

/// Les boutons d'une séance : ceux de l'écran, puis silence, pause et terminer.
fn barre_seance(
    boutons: impl IntoIterator<Item = Stateful<Div>>,
    cx: &mut Context<Kuulino>,
) -> Div {
    div()
        .flex()
        .gap_3()
        .children(boutons)
        .child(
            bouton("silence", "Silence (S)")
                .on_click(cx.listener(|this, _, _, cx| this.couper_son(cx))),
        )
        .child(
            bouton("pause", "Pause (P)")
                .on_click(cx.listener(|this, _, _, cx| this.basculer_pause(cx))),
        )
        .child(bouton_terminer(cx))
}

fn bouton_terminer(cx: &mut Context<Kuulino>) -> Stateful<Div> {
    bouton("terminer", "Terminer (Échap)").on_click(cx.listener(|this, _, _, cx| this.terminer(cx)))
}

fn bouton_reecouter(cx: &mut Context<Kuulino>) -> Stateful<Div> {
    bouton("reecouter", "Réécouter (R)").on_click(cx.listener(|this, _, _, cx| this.reecouter(cx)))
}

fn bouton_suivant(cx: &mut Context<Kuulino>) -> Stateful<Div> {
    bouton("suivant", "Suivant (Entrée)").on_click(cx.listener(|this, _, _, cx| this.continuer(cx)))
}

impl Render for Kuulino {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contenu = match &self.ecran {
            _ if self.en_pause() => self.pause_vue(cx),
            Ecran::Accueil => div()
                .flex()
                .gap_6()
                .child(haut_ou_bas::carte_accueil(&self.bilans, cx))
                .child(accord::carte_accueil(&self.bilans_accord, cx)),
            Ecran::Seance(_, Exercice::HautOuBas(courant)) => courant.vue(cx),
            Ecran::Seance(_, Exercice::Accord(courant)) => courant.vue(cx),
            Ecran::BilanHautOuBas(bilan) => haut_ou_bas::bilan_vue(&self.bilans, bilan, cx),
            Ecran::BilanAccord(bilan) => accord::bilan_vue(&self.bilans_accord, bilan, cx),
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.touche(event, cx)))
            // Le curseur d'« Accord juste » suit le pointeur partout dans la fenêtre tant que
            // le bouton est tenu.
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.accord_glisser(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.accord_lacher()),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(FOND))
            .text_color(rgb(TEXTE))
            .font_family("IBM Plex Sans")
            .child(self.entete())
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .p_8()
                    .child(contenu),
            )
            .child(self.pied())
    }
}

fn open(cx: &mut App) {
    let polices = [
        include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice(),
        include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
    ];
    if let Err(erreur) = cx
        .text_system()
        .add_fonts(polices.map(Cow::Borrowed).into())
    {
        log::error!("polices : {erreur:#}");
    }
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Kuulino".into()),
            ..Default::default()
        }),
        #[cfg(not(target_family = "wasm"))]
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(920.), px(640.)),
            cx,
        ))),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            Kuulino::new(focus)
        })
    })
    .detach_and_log_err(cx);
    // Fermer la fenêtre quitte l'app : sans menu, macOS la laisserait tourner sans fenêtre.
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    cx.activate(true);
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    gpui_platform::application().run(open);
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    gpui_platform::single_threaded_web().run(open);
}

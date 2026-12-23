#![cfg_attr(target_family = "wasm", no_main)]

//! Le cadre de l'app : l'accueil, l'en-tête et le pied, la pause et les touches communes
//! aux séances. Chaque exercice a son module, avec son état, ses touches et ses écrans.

mod accord;
mod clavier;
mod corde;
mod haut_ou_bas;
mod intervalles;
mod progres;
mod seance;
mod son;
mod stockage;
mod ui;

use std::borrow::Cow;

use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent,
    SharedString, TitlebarOptions, Window, WindowOptions, div, prelude::*, px, rgb,
};
use gpui_kit::{
    assets::IconName,
    component::{Sizable as _, button::Button, progress::Progress},
};
use kuulino_audio::Instrument;
use kuulino_core::hauteur::midi_hz;
use kuulino_exercices::{accord_juste, haut_ou_bas as hob, intervalles as inter};

use seance::{Carnet, Seance, maintenant_ms};
use son::Son;
use stockage::Stockage;
use ui::{
    CHAUD, DISCRET, FOND, Icones, TEXTE, au_clic, bouton, bouton_icone, bouton_principal, choisi,
};

#[derive(Clone, Copy)]
enum Sorte {
    HautOuBas,
    Accord,
    Intervalles,
}

impl Sorte {
    fn nom(self) -> &'static str {
        match self {
            Self::HautOuBas => "Haut ou bas",
            Self::Accord => "Accord juste",
            Self::Intervalles => "Intervalles",
        }
    }
}

enum Ecran {
    Accueil,
    Seance(Seance, Exercice),
    BilanHautOuBas(hob::Bilan),
    BilanAccord(accord_juste::Bilan),
    BilanIntervalles(inter::Bilan),
}

enum Exercice {
    HautOuBas(haut_ou_bas::EnCours),
    Accord(accord::EnCours),
    Intervalles(intervalles::EnCours),
}

struct Kuulino {
    focus: FocusHandle,
    carnet: Carnet,
    son: Son,
    /// L'instrument des exercices dont les notes n'ont pas besoin de tenir.
    instrument: Instrument,
    avertissement: Option<SharedString>,
    /// Bilans des séances, recalculés à l'ouverture et à chaque fin de séance.
    bilans: Vec<hob::Bilan>,
    bilans_accord: Vec<accord_juste::Bilan>,
    bilans_intervalles: Vec<inter::Bilan>,
    /// Les intervalles ouverts, recalculés en même temps que les bilans.
    parcours: inter::Parcours,
    ecran: Ecran,
}

impl Kuulino {
    fn new(focus: FocusHandle) -> Self {
        let (stockage, journal, avertissement) = Stockage::ouvrir();
        Self {
            focus,
            bilans: hob::bilans(&journal),
            bilans_accord: accord_juste::bilans(&journal),
            bilans_intervalles: inter::bilans(&journal),
            parcours: inter::Parcours::relire(&journal),
            carnet: Carnet::new(stockage, journal),
            son: Son::default(),
            instrument: Instrument::Piano,
            avertissement: avertissement.map(Into::into),
            ecran: Ecran::Accueil,
        }
    }

    /// Change d'instrument et en fait entendre un accord, depuis le ré à vide.
    fn choisir_instrument(&mut self, instrument: Instrument, cx: &mut Context<Self>) {
        self.instrument = instrument;
        if self.son.ouvrir() {
            self.son.arpege(instrument, midi_hz(50));
        }
        cx.notify();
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
            Sorte::Intervalles => {
                Exercice::Intervalles(intervalles::EnCours::new(maintenant, self.parcours.clone()))
            }
        };
        self.ecran = Ecran::Seance(seance, exercice);
        self.ecouter(true, cx);
    }

    /// Joue la question en cours. `compter` est faux quand on la rejoue après une pause.
    fn ecouter(&mut self, compter: bool, cx: &mut Context<Self>) {
        match &self.ecran {
            Ecran::Seance(_, Exercice::HautOuBas(_)) => self.haut_ou_bas_ecouter(compter, cx),
            Ecran::Seance(_, Exercice::Accord(_)) => self.accord_ecouter(compter, cx),
            Ecran::Seance(_, Exercice::Intervalles(_)) => self.intervalles_ecouter(compter, cx),
            _ => {}
        }
    }

    fn reecouter(&mut self, cx: &mut Context<Self>) {
        match &self.ecran {
            Ecran::Seance(_, Exercice::HautOuBas(_)) => self.haut_ou_bas_ecouter(true, cx),
            Ecran::Seance(_, Exercice::Accord(_)) => self.accord_reecouter(cx),
            Ecran::Seance(_, Exercice::Intervalles(_)) => self.intervalles_ecouter(true, cx),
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
            Exercice::Intervalles(courant) => courant.suivante(),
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
                Exercice::Intervalles(courant) => courant.suspendre(),
            }
            self.couper_son(cx);
            return;
        }
        match exercice {
            Exercice::HautOuBas(_) => self.haut_ou_bas_reprendre(cx),
            Exercice::Accord(_) => self.accord_reprendre(cx),
            Exercice::Intervalles(_) => self.intervalles_reprendre(cx),
        }
        cx.notify();
    }

    /// Coupe le son en cours sans arrêter la séance. Réécouter, régler ou passer à la suite
    /// le relance.
    fn couper_son(&mut self, cx: &mut Context<Self>) {
        self.son.couper();
        match &mut self.ecran {
            Ecran::Seance(_, Exercice::HautOuBas(courant)) => courant.faire_silence(),
            Ecran::Seance(_, Exercice::Intervalles(courant)) => courant.faire_silence(),
            _ => {}
        }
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
        self.bilans_intervalles = inter::bilans(&self.carnet.journal);
        self.parcours = inter::Parcours::relire(&self.carnet.journal);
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
            Exercice::Intervalles(_) => self
                .bilans_intervalles
                .iter()
                .find(|bilan| bilan.seance == seance.id)
                .cloned()
                .map_or(Ecran::Accueil, Ecran::BilanIntervalles),
        };
        cx.notify();
    }

    fn touche(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        // Cmd-1 ou Ctrl-R sont des raccourcis du système, pas des réponses.
        if event.keystroke.modifiers.modified() {
            return;
        }
        let touche = event.keystroke.key.as_str();
        // Un bouton atteint avec Tab reçoit lui-même Entrée et Espace.
        if matches!(touche, "enter" | "space") && !self.focus.is_focused(window) {
            return;
        }
        let en_pause = self.en_pause();
        match (&self.ecran, touche) {
            (Ecran::Seance(..), "p") => self.basculer_pause(cx),
            (Ecran::Seance(..), "escape") => self.terminer(cx),
            _ if en_pause => return,
            (Ecran::Accueil, "1") => self.commencer(Sorte::HautOuBas, cx),
            (Ecran::Accueil, "2") => self.commencer(Sorte::Accord, cx),
            (Ecran::Accueil, "3") => self.commencer(Sorte::Intervalles, cx),
            (Ecran::BilanHautOuBas(_), "enter" | "space") => self.commencer(Sorte::HautOuBas, cx),
            (Ecran::BilanAccord(_), "enter" | "space") => self.commencer(Sorte::Accord, cx),
            (Ecran::BilanIntervalles(_), "enter" | "space") => {
                self.commencer(Sorte::Intervalles, cx)
            }
            (
                Ecran::BilanHautOuBas(_) | Ecran::BilanAccord(_) | Ecran::BilanIntervalles(_),
                "escape",
            ) => {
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
            (Ecran::Seance(_, Exercice::Intervalles(_)), _) => {
                if !self.intervalles_touche(touche, cx) {
                    return;
                }
            }
            _ => return,
        }
        // Dans le navigateur, une Entrée laissée au navigateur revient en seconde Entrée,
        // qui passerait l'accord tout juste validé.
        cx.stop_propagation();
    }

    /// L'en-tête d'une séance : quitter, le temps qui passe, couper le son et la pause.
    fn entete(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Ecran::Seance(seance, exercice) = &self.ecran else {
            return None;
        };
        let (sorte, detail) = match exercice {
            Exercice::HautOuBas(courant) => (Sorte::HautOuBas, courant.entete(seance)),
            Exercice::Accord(courant) => (Sorte::Accord, courant.entete(seance)),
            Exercice::Intervalles(courant) => (Sorte::Intervalles, courant.entete(seance)),
        };
        let (icone_pause, nom_pause) = match seance.en_pause() {
            true => (IconName::Play, "Reprendre (P)"),
            false => (IconName::Pause, "Pause (P)"),
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap_4()
                .px_4()
                .py_3()
                .child(bouton_icone(
                    "terminer",
                    IconName::X,
                    "Terminer (Échap)",
                    cx,
                    |this, cx| this.terminer(cx),
                ))
                .child(
                    div()
                        .w(px(220.))
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(sorte.nom()))
                        .child(div().text_sm().text_color(rgb(DISCRET)).child(detail)),
                )
                .child(
                    Progress::new("temps")
                        .flex_1()
                        .small()
                        .value(seance.avancement())
                        .accessibility_label("Temps de la séance"),
                )
                .child(
                    div()
                        .w(px(112.))
                        .text_right()
                        .text_sm()
                        .text_color(rgb(DISCRET))
                        .child(seance.temps()),
                )
                .child(bouton_icone(
                    "silence",
                    IconName::VolumeOff,
                    "Couper le son (S)",
                    cx,
                    |this, cx| this.couper_son(cx),
                ))
                .child(bouton_icone(
                    "pause",
                    icone_pause,
                    nom_pause,
                    cx,
                    |this, cx| this.basculer_pause(cx),
                )),
        )
    }

    /// Ce qui ne va pas, et l'avertissement du stockage sur l'accueil seulement.
    fn pied(&self) -> Div {
        let erreurs = [&self.carnet.erreur, &self.son.erreur];
        let avertissement = match &self.ecran {
            Ecran::Accueil => self.avertissement.clone(),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .px_6()
            .pb_4()
            .text_sm()
            .children(
                erreurs
                    .into_iter()
                    .flatten()
                    .map(|e| div().text_color(rgb(CHAUD)).child(e.clone())),
            )
            .children(avertissement.map(|a| div().text_color(rgb(DISCRET)).child(a)))
    }

    fn accueil_vue(&self, cx: &mut Context<Self>) -> Div {
        let instruments = Instrument::TOUS.map(|instrument| {
            let (nom, icone) = match instrument {
                Instrument::Piano => ("Piano", IconName::Piano),
                Instrument::Guitare => ("Guitare", IconName::Guitar),
                Instrument::Rhodes => ("Piano électrique", IconName::KeyboardMusic),
                Instrument::Harmonium => ("Harmonium", IconName::Wind),
            };
            Button::new(nom)
                .label(nom)
                .icon(icone)
                .h(px(40.))
                .px_4()
                .map(|b| choisi(b, instrument == self.instrument))
                .on_click(au_clic(cx, move |this, cx| {
                    this.choisir_instrument(instrument, cx)
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(32.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("On affine ton oreille ?"),
                    )
                    .child(
                        div()
                            .text_color(rgb(DISCRET))
                            .child("Dix minutes au casque, sans instrument."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(haut_ou_bas::carte_accueil(
                        &self.bilans,
                        self.instrument,
                        cx,
                    ))
                    .child(accord::carte_accueil(&self.bilans_accord, cx))
                    .child(intervalles::carte_accueil(
                        !self.bilans_intervalles.is_empty(),
                        &self.parcours,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .pr_2()
                            .text_color(rgb(DISCRET))
                            .child("Son (sauf Accord juste)"),
                    )
                    .children(instruments),
            )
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
                bouton_principal("reprendre", "Reprendre", "P", cx, |this, cx| {
                    this.basculer_pause(cx)
                })
                .mt_2(),
            )
    }
}

fn bouton_reecouter(cx: &mut Context<Kuulino>) -> Button {
    bouton("reecouter", "Réécouter", "R", cx, |this, cx| {
        this.reecouter(cx)
    })
    .icon(IconName::RotateCcw)
}

fn bouton_suivant(cx: &mut Context<Kuulino>) -> Button {
    bouton_principal("suivant", "Suivant", "Entrée", cx, |this, cx| {
        this.continuer(cx)
    })
}

/// Sous un bilan : revenir à l'accueil ou repartir pour une séance.
fn boutons_bilan(sorte: Sorte, cx: &mut Context<Kuulino>) -> Div {
    div()
        .pt_3()
        .flex()
        .gap_3()
        .child(bouton("accueil", "Accueil", "Échap", cx, |this, cx| {
            this.ecran = Ecran::Accueil;
            cx.notify();
        }))
        .child(bouton_principal(
            "nouvelle",
            "Nouvelle séance",
            "Entrée",
            cx,
            move |this, cx| this.commencer(sorte, cx),
        ))
}

impl Render for Kuulino {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contenu = match &self.ecran {
            _ if self.en_pause() => self.pause_vue(cx),
            Ecran::Accueil => self.accueil_vue(cx),
            Ecran::Seance(_, Exercice::HautOuBas(courant)) => courant.vue(cx),
            Ecran::Seance(_, Exercice::Accord(courant)) => courant.vue(cx),
            Ecran::Seance(_, Exercice::Intervalles(courant)) => courant.vue(cx),
            Ecran::BilanHautOuBas(bilan) => {
                haut_ou_bas::bilan_vue(&self.bilans, self.instrument, bilan, cx)
            }
            Ecran::BilanAccord(bilan) => accord::bilan_vue(&self.bilans_accord, bilan, cx),
            Ecran::BilanIntervalles(bilan) => intervalles::bilan_vue(&self.parcours, bilan, cx),
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.touche(event, window, cx)
                }),
            )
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
            .children(self.entete(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .px_8()
                    .py_4()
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
    gpui_kit::init(cx);
    ui::appliquer_theme(cx);
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("Kuulino".into()),
            ..Default::default()
        }),
        #[cfg(not(target_family = "wasm"))]
        window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
            None,
            gpui::size(px(960.), px(700.)),
            cx,
        ))),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            // Quand le bouton qui avait le focus disparaît, les touches reviennent à la fenêtre.
            cx.on_focus_lost(window, |this: &mut Kuulino, window, cx| {
                this.focus.focus(window, cx)
            })
            .detach();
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
    gpui_platform::application().with_assets(Icones).run(open);
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    gpui_platform::single_threaded_web()
        .with_assets(Icones)
        .run(open);
}

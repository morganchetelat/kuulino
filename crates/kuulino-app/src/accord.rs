//! Les écrans d'« Accord juste » : le curseur qui monte ou descend la note du doigt, la
//! réponse comparée à l'accord juste et à l'accordeur, puis le bilan.

use std::time::Duration;

use gpui::{
    Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, div, prelude::*,
    px, rgb,
};
use kuulino_audio::TIMBRE;
use kuulino_exercices::accord_juste::{
    AccordJuste, Bilan, Details, ID, Justesse, NOTE_DU_DOIGT, Question, VERSION,
};
use web_time::Instant;

use crate::{
    Ecran, Exercice, Kuulino, Sorte, barre_seance, bouton_reecouter, bouton_suivant, progres,
    seance::Seance,
    son::Son,
    ui::{
        BORDURE, BOUTON, CHAUD, DISCRET, FROID, LARGEUR_COURBE_CARTE, LUMINEUX, PANNEAU, TEXTE,
        bouton, carte, date_courte, decimal, signe, statistique,
    },
};

const HAUTEUR_CURSEUR: f32 = 240.;
const HAUTEUR_DOIGT: f32 = 16.;
/// Largeur de la règle de la réponse, de −50 à +50 cents.
const LARGEUR_REGLE: f32 = 560.;
const REGLE_CENTS: f64 = 50.;
/// Si le coup d'archet finit dans moins que ça, un réglage relance un nouveau coup plutôt
/// que de changer la hauteur d'une note qui s'éteint.
const FIN_DE_COUP: Duration = Duration::from_millis(300);

pub struct EnCours {
    exercice: AccordJuste,
    etape: Etape,
    /// Curseur tenu : position verticale du pointeur et décalage au moment de la prise.
    glisse: Option<(Pixels, f64)>,
}

enum Etape {
    /// La note du doigt se règle au curseur. `depuis` marque l'entrée de la note du doigt.
    Ajuste {
        question: Question,
        decalage: f64,
        depuis: Instant,
    },
    Revele {
        question: Question,
        decalage: f64,
        /// La version de l'accord qui sonne.
        ecoute: Version,
    },
}

/// La version de l'accord qu'on écoute après avoir répondu.
#[derive(Clone, Copy, PartialEq)]
enum Version {
    Toi,
    Juste,
    Accordeur,
}

impl EnCours {
    pub fn new(graine: u64) -> Self {
        let mut exercice = AccordJuste::new(graine);
        let etape = ajuste(exercice.question());
        Self {
            exercice,
            etape,
            glisse: None,
        }
    }

    pub fn suivante(&mut self) {
        self.etape = ajuste(self.exercice.question());
    }

    /// À la pause, le curseur est lâché.
    pub fn suspendre(&mut self) {
        self.glisse = None;
    }

    pub fn entete(&self, seance: &Seance) -> String {
        let numero = match self.etape {
            Etape::Revele { .. } => seance.essais,
            Etape::Ajuste { .. } => seance.essais + 1,
        };
        format!("Accord {numero} · {}", seance.temps())
    }

    pub fn aide(&self) -> &'static str {
        match self.etape {
            Etape::Ajuste { .. } => {
                "↑ ↓ ou glisser : régler   Entrée : c'est juste   R : réécouter   S : silence   \
                 P : pause   Échap : terminer"
            }
            Etape::Revele { .. } => {
                "R : ta version   J : sans frottement   T : accordeur   S : silence   \
                 Entrée : suivant   P : pause   Échap : terminer"
            }
        }
    }

    pub fn vue(&self, cx: &mut Context<Kuulino>) -> Div {
        match &self.etape {
            Etape::Ajuste {
                question, decalage, ..
            } => self.ajuste_vue(question, *decalage, cx),
            Etape::Revele {
                question,
                decalage,
                ecoute,
            } => revele_vue(question, *decalage, *ecoute, cx),
        }
    }

    fn ajuste_vue(&self, question: &Question, decalage: f64, cx: &mut Context<Kuulino>) -> Div {
        let accord = question.accord;
        let (bas, haut) = question.etendue();
        let position = ((decalage - bas) / (haut - bas)) as f32;
        let doigt_top = (1. - position) * (HAUTEUR_CURSEUR - HAUTEUR_DOIGT);
        let tenu = self.glisse.is_some();
        let curseur = div()
            .id("curseur")
            .relative()
            .w(px(72.))
            .h(px(HAUTEUR_CURSEUR))
            .rounded_lg()
            .bg(rgb(PANNEAU))
            .border_2()
            .border_color(rgb(BORDURE))
            .cursor_ns_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.accord_prendre(event.position.y, cx)
                }),
            )
            // La corde : le doigt glisse dessus.
            .child(
                div()
                    .absolute()
                    .left(px(34.))
                    .top_0()
                    .w(px(1.5))
                    .h_full()
                    .bg(rgb(BORDURE)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(6.))
                    .top(px(doigt_top))
                    .w(px(56.))
                    .h(px(HAUTEUR_DOIGT))
                    .rounded_md()
                    .bg(rgb(if tenu { LUMINEUX } else { TEXTE })),
            );
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .child(div().text_size(px(20.)).child(format!(
                "{} à vide, puis {} sur la corde de {}",
                majuscule(accord.basse),
                accord.haute,
                accord.corde
            )))
            .child(div().text_color(rgb(DISCRET)).child(format!(
                "Monte ou descends le {} jusqu'à ce que l'accord ne frotte plus.",
                accord.haute
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .text_color(rgb(DISCRET))
                    .child("plus haut")
                    .child(curseur)
                    .child("plus bas"),
            )
            .child(barre_seance(
                [
                    bouton("valider", "C'est juste (Entrée)")
                        .on_click(cx.listener(|this, _, _, cx| this.accord_valider(cx))),
                    bouton_reecouter(cx),
                ],
                cx,
            ))
    }
}

fn ajuste(question: Question) -> Etape {
    Etape::Ajuste {
        question,
        decalage: question.depart_cents,
        depuis: Instant::now(),
    }
}

fn en_cours(ecran: &mut Ecran) -> Option<(&mut Seance, &mut EnCours)> {
    match ecran {
        Ecran::Seance(seance, Exercice::Accord(courant)) => Some((seance, courant)),
        _ => None,
    }
}

/// Fait entendre l'accord avec la note du doigt à `decalage` : en changeant la hauteur
/// si le coup d'archet sonne encore, sinon par un nouveau coup sur les deux cordes.
fn sonner(son: &mut Son, question: &Question, decalage: f64) {
    if son.sonne_encore(FIN_DE_COUP) {
        son.changer_hauteur(NOTE_DU_DOIGT, question.haute_hz(decalage));
    } else {
        son.jouer(&question.coup(decalage));
    }
}

impl Kuulino {
    /// Rejoue la corde à vide, puis la note du doigt à son réglage actuel. `compter` est
    /// faux à la reprise après une pause : ce n'est pas une écoute demandée.
    pub(crate) fn accord_ecouter(&mut self, compter: bool, cx: &mut Context<Self>) {
        let Some((seance, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Etape::Ajuste {
            question,
            decalage,
            depuis,
        } = &mut courant.etape
        else {
            return;
        };
        let notes = question.notes(*decalage);
        if self.son.jouer(&notes).is_none() {
            cx.notify();
            return;
        }
        if compter {
            seance.ecoutes += 1;
        }
        *depuis = Instant::now() + Duration::from_secs_f64(notes[NOTE_DU_DOIGT].debut_s);
        cx.notify();
    }

    /// Réécoute : la question en réglage, sa propre version une fois la réponse donnée.
    pub(crate) fn accord_reecouter(&mut self, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        match courant.etape {
            Etape::Ajuste { .. } => self.accord_ecouter(true, cx),
            Etape::Revele { .. } => self.comparer(Version::Toi, cx),
        }
    }

    /// Fait réentendre après une pause ce qui sonnait avant.
    pub(crate) fn accord_reprendre(&mut self, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        match courant.etape {
            Etape::Ajuste { .. } => self.accord_ecouter(false, cx),
            Etape::Revele { ecoute, .. } => self.comparer(ecoute, cx),
        }
    }

    /// Les touches propres à l'exercice. Renvoie faux pour une touche qu'il ne traite pas.
    pub(crate) fn accord_touche(&mut self, touche: &str, cx: &mut Context<Self>) -> bool {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return false;
        };
        match (&courant.etape, touche) {
            (Etape::Ajuste { .. }, "up") => self.deplacer(1.0, cx),
            (Etape::Ajuste { .. }, "down") => self.deplacer(-1.0, cx),
            (Etape::Ajuste { .. }, "enter" | "space") => self.accord_valider(cx),
            (Etape::Revele { .. }, "j") => self.comparer(Version::Juste, cx),
            (Etape::Revele { .. }, "t") => self.comparer(Version::Accordeur, cx),
            (Etape::Revele { .. }, "enter" | "space") => self.continuer(cx),
            _ => return false,
        }
        true
    }

    fn deplacer(&mut self, cents: f64, cx: &mut Context<Self>) {
        if let Some((_, courant)) = en_cours(&mut self.ecran)
            && let Etape::Ajuste { decalage, .. } = courant.etape
        {
            self.regler(decalage + cents, cx);
        }
    }

    fn accord_prendre(&mut self, y: Pixels, cx: &mut Context<Self>) {
        if let Some((_, courant)) = en_cours(&mut self.ecran)
            && let Etape::Ajuste { decalage, .. } = courant.etape
        {
            courant.glisse = Some((y, decalage));
            cx.notify();
        }
    }

    /// Suit le pointeur tant que le curseur est tenu, partout dans la fenêtre.
    pub(crate) fn accord_glisser(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Some((y, depart)) = courant.glisse else {
            return;
        };
        // Bouton relâché hors de la fenêtre.
        if event.pressed_button != Some(MouseButton::Left) {
            courant.glisse = None;
            return;
        }
        let Etape::Ajuste { question, .. } = courant.etape else {
            return;
        };
        let (bas, haut) = question.etendue();
        let cents_par_px = (haut - bas) / f64::from(HAUTEUR_CURSEUR - HAUTEUR_DOIGT);
        let monte = f64::from(f32::from(y - event.position.y));
        self.regler(depart + monte * cents_par_px, cx);
    }

    pub(crate) fn accord_lacher(&mut self) {
        if let Some((_, courant)) = en_cours(&mut self.ecran) {
            courant.glisse = None;
        }
    }

    /// Place la note du doigt à `decalage` cents de l'accord juste, dans l'étendue du curseur.
    fn regler(&mut self, decalage: f64, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Etape::Ajuste {
            question,
            decalage: actuel,
            ..
        } = &mut courant.etape
        else {
            return;
        };
        let (bas, haut) = question.etendue();
        *actuel = decalage.clamp(bas, haut);
        sonner(&mut self.son, question, *actuel);
        cx.notify();
    }

    /// Enregistre le réglage comme réponse, une fois l'accord entier entendu.
    fn accord_valider(&mut self, cx: &mut Context<Self>) {
        let Some((seance, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Etape::Ajuste {
            question,
            decalage,
            depuis,
        } = courant.etape
        else {
            return;
        };
        let maintenant = Instant::now();
        if maintenant < depuis {
            return;
        }
        let details = Details {
            intervalle: question.accord.intervalle.id.into(),
            rapport: question.accord.intervalle.rapport,
            basse_hz: question.basse_hz,
            juste_hz: question.juste_hz,
            depart_cents: question.depart_cents,
            reponse_cents: decalage,
            timbre: TIMBRE.into(),
            temps_reponse_ms: (maintenant - depuis).as_millis() as u32,
            ecoutes: seance.ecoutes,
        };
        let essai = seance.essai(ID, VERSION, details);
        courant.glisse = None;
        courant.etape = Etape::Revele {
            question,
            decalage,
            ecoute: Version::Toi,
        };
        self.carnet.enregistrer(essai);
        cx.notify();
    }

    /// Fait sonner une autre version de l'accord sans le couper, pour comparer les battements.
    fn comparer(&mut self, version: Version, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Etape::Revele {
            question,
            decalage,
            ecoute,
        } = &mut courant.etape
        else {
            return;
        };
        *ecoute = version;
        let decalage = match version {
            Version::Toi => *decalage,
            Version::Juste => 0.0,
            Version::Accordeur => question.egal_cents(),
        };
        sonner(&mut self.son, question, decalage);
        cx.notify();
    }
}

fn revele_vue(
    question: &Question,
    decalage: f64,
    ecoute: Version,
    cx: &mut Context<Kuulino>,
) -> Div {
    let couleur = couleur(decalage);
    let verdict = match Justesse::de(decalage) {
        Justesse::Juste => "Juste",
        Justesse::TropHaut => "Trop haut",
        Justesse::TropBas => "Trop bas",
    };
    let egal = question.egal_cents();
    let choix = |id: &'static str, texte: &'static str, version: Version| {
        let actif = ecoute == version;
        bouton(id, texte)
            .border_2()
            .border_color(rgb(if actif { LUMINEUX } else { BOUTON }))
            .on_click(cx.listener(move |this, _, _, cx| this.comparer(version, cx)))
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .child(
            div()
                .text_size(px(20.))
                .text_color(rgb(couleur))
                .child(verdict),
        )
        .child(
            div()
                .text_size(px(56.))
                .text_color(rgb(couleur))
                .child(format!("{} cents", signe(decalage))),
        )
        .child(div().text_color(rgb(DISCRET)).child(format!(
            "par rapport à l'accord juste. L'accordeur met le {} {} cents plus haut.",
            question.accord.haute,
            decimal(egal, 1)
        )))
        .child(div().py_4().child(regle(decalage, egal)))
        .child(
            div()
                .flex()
                .gap_3()
                .child(choix("toi", "Ta version (R)", Version::Toi))
                .child(choix("juste", "Sans frottement (J)", Version::Juste))
                .child(choix("accordeur", "Accordeur (T)", Version::Accordeur)),
        )
        .child(barre_seance([bouton_suivant(cx)], cx).pt_2())
}

pub fn bilan_vue(bilans: &[Bilan], bilan: &Bilan, cx: &mut Context<Kuulino>) -> Div {
    let fin = bilans
        .iter()
        .position(|b| b.seance == bilan.seance)
        .map_or(bilans.len(), |i| i + 1);
    let jusqu_ici = &bilans[..fin];
    let tendance = match bilan.tendance_nette() {
        None => "Pas de tendance nette vers le haut ou le bas.".to_string(),
        Some(tendance) => format!(
            "Tes réglages tirent vers le {} ({} cents en médiane).",
            if tendance > 0. { "haut" } else { "bas" },
            signe(tendance)
        ),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .child(
            div()
                .text_color(rgb(DISCRET))
                .child("Ton écart médian aujourd'hui"),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(div().text_size(px(56.)).child(decimal(bilan.erreur, 1)))
                .child(div().text_sm().text_color(rgb(DISCRET)).child("cents")),
        )
        .child(div().text_size(px(17.)).child(tendance))
        .when(jusqu_ici.len() > 1, |d| {
            d.child(div().pt_2().child(courbe(jusqu_ici, 560., 76.)))
        })
        .child(
            div()
                .flex()
                .gap_8()
                .text_sm()
                .text_color(rgb(DISCRET))
                .child(statistique(bilan.essais.to_string(), "accords"))
                .child(statistique(
                    bilan.justes.to_string(),
                    "justes à 5 cents près",
                )),
        )
        .child(
            div()
                .max_w(px(520.))
                .text_xs()
                .text_color(rgb(DISCRET))
                .child(
                    "L'écart médian : la moitié de tes accords sont plus proches du juste, \
                     l'autre moitié plus loin.",
                ),
        )
        .child(
            bouton("nouvelle", "Nouvelle séance")
                .on_click(cx.listener(|this, _, _, cx| this.commencer(Sorte::Accord, cx))),
        )
}

/// La carte de l'accueil, avec l'écart médian des séances passées.
pub fn carte_accueil(bilans: &[Bilan], cx: &mut Context<Kuulino>) -> Div {
    let resume = match (bilans.first(), bilans.last()) {
        (Some(premier), Some(dernier)) if bilans.len() > 1 => format!(
            "Ton écart médian : {} cents, contre {} à ta première séance.",
            decimal(dernier.erreur, 1),
            decimal(premier.erreur, 1)
        ),
        (_, Some(dernier)) => format!("Ton écart médian : {} cents.", decimal(dernier.erreur, 1)),
        _ => "Aucune séance enregistrée pour l'instant.".into(),
    };
    carte(
        Sorte::Accord.nom(),
        "La corde à vide, puis la note du doigt, fausse. Monte-la ou descends-la \
         jusqu'à ce que l'accord ne frotte plus.",
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .child(div().text_sm().child(resume))
            .when(bilans.len() > 1, |d| {
                d.child(courbe(bilans, LARGEUR_COURBE_CARTE, 56.))
            }),
    )
    .child(
        bouton("commencer-accord", "Commencer · 10 min (2)")
            .on_click(cx.listener(|this, _, _, cx| this.commencer(Sorte::Accord, cx))),
    )
}

fn courbe(bilans: &[Bilan], largeur: f32, hauteur: f32) -> Div {
    // La courbe a une échelle logarithmique : un écart nul y est ramené à 0,1 cent.
    let erreurs: Vec<f64> = bilans.iter().map(|b| b.erreur.max(0.1)).collect();
    let date = |b: Option<&Bilan>| b.map_or(String::new(), |b| date_courte(&b.date));
    progres::courbe(
        &erreurs,
        date(bilans.first()),
        date(bilans.last()),
        largeur,
        hauteur,
    )
}

/// La réponse sur une règle de −50 à +50 cents, avec l'accord juste et l'accordeur.
fn regle(decalage: f64, egal: f64) -> Div {
    let x = |cents: f64| {
        px(
            ((cents.clamp(-REGLE_CENTS, REGLE_CENTS) + REGLE_CENTS) / (2. * REGLE_CENTS)) as f32
                * LARGEUR_REGLE,
        )
    };
    // La règle passe à `LIGNE` du haut ; les noms des repères sont tous à la même hauteur.
    const LIGNE: f32 = 44.;
    let repere = |cents: f64, hauteur: f32, couleur: u32, texte: &'static str| {
        div()
            .absolute()
            .size_full()
            .child(
                div()
                    .absolute()
                    .left(x(cents) - px(1.))
                    .top(px(LIGNE - hauteur / 2.))
                    .w(px(2.))
                    .h(px(hauteur))
                    .bg(rgb(couleur)),
            )
            .child(
                div()
                    .absolute()
                    .left(x(cents) - px(40.))
                    .top(px(LIGNE + 18.))
                    .w(px(80.))
                    .text_center()
                    .text_xs()
                    .text_color(rgb(couleur))
                    .child(texte),
            )
    };
    div()
        .relative()
        .w(px(LARGEUR_REGLE))
        .h(px(84.))
        .child(
            div()
                .absolute()
                .top(px(LIGNE))
                .w_full()
                .h(px(1.))
                .bg(rgb(BORDURE)),
        )
        .child(repere(0., 28., LUMINEUX, "juste"))
        .child(repere(egal, 16., DISCRET, "accordeur"))
        .child(
            div()
                .absolute()
                .left(x(decalage) - px(30.))
                .top(px(LIGNE - 28.))
                .w(px(60.))
                .text_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(couleur(decalage)))
                .child("toi"),
        )
        .child(
            div()
                .absolute()
                .left(x(decalage) - px(7.))
                .top(px(LIGNE - 7.))
                .size(px(14.))
                .rounded_full()
                .bg(rgb(couleur(decalage))),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .w_full()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(rgb(DISCRET))
                .child("plus bas")
                .child("plus haut"),
        )
}

/// Froid pour trop bas, chaud pour trop haut, neutre lumineux autour du juste.
fn couleur(decalage: f64) -> u32 {
    match Justesse::de(decalage) {
        Justesse::Juste => LUMINEUX,
        Justesse::TropHaut => CHAUD,
        Justesse::TropBas => FROID,
    }
}

fn majuscule(mot: &str) -> String {
    let mut lettres = mot.chars();
    lettres
        .next()
        .map_or(String::new(), |l| l.to_uppercase().chain(lettres).collect())
}

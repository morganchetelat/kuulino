//! Les écrans d'« Accord juste » : le curseur qui monte ou descend la note du doigt, la
//! réponse comparée à l'accord juste et à l'accordeur, puis le bilan.

use std::time::Duration;

use gpui::{Context, Div, FontWeight, MouseButton, MouseMoveEvent, div, prelude::*, px, rgb};
use kuulino_audio::{Note, TIMBRE};
use kuulino_core::{
    hauteur::NoteJouee,
    journal::{Essai, FORMAT, date_iso},
};
use kuulino_exercices::accord_juste::{self, Bilan, Details, Question, TOLERANCE_CENTS};
use web_time::Instant;

use super::{
    BORDURE, CHAUD, DISCRET, Etape, FROID, Kuulino, LUMINEUX, PANNEAU, TEXTE, bouton, bouton_pause,
    bouton_silence, date_courte, decimal, maintenant_ms, progres, statistique,
};

const HAUTEUR_CURSEUR: f32 = 240.;
const HAUTEUR_DOIGT: f32 = 16.;
/// Largeur de la règle de la réponse, de −50 à +50 cents.
const LARGEUR_REGLE: f32 = 560.;
const REGLE_CENTS: f64 = 50.;
/// Indice de la note du doigt dans la séquence jouée.
const NOTE_DU_DOIGT: usize = 1;
/// Si le coup d'archet finit dans moins que ça, un réglage relance un nouveau coup plutôt
/// que de changer la hauteur d'une note qui s'éteint.
const FIN_DE_COUP: Duration = Duration::from_millis(300);

/// La version de l'accord qu'on écoute après avoir répondu.
#[derive(Clone, Copy, PartialEq)]
pub enum Version {
    Toi,
    Juste,
    Accordeur,
}

impl Kuulino {
    pub(crate) fn accord_commencer(&mut self, question: Question, cx: &mut Context<Self>) {
        self.etape = Etape::Ajuste {
            question,
            decalage: question.depart_cents,
            depuis: Instant::now(),
        };
        self.accord_ecouter(question, question.depart_cents, true, cx);
    }

    /// Rejoue la corde à vide, puis la note du doigt à son réglage actuel. `compter` est
    /// faux à la reprise après une pause : ce n'est pas une écoute demandée.
    pub(crate) fn accord_ecouter(
        &mut self,
        question: Question,
        decalage: f64,
        compter: bool,
        cx: &mut Context<Self>,
    ) {
        if self.seance.is_none() || !self.accord_jouer(question.notes(decalage), cx) {
            return;
        }
        if let Some(seance) = &mut self.seance
            && compter
        {
            seance.ecoutes += 1;
        }
        if let Etape::Ajuste { depuis, .. } = &mut self.etape {
            *depuis = Instant::now() + Duration::from_secs_f64(question.entree_s());
        }
        cx.notify();
    }

    /// Joue `notes` et retient quand le coup d'archet finit. Renvoie faux en cas d'échec.
    fn accord_jouer(&mut self, notes: [NoteJouee; 2], cx: &mut Context<Self>) -> bool {
        let Some(moteur) = &mut self.moteur else {
            return false;
        };
        let notes = notes.map(|n| Note {
            hz: n.hz,
            debut_s: n.debut_s,
            duree_s: n.duree_s,
        });
        let resultat = moteur.jouer(&notes);
        let Some(duree) = self.suivre_son(resultat, "Lecture impossible") else {
            cx.notify();
            return false;
        };
        self.son_fin = Some(Instant::now() + duree);
        true
    }

    /// Fait entendre l'accord avec la note du doigt à `decalage` : en changeant la hauteur
    /// si le coup d'archet sonne encore, sinon par un nouveau coup sur les deux cordes.
    fn accord_sonner(&mut self, question: Question, decalage: f64, cx: &mut Context<Self>) {
        let sonne = self
            .son_fin
            .is_some_and(|fin| Instant::now() + FIN_DE_COUP < fin);
        if !sonne {
            self.accord_jouer(question.coup(decalage), cx);
            return;
        }
        if let Some(moteur) = &mut self.moteur {
            let resultat = moteur.changer_hauteur(NOTE_DU_DOIGT, question.haute_hz(decalage));
            self.suivre_son(resultat, "Réglage non joué");
        }
    }

    pub(crate) fn accord_deplacer(&mut self, cents: f64, cx: &mut Context<Self>) {
        if let Etape::Ajuste { decalage, .. } = self.etape {
            self.accord_regler(decalage + cents, cx);
        }
    }

    pub(crate) fn accord_glisser(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((y, depart)) = self.glisse else {
            return;
        };
        // Bouton relâché hors de la fenêtre.
        if event.pressed_button != Some(MouseButton::Left) {
            self.glisse = None;
            return;
        }
        let Etape::Ajuste { question, .. } = self.etape else {
            return;
        };
        let (bas, haut) = question.etendue();
        let cents_par_px = (haut - bas) / f64::from(HAUTEUR_CURSEUR - HAUTEUR_DOIGT);
        let monte = f64::from(f32::from(y - event.position.y));
        self.accord_regler(depart + monte * cents_par_px, cx);
    }

    /// Place la note du doigt à `decalage` cents de l'accord juste, dans l'étendue du curseur.
    fn accord_regler(&mut self, decalage: f64, cx: &mut Context<Self>) {
        let Etape::Ajuste {
            question,
            decalage: actuel,
            ..
        } = &mut self.etape
        else {
            return;
        };
        let (bas, haut) = question.etendue();
        *actuel = decalage.clamp(bas, haut);
        let (question, decalage) = (*question, *actuel);
        self.accord_sonner(question, decalage, cx);
        cx.notify();
    }

    /// Enregistre le réglage comme réponse, une fois l'accord entier entendu.
    pub(crate) fn accord_valider(&mut self, cx: &mut Context<Self>) {
        let Etape::Ajuste {
            question,
            decalage,
            depuis,
        } = self.etape
        else {
            return;
        };
        let maintenant = Instant::now();
        let Some(seance) = &mut self.seance else {
            return;
        };
        if maintenant < depuis {
            return;
        }
        seance.essais += 1;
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
        let essai = Essai {
            format: FORMAT,
            id: format!("{}-{}", seance.id, seance.essais),
            appareil: self.stockage.appareil.clone(),
            seance: seance.id.clone(),
            ordre: seance.essais,
            date: date_iso(maintenant_ms()),
            exercice: accord_juste::ID.into(),
            version_exercice: accord_juste::VERSION,
            details: serde_json::to_value(details).expect("les détails se sérialisent"),
        };
        self.glisse = None;
        self.etape = Etape::AccordRevele {
            question,
            decalage,
            ecoute: Version::Toi,
        };
        self.enregistrer(essai);
        cx.notify();
    }

    /// Fait sonner une autre version de l'accord sans le couper, pour comparer les battements.
    pub(crate) fn accord_comparer(&mut self, version: Version, cx: &mut Context<Self>) {
        let Etape::AccordRevele {
            question,
            decalage,
            ecoute,
        } = &mut self.etape
        else {
            return;
        };
        *ecoute = version;
        let question = *question;
        let decalage = match version {
            Version::Toi => *decalage,
            Version::Juste => 0.0,
            Version::Accordeur => question.egal_cents(),
        };
        self.accord_sonner(question, decalage, cx);
        cx.notify();
    }

    pub(crate) fn accord_ajuste_vue(
        &self,
        question: &Question,
        decalage: f64,
        cx: &mut Context<Self>,
    ) -> Div {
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
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if let Etape::Ajuste { decalage, .. } = this.etape {
                        this.glisse = Some((event.position.y, decalage));
                        cx.notify();
                    }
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
                "Monte ou descends le {} jusqu'à ce que l'accord ne batte plus.",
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
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        bouton("valider", "C'est juste (Entrée)")
                            .on_click(cx.listener(|this, _, _, cx| this.accord_valider(cx))),
                    )
                    .child(
                        bouton("reecouter", "Réécouter (R)")
                            .on_click(cx.listener(|this, _, _, cx| this.reecouter(cx))),
                    )
                    .child(bouton_silence(cx))
                    .child(bouton_pause(cx))
                    .child(
                        bouton("terminer", "Terminer (Échap)")
                            .on_click(cx.listener(|this, _, _, cx| this.terminer(cx))),
                    ),
            )
    }

    pub(crate) fn accord_revele_vue(
        &self,
        question: &Question,
        decalage: f64,
        ecoute: Version,
        cx: &mut Context<Self>,
    ) -> Div {
        let couleur = couleur(decalage);
        let verdict = if decalage.abs() <= TOLERANCE_CENTS {
            "Juste"
        } else if decalage > 0. {
            "Trop haut"
        } else {
            "Trop bas"
        };
        let egal = question.egal_cents();
        let choix = |id: &'static str, texte: &'static str, version: Version| {
            let actif = ecoute == version;
            bouton(id, texte)
                .border_2()
                .border_color(rgb(if actif { LUMINEUX } else { 0x3a3f4b }))
                .on_click(cx.listener(move |this, _, _, cx| this.accord_comparer(version, cx)))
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
                    .child(choix("juste", "Juste (J)", Version::Juste))
                    .child(choix("accordeur", "Accordeur (T)", Version::Accordeur)),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .pt_2()
                    .child(
                        bouton("suivant", "Suivant (Entrée)")
                            .on_click(cx.listener(|this, _, _, cx| this.continuer(cx))),
                    )
                    .child(bouton_silence(cx))
                    .child(bouton_pause(cx))
                    .child(
                        bouton("terminer", "Terminer (Échap)")
                            .on_click(cx.listener(|this, _, _, cx| this.terminer(cx))),
                    ),
            )
    }

    pub(crate) fn accord_bilan_vue(&self, bilan: &Bilan, cx: &mut Context<Self>) -> Div {
        let fin = self
            .bilans_accord
            .iter()
            .position(|b| b.seance == bilan.seance)
            .map_or(self.bilans_accord.len(), |i| i + 1);
        let jusqu_ici = &self.bilans_accord[..fin];
        let tendance = if bilan.tendance.abs() < 2. {
            "Pas de tendance nette vers le haut ou le bas.".to_string()
        } else {
            format!(
                "Tes réglages tirent vers le {} ({} cents en médiane).",
                if bilan.tendance > 0. { "haut" } else { "bas" },
                signe(bilan.tendance)
            )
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
                bouton("nouvelle", "Nouvelle séance").on_click(
                    cx.listener(|this, _, _, cx| this.commencer(super::Sorte::Accord, cx)),
                ),
            )
    }

    /// Le résumé de la carte d'accueil.
    pub(crate) fn accord_accueil(&self) -> Div {
        let resume = match (self.bilans_accord.first(), self.bilans_accord.last()) {
            (Some(premier), Some(dernier)) if self.bilans_accord.len() > 1 => format!(
                "Ton écart médian : {} cents, contre {} à ta première séance.",
                decimal(dernier.erreur, 1),
                decimal(premier.erreur, 1)
            ),
            (_, Some(dernier)) => {
                format!("Ton écart médian : {} cents.", decimal(dernier.erreur, 1))
            }
            _ => "Aucune séance enregistrée pour l'instant.".into(),
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .child(div().text_sm().child(resume))
            .when(self.bilans_accord.len() > 1, |d| {
                d.child(courbe(
                    &self.bilans_accord,
                    super::LARGEUR_COURBE_CARTE,
                    56.,
                ))
            })
    }
}

fn courbe(bilans: &[Bilan], largeur: f32, hauteur: f32) -> Div {
    // L'échelle de la courbe est logarithmique : un écart nul reste visible.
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
    if decalage.abs() <= TOLERANCE_CENTS {
        LUMINEUX
    } else if decalage > 0. {
        CHAUD
    } else {
        FROID
    }
}

/// Nombre signé à la française : « +7,4 », « −3,0 ».
fn signe(valeur: f64) -> String {
    let signe = if valeur < 0. { "−" } else { "+" };
    format!("{signe}{}", decimal(valeur.abs(), 1))
}

fn majuscule(mot: &str) -> String {
    let mut lettres = mot.chars();
    lettres
        .next()
        .map_or(String::new(), |l| l.to_uppercase().chain(lettres).collect())
}

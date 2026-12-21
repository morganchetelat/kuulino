//! Les écrans de « Haut ou bas » : deux notes l'une après l'autre, la réponse, puis le
//! seuil en fin de séance.

use gpui::{Context, Div, SharedString, Task, div, prelude::*, px, rgb};
use kuulino_audio::TIMBRE;
use kuulino_exercices::haut_ou_bas::{
    Bilan, Details, HautOuBas, ID, NotePlusHaute, Progression, Question, VERSION,
};
use web_time::Instant;

use crate::{
    Ecran, Exercice, Kuulino, Sorte, barre_seance, bouton_reecouter, bouton_suivant, progres,
    seance::Seance,
    ui::{
        BORDURE, DISCRET, LARGEUR_COURBE_CARTE, PANNEAU, PANNEAU_SURVOL, bouton, carte,
        date_courte, decimal, statistique,
    },
};

pub struct EnCours {
    exercice: HautOuBas,
    etape: Etape,
    /// Passe de l'écoute à la réponse quand les notes finissent.
    minuterie: Option<Task<()>>,
}

enum Etape {
    /// Les notes jouent : la réponse attend la fin de l'écoute.
    Ecoute(Question),
    Reponse {
        question: Question,
        depuis: Instant,
    },
    Revele {
        question: Question,
        reponse: NotePlusHaute,
        bonne: bool,
    },
}

impl EnCours {
    pub fn new(graine: u64) -> Self {
        let mut exercice = HautOuBas::new(graine);
        let etape = Etape::Ecoute(exercice.question());
        Self {
            exercice,
            etape,
            minuterie: None,
        }
    }

    pub fn suivante(&mut self) {
        self.etape = Etape::Ecoute(self.exercice.question());
    }

    /// À la pause : sans minuterie, une écoute coupée ne passe pas à la réponse.
    pub fn suspendre(&mut self) {
        self.minuterie = None;
    }

    fn question(&self) -> Question {
        match self.etape {
            Etape::Ecoute(question)
            | Etape::Reponse { question, .. }
            | Etape::Revele { question, .. } => question,
        }
    }

    pub fn entete(&self, seance: &Seance) -> String {
        // Une fois la réponse donnée, l'essai affiché reste celui qu'on vient de jouer,
        // et non le suivant que l'escalier a déjà préparé.
        let (numero, ecart) = match &self.etape {
            Etape::Revele { question, .. } => (seance.essais, question.ecart_cents.abs()),
            _ => (seance.essais + 1, self.exercice.ecart()),
        };
        format!(
            "Essai {numero} · {} · écart {} cents",
            seance.temps(),
            decimal(ecart, 1)
        )
    }

    pub fn aide(&self) -> &'static str {
        match self.etape {
            Etape::Ecoute(_) => {
                "Écoute…   R : réécouter   S : silence   P : pause   Échap : terminer"
            }
            Etape::Reponse { .. } => {
                "← ou 1 : la première   → ou 2 : la seconde   R : réécouter   S : silence   \
                 P : pause   Échap : terminer"
            }
            Etape::Revele { .. } => {
                "Entrée : suivant   R : réécouter   S : silence   P : pause   Échap : terminer"
            }
        }
    }

    pub fn vue(&self, cx: &mut Context<Kuulino>) -> Div {
        match self.etape {
            Etape::Ecoute(_) => question_vue(false, cx),
            Etape::Reponse { .. } => question_vue(true, cx),
            Etape::Revele {
                question,
                reponse,
                bonne,
            } => revele_vue(question, reponse, bonne, cx),
        }
    }
}

fn en_cours(ecran: &mut Ecran) -> Option<(&mut Seance, &mut EnCours)> {
    match ecran {
        Ecran::Seance(seance, Exercice::HautOuBas(courant)) => Some((seance, courant)),
        _ => None,
    }
}

impl Kuulino {
    /// Joue la question. Avant la réponse, celle-ci n'est acceptée qu'une fois les notes
    /// finies ; après, la réécoute ne change rien à l'essai. `compter` est faux quand on
    /// rejoue la question après une pause : ce n'est pas une écoute demandée.
    pub(crate) fn haut_ou_bas_ecouter(&mut self, compter: bool, cx: &mut Context<Self>) {
        let Some((seance, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let question = courant.question();
        let Some(duree) = self.son.jouer(&question.notes()) else {
            cx.notify();
            return;
        };
        if matches!(courant.etape, Etape::Revele { .. }) {
            return;
        }
        if compter {
            seance.ecoutes += 1;
        }
        courant.etape = Etape::Ecoute(question);
        courant.minuterie = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duree).await;
            this.update(cx, |this, cx| {
                if let Some((_, courant)) = en_cours(&mut this.ecran)
                    && let Etape::Ecoute(question) = courant.etape
                {
                    courant.etape = Etape::Reponse {
                        question,
                        depuis: Instant::now(),
                    };
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// Rejoue la question après une pause, si la réponse n'est pas encore donnée.
    pub(crate) fn haut_ou_bas_reprendre(&mut self, cx: &mut Context<Self>) {
        if let Some((_, courant)) = en_cours(&mut self.ecran)
            && !matches!(courant.etape, Etape::Revele { .. })
        {
            self.haut_ou_bas_ecouter(false, cx);
        }
    }

    /// Les touches propres à l'exercice. Renvoie faux pour une touche qu'il ne traite pas.
    pub(crate) fn haut_ou_bas_touche(&mut self, touche: &str, cx: &mut Context<Self>) -> bool {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return false;
        };
        match (&courant.etape, touche) {
            (Etape::Reponse { .. }, "left" | "1") => self.repondre(NotePlusHaute::Premiere, cx),
            (Etape::Reponse { .. }, "right" | "2") => self.repondre(NotePlusHaute::Seconde, cx),
            (Etape::Revele { .. }, "enter" | "space") => self.continuer(cx),
            _ => return false,
        }
        true
    }

    fn repondre(&mut self, reponse: NotePlusHaute, cx: &mut Context<Self>) {
        let Some((seance, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Etape::Reponse { question, depuis } = courant.etape else {
            return;
        };
        let bonne = courant.exercice.evaluer(&question, reponse);
        let details = Details {
            reference_hz: question.reference_hz,
            seconde_hz: question.seconde_hz,
            ecart_cents: question.ecart_cents,
            timbre: TIMBRE.into(),
            reponse,
            bonne,
            temps_reponse_ms: depuis.elapsed().as_millis() as u32,
            ecoutes: seance.ecoutes,
        };
        let essai = seance.essai(ID, VERSION, details);
        courant.etape = Etape::Revele {
            question,
            reponse,
            bonne,
        };
        self.carnet.enregistrer(essai);
        cx.notify();
    }
}

fn question_vue(actif: bool, cx: &mut Context<Kuulino>) -> Div {
    let consigne = if actif {
        "Quelle note était la plus haute ?"
    } else {
        "Écoute les deux notes…"
    };
    let zone = |id: &'static str, texte: &'static str, touche: &'static str, note| {
        let zone = div()
            .id(id)
            .w(px(220.))
            .h(px(140.))
            .flex()
            .flex_col()
            .gap_2()
            .items_center()
            .justify_center()
            .rounded_lg()
            .bg(rgb(PANNEAU))
            .border_2()
            .border_color(rgb(BORDURE))
            .child(div().text_size(px(24.)).child(texte))
            .child(div().text_sm().text_color(rgb(DISCRET)).child(touche));
        if actif {
            zone.cursor_pointer()
                .hover(|s| s.bg(rgb(PANNEAU_SURVOL)))
                .on_click(cx.listener(move |this, _, _, cx| this.repondre(note, cx)))
        } else {
            zone.opacity(0.35)
        }
    };
    let premiere = zone("premiere", "La première", "← ou 1", NotePlusHaute::Premiere);
    let seconde = zone("seconde", "La seconde", "→ ou 2", NotePlusHaute::Seconde);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_6()
        .child(div().text_size(px(20.)).child(consigne))
        .child(div().flex().gap_6().child(premiere).child(seconde))
        .child(barre_seance([bouton_reecouter(cx)], cx))
}

fn revele_vue(
    question: Question,
    reponse: NotePlusHaute,
    bonne: bool,
    cx: &mut Context<Kuulino>,
) -> Div {
    let solution = match question.plus_haute() {
        NotePlusHaute::Premiere => "La première note était plus haute",
        NotePlusHaute::Seconde => "La seconde note était plus haute",
    };
    let verdict = match (bonne, reponse) {
        (true, _) => "Bonne réponse",
        (false, NotePlusHaute::Premiere) => "Tu as choisi la première",
        (false, NotePlusHaute::Seconde) => "Tu as choisi la seconde",
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .child(div().text_size(px(20.)).child(verdict))
        .child(div().text_size(px(24.)).child(solution))
        .child(
            div()
                .text_size(px(56.))
                .child(format!("{} cents", decimal(question.ecart_cents.abs(), 1))),
        )
        .child(
            div()
                .text_color(rgb(DISCRET))
                .child("d'écart entre les deux notes"),
        )
        .child(barre_seance([bouton_reecouter(cx), bouton_suivant(cx)], cx))
}

pub fn bilan_vue(bilans: &[Bilan], bilan: &Bilan, cx: &mut Context<Kuulino>) -> Div {
    let progression = Progression::a(bilans, Some(&bilan.seance));
    let id = SharedString::from(format!("cadran-{}", bilan.seance));
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_color(rgb(DISCRET))
                .child("Ton seuil aujourd'hui"),
        )
        .child(progres::cadran(id, &progression))
        .child(
            div()
                .max_w(px(720.))
                .text_center()
                .text_size(px(17.))
                .child(progres::phrase(&progression)),
        )
        .when(progression.seuils.len() > 1, |d| {
            // Sans seuil aujourd'hui, le dernier point est celui d'une séance d'avant.
            let derniere = match progression.seuil {
                Some(_) => "aujourd'hui".into(),
                None => date_du_dernier_seuil(bilans, Some(&bilan.seance)),
            };
            d.child(div().pt_1().child(progres::courbe(
                &progression.seuils,
                date_du_premier_seuil(bilans),
                derniere,
                560.,
                76.,
            )))
        })
        .child(
            div()
                .flex()
                .gap_8()
                .text_sm()
                .text_color(rgb(DISCRET))
                .child(statistique(bilan.essais.to_string(), "essais"))
                .child(statistique(
                    format!("{} %", (100 * bilan.bonnes) / bilan.essais.max(1)),
                    "justes",
                )),
        )
        .child(
            div()
                .max_w(px(520.))
                .text_xs()
                .text_color(rgb(DISCRET))
                .child("Le seuil est l'écart que tu reconnais environ 7 fois sur 10."),
        )
        .child(
            bouton("nouvelle", "Nouvelle séance")
                .on_click(cx.listener(|this, _, _, cx| this.commencer(Sorte::HautOuBas, cx))),
        )
}

/// La carte de l'accueil, avec le seuil actuel et sa courbe recalculés à partir du journal.
pub fn carte_accueil(bilans: &[Bilan], cx: &mut Context<Kuulino>) -> Div {
    let progression = Progression::a(bilans, None);
    let resume = match (progression.seuils.last(), progression.depart()) {
        _ if bilans.is_empty() => "Aucune séance enregistrée pour l'instant.".into(),
        (None, _) => "Pas encore de seuil : il faut en général 40 à 60 essais.".into(),
        (Some(&seuil), Some(depart)) if progression.seuils.len() > 1 => format!(
            "Ton seuil : {} cents, contre {} à ta première séance.",
            decimal(seuil, 1),
            decimal(depart, 1)
        ),
        (Some(&seuil), _) => format!("Ton seuil : {} cents.", decimal(seuil, 1)),
    };
    carte(
        Sorte::HautOuBas.nom(),
        "Deux notes proches, l'une après l'autre. Laquelle est la plus haute ? \
         L'écart se resserre quand tu réussis.",
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .child(div().text_sm().child(resume))
            .when(progression.seuils.len() > 1, |d| {
                d.child(progres::courbe(
                    &progression.seuils,
                    date_du_premier_seuil(bilans),
                    date_du_dernier_seuil(bilans, None),
                    LARGEUR_COURBE_CARTE,
                    56.,
                ))
            }),
    )
    .child(
        bouton("commencer", "Commencer · 10 min (1)")
            .on_click(cx.listener(|this, _, _, cx| this.commencer(Sorte::HautOuBas, cx))),
    )
}

/// Date de la dernière séance avec un seuil, jusqu'à `seance` comprise. Même lecture
/// de `seance` que `Progression::a` : absente ou inconnue, c'est la dernière séance.
fn date_du_dernier_seuil(bilans: &[Bilan], seance: Option<&str>) -> String {
    let fin = seance
        .and_then(|id| bilans.iter().position(|b| b.seance == id))
        .map_or(bilans.len(), |i| i + 1);
    bilans[..fin]
        .iter()
        .rev()
        .find(|b| b.seuil.is_some())
        .map_or(String::new(), |b| date_courte(&b.date))
}

fn date_du_premier_seuil(bilans: &[Bilan]) -> String {
    bilans
        .iter()
        .find(|b| b.seuil.is_some())
        .map_or(String::new(), |b| date_courte(&b.date))
}

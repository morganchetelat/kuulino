//! Les écrans de « Haut ou bas » : deux notes l'une après l'autre, la réponse, puis le
//! seuil en fin de séance.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, Div, FontWeight, SharedString, Task, div,
    prelude::*, px, rgb,
};
use kuulino_audio::Instrument;
use kuulino_exercices::haut_ou_bas::{
    Bilan, Details, HautOuBas, ID, NotePlusHaute, Progression, Question, VERSION, avec_timbre,
};
use web_time::Instant;

use crate::{
    Ecran, Exercice, Kuulino, Sorte, bouton_reecouter, bouton_suivant, boutons_bilan,
    corde::corde,
    progres,
    seance::Seance,
    ui::{
        BORDURE, CHAUD, DISCRET, FROID, LARGEUR_COURBE_CARTE, LUMINEUX, PANNEAU, PANNEAU_SURVOL,
        TEXTE, TRAIT, bouton_principal, carte, date_courte, decimal, statistique,
    },
};

/// Après une bonne réponse, le temps d'entendre l'accord avant la question suivante.
const ENCHAINEMENT: Duration = Duration::from_millis(1500);

pub struct EnCours {
    exercice: HautOuBas,
    etape: Etape,
    /// Passe de l'écoute à la réponse quand les notes finissent, puis d'une bonne réponse à
    /// la question suivante.
    minuterie: Option<Task<()>>,
    /// Les deux notes jouées en dernier, tant que rien d'autre ne les a remplacées.
    lecture: Option<Lecture>,
    lectures: usize,
}

/// Une écoute des deux notes, pour faire vibrer leurs cordes. Le numéro distingue les écoutes
/// et relance l'animation à chacune.
#[derive(Clone, Copy)]
struct Lecture {
    numero: usize,
    /// De l'envoi au moteur audio à la fin de la seconde note.
    duree: Duration,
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
            lecture: None,
            lectures: 0,
        }
    }

    pub fn suivante(&mut self) {
        self.minuterie = None;
        self.etape = Etape::Ecoute(self.exercice.question());
    }

    /// À la pause : sans minuterie, une écoute coupée ne passe pas à la réponse, ni une bonne
    /// réponse à la question suivante.
    pub fn suspendre(&mut self) {
        self.minuterie = None;
    }

    /// Quand le son est coupé, les cordes ne vibrent plus et la question suivante attend.
    pub fn faire_silence(&mut self) {
        self.lecture = None;
        if matches!(self.etape, Etape::Revele { .. }) {
            self.minuterie = None;
        }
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
        format!("Essai {numero} · {} cents", decimal(ecart, 1))
    }

    pub fn vue(&self, cx: &mut Context<Kuulino>) -> Div {
        let question = self.question();
        let titre = match self.etape {
            Etape::Ecoute(_) => "Écoute…",
            Etape::Reponse { .. } => "Laquelle est la plus haute ?",
            Etape::Revele {
                bonne: true,
                reponse: NotePlusHaute::Premiere,
                ..
            } => "Oui, la première",
            Etape::Revele { bonne: true, .. } => "Oui, la seconde",
            Etape::Revele {
                reponse: NotePlusHaute::Seconde,
                ..
            } => "Non, c'était la première",
            Etape::Revele { .. } => "Non, c'était la seconde",
        };
        let revele = matches!(self.etape, Etape::Revele { .. });
        let sous_titre = match revele {
            true => format!("{} cents d'écart", decimal(question.ecart_cents.abs(), 1)),
            false => " ".into(),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(32.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(titre),
                    )
                    .child(
                        div()
                            .text_size(px(18.))
                            .text_color(rgb(DISCRET))
                            .child(sous_titre),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(self.note_vue(NotePlusHaute::Premiere, cx))
                    .child(self.note_vue(NotePlusHaute::Seconde, cx)),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(bouton_reecouter(cx))
                    .when(revele, |d| d.child(bouton_suivant(cx))),
            )
    }

    /// Une des deux notes : sa corde vibre quand elle sonne, et l'on clique dessus pour
    /// répondre. Après la réponse, la corde monte ou descend selon sa hauteur.
    fn note_vue(&self, note: NotePlusHaute, cx: &mut Context<Kuulino>) -> impl IntoElement {
        let (id, rang, nom, touche) = match note {
            NotePlusHaute::Premiere => ("premiere", 0, "La première", "← ou 1"),
            NotePlusHaute::Seconde => ("seconde", 1, "La seconde", "→ ou 2"),
        };
        let actif = matches!(self.etape, Etape::Reponse { .. });
        let revele = match self.etape {
            Etape::Revele {
                question, reponse, ..
            } => Some((question.plus_haute() == note, reponse == note)),
            _ => None,
        };
        let (couleur, decalage, legende) = match revele {
            Some((true, _)) => (CHAUD, -26., "plus haute"),
            Some((false, _)) => (FROID, 26., "plus basse"),
            None => (LUMINEUX, 0., touche),
        };
        let choisie = revele.is_some_and(|(_, choisie)| choisie);
        div()
            .id(id)
            .w(px(300.))
            .h(px(230.))
            .p_5()
            .flex()
            .flex_col()
            .items_center()
            .rounded(px(20.))
            .bg(rgb(PANNEAU))
            .border_2()
            .border_color(rgb(match (choisie, actif) {
                (true, _) => couleur,
                (_, true) => BORDURE,
                _ => PANNEAU,
            }))
            .child(
                div().w_full().h(px(120.)).child(
                    div()
                        .relative()
                        .top(px(decalage))
                        .size_full()
                        .child(self.corde_vue(rang, couleur)),
                ),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if actif || revele.is_some() {
                        TEXTE
                    } else {
                        DISCRET
                    }))
                    .child(nom),
            )
            .child(
                div()
                    .text_color(rgb(if revele.is_some() { couleur } else { DISCRET }))
                    .child(legende),
            )
            .when(actif, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(rgb(PANNEAU_SURVOL)).border_color(rgb(TRAIT)))
                    .on_click(cx.listener(move |this, _, _, cx| this.repondre(note, cx)))
            })
    }

    fn corde_vue(&self, rang: usize, couleur: u32) -> AnyElement {
        let Some(lecture) = self.lecture else {
            return corde(rgb(couleur), 0., 0.).into_any_element();
        };
        let question = self.question();
        let note = question.notes()[rang];
        let duree_s = lecture.duree.as_secs_f64();
        // Le moteur audio laisse une marge avant la première note.
        let debut_s = duree_s - question.duree_s() + note.debut_s;
        div()
            .size_full()
            .with_animation(
                ("corde", 2 * lecture.numero + rang),
                Animation::new(lecture.duree),
                move |d, k| {
                    let instant = f64::from(k) * duree_s - debut_s;
                    let amplitude = if (0. ..note.duree_s).contains(&instant) {
                        let attaque = (instant / 0.03).min(1.);
                        let relache = ((note.duree_s - instant) / 0.25).min(1.);
                        38. * attaque * relache * (-0.8 * instant).exp()
                    } else {
                        0.
                    };
                    d.child(corde(rgb(couleur), amplitude as f32, instant as f32))
                },
            )
            .into_any_element()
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
        let Some(duree) = self.son.jouer(self.instrument, &question.notes()) else {
            cx.notify();
            return;
        };
        courant.minuterie = None;
        courant.lectures += 1;
        courant.lecture = Some(Lecture {
            numero: courant.lectures,
            duree,
        });
        cx.notify();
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
            timbre: self.instrument.timbre().into(),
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
        if bonne {
            self.feliciter(&question, cx);
        } else {
            // On réentend les deux notes en voyant laquelle est la plus haute.
            self.haut_ou_bas_ecouter(false, cx);
        }
        cx.notify();
    }

    /// Un accord depuis la note la plus grave, puis la question suivante, sans rien toucher.
    fn feliciter(&mut self, question: &Question, cx: &mut Context<Self>) {
        self.son.arpege(
            self.instrument,
            question.reference_hz.min(question.seconde_hz),
        );
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        courant.lecture = None;
        courant.minuterie = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ENCHAINEMENT).await;
            this.update(cx, |this, cx| this.continuer(cx)).ok();
        }));
    }
}

/// Le seuil dépend du son : chaque instrument a le sien.
fn a_l_instrument(instrument: Instrument) -> &'static str {
    match instrument {
        Instrument::Piano => "au piano",
        Instrument::Guitare => "à la guitare",
        Instrument::Rhodes => "au piano électrique",
        Instrument::Harmonium => "à l'harmonium",
    }
}

pub fn bilan_vue(
    bilans: &[Bilan],
    instrument: Instrument,
    bilan: &Bilan,
    cx: &mut Context<Kuulino>,
) -> Div {
    let bilans = &avec_timbre(bilans, instrument.timbre());
    let progression = Progression::a(bilans, Some(&bilan.seance));
    let id = SharedString::from(format!("cadran-{}", bilan.seance));
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(div().text_color(rgb(DISCRET)).child(format!(
            "Ton seuil aujourd'hui, {}",
            a_l_instrument(instrument)
        )))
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
        .child(boutons_bilan(Sorte::HautOuBas, cx))
}

/// La carte de l'accueil, avec le seuil actuel et sa courbe pour l'instrument choisi,
/// recalculés à partir du journal.
pub fn carte_accueil(bilans: &[Bilan], instrument: Instrument, cx: &mut Context<Kuulino>) -> Div {
    let jamais_joue = bilans.is_empty();
    let bilans = &avec_timbre(bilans, instrument.timbre());
    let progression = Progression::a(bilans, None);
    let avec = a_l_instrument(instrument);
    let resume = match (progression.seuils.last(), progression.depart()) {
        _ if jamais_joue => "Deux notes proches. Laquelle est la plus haute ?".into(),
        (None, _) => {
            format!("Pas encore de seuil {avec} : il faut en général 40 à 60 essais.")
        }
        (Some(&seuil), Some(depart)) if progression.seuils.len() > 1 => format!(
            "Ton seuil {avec} : {} cents, contre {} au début.",
            decimal(seuil, 1),
            decimal(depart, 1)
        ),
        (Some(&seuil), _) => format!("Ton seuil {avec} : {} cents.", decimal(seuil, 1)),
    };
    let dessin = div().h(px(110.)).map(|d| {
        if progression.seuils.len() > 1 {
            return d.child(progres::courbe(
                &progression.seuils,
                date_du_premier_seuil(bilans),
                date_du_dernier_seuil(bilans, None),
                LARGEUR_COURBE_CARTE,
                84.,
            ));
        }
        let note = |couleur: u32, haut: f32| {
            div()
                .flex_1()
                .h(px(76.))
                .mt(px(haut))
                .child(corde(rgb(couleur), 22., 0.))
        };
        d.flex()
            .gap_5()
            .child(note(FROID, 26.))
            .child(note(CHAUD, 4.))
    });
    carte(dessin, Sorte::HautOuBas.nom())
        .child(div().flex_1().text_color(rgb(DISCRET)).child(resume))
        .child(
            bouton_principal("commencer", "Commencer", "1", cx, |this, cx| {
                this.commencer(Sorte::HautOuBas, cx)
            })
            .mt_2(),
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

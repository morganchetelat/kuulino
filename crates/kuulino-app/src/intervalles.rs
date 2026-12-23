//! Les écrans d'« Intervalles » : deux notes, leur nom à trouver, puis le clavier qui les
//! montre avec un peu de théorie.

use gpui::{Context, Div, FontWeight, Task, div, prelude::*, px, rgb};
use gpui_kit::component::button::Button;
use kuulino_exercices::intervalles::{
    BASSES, Bilan, Details, ID, INTERVALLES, Intervalle, Intervalles, Parcours, Question, VERSION,
    intervalle_joue,
};
use web_time::Instant;

use crate::{
    Ecran, Exercice, Kuulino, Sorte, bouton_reecouter, bouton_suivant, boutons_bilan,
    clavier::clavier,
    seance::Seance,
    ui::{
        CHAUD, DISCRET, FROID, LARGEUR_COURBE_CARTE, au_clic, bouton, bouton_principal, carte,
        choisi, statistique,
    },
};

/// La touche de chaque réponse, dans l'ordre affiché.
const TOUCHES: [&str; INTERVALLES.len()] =
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "a", "b"];

pub struct EnCours {
    exercice: Intervalles,
    /// Les réponses proposées. Un intervalle ouvert par une réponse n'y entre qu'à la
    /// question suivante.
    choix: Vec<&'static Intervalle>,
    question: Question,
    etape: Etape,
    /// Passe de l'écoute à la réponse quand les notes finissent, puis d'une bonne réponse à
    /// la question suivante.
    minuterie: Option<Task<()>>,
}

#[derive(Clone, Copy)]
enum Etape {
    /// Les notes jouent : la réponse attend la fin de l'écoute.
    Ecoute,
    Reponse {
        depuis: Instant,
    },
    Revele {
        bonne: bool,
        /// L'intervalle que cette réponse vient d'ouvrir.
        ouvert: Option<&'static Intervalle>,
        /// L'intervalle montré au clavier, en demi-tons : le bon, puis celui qu'on compare.
        montre: u8,
    },
}

impl EnCours {
    pub fn new(graine: u64, parcours: Parcours) -> Self {
        let mut exercice = Intervalles::new(graine, parcours);
        Self {
            choix: exercice.choix(),
            question: exercice.question(),
            exercice,
            etape: Etape::Ecoute,
            minuterie: None,
        }
    }

    pub fn suivante(&mut self) {
        self.minuterie = None;
        self.choix = self.exercice.choix();
        self.question = self.exercice.question();
        self.etape = Etape::Ecoute;
    }

    /// À la pause : sans minuterie, une écoute coupée ne passe pas à la réponse, ni une bonne
    /// réponse à la question suivante.
    pub fn suspendre(&mut self) {
        self.minuterie = None;
    }

    /// Quand le son est coupé après une réponse, la question suivante attend.
    pub fn faire_silence(&mut self) {
        if matches!(self.etape, Etape::Revele { .. }) {
            self.minuterie = None;
        }
    }

    pub fn entete(&self, seance: &Seance) -> String {
        let numero = match self.etape {
            Etape::Revele { .. } => seance.essais,
            _ => seance.essais + 1,
        };
        format!("Essai {numero} · {} intervalles", self.choix.len())
    }

    pub fn vue(&self, cx: &mut Context<Kuulino>) -> Div {
        let juste = self.question.intervalle;
        let (titre, sous_titre) = match self.etape {
            Etape::Ecoute => ("Écoute…".into(), " "),
            Etape::Reponse { .. } => ("Quel est cet intervalle ?".into(), " "),
            Etape::Revele { bonne: true, .. } => {
                (format!("Oui : {}", juste.nom.to_lowercase()), juste.theorie)
            }
            Etape::Revele { .. } => (
                format!("C'était : {}", juste.nom.to_lowercase()),
                juste.theorie,
            ),
        };
        let (revele, ouvert) = match self.etape {
            Etape::Revele { ouvert, .. } => (true, ouvert),
            _ => (false, None),
        };
        let basse = self.question.basse_midi;
        let mut allumees = vec![(basse, FROID)];
        if let Etape::Revele { montre, .. } = self.etape {
            allumees.push((basse + montre, CHAUD));
        }
        let choix: Vec<_> = self
            .choix
            .iter()
            .enumerate()
            .map(|(rang, intervalle)| {
                self.choix_vue(rang, intervalle, revele && *intervalle == juste, cx)
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_5()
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
                    .child(div().text_color(rgb(DISCRET)).child(sous_titre)),
            )
            .child(clavier((BASSES.0, BASSES.1 + 12), (720., 130.), &allumees))
            .child(
                div()
                    .w(px(836.))
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_3()
                    .children(choix),
            )
            .children(ouvert.map(|nouveau| {
                div()
                    .text_center()
                    .child(format!(
                        "Nouvel intervalle : {}",
                        nouveau.nom.to_lowercase()
                    ))
                    .child(div().text_color(rgb(DISCRET)).child(nouveau.theorie))
            }))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(bouton_reecouter(cx))
                    .children(ouvert.map(|nouveau| {
                        bouton(
                            "nouveau",
                            "Écouter le nouveau",
                            "N",
                            cx,
                            move |this, cx| this.intervalles_comparer(nouveau.demi_tons, cx),
                        )
                    }))
                    .when(revele, |d| d.child(bouton_suivant(cx))),
            )
    }

    /// Une réponse possible. Une fois la réponse donnée, elle fait entendre son intervalle
    /// depuis la même note basse, pour comparer.
    fn choix_vue(
        &self,
        rang: usize,
        intervalle: &'static Intervalle,
        juste: bool,
        cx: &mut Context<Kuulino>,
    ) -> Button {
        let demi_tons = intervalle.demi_tons;
        Button::new(("choix", rang))
            .label(intervalle.nom)
            .w(px(200.))
            .h(px(44.))
            .text_size(px(16.))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(DISCRET))
                    .child(TOUCHES[rang].to_uppercase()),
            )
            .map(|b| choisi(b, juste))
            .on_click(au_clic(cx, move |this, cx| {
                this.intervalles_choisir(demi_tons, cx)
            }))
    }
}

fn en_cours(ecran: &mut Ecran) -> Option<(&mut Seance, &mut EnCours)> {
    match ecran {
        Ecran::Seance(seance, Exercice::Intervalles(courant)) => Some((seance, courant)),
        _ => None,
    }
}

impl Kuulino {
    /// Joue la question. Avant la réponse, celle-ci n'est acceptée qu'une fois les notes
    /// finies ; après, on entend aussi les deux notes ensemble. `compter` est faux quand on
    /// rejoue la question après une pause : ce n'est pas une écoute demandée.
    pub(crate) fn intervalles_ecouter(&mut self, compter: bool, cx: &mut Context<Self>) {
        let Some((seance, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        cx.notify();
        if let Etape::Revele { montre, .. } = &mut courant.etape {
            *montre = courant.question.intervalle.demi_tons;
            courant.minuterie = None;
            self.son
                .jouer(self.instrument, &courant.question.notes_et_accord());
            return;
        }
        let Some(duree) = self.son.jouer(self.instrument, &courant.question.notes()) else {
            return;
        };
        if compter {
            seance.ecoutes += 1;
        }
        courant.etape = Etape::Ecoute;
        courant.minuterie = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duree).await;
            this.update(cx, |this, cx| {
                if let Some((_, courant)) = en_cours(&mut this.ecran)
                    && matches!(courant.etape, Etape::Ecoute)
                {
                    courant.etape = Etape::Reponse {
                        depuis: Instant::now(),
                    };
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Rejoue la question après une pause, si la réponse n'est pas encore donnée.
    pub(crate) fn intervalles_reprendre(&mut self, cx: &mut Context<Self>) {
        if let Some((_, courant)) = en_cours(&mut self.ecran)
            && !matches!(courant.etape, Etape::Revele { .. })
        {
            self.intervalles_ecouter(false, cx);
        }
    }

    /// Les touches propres à l'exercice. Renvoie faux pour une touche qu'il ne traite pas.
    pub(crate) fn intervalles_touche(&mut self, touche: &str, cx: &mut Context<Self>) -> bool {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return false;
        };
        match (courant.etape, touche) {
            (Etape::Revele { .. }, "enter" | "space") => self.continuer(cx),
            (
                Etape::Revele {
                    ouvert: Some(nouveau),
                    ..
                },
                "n",
            ) => self.intervalles_comparer(nouveau.demi_tons, cx),
            _ => {
                let Some(intervalle) = TOUCHES
                    .iter()
                    .position(|t| *t == touche)
                    .and_then(|rang| courant.choix.get(rang))
                else {
                    return false;
                };
                let demi_tons = intervalle.demi_tons;
                self.intervalles_choisir(demi_tons, cx);
            }
        }
        true
    }

    /// Répond, ou compare une fois la réponse donnée.
    fn intervalles_choisir(&mut self, demi_tons: u8, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        match courant.etape {
            Etape::Ecoute => {}
            Etape::Reponse { depuis } => self.intervalles_repondre(demi_tons, depuis, cx),
            Etape::Revele { .. } => self.intervalles_comparer(demi_tons, cx),
        }
    }

    fn intervalles_repondre(&mut self, reponse: u8, depuis: Instant, cx: &mut Context<Self>) {
        let Some((seance, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let question = courant.question;
        let demi_tons = question.intervalle.demi_tons;
        let bonne = reponse == demi_tons;
        let details = Details {
            basse_midi: question.basse_midi,
            demi_tons,
            reponse,
            choix: courant.choix.iter().map(|i| i.demi_tons).collect(),
            timbre: self.instrument.timbre().into(),
            temps_reponse_ms: depuis.elapsed().as_millis() as u32,
            ecoutes: seance.ecoutes,
        };
        let essai = seance.essai(ID, VERSION, details);
        let ouvert = courant.exercice.repondre(&question, reponse);
        courant.etape = Etape::Revele {
            bonne,
            ouvert,
            montre: demi_tons,
        };
        courant.minuterie = None;
        self.carnet.enregistrer(essai);
        let duree = self.son.jouer(self.instrument, &question.notes_et_accord());
        // Après une bonne réponse, la suite vient seule, sauf s'il y a un nouvel intervalle
        // à découvrir.
        if let (true, None, Some(duree)) = (bonne, ouvert, duree)
            && let Some((_, courant)) = en_cours(&mut self.ecran)
        {
            courant.minuterie = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(duree).await;
                this.update(cx, |this, cx| this.continuer(cx)).ok();
            }));
        }
        cx.notify();
    }

    /// Fait entendre un autre intervalle depuis la même note basse et le montre au clavier.
    fn intervalles_comparer(&mut self, demi_tons: u8, cx: &mut Context<Self>) {
        let Some((_, courant)) = en_cours(&mut self.ecran) else {
            return;
        };
        let Etape::Revele { montre, .. } = &mut courant.etape else {
            return;
        };
        *montre = demi_tons;
        courant.minuterie = None;
        self.son.jouer(
            self.instrument,
            &intervalle_joue(courant.question.basse_midi, demi_tons),
        );
        cx.notify();
    }
}

pub fn bilan_vue(parcours: &Parcours, bilan: &Bilan, cx: &mut Context<Kuulino>) -> Div {
    let phrase = match bilan.confusion {
        Some((joue, reponse)) => format!(
            "Confusion fréquente : tu réponds « {} » pour « {} ».",
            reponse.nom.to_lowercase(),
            joue.nom.to_lowercase()
        ),
        None => "Aucune confusion ne revient dans cette séance.".into(),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .child(
            div()
                .text_color(rgb(DISCRET))
                .child("Intervalles bien reconnus aujourd'hui"),
        )
        .child(
            div()
                .text_size(px(56.))
                .child(format!("{} %", 100 * bilan.bonnes / bilan.essais.max(1))),
        )
        .child(div().text_size(px(17.)).child(phrase))
        .child(
            div()
                .flex()
                .gap_8()
                .text_sm()
                .text_color(rgb(DISCRET))
                .child(statistique(bilan.essais.to_string(), "essais"))
                .child(statistique(
                    format!("{} sur {}", parcours.ouverts().len(), INTERVALLES.len()),
                    "intervalles ouverts",
                )),
        )
        .when(parcours.ouverts().len() < INTERVALLES.len(), |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(rgb(DISCRET))
                    .child("Un intervalle s'ajoute à 10 bonnes réponses sur les 12 dernières."),
            )
        })
        .child(boutons_bilan(Sorte::Intervalles, cx))
}

/// La carte de l'accueil, avec le nombre d'intervalles ouverts.
pub fn carte_accueil(commence: bool, parcours: &Parcours, cx: &mut Context<Kuulino>) -> Div {
    let resume = match commence {
        true => format!(
            "{} intervalles ouverts sur {}.",
            parcours.ouverts().len(),
            INTERVALLES.len()
        ),
        false => "Deux notes. Quel est l'écart entre elles ?".into(),
    };
    let dessin = div().h(px(110.)).child(clavier(
        (60, 72),
        (LARGEUR_COURBE_CARTE, 84.),
        &[(60, FROID), (67, CHAUD)],
    ));
    carte(dessin, Sorte::Intervalles.nom())
        .child(div().flex_1().text_color(rgb(DISCRET)).child(resume))
        .child(
            bouton_principal("commencer-intervalles", "Commencer", "3", cx, |this, cx| {
                this.commencer(Sorte::Intervalles, cx)
            })
            .mt_2(),
        )
}

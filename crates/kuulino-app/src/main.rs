#![cfg_attr(target_family = "wasm", no_main)]

mod accord;
mod progres;
mod stockage;

use std::{borrow::Cow, time::Duration};

use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, MouseMoveEvent, Pixels,
    SharedString, Stateful, Task, TitlebarOptions, Window, WindowOptions, div, prelude::*, px, rgb,
};
use kuulino_audio::{Moteur, Note, TIMBRE};
use kuulino_core::journal::{Essai, FORMAT, Journal, date_iso};
use kuulino_exercices::{
    accord_juste::{self, AccordJuste},
    haut_ou_bas::{self, Bilan, Details, HautOuBas, NotePlusHaute, Progression, Question},
};
use web_time::{Instant, SystemTime, UNIX_EPOCH};

use stockage::Stockage;

const DUREE_SEANCE: Duration = Duration::from_secs(10 * 60);

// Jamais de rouge ni de vert : une erreur n'est pas une faute.
const FOND: u32 = 0x1c1e24;
const PANNEAU: u32 = 0x262a33;
const PANNEAU_SURVOL: u32 = 0x323743;
const BORDURE: u32 = 0x5a6274;
const TEXTE: u32 = 0xe0e0e0;
const DISCRET: u32 = 0x8a8f9a;
const CHAUD: u32 = 0xffa45c;
const FROID: u32 = 0x6cb4ff;
/// Neutre lumineux : ce qui marque un progrès. Le chaud et le froid disent trop haut ou trop bas.
const LUMINEUX: u32 = 0xfff1cc;

enum Etape {
    Accueil,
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
    Bilan(Bilan),
    /// La note du doigt se règle au curseur. `depuis` marque l'entrée de la note du doigt.
    Ajuste {
        question: accord_juste::Question,
        decalage: f64,
        depuis: Instant,
    },
    AccordRevele {
        question: accord_juste::Question,
        decalage: f64,
        /// La version de l'accord qui sonne.
        ecoute: accord::Version,
    },
    AccordBilan(accord_juste::Bilan),
}

#[derive(Clone, Copy, PartialEq)]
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

enum Exercice {
    HautOuBas(HautOuBas),
    Accord(AccordJuste),
}

struct Seance {
    id: String,
    debut: Instant,
    exercice: Exercice,
    /// Essais répondus.
    essais: u32,
    /// Écoutes de la question en cours.
    ecoutes: u32,
    /// Début de la pause en cours. Le temps passé en pause ne compte pas dans la séance.
    pause: Option<Instant>,
}

impl Seance {
    /// Temps de séance écoulé, sans les pauses.
    fn ecoule(&self) -> Duration {
        self.pause
            .unwrap_or_else(Instant::now)
            .duration_since(self.debut)
    }
}

struct Kuulino {
    focus: FocusHandle,
    stockage: Stockage,
    journal: Journal,
    /// Bilans des séances, recalculés à l'ouverture et à chaque fin de séance.
    bilans: Vec<Bilan>,
    bilans_accord: Vec<accord_juste::Bilan>,
    moteur: Option<Moteur>,
    etape: Etape,
    seance: Option<Seance>,
    /// Essai pas encore écrit après un échec d'écriture, à réessayer tel quel.
    en_attente: Option<Essai>,
    /// Échec d'écriture du journal, jusqu'au prochain enregistrement réussi.
    erreur: Option<SharedString>,
    /// Échec du son, jusqu'au prochain appel au son réussi.
    erreur_son: Option<SharedString>,
    avertissement: Option<SharedString>,
    minuterie: Option<Task<()>>,
    /// Curseur tenu : position verticale du pointeur et décalage au moment de la prise.
    glisse: Option<(Pixels, f64)>,
    /// Fin du coup d'archet en cours dans « Accord juste ».
    son_fin: Option<Instant>,
}

impl Kuulino {
    fn new(focus: FocusHandle) -> Self {
        let (stockage, journal, avertissement) = Stockage::ouvrir();
        Self {
            focus,
            stockage,
            bilans: haut_ou_bas::bilans(&journal),
            bilans_accord: accord_juste::bilans(&journal),
            journal,
            moteur: None,
            etape: Etape::Accueil,
            seance: None,
            en_attente: None,
            erreur: None,
            erreur_son: None,
            avertissement: avertissement.map(Into::into),
            minuterie: None,
            glisse: None,
            son_fin: None,
        }
    }

    fn commencer(&mut self, sorte: Sorte, cx: &mut Context<Self>) {
        if self.moteur.is_none() {
            self.moteur = self.suivre_son(Moteur::ouvrir(), "Pas de son");
            if self.moteur.is_none() {
                cx.notify();
                return;
            }
        }
        let maintenant = maintenant_ms();
        self.seance = Some(Seance {
            id: format!("{}:{maintenant}", self.stockage.appareil),
            debut: Instant::now(),
            exercice: match sorte {
                Sorte::HautOuBas => Exercice::HautOuBas(HautOuBas::new(maintenant)),
                Sorte::Accord => Exercice::Accord(AccordJuste::new(maintenant)),
            },
            essais: 0,
            ecoutes: 0,
            pause: None,
        });
        self.question_suivante(cx);
    }

    fn question_suivante(&mut self, cx: &mut Context<Self>) {
        let Some(seance) = &mut self.seance else {
            return;
        };
        if seance.ecoule() >= DUREE_SEANCE {
            self.terminer(cx);
            return;
        }
        seance.ecoutes = 0;
        let exercice = match &mut seance.exercice {
            Exercice::HautOuBas(exercice) => exercice,
            Exercice::Accord(exercice) => {
                let question = exercice.question();
                self.accord_commencer(question, cx);
                return;
            }
        };
        let question = exercice.question();
        // Quitte l'étape « Revele » avant de jouer, sinon `ecouter` y verrait une réécoute.
        self.etape = Etape::Ecoute(question);
        self.ecouter(question, true, cx);
    }

    /// Joue la question. Avant la réponse, celle-ci n'est acceptée qu'une fois les notes
    /// finies ; après, la réécoute ne change rien à l'essai. `compter` est faux quand on
    /// rejoue la question après une pause : ce n'est pas une écoute demandée.
    fn ecouter(&mut self, question: Question, compter: bool, cx: &mut Context<Self>) {
        let (Some(moteur), Some(_)) = (&mut self.moteur, &self.seance) else {
            return;
        };
        let notes = question.notes().map(|n| Note {
            hz: n.hz,
            debut_s: n.debut_s,
            duree_s: n.duree_s,
        });
        let resultat = moteur.jouer(&notes);
        let Some(duree) = self.suivre_son(resultat, "Lecture impossible") else {
            cx.notify();
            return;
        };
        if matches!(self.etape, Etape::Revele { .. }) {
            return;
        }
        if let Some(seance) = &mut self.seance
            && compter
        {
            seance.ecoutes += 1;
        }
        self.etape = Etape::Ecoute(question);
        self.minuterie = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duree).await;
            this.update(cx, |this, cx| {
                if let Etape::Ecoute(question) = this.etape {
                    this.etape = Etape::Reponse {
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

    fn reecouter(&mut self, cx: &mut Context<Self>) {
        match self.etape {
            Etape::Ajuste {
                question, decalage, ..
            } => return self.accord_ecouter(question, decalage, true, cx),
            Etape::AccordRevele { .. } => return self.accord_comparer(accord::Version::Toi, cx),
            _ => {}
        }
        let question = match self.etape {
            Etape::Ecoute(question)
            | Etape::Reponse { question, .. }
            | Etape::Revele { question, .. } => question,
            _ => return,
        };
        self.ecouter(question, true, cx);
    }

    fn repondre(&mut self, reponse: NotePlusHaute, cx: &mut Context<Self>) {
        let Etape::Reponse { question, depuis } = self.etape else {
            return;
        };
        let Some(seance) = &mut self.seance else {
            return;
        };
        let Exercice::HautOuBas(exercice) = &mut seance.exercice else {
            return;
        };
        let bonne = exercice.evaluer(&question, reponse);
        seance.essais += 1;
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
        let essai = Essai {
            format: FORMAT,
            id: format!("{}-{}", seance.id, seance.essais),
            appareil: self.stockage.appareil.clone(),
            seance: seance.id.clone(),
            ordre: seance.essais,
            date: date_iso(maintenant_ms()),
            exercice: haut_ou_bas::ID.into(),
            version_exercice: haut_ou_bas::VERSION,
            details: serde_json::to_value(details).expect("les détails se sérialisent"),
        };
        self.etape = Etape::Revele {
            question,
            reponse,
            bonne,
        };
        self.enregistrer(essai);
        cx.notify();
    }

    fn enregistrer(&mut self, essai: Essai) {
        match self.stockage.enregistrer(&essai) {
            Ok(()) => {
                self.journal.ajouter(essai);
                self.erreur = None;
            }
            Err(erreur) => {
                self.erreur = Some(
                    format!("Essai non enregistré : {erreur:#}. Entrée pour réessayer.").into(),
                );
                self.en_attente = Some(essai);
            }
        }
    }

    /// Passe à la question suivante, une fois l'essai en cours enregistré.
    fn continuer(&mut self, cx: &mut Context<Self>) {
        if let Some(essai) = self.en_attente.take() {
            self.enregistrer(essai);
            if self.en_attente.is_some() {
                cx.notify();
                return;
            }
        }
        self.question_suivante(cx);
    }

    /// Met la séance en pause en coupant le son, ou la reprend en rejouant la question.
    fn basculer_pause(&mut self, cx: &mut Context<Self>) {
        let Some(seance) = &mut self.seance else {
            return;
        };
        let Some(depuis) = seance.pause.take() else {
            seance.pause = Some(Instant::now());
            // Sans minuterie, une écoute coupée ne passe pas à la réponse pendant la pause.
            self.minuterie = None;
            self.glisse = None;
            self.son_fin = None;
            self.couper_son(cx);
            return;
        };
        seance.debut += depuis.elapsed();
        match self.etape {
            Etape::Ecoute(question) | Etape::Reponse { question, .. } => {
                self.ecouter(question, false, cx)
            }
            Etape::Ajuste {
                question, decalage, ..
            } => self.accord_ecouter(question, decalage, false, cx),
            Etape::AccordRevele { ecoute, .. } => self.accord_comparer(ecoute, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Coupe le son en cours sans arrêter la séance. Réécouter ou régler le relance.
    fn couper_son(&mut self, cx: &mut Context<Self>) {
        self.son_fin = None;
        if let Some(moteur) = &mut self.moteur {
            let resultat = moteur.couper();
            self.suivre_son(resultat, "Son non coupé");
        }
        cx.notify();
    }

    /// Retient l'échec d'un appel au son, ou l'efface quand le son remarche.
    fn suivre_son<T>(&mut self, resultat: anyhow::Result<T>, echec: &str) -> Option<T> {
        match resultat {
            Ok(valeur) => {
                self.erreur_son = None;
                Some(valeur)
            }
            Err(erreur) => {
                self.erreur_son = Some(format!("{echec} : {erreur:#}").into());
                None
            }
        }
    }

    fn en_pause(&self) -> bool {
        self.seance.as_ref().is_some_and(|s| s.pause.is_some())
    }

    /// Termine la séance, sauf si un essai reste impossible à enregistrer : la séance reste
    /// alors ouverte pour qu'il ne se perde pas.
    fn terminer(&mut self, cx: &mut Context<Self>) {
        if let Some(essai) = self.en_attente.take() {
            self.enregistrer(essai);
            if self.en_attente.is_some() {
                cx.notify();
                return;
            }
        }
        // Fermer le flux libère la sortie audio entre deux séances ; `commencer` le rouvre.
        self.moteur = None;
        self.minuterie = None;
        self.glisse = None;
        self.son_fin = None;
        let Some(seance) = self.seance.take() else {
            return;
        };
        self.bilans = haut_ou_bas::bilans(&self.journal);
        self.bilans_accord = accord_juste::bilans(&self.journal);
        self.etape = match seance.exercice {
            Exercice::HautOuBas(_) => self
                .bilans
                .iter()
                .find(|bilan| bilan.seance == seance.id)
                .cloned()
                .map_or(Etape::Accueil, Etape::Bilan),
            Exercice::Accord(_) => self
                .bilans_accord
                .iter()
                .find(|bilan| bilan.seance == seance.id)
                .cloned()
                .map_or(Etape::Accueil, Etape::AccordBilan),
        };
        cx.notify();
    }

    fn touche(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        // Cmd-1 ou Ctrl-R sont des raccourcis du système, pas des réponses.
        if event.keystroke.modifiers.modified() {
            return;
        }
        let en_seance = self.seance.is_some();
        if self.en_pause() {
            match event.keystroke.key.as_str() {
                "p" => self.basculer_pause(cx),
                "escape" => self.terminer(cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        match (&self.etape, event.keystroke.key.as_str()) {
            (Etape::Accueil, "1") => self.commencer(Sorte::HautOuBas, cx),
            (Etape::Accueil, "2") => self.commencer(Sorte::Accord, cx),
            (Etape::Bilan(_), "enter" | "space") => self.commencer(Sorte::HautOuBas, cx),
            (Etape::AccordBilan(_), "enter" | "space") => self.commencer(Sorte::Accord, cx),
            (Etape::Bilan(_) | Etape::AccordBilan(_), "escape") => {
                self.etape = Etape::Accueil;
                cx.notify();
            }
            (Etape::Ajuste { .. }, "up") => self.accord_deplacer(1.0, cx),
            (Etape::Ajuste { .. }, "down") => self.accord_deplacer(-1.0, cx),
            (Etape::Ajuste { .. }, "enter" | "space") => self.accord_valider(cx),
            (Etape::AccordRevele { .. }, "j") => self.accord_comparer(accord::Version::Juste, cx),
            (Etape::AccordRevele { .. }, "t") => {
                self.accord_comparer(accord::Version::Accordeur, cx)
            }
            (Etape::AccordRevele { .. }, "enter" | "space") => self.continuer(cx),
            (Etape::Reponse { .. }, "left" | "1") => self.repondre(NotePlusHaute::Premiere, cx),
            (Etape::Reponse { .. }, "right" | "2") => self.repondre(NotePlusHaute::Seconde, cx),
            (Etape::Revele { .. }, "enter" | "space") => self.continuer(cx),
            (_, "r") if en_seance => self.reecouter(cx),
            (_, "p") if en_seance => self.basculer_pause(cx),
            (_, "s") if en_seance => self.couper_son(cx),
            (_, "escape") if en_seance => self.terminer(cx),
            _ => return,
        }
        // Dans le navigateur, une Entrée laissée au navigateur revient en seconde Entrée,
        // qui passerait l'accord tout juste validé.
        cx.stop_propagation();
    }

    fn entete(&self) -> Div {
        let progression = self.seance.as_ref().map(|seance| {
            let minutes = seance.ecoule().as_secs() / 60;
            let exercice = match &seance.exercice {
                Exercice::HautOuBas(exercice) => exercice,
                Exercice::Accord(_) => {
                    let numero = match self.etape {
                        Etape::AccordRevele { .. } => seance.essais,
                        _ => seance.essais + 1,
                    };
                    let pause = if seance.pause.is_some() {
                        " · en pause"
                    } else {
                        ""
                    };
                    return format!("Accord {numero} · {minutes} min sur 10{pause}");
                }
            };
            // Une fois la réponse donnée, l'essai affiché reste celui qu'on vient de jouer,
            // et non le suivant que l'escalier a déjà préparé.
            let (numero, ecart) = match &self.etape {
                Etape::Revele { question, .. } => (seance.essais, question.ecart_cents.abs()),
                _ => (seance.essais + 1, exercice.ecart()),
            };
            let pause = if seance.pause.is_some() {
                " · en pause"
            } else {
                ""
            };
            format!(
                "Essai {numero} · {minutes} min sur 10 · écart {} cents{pause}",
                decimal(ecart, 1)
            )
        });
        let sorte = match (&self.seance, &self.etape) {
            (
                Some(Seance {
                    exercice: Exercice::HautOuBas(_),
                    ..
                }),
                _,
            )
            | (None, Etape::Bilan(_)) => Some(Sorte::HautOuBas),
            (Some(_), _) | (None, Etape::AccordBilan(_)) => Some(Sorte::Accord),
            _ => None,
        };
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
        let aide = match self.etape {
            _ if self.en_pause() => "P : reprendre   Échap : terminer",
            Etape::Accueil => "1 : haut ou bas   2 : accord juste",
            Etape::Bilan(_) | Etape::AccordBilan(_) => "Entrée : nouvelle séance   Échap : accueil",
            Etape::Ajuste { .. } => {
                "↑ ↓ ou glisser : régler   Entrée : c'est juste   R : réécouter   S : silence   \
                 P : pause   Échap : terminer"
            }
            Etape::AccordRevele { .. } => {
                "R : ta version   J : juste   T : accordeur   S : silence   Entrée : suivant   P : pause   \
                 Échap : terminer"
            }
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
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_6()
            .py_3()
            .text_sm()
            .children(
                [&self.erreur, &self.erreur_son]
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

    fn accueil(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .gap_6()
            .child(
                carte(
                    Sorte::HautOuBas.nom(),
                    "Deux notes proches, l'une après l'autre. Laquelle est la plus haute ? \
                     L'écart se resserre quand tu réussis.",
                )
                .child(self.progression_accueil())
                .child(
                    bouton("commencer", "Commencer · 10 min (1)").on_click(
                        cx.listener(|this, _, _, cx| this.commencer(Sorte::HautOuBas, cx)),
                    ),
                ),
            )
            .child(
                carte(
                    Sorte::Accord.nom(),
                    "La corde à vide, puis la note du doigt, fausse. Monte-la ou descends-la \
                     jusqu'à ce que l'accord ne batte plus.",
                )
                .child(self.accord_accueil())
                .child(
                    bouton("commencer-accord", "Commencer · 10 min (2)")
                        .on_click(cx.listener(|this, _, _, cx| this.commencer(Sorte::Accord, cx))),
                ),
            )
    }

    fn question_vue(&self, actif: bool, cx: &mut Context<Self>) -> Div {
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
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_6()
            .child(div().text_size(px(20.)).child(consigne))
            .child(
                div()
                    .flex()
                    .gap_6()
                    .child(zone(
                        "premiere",
                        "La première",
                        "← ou 1",
                        NotePlusHaute::Premiere,
                    ))
                    .child(zone(
                        "seconde",
                        "La seconde",
                        "→ ou 2",
                        NotePlusHaute::Seconde,
                    )),
            )
            .child(self.actions(false, cx))
    }

    fn revele(
        &self,
        question: Question,
        reponse: NotePlusHaute,
        bonne: bool,
        cx: &mut Context<Self>,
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
            .child(self.actions(true, cx))
    }

    fn actions(&self, suivant: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .gap_3()
            .child(
                bouton("reecouter", "Réécouter (R)")
                    .on_click(cx.listener(|this, _, _, cx| this.reecouter(cx))),
            )
            .when(suivant, |d| {
                d.child(
                    bouton("suivant", "Suivant (Entrée)")
                        .on_click(cx.listener(|this, _, _, cx| this.continuer(cx))),
                )
            })
            .child(bouton_silence(cx))
            .child(bouton_pause(cx))
            .child(
                bouton("terminer", "Terminer (Échap)")
                    .on_click(cx.listener(|this, _, _, cx| this.terminer(cx))),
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
                div()
                    .flex()
                    .gap_3()
                    .pt_2()
                    .child(
                        bouton("reprendre", "Reprendre (P)")
                            .on_click(cx.listener(|this, _, _, cx| this.basculer_pause(cx))),
                    )
                    .child(
                        bouton("terminer", "Terminer (Échap)")
                            .on_click(cx.listener(|this, _, _, cx| this.terminer(cx))),
                    ),
            )
    }

    fn bilan_vue(&self, bilan: &Bilan, cx: &mut Context<Self>) -> Div {
        let progression = Progression::a(&self.bilans, Some(&bilan.seance));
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
                    None => self.date_du_dernier_seuil(Some(&bilan.seance)),
                };
                d.child(div().pt_1().child(progres::courbe(
                    &progression.seuils,
                    self.date_du_premier_seuil(),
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
                    .child(statistique(pourcentage(bilan), "justes")),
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

    /// Le seuil actuel et sa courbe, recalculés à partir du journal.
    fn progression_accueil(&self) -> Div {
        let progression = Progression::a(&self.bilans, None);
        let resume = match (progression.seuils.last(), progression.depart()) {
            _ if self.bilans.is_empty() => "Aucune séance enregistrée pour l'instant.".into(),
            (None, _) => "Pas encore de seuil : il faut en général 40 à 60 essais.".into(),
            (Some(&seuil), Some(depart)) if progression.seuils.len() > 1 => format!(
                "Ton seuil : {} cents, contre {} à ta première séance.",
                decimal(seuil, 1),
                decimal(depart, 1)
            ),
            (Some(&seuil), _) => format!("Ton seuil : {} cents.", decimal(seuil, 1)),
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .child(div().text_sm().child(resume))
            .when(progression.seuils.len() > 1, |d| {
                d.child(progres::courbe(
                    &progression.seuils,
                    self.date_du_premier_seuil(),
                    self.date_du_dernier_seuil(None),
                    LARGEUR_COURBE_CARTE,
                    56.,
                ))
            })
    }

    /// Date de la dernière séance avec un seuil, jusqu'à `seance` comprise. Même lecture
    /// de `seance` que `Progression::a` : absente ou inconnue, c'est la dernière séance.
    fn date_du_dernier_seuil(&self, seance: Option<&str>) -> String {
        let fin = seance
            .and_then(|id| self.bilans.iter().position(|b| b.seance == id))
            .map_or(self.bilans.len(), |i| i + 1);
        self.bilans[..fin]
            .iter()
            .rev()
            .find(|b| b.seuil.is_some())
            .map_or(String::new(), |b| date_courte(&b.date))
    }

    fn date_du_premier_seuil(&self) -> String {
        self.bilans
            .iter()
            .find(|b| b.seuil.is_some())
            .map_or(String::new(), |b| date_courte(&b.date))
    }
}

impl Render for Kuulino {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contenu = match &self.etape {
            _ if self.en_pause() => self.pause_vue(cx),
            Etape::Accueil => self.accueil(cx),
            Etape::Ecoute(_) => self.question_vue(false, cx),
            Etape::Reponse { .. } => self.question_vue(true, cx),
            Etape::Revele {
                question,
                reponse,
                bonne,
            } => self.revele(*question, *reponse, *bonne, cx),
            Etape::Bilan(bilan) => self.bilan_vue(bilan, cx),
            Etape::Ajuste {
                question, decalage, ..
            } => self.accord_ajuste_vue(question, *decalage, cx),
            Etape::AccordRevele {
                question,
                decalage,
                ecoute,
            } => self.accord_revele_vue(question, *decalage, *ecoute, cx),
            Etape::AccordBilan(bilan) => self.accord_bilan_vue(bilan, cx),
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.touche(event, cx)))
            // Le curseur suit le pointeur partout dans la fenêtre tant que le bouton est tenu.
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, _, cx| this.accord_glisser(event, cx)),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.glisse = None),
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

/// Largeur utile d'une carte de l'accueil.
const LARGEUR_COURBE_CARTE: f32 = 344.;

/// Un exercice sur l'accueil : son nom, ce qu'on y fait, puis ce que la carte ajoute.
fn carte(nom: &'static str, description: &'static str) -> Div {
    div()
        .w(px(LARGEUR_COURBE_CARTE + 48.))
        .h(px(380.))
        .flex()
        .flex_col()
        .gap_4()
        .p_6()
        .rounded_lg()
        .bg(rgb(PANNEAU))
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(nom),
        )
        .child(div().text_color(rgb(DISCRET)).child(description))
}

fn bouton(id: &'static str, texte: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_md()
        .bg(rgb(0x3a3f4b))
        .hover(|s| s.bg(rgb(0x4a5060)))
        .active(|s| s.bg(rgb(0x5a6274)))
        .cursor_pointer()
        .child(texte)
}

fn bouton_silence(cx: &mut Context<Kuulino>) -> Stateful<Div> {
    bouton("silence", "Silence (S)").on_click(cx.listener(|this, _, _, cx| this.couper_son(cx)))
}

fn bouton_pause(cx: &mut Context<Kuulino>) -> Stateful<Div> {
    bouton("pause", "Pause (P)").on_click(cx.listener(|this, _, _, cx| this.basculer_pause(cx)))
}

fn statistique(valeur: String, libelle: &'static str) -> Div {
    div()
        .flex()
        .gap_1()
        .child(div().text_color(rgb(TEXTE)).child(valeur))
        .child(libelle)
}

fn pourcentage(bilan: &Bilan) -> String {
    format!("{} %", (100 * bilan.bonnes) / bilan.essais.max(1))
}

/// Nombre à virgule, à la française.
fn decimal(valeur: f64, chiffres: usize) -> String {
    format!("{valeur:.chiffres$}").replace('.', ",")
}

/// « 2026-12-19T10:30:54.051Z » devient « 19.12.2026 ».
fn date_courte(iso: &str) -> String {
    match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) {
        (Some(annee), Some(mois), Some(jour)) => format!("{jour}.{mois}.{annee}"),
        _ => iso.into(),
    }
}

fn maintenant_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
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

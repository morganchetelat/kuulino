# App oreille violoncelle : document de reprise

Dec 13, 2026 · @Morgan Chételat

## Objectif

Depuis le 23.12.2026, Kuulino s'utilise surtout au casque, sans violoncelle en main. Elle a deux buts : affiner l'oreille et apprendre la théorie de la musique. Le rythme et la création viennent ensuite. Ces compétences doivent servir au violoncelle, à la batterie et à la composition dans Ableton. Le micro n'est pas prioritaire. Le texte ci-dessous est le point de départ du projet.

Une app perso pour entraîner l'oreille relative au violoncelle : repérer une note fausse, savoir si elle est trop haute ou trop basse, entendre la note suivante avant de la jouer. Elle doit ensuite accueillir la théorie (gammes, accords) et le rythme.

Point de départ : Morgan sent à peu près les fausses notes en jouant, mais doute à la fois de la détection et de la direction. Le frein principal est la confiance, donc l'app mesure et montre quand il a raison.

## Décisions prises

| Sujet | Décision |
| --- | --- |
| Langage | Rust, pour un moteur audio précis et performant |
| Interface | GPUI, avec les composants de GPUI Kit (23.12.2026) |
| Plateformes | Mac d'abord, puis iPad et iPhone. Linux et navigateur (WebAssembly) pour développer et tester dans un Orb avec AmpCode |
| Style | Base plate et dense façon Ableton Live, avec un ou deux instruments de mesure « analogiques » |
| Contenu | Parcours guidé fondé sur la recherche, extensible ensuite |

Le support iOS de GPUI reste expérimental en décembre 2026 ([annonce GPUI 0.3.0](https://alphasignal.ai/news/zed-spins-off-gpui-0-3-0-as-a-standalone-open-source-rust-ui-framework)). Le moteur audio et la logique vivent donc dans un crate séparé, pour pouvoir brancher une autre interface (SwiftUI) si besoin.

Linux est une cible de premier rang dans GPUI, et le web passe par WebAssembly ([même source](https://alphasignal.ai/news/zed-spins-off-gpui-0-3-0-as-a-standalone-open-source-rust-ui-framework)). Un Orb n'a ni haut-parleur ni micro : la version navigateur règle ça, puisque le son se joue et s'enregistre dans le navigateur de Morgan. À vérifier : le support du micro par cpal en WebAssembly (sinon passer directement par la Web Audio API).

Détails du style :

- Instruments : accordeur stroboscopique, oscilloscope avec figures de Lissajous. Ils s'affichent seulement après la réponse, pour écouter sans regarder l'écran.
- Couleurs de résultat : froid pour trop bas, chaud pour trop haut, neutre lumineux autour du juste. Pas de rouge et vert.
- Typo sobre avec variante mono (piste : IBM Plex), chiffres tabulaires pour les cents.
- Mac : tout visible. iPad sur pupitre : un instrument en grand, grosses zones de réponse. iPhone : module haut ou bas au casque.

## Parcours guidé

Quatre étapes validées par Morgan, chacune avec un critère mesurable pour passer à la suivante :

1. Haut ou bas : difficulté adaptative en escalier. Timbre de violoncelle visé ; pour l'instant piano, guitare, piano électrique ou harmonium au choix (voir « Instruments » plus bas).
2. Haut ou bas après une courte cadence qui pose la tonalité.
3. Ses propres notes sur un bourdon : il juge, puis l'app vérifie et calcule un score de calibration.
4. Intervalles chantés puis joués, avec la théorie par-dessus.

Aucun programme complet n'a été validé pour ce cas. Le parcours assemble des principes issus d'études séparées :

| Principe | Ce que ça change dans l'app | Confiance |
| --- | --- | --- |
| Difficulté en escalier | L'écart en cents s'adapte à chaque réponse | Établie |
| Apprentissage spécifique au matériel ([Zhang et al. 2020](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC7653913/)) | Timbre et registre de violoncelle, puis son propre instrument ; varier les stimuli | Bonne |
| Contexte tonal ([Marmel et al. 2008](https://doi.org/10.3758/PP.70.5.841), [Graves & Oxenham 2017](https://doi.org/10.3389/fpsyg.2017.01753)) | Poser la tonalité avant de juger | Moyenne, effet modeste |
| Pratique espacée ([thèse Memphis](https://digitalcommons.memphis.edu/etd/1262)) | Séances courtes et régulières, répétition espacée | Moyenne |
| Alternance des exercices ([SMU 2021](https://ink.library.smu.edu.sg/soss_research/4316)) | Mélanger 2 ou 3 types d'exercices par séance | Mitigée |
| Pratique + écoute passive ([Little et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC6384134)) | Minutes d'écoute sans répondre entre les blocs | Piste, une seule équipe |

Autre point : en musique, la justesse dépend du contexte. Les cordistes jouent souvent la sensible plus haut que le tempérament égal ([thèse de Lund](https://lup.lub.lu.se/record/f9efecc4-8caa-46b8-b348-b541c60a98d1)). L'app ne doit pas juger tout en tempérament égal.

## Séances

Rythme réaliste : 15 à 30 minutes tous les deux jours, avec 10 minutes quotidiennes en bonus. L'app se construit sur ce plancher.

| Format | Durée | Matériel | Contenu |
| --- | --- | --- | --- |
| Courte | 10 min | Casque, sans violoncelle | Escalier haut ou bas, quelques intervalles, une minute d'écoute passive |
| Longue | 15 à 30 min | Violoncelle | Notes jugées sur bourdon, intervalles chantés puis joués |

Au lancement, l'app demande si le violoncelle est en main et compose la séance en conséquence. Pas de série de jours à tenir : après une pause, l'app reprend là où il en est, sans reproche.

Ce qui se mémorise (intervalles, fonctions, accords) passe par une répétition espacée de type FSRS. Ce qui relève de la finesse perceptive (seuil en cents, calibration) est mesuré à chaque séance et suivi en courbe.

La première séance sert de mesure de départ : seuil haut ou bas, quelques intervalles, calibration sur une vingtaine de notes au violoncelle.

## Architecture

Deux couches, pour pouvoir ajouter théorie, exercices et rythme sans toucher au reste.

- **Socle commun**, écrit une fois : moteur audio (jouer, écouter le micro, détecter la hauteur), stockage de la progression, planificateur de révisions, composants visuels.
- **Exercices**, branchés sur le socle. Chacun prépare une question, la fait jouer, évalue la réponse et écrit ses essais dans le journal.
- **Contenu de théorie** (gammes, accords, intervalles) dans des fichiers de données, en TOML par exemple, pour en ajouter sans recompiler.

Trois exercices existent, « Haut ou bas », « Accord juste » et « Intervalles », sans trait Rust commun : l'app passe de l'un à l'autre par un simple `match`. Ce qu'ils partagent vraiment (l'horloge de la séance, le journal, le son, la pause) vit dans le cadre de l'app ; chaque exercice garde son état, ses touches et ses écrans dans son module. Avec trois exercices, ces `match` se répètent dans `main.rs` : un trait est à envisager avant le quatrième.

Règles du moteur audio :

1. Le thread audio n'alloue pas, ne verrouille pas, n'attend jamais l'interface. L'interface lui parle par une file sans verrou.
2. Le temps se compte en échantillons : un clic de métronome se planifie à l'échantillon près dans le callback.
3. La latence entrée et sortie se calibre au premier lancement, indispensable pour juger le rythme.

Crates à regarder : cpal (entrée et sortie audio), fundsp (synthèse), rtrb ou ringbuf (files sans verrou), et une détection de hauteur de type YIN ou pYIN. Le grave du violoncelle (do à environ 65 Hz) piège les algorithmes simples avec des erreurs d'octave.

### Stockage de la progression : JSONL

Chaque essai brut est gardé : date, exercice, stimulus, réponse, écart en cents, temps de réponse. Les seuils, la calibration et les révisions se recalculent à partir de ce journal.

Format retenu : une ligne JSON par essai, un fichier par appareil. Apple interdit de placer une base SQLite dans iCloud (« a SQLite database's store file must never be stored in iCloud », [guide iCloud](https://developer.apple.com/library/archive/documentation/General/Conceptual/iCloudDesignGuide/Chapters/iCloudFundametals.html)), alors que le journal JSONL se synchronise tel quel. Si la relecture ralentit un jour, une base SQLite locale servira de cache reconstruit à partir des journaux. Dans le navigateur, l'historique reste en mémoire pour l'instant.

Synchronisation entre Mac, iPad et iPhone : chaque appareil écrit son propre journal d'essais, et chaque appareil lit tous les journaux. Fusionner revient à additionner, donc aucun conflit. Transport pour la v1 : dossier iCloud de l'app, appelé depuis Rust via les bindings objc2 (à valider par un prototype). Plus tard, si l'app est partagée : serveur perso sur VPS, par exemple en Laravel Rust.

## Prochaine étape

Les trois exercices sont jouables dans le navigateur. Suite proposée : le rythme, puis les accords. Le bourdon avec micro attend.

« Intervalles » (23.12.2026) : deux notes en montant, en tempérament égal, depuis une note basse qui change à chaque question. Les intervalles s'ouvrent un par un, des plus faciles à distinguer aux plus proches, et ceux qu'on rate reviennent plus souvent. Le parcours se recalcule depuis le journal. Pas encore d'intervalles en descendant ni joués ensemble.

Instruments (23.12.2026) : « Haut ou bas » et « Intervalles » se jouent au piano, à la guitare, au piano électrique ou à l'harmonium. « Accord juste » garde l'harmonium, le seul son tenu. Le seuil de « Haut ou bas » se suit par instrument : comparer le piano à l'harmonium ferait passer un changement de son pour un progrès.

Enchaînement (23.12.2026) : dans « Haut ou bas » et « Intervalles », une bonne réponse amène seule la question suivante, sauf si un nouvel intervalle vient de s'ouvrir. Couper le son (S) ou réécouter (R) après la réponse arrête cet enchaînement ; Entrée passe à la suite.

« Accord juste » (20.12.2026) reprend un exercice du professeur : ré à vide, puis si au premier doigt sur la corde de la. La note du doigt part décalée de 10 à 40 cents et se règle au curseur ; l'erreur restante est mesurée par rapport à la sixte juste (5/3), pas au tempérament égal. Le curseur ne montre aucune graduation et sa position ne dit pas où est le juste. Après la réponse, on compare en direct sa version, l'accord juste et celui de l'accordeur. Sixtes sur do, sol et ré pour varier le registre. L'accord sonne par coups d'archet de 6 secondes, et non en bourdon tenu, trop fatigant : bouger le curseur relance un coup. Une pause (P) coupe le son et arrête le temps de la séance ; S coupe seulement le son.

Timbre (21.12.2026) : harmonium de la banque FluidR3 GM (licence MIT), dans une petite salle, pour les deux exercices d'alors ; depuis le 23.12.2026, « Haut ou bas » a aussi d'autres instruments. Morgan trouvait les synthèses fatigantes. Les autres sons ont été écartés après mesure : les violoncelles des banques MIDI ont un vibrato enregistré de ±10 cents, qui laisse une pulsation de timbre même redressé ; les notes sans vibrato d'Iowa durent 1,5 s et il faut les allonger par raccords audibles ; celles du Philharmonia durent moins d'une seconde ; les orgues et les cors des banques libres pulsent de 15 à 50 % ; la clarinette bat à peine sur la sixte, faute de 3e harmonique sur le si ; la resynthèse du violoncelle d'Iowa sonnait synthétique et désagréable. Chaque échantillon d'harmonium boucle sur quelques périodes, donc le son tenu est parfaitement stable ; la boucle compte un nombre entier de trames, ce qui décale sa hauteur de quelques cents, et le moteur la calcule à partir de la longueur de boucle. Piste ouverte : enregistrer le violoncelle de Morgan, sans vibrato, en notes longues.

- [x] Choisir la structure des crates : `kuulino-core`, `kuulino-exercices`, `kuulino-audio`, `kuulino-app` (voir le README)
- [ ] Choisir la détection de hauteur et tester sur les graves du violoncelle
- [x] Choisir le timbre de référence : harmonium pour « Accord juste », instrument au choix ailleurs (voir « Instruments » et « Timbre » plus haut)
- [ ] Définir le critère de passage d'une étape à la suivante
- [x] Décider du format de stockage de la progression : JSONL, un fichier par appareil
- [ ] Prévoir la calibration de latence pour le futur module de rythme

## Mesures

Seuil « Haut ou bas » : la note la plus haute parmi deux notes jouées l'une après l'autre, au casque. Les mesures ci-dessous datent des notes de synthèse, avant l'harmonium.

| Date | Essais | Justes | Seuil | Remarque |
| --- | --- | --- | --- | --- |
| 19.12.2026 | 42 | 70 % | environ 7 cents | Première mesure, dans le navigateur, avec l'ancienne question (« la seconde est-elle plus haute ou plus basse ? »). Mêmes sons. Le seuil repose sur peu d'inversions : à confirmer sur trois séances. |
| 19.12.2026 | 66 | 78 % | 10,6 cents | Sur Mac, avec la question « Quelle note était la plus haute ? ». Le pourcentage inclut les premiers essais faciles, d'où plus de 70 %. |

## Sources

- [Little, Cheng & Wright : apprentissage des intervalles](https://pmc.ncbi.nlm.nih.gov/articles/PMC6384134)
- [Van Hedger et al. 2019 : oreille absolue chez l'adulte](https://pubmed.ncbi.nlm.nih.gov/31550277/)
- [Zhang et al. 2020 : spécificité et transfert de l'apprentissage auditif](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC7653913/)
- [Marmel et al. 2008 : attentes tonales et perception de la hauteur](https://doi.org/10.3758/PP.70.5.841)
- [Graves & Oxenham 2017 : contexte tonal et intervalles](https://doi.org/10.3389/fpsyg.2017.01753)
- [Thèse Memphis : pratique espacée et intervalles](https://digitalcommons.memphis.edu/etd/1262)
- [SMU 2021 : alterner ou grouper les intervalles](https://ink.library.smu.edu.sg/soss_research/4316)
- [Thèse de Lund : intonation des cordistes](https://lup.lub.lu.se/record/f9efecc4-8caa-46b8-b348-b541c60a98d1)
- [Becker : intonation au violoncelle](https://uidaho.pressbooks.pub/beckervioloncellospiels/chapter/on-intonation)
- [GPUI 0.3.0 et plateformes](https://alphasignal.ai/news/zed-spins-off-gpui-0-3-0-as-a-standalone-open-source-rust-ui-framework)

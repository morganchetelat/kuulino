# Kuulino

App perso d'apprentissage de la musique, à utiliser au casque, sans instrument : affiner l'oreille et apprendre la théorie, puis le rythme et la création. Elle sert autant au violoncelle qu'à la batterie et à la composition.

- **Langage** : Rust
- **Interface** : GPUI et GPUI Kit
- **Plateformes** : macOS d'abord, puis iPadOS et iOS. Linux et navigateur (WebAssembly) pour le développement.
- **Synchronisation** : journal d'essais par appareil, via iCloud.

## Documents

- [Document de reprise](docs/reprise.md) : objectif, décisions, parcours, architecture, prochaines étapes.

## État

Trois exercices au casque, en séances de 10 minutes avec bilan et historique :

- « Haut ou bas » : laquelle de deux notes proches est la plus haute, difficulté en escalier.
- « Accord juste » : une corde à vide, puis une note jouée au doigt, fausse, à régler au curseur jusqu'à ce que la sixte majeure ne frotte plus (on parle aussi de battements). L'app mesure l'écart restant à l'accord juste (rapport 5/3) et fait entendre l'accord de l'accordeur, 15,6 cents plus haut.
- « Intervalles » : deux notes, leur intervalle à nommer. La réponse s'affiche sur un clavier avec un peu de théorie. On commence avec trois intervalles, et un nouveau s'ouvre à 10 bonnes réponses sur les 12 dernières.

| Crate | Rôle |
| --- | --- |
| `crates/kuulino-core` | Hauteurs et cents, escalier, format du journal. Ne dépend ni de l'audio ni de l'interface. |
| `crates/kuulino-exercices` | Un module par exercice : `haut_ou_bas`, `accord_juste`, `intervalles`. |
| `crates/kuulino-audio` | Lecture avec cpal d'échantillons de piano (Salamander, Alexander Holm, CC-BY 3.0), de guitare, de piano électrique et d'harmonium (FluidR3 GM, MIT) dans une petite salle, notes placées à l'échantillon près, hauteur réglable pendant qu'une note sonne. |
| `crates/kuulino-app` | Interface GPUI, avec les composants de [GPUI Kit](https://gpui-kit.com) : le cadre commun (accueil, séance, pause, son, journal sur disque) et un module d'écrans par exercice. |

Le journal est un fichier JSONL par appareil, dans `~/Library/Application Support/Kuulino/journal/` sur Mac et `~/.local/share/kuulino/journal/` sur Linux. La variable `KUULINO_DONNEES` désigne un autre dossier, pour essayer sans toucher au vrai journal. Dans le navigateur, l'historique reste en mémoire.

```sh
cargo test --workspace
cargo run -p kuulino-app            # natif (sur Mac : Xcode requis)
cd crates/kuulino-app && trunk serve  # navigateur, voir spikes/web-audio pour les prérequis
```

Sur Mac, GPUI compile ses shaders avec la Metal Toolchain, que Xcode 27.3 n'installe pas d'office. Sans elle, la compilation échoue sur `cannot execute tool 'metal' due to missing Metal Toolchain`. Pour l'installer (environ 840 Mo) :

```sh
xcodebuild -downloadComponent MetalToolchain
```

Prototypes :

- `spikes/icloud` : écrire et lire des fichiers dans iCloud depuis Rust.
- `spikes/web-audio` : GPUI, son et micro dans le navigateur.

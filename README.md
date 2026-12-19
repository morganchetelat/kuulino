# Kuulino

App perso d'apprentissage de la musique : entraînement de l'oreille (d'abord la justesse au violoncelle), puis théorie et rythme.

- **Langage** : Rust
- **Interface** : GPUI
- **Plateformes** : macOS d'abord, puis iPadOS et iOS. Linux et navigateur (WebAssembly) pour le développement.
- **Synchronisation** : journal d'essais par appareil, via iCloud.

## Documents

- [Document de reprise](docs/reprise.md) : objectif, décisions, parcours, architecture, prochaines étapes.

## État

Première version de l'exercice « Haut ou bas » : séance de 10 minutes au casque, difficulté en escalier, bilan et historique des séances.

| Crate | Rôle |
| --- | --- |
| `crates/kuulino-core` | Hauteurs et cents, escalier, format du journal. Ne dépend ni de l'audio ni de l'interface. |
| `crates/kuulino-exercices` | Un module par exercice, pour l'instant `haut_ou_bas`. |
| `crates/kuulino-audio` | Synthèse et lecture avec cpal, notes placées à l'échantillon près. |
| `crates/kuulino-app` | Interface GPUI, déroulé de la séance, journal sur disque. |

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

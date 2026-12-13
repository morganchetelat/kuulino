# Kuulino

App perso d'apprentissage de la musique : entraînement de l'oreille (d'abord la justesse au violoncelle), puis théorie et rythme.

- **Langage** : Rust
- **Interface** : GPUI
- **Plateformes** : macOS d'abord, puis iPadOS et iOS. Linux et navigateur (WebAssembly) pour le développement.
- **Synchronisation** : journal d'essais par appareil, via iCloud.

## Documents

- [Document de reprise](docs/reprise.md) : objectif, décisions, parcours, architecture, prochaines étapes.

## État

Phase de spikes :

- `spikes/icloud` : écrire et lire des fichiers dans iCloud depuis Rust.
- `spikes/web-audio` : GPUI, son et micro dans le navigateur.

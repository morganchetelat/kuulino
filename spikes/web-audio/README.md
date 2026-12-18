# Spike B : GPUI + audio dans le navigateur

Une page GPUI compilée en WebAssembly, servie depuis l'Orb, qui joue un la 440 Hz et affiche la hauteur captée au micro (fréquence, note la plus proche, écart en cents). Le même code compile en natif Linux.

## Ce qui marche

- **GPUI en WebAssembly** : rendu WebGL2 (WebGPU si le navigateur l'a), boutons cliquables, polices IBM Plex embarquées. Build mono-thread en Rust stable, sans en-têtes COOP/COEP.
- **Sortie par cpal** : le bouton joue un sinus de 2 s à 440 Hz par le backend Web Audio de cpal (`feature wasm-bindgen`), avec un fondu de 10 ms.
- **Micro par web-sys** : getUserMedia (sans annulation d'écho, réduction de bruit ni contrôle de gain) → AudioWorklet → paquets de 512 échantillons envoyés au thread principal → détection en Rust toutes les 30 ms.
- **Détection McLeod maison** (`src/pitch.rs`), testée dans Chromium avec un faux micro qui lit un fichier WAV :

| Signal injecté | Affiché |
| --- | --- |
| Do 65,41 Hz, timbre de violoncelle à fondamentale faible (harmonique 2 cinq fois plus forte) | C2 (do) +0,0 cents, 65,41 Hz |
| La 441,79 Hz (+7 cents) | A4 (la) +7,0 cents, 441,79 Hz |

Hors navigateur, sur des signaux synthétiques (fenêtre de 4096 échantillons à 48 kHz, pire cas sur 19 tirages), sans aucune erreur d'octave :

| Bruit ajouté | Sons riches (violoncelle, voix) | Sinus purs | Crate `pitch-detection` 0.3.0 |
| --- | --- | --- | --- |
| Aucun | 0,0 cent | 0,0 cent | 1 à 17 cents |
| Faible | ≤ 1,1 cent | ≤ 4,9 cents (do à 65 Hz) | 1,5 à 23 cents |
| Fort | ≤ 7 cents | ≤ 19 cents | 4 à 28 cents |

Le bruit fort dégrade surtout les sinus purs ; un violoncelle ou une voix ont des harmoniques qui stabilisent la mesure. D'où l'implémentation maison, qui suit l'article de McLeod : elle garde le premier maximum de la NSDF qui atteint 90 % du plus haut, ce qui évite le saut d'octave quand l'harmonique 2 domine.

## Ce qui bloque ou reste à vérifier

- **cpal 0.18.2 n'a pas d'entrée micro en WebAssembly.** Dans `host/webaudio`, `default_input_device()` renvoie `None` (marqué `// TODO`) et `build_input_stream_raw` renvoie « Device does not support input ». Le backend `audioworklet` de cpal ne gère pas non plus l'entrée (`set_number_of_inputs(0)`). L'app essaie quand même cpal d'abord et affiche l'échec, puis passe par web-sys. En natif, l'entrée passe par cpal.
- **Testé dans le navigateur de Morgan** : le la s'entend, le micro capte et affiche une note, les boutons répondent, et la latence paraît faible à l'usage. Mesures avec des sinus joués par un iPad, posé près du micro de l'ordinateur :

| Joué | Attendu | Affiché | Verdict |
| --- | --- | --- | --- |
| 440 Hz | A4 0,0 | A4 0,0 à +0,1 | OK |
| 442 Hz | A4 +7,9 | A4 +7,5 à +9 | OK |
| 436 Hz | A4 −15,8 | A4 −15,9 à −15,8 | OK |
| 130,81 Hz | C3 0,0 | C3 0,0 à +1,5 | OK (iPad collé au micro, volume à fond) |
| 65,41 Hz | C2 0,0 | C2 −15 à −20 | Bonne octave, **trop bas de 15 à 20 cents** |

- **Corde de do au violoncelle (iPad comme micro) : détection améliorée, justesse non validée.** Avant, toutes les notes n'étaient pas captées. Après les deux changements ci-dessous, Morgan constate que la corde de do est reconnue beaucoup plus facilement. La justesse en cents reste à comparer à un accordeur (point suivant) :
  - Le seuil de niveau passe de −46 à −54 dBFS. Au banc d'essai, la netteté rejette seule le bruit irrégulier (souffle, bruit de fond : au plus 0,51 contre un seuil de 0,80, de −70 à −40 dBFS), et un do de violoncelle à −50 dBFS est détecté 100 fois sur 100. L'ancien seuil l'ignorait. **Limite** : un bruit périodique est net, donc la netteté ne le rejette pas. Un ronflement électrique à 50 Hz ou un ventilateur capté entre −54 et −46 dBFS peut afficher une note (sol grave, G1 +35 cents) sans que personne ne joue ; l'ancien seuil le masquait. Non testé.
  - La page affiche le niveau, le taux de détection sur 2 s, et la raison d'un rejet : « trop faible » ou « pas assez net ». Le bouton « Enregistrer 10 s » télécharge ce que capte le micro (WAV 16 bits), pour rejouer le son au banc d'essai.
- **Le do grave à 65 Hz n'est pas validé à ±5 cents.** L'iPad ne restitue presque pas 65 Hz : le signal capté reste faible, au niveau du bruit grave de la pièce. Dans le banc d'essai, un do à 65,41 Hz faible accompagné d'un léger ronflement à 50 Hz (secteur, ventilation) sort en moyenne à −12 à −14 cents, avec des pointes à −30. Une fenêtre d'analyse deux fois plus longue n'y change rien. Avec un do fort et riche en harmoniques, comme une corde de violoncelle, l'erreur moyenne retombe à 2 cents. La justesse en cents sur la vraie corde de do n'a pas encore été comparée à un accordeur. Si l'écart persiste, piste : filtrer le grave sous la note jouée, ou estimer la hauteur à partir des harmoniques.
- **Écran Retina, à surveiller** : dans Chromium sans écran avec une densité de pixels émulée à 2, GPUI ne recevait la souris que dans le quart haut-gauche de la page. À densité 1, tout marche. Je ne sais pas si un vrai écran Retina reproduit le problème ; si un bouton ne répond pas, c'est la piste.
- **Thread principal partagé** : la sortie Web Audio de cpal programme ses tampons par `setTimeout`, et les paquets du micro arrivent par messages, tous deux sur le thread de GPUI. Un rendu lent peut donc provoquer des craquements ou des trous.
- **Le tampon du micro prend un verrou** (`Mutex`), contraire à la règle du moteur audio. Sans conséquence sur le web (un seul thread), mais à remplacer par une file sans verrou (rtrb) en natif.
- Le WebAssembly fait 17,7 Mo en build de développement ; non optimisé.

## Latence observée

Mesures dans Chromium 159 sans écran, sortie et micro factices, 44,1 kHz :

| Étape | Valeur |
| --- | --- |
| Latence de base du contexte audio du micro (`baseLatency`) | 10 ms |
| Paquet de l'AudioWorklet | 512 échantillons, 11,6 ms |
| Fenêtre d'analyse | 4096 échantillons, 93 ms |
| Calcul d'une détection | 0,3 à 0,4 ms |
| Sortie cpal (callback → haut-parleur) | non mesurable sans vraie sortie ; tampon par défaut de 2048 échantillons, 46 ms, plus la latence du contexte |

La page affiche aussi un **aller-retour** : le temps entre le clic sur « Jouer » et la première détection du la par le micro. C'est une **borne haute**, pas la latence audio : il comprend le remplissage de la fenêtre d'analyse (jusqu'à 93 ms) et jusqu'à 30 ms d'attente avant l'analyse suivante. Il ne se remplit qu'avec des haut-parleurs que le micro entend (pas au casque). **Aucun chiffre réel n'a encore été relevé** : dans son navigateur, Morgan juge la latence faible à l'usage, sans mesure.

## Lancer depuis l'Orb

Prérequis (déjà installés dans cet Orb) : Rust stable 1.100, la cible WebAssembly et Trunk 0.22.

```sh
rustup target add wasm32-unknown-unknown
# Trunk : binaire publié sur https://github.com/trunk-rs/trunk/releases
cd spikes/web-audio
amp orb service start web-audio --command 'exec trunk serve --address 127.0.0.1 --port $PORT' --portal
```

La commande affiche une adresse de portail en HTTPS. getUserMedia exige un contexte sécurisé : le portail en est un, donc pas besoin de redirection de port. Ouvre l'adresse, clique « Activer le micro », accepte la demande du navigateur, puis « Jouer un la ». La première compilation prend une dizaine de minutes sur l'Orb ; Trunk recompile et recharge la page à chaque modification.

Sans portail, `trunk serve` sert sur `http://127.0.0.1:8080`, accessible depuis ta machine par une redirection de port SSH (localhost est aussi un contexte sécurisé).

Natif Linux (compile seulement, pas de son dans l'Orb) :

```sh
sudo apt-get install libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb-xkb-dev libvulkan-dev
cargo build --target x86_64-unknown-linux-gnu
cargo test --target x86_64-unknown-linux-gnu
```

## Versions

| Crate ou outil | Version |
| --- | --- |
| gpui, gpui_platform, gpui_platform_web, gpui_renderer_wgpu | 0.3.0 |
| wgpu | 31.0.1 |
| cpal | 0.18.2 |
| rustfft | 6.4.1 |
| wasm-bindgen | 0.2.130 |
| web-sys, js-sys | 0.3.107 |
| wasm-bindgen-futures | 0.4.80 |
| web-time | 1.1.0 |
| rustc | 1.100.1 |
| Trunk | 0.22.2 |

Polices IBM Plex Sans sous licence SIL OFL 1.1 (`assets/fonts/OFL-IBM-Plex.txt`).

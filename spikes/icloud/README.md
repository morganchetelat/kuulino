# Spike A : iCloud depuis Rust

Question : une app Rust peut-elle écrire et lire un journal par appareil dans le conteneur iCloud de l'app ?

## État

**Ça marche sur macOS.** Depuis Rust, l'app trouve le conteneur, ajoute une ligne à chaque lancement, et iCloud confirme l'envoi en 4 secondes environ. Rien n'est testé sur un deuxième appareil.

| Vérification | Résultat |
| --- | --- |
| Une ligne ajoutée à chaque lancement, depuis le terminal comme via `open` | OK, trois lancements donnent trois lignes |
| Fichier sous `~/Library/Mobile Documents/iCloud~com~morganchetelat~kuulino/journal/` | OK |
| `NSURLUbiquitousItemIsUploadedKey` | `false`, puis `isUploading=true`, puis `true` après 4 s |
| Fichier pas encore local (simulé avec `brctl evict`) | Détecté, `startDownloadingUbiquitousItemAtURL` appelé, fichier lu au lancement suivant |
| Signé avec les entitlements iCloud mais sans profil, ou avec un profil incorrect | Tué au lancement : `amfid: No matching profile found` |

Sur macOS récent, un fichier pas encore téléchargé garde son vrai nom et apparaît comme « dataless » sur le disque. Les repères `.<nom>.icloud` restent gérés au cas où.

## Ce que fait l'app

À chaque lancement, `kuulino-icloud` :

1. récupère le conteneur avec `URLForUbiquityContainerIdentifier(nil)` ;
2. ajoute `{"date": "...", "id": "<uuid>"}` à `journal/<nom-du-mac>.jsonl` ;
3. liste `journal/` : lit les fichiers déjà locaux et appelle `startDownloadingUbiquitousItemAtURL` pour les autres (y compris les anciens repères `.<nom>.icloud`) ;
4. interroge `NSURLUbiquitousItemIsUploadedKey` toutes les 2 s, 120 s au plus, et s'arrête sur `true` ou sur une erreur d'envoi.

Le fichier se trouve dans `~/Library/Mobile Documents/iCloud~com~morganchetelat~kuulino/journal/`. Il reste hors de `Documents/`, donc invisible dans iCloud Drive pour l'utilisateur.

## Versions

| Élément | Version |
| --- | --- |
| Rust | 1.100.1 |
| objc2 | 0.6.5 |
| objc2-foundation | 0.3.2 (features par défaut) |
| serde_json | 1 |
| macOS, Xcode | 27.2, 27.2 |

## Signature

À créer une fois dans le portail Apple Developer (équipe `VC8DWH4753`) :

1. Conteneur iCloud `iCloud.com.morganchetelat.kuulino`. Un conteneur ne se supprime pas : autant prendre celui de l'app finale.
2. App ID explicite `com.morganchetelat.kuulino`, capacité iCloud (CloudKit / Documents) cochée et liée au conteneur.
3. Le Mac enregistré comme appareil, Provisioning UDID `00006000-001C71813E62801E`.
4. Profil « macOS App Development » pour cet App ID, ce Mac et le certificat `Apple Development: Morgan Chtelat (Y649M57SJG)`.

Deux pièges rencontrés, qui donnent tous les deux l'erreur `No matching profile found` :

- un profil sur l'App ID joker (`VC8DWH4753.*`) : iCloud exige un App ID explicite ;
- un App ID avec iCloud coché mais sans conteneur associé : les listes de conteneurs du profil restent vides. Après avoir associé le conteneur, il faut régénérer le profil (Edit, puis Save) et le retélécharger.

Pour vérifier un profil : `security cms -D -i fichier.provisionprofile` doit montrer `iCloud.com.morganchetelat.kuulino` dans `com.apple.developer.icloud-container-identifiers`.

Un profil vaut pour une app, une plateforme et un usage : il en faudra un autre pour iOS et pour la distribution. Chacun expire au bout d'un an.

Puis :

```sh
PROFILE=~/Downloads/Kuulino_macOS_dev.provisionprofile ./bundle.sh
./target/KuulinoICloud.app/Contents/MacOS/kuulino-icloud
```

`bundle.sh` assemble le bundle, copie le profil en `Contents/embedded.provisionprofile`, écrit les entitlements (`application-identifier`, `team-identifier`, les deux listes de conteneurs, `CloudDocuments`) et signe avec `codesign`. Lancer le binaire du bundle depuis le terminal garde les entitlements et affiche la sortie.

## Limites connues

- Le nom d'appareil vient de `NSProcessInfo.hostName`. Pour l'app, un identifiant aléatoire créé au premier lancement et stocké hors iCloud sera plus fiable : les noms changent et iOS ne donne plus de nom utile.
- Pas de `NSFileCoordinator` : chaque appareil n'écrit que son fichier, mais lire un fichier pendant que le démon iCloud le remplace peut donner une lecture partielle. À ajouter dans l'app (via `block2`).
- `URLForUbiquityContainerIdentifier` peut bloquer ; l'app devra l'appeler hors du thread de l'interface.

## Avis sur iOS

Le code Rust se reprend presque tel quel : les mêmes API Foundation existent sur iOS et objc2-foundation les couvre. L'effort est ailleurs, estimé à un ou deux jours :

- empaquetage : une app iOS doit être une vraie `UIApplication` signée et installée sur l'appareil, ce qui passe plutôt par un projet Xcode qui lie la bibliothèque Rust que par un script ;
- découverte des fichiers des autres appareils : sur iOS, lister le dossier ne montre probablement pas les fichiers distants pas encore connus ; `NSMetadataQuery` est la voie recommandée, mais demande une boucle d'exécution. À vérifier ;
- un profil iOS de plus, avec le même App ID et le même conteneur.

# Validation de GenVirtual DJ 0.1.0

**29 décembre 2026 · prototype privé Ubuntu amd64.** La console Qt, le décodage, le catalogue, les commandes, les fichiers de prise et les bancs ont été exécutés localement. Les mesures de sortie portent sur des signaux numériques. L’environnement d’exécution isolé n’ouvre ni les périphériques audio ni le serveur PipeWire de la session. La répétition sur la Komplete Audio 6 MK2 reste nécessaire avant tout usage de scène.

## Poste et protocole

Ubuntu 26.04.1 LTS, Linux 7.0.0-48-generic, Intel Core i7-11800H 8 cœurs et 16 processeurs logiques, environ 31 Gio de RAM, SSD NVMe. Profil de plateforme `performance`, gouverneur `powersave` avec Intel P-state. Intel UHD et NVIDIA RTX 3050 Ti recensés. Les essais graphiques ci-dessous emploient Qt hors écran avec rendu logiciel, sans validation du pilote graphique. Les médias synthétiques et la base des bancs résident dans le répertoire temporaire sur tmpfs. Les caches système ne sont pas vidés.

Rust 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, FFmpeg 8.0.1, PipeWire et PipeWire-JACK 1.6.2, ALSA 1.2.15.3, Rubber Band 4.0.0. Compilation avec verrou Cargo hors ligne. Les versions de production utilisent la fonctionnalité `desktop`. Le parcours instrumenté de la vue utilise le profil de développement avec `ui-test`. La détection d’éditeur de liens de CXX-Qt émet un avertissement dans ce profil. L’édition de liens et les lancements ont réussi.

Les séries donnent les observations triées au rang supérieur, avec horloges monotones. L’initialisation, les lectures de fichiers et le rafraîchissement visuel font l’objet de scénarios distincts. La révision du dossier de départ ne possède pas de commit Git exploitable. Le binaire et le paquet sont identifiés par leurs empreintes. Les mesures ont été effectuées pendant l’intégration de cette version. Après les séries, la sonde a été étendue aux clics souris, aux descripteurs de fin de processus et à l’injection d’erreur d’enregistrement.

## Raccord des deux platines

Le [rapport numérique](proofs/diagnostic.json) provient du cas de référence indépendant, huit secondes à 48 kHz, blocs de 128, rampes désactivées. A contient des impulsions positives à gauche à 120 BPM. B contient des impulsions négatives à droite à 128 BPM.

| Contrôle | Observation |
|---|---|
| Demande admise à 23 940, bloc commençant à 23 936 | Lancement de B à la trame 24 000, décalage 64 |
| Vitesse et boucle de quatre temps de B | 0,9375×, 90 000 trames source, 96 000 trames moteur |
| Façade A seule | 16 impulsions à gauche, canal droit intégralement nul |
| PFL B seul | Gauche intégralement nulle, 15 pics à droite à partir de 24 000, espacés de 24 000 trames |
| Interpolation de B | 255 valeurs non nulles autour des 15 pics de valeur −0,03125 |
| Continuité | 384 000 trames par bus et aucun manque de données sur A ou B |

Le cas d’origine utilise la façade 1–2. Un second essai automatisé emploie A à 44,1 kHz, B à 48 kHz avec une ancre décalée, les deux permutations stéréo puis la façade seule. Les WAV master sont identiques octet pour octet. La préécoute est silencieuse en stéréo seule. Un recouvrement des ports et une sortie déjà réservée sont refusés. Le [relevé média](proofs/media.json) contient les empreintes des fichiers et les indices non nuls par canal.

## Mesures

| Banc | Échantillons | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Moteur optimisé, cinq passages de 30 s simulées | 56 250 blocs | 20,622 µs | 24,780 µs | 33,812 µs | 330,292 µs |
| Moteur optimisé, une heure accélérée | 1 350 000 blocs | 20,080 µs | 22,933 µs | 32,534 µs | 449,893 µs |
| Retour visuel PFL, cadence initiale | 150 appuis | 42,091 ms | 65,094 ms | 70,515 ms | 72,107 ms |
| Retour visuel PFL, cadence en lecture | 150 appuis | 25,330 ms | 36,731 ms | 39,048 ms | 39,591 ms |
| Recherche SQLite à chaud, 50 000 titres | 25 requêtes | 13,408 ms | 29,019 ms | 29,421 ms | 29,421 ms |
| WAV préindexé jusqu’au premier relevé master non nul | 25 chargements | 6,942 ms | 11,101 ms | 11,330 ms | 11,330 ms |
| Mémoire haute observée à l’ouverture hors écran | 30 processus | 113 104 Kio | 113 424 Kio | 113 448 Kio | 113 448 Kio |

**Moteur.** Deux exercices générés avec graine fixe `0xf1371127`, deux boucles de 32 temps, B calée sur A, correction des graves, filtre, écho et crossfader central. Chaque passage préchauffe 128 blocs. À 48 kHz et 128 trames, le budget est 2,667 ms. Le p99,9 vaut 48,156 µs sur les [cinq passages](proofs/engine.json.gz) et 44,916 µs sur [une heure accélérée](proofs/hour.json.gz). Aucun bloc au-delà du budget et aucun manque PCM sur les deux bancs. Le chronomètre entoure uniquement `Engine::process_block`. Le pilote, l’ordonnanceur système, la capture et la latence du convertisseur sont exclus. Ces valeurs ne comptent aucun xrun matériel.

**Qt.** La sonde adresse des touches à une vraie fenêtre Qt Quick en 1 366 × 768. Elle relève le premier signal de permutation d’image associé au nouvel état PFL confirmé. Cinq paires de passages alternent l’ordre des variantes, 30 gestes par passage. La publication du contrôleur et la lecture Qt passent de 28/33 à 14/16 ms en mouvement. Les 300 bascules ont été confirmées. Le [relevé de la vue](proofs/feedback.json.gz) inclut les dix gels Qt volontaires de deux secondes. Entre la mesure avant le gel et le relevé suivant environ 350 ms après le réveil, A a avancé de 112 000 à 113 408 trames et B jouait toujours. Le test numérique vérifie séparément la position relative exacte des deux lecteurs après 750 blocs sans consommation de l’affichage. Les images perdues sur écran physique n’ont pas été mesurées.

**Catalogue et WAV.** Premier passage séparé puis cinq passages en sens alterné. La recherche compte les lignes et lit une page de 50 pour une requête vide, un artiste, un titre unique, une plage BPM et un terme absent. Les métadonnées sont fictives, les fichiers du catalogue n’existent pas. Le second scénario charge cinq WAV stéréo PCM 16 bits de quatre secondes déjà indexés, lance la platine dès l’adoption et attend la première crête master positive sur l’horloge simulée. La mesure inclut le sondage du contrôleur toutes les deux millisecondes. Les [séries brutes](proofs/media.json) ne prédisent ni la lecture à froid sur SSD, ni le temps de préparation d’un long MP3.

**Ouvertures.** [Trente processus successifs](proofs/windows.json.gz) ont ouvert, capturé et fermé la console dans des dossiers de test. Le délai de capture est volontairement fixé à 1,2 s. Les 30 sorties sont normales. Le nombre de descripteurs passe de 3 à 5 avant la fin de chaque processus. Les contrôles complémentaires ont repéré deux `eventfd` à cet instant. Aucun cumul interprocessus observé. La croissance dans un processus long et les ressources GPU restent à examiner. La [capture de portable](console.png) montre les positions médianes de la démo arrêtée, imposées pour la capture. Contrôles de rendu également à 1 100 × 700 et 1 920 × 1 080, puis avec facteurs Qt 1,25 et 1,5.

## Couverture et réserves

| Jalon | Couverture exécutée | Reste ouvert |
|---|---|---|
| D0 | Rendu WAV des deux bus, frontières absolues à 123 BPM, dernière trame et bloc suivant à 44,1 et 48 kHz pour 64, 128, 256 et 512 trames, 1 000 tours fractionnaires | Horodatage matériel des commandes et mesure des retards réels |
| D1 | Rappel JACK réel invoqué sur quatre tampons mémoire, permutation Komplete, signaux de test, invalidation de route, perte du casque et changement de taux simulés | Serveur JACK réel, prise casque, câblage, niveau et mesure de séparation électrique |
| D2 | CUE momentané, reprise par Lecture, huit repères, boucles automatiques et manuelles, Slip, nudge, scratch, approbation des grilles, limitation de phase et protection de la platine en diffusion | Grille variable à plusieurs ancres, mémorisation de plusieurs boucles, réglage de la zone de coupe |
| D3 | WAV mono et stéréo, PCM 24 bits, MP3 et FLAC par FFmpeg, pagination d’un long WAV, déplacement, annulation et restauration, base étrangère, historique, favoris, file, import concurrent pendant une prise | Listes nommées multiples, tags, filtre global de disponibilité, édition de tonalité, migration d’un schéma futur |
| D4 | Inserts, EQ et limiteur, indépendance du master au bit près, écriture et récupération WAV, saturation de la file, injection de l’erreur disque plein dans le worker, mappages et LED MIDI en mémoire | Contrôleur ALSA réel, débranchement physique et latence. [Verrou tonal](PITCH.md) hors direct, erreur de −34 trames à 1,0625× |
| D5 | Application Qt, test de saisie, clavier, clics sur le crossfader et un fader vertical, gel, arrêt, 30 ouvertures, assemblage local | Installation sur poste de test, mise à niveau, désinstallation, regroupement GNOME, lecteur d’écran, rendu GPU et répétitions continues avec capture |

Le compteur d’allocateur Rust du test de transport mesure zéro allocation et zéro libération pendant 230 blocs de 512 trames avec adoption et DSP. Sa portée est limitée au thread observé. Les tests de reprise couvrent l’annulation sans toucher au média, une version de manifeste inconnue, une troncature et une bibliothèque de secours volontairement vide. L’erreur de stockage est injectée au niveau du worker. Aucun disque n’a été rempli physiquement.

L’analyse a retrouvé 120 et 128 BPM sans erreur de tempo ou d’ancre sur trois signaux synthétiques de huit secondes, dont une ancre décalée de 137 trames. Le silence garde une confiance nulle. Un autre test contrôle une période fractionnaire sur trois minutes et le chroma sur des accords de référence. Ces données ne constituent pas un corpus musical annoté. Le taux de demi-tempos ou doubles tempos sur musique réelle, la couverture de tonalité, l’écart d’ancre à tempo variable et l’erreur par rapport à un rééchantillonneur de référence restent à publier.

Les deux bandes de lecture utilisent des tuiles Canvas dans Qt Quick. Les formes d’onde à plusieurs résolutions, une géométrie QSG spécialisée et la traduction complète de la console restent à étudier. L’interface de travail est en français. Le démarrage anglais est dans le [guide](../README.md).

## Reproduction depuis le workspace

Le profil sans affichage a exécuté 64 tests avec trois essais facultatifs ignorés. Le profil complet a exécuté **68 tests, zéro échec et zéro test ignoré**, dont une fenêtre Qt native. Les cinq tests du dossier de contrats restent indépendants. Les commandes suivantes utilisent des sorties neuves.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --features ui-test -- --include-ignored --test-threads=1
cargo test --release --locked -p gv-media -- --include-ignored --test-threads=1 --nocapture
cargo test --release --locked -p genvirtual-dj --lib indexed_wav -- --ignored --nocapture
cargo test --locked -p genvirtual-dj --lib pitch:: -- --ignored --nocapture
tools/build-release.sh
```

La commande complète nécessite Qt Quick, FFmpeg, ffprobe et Rubber Band 4. Le test de bureau fixe sa propre plateforme hors écran. La démo autonome produit des données distinctes des impulsions de diagnostic. Les deux commandes utilisant le dossier parent rejouent les oracles fournis dans le dossier de réalisation. Les tests Cargo fonctionnent aussi depuis le workspace extrait seul.

```sh
results=$(mktemp -d)
python3 ../outils/verifier.py
python3 ../outils/fixtures.py "$results/cas"
target/release/genvirtual-dj simulate --case "$results/cas/cas.json" --out "$results/rendu"
python3 tools/qualify.py engine "$results/engine.json.gz"
python3 tools/qualify.py engine "$results/hour.json.gz" --runs 1 --seconds 3600
python3 tools/qualify.py windows "$results/windows.json.gz"
cargo build --locked --features ui-test
python3 tools/qualify.py feedback "$results/feedback.json.gz" --binary target/debug/genvirtual-dj
```

Le binaire livré a pour SHA-256 `ae9ee3a856a01d7e153f740cbdc5fa7e96fa338e43e46599bc8a88b66eca3a6a`. Le script de paquet exécute `desktop-file-validate`, `appstreamcli validate-tree --no-net`, vérifie les ressources Qt, les permissions et les dépendances ELF, puis écrit le fichier de contrôle à côté du paquet. L’assemblage hors ligne documente 82 dépendances Cargo. Le contrôle par extraction emploie les bibliothèques de l’hôte, sans installation.

```sh
tools/package-deb.sh --check
tools/package-deb.sh
(cd dist && sha256sum --check genvirtual-dj_0.1.0_amd64.deb.sha256)
stage=$(mktemp -d)
dpkg-deb -x dist/genvirtual-dj_0.1.0_amd64.deb "$stage"
env -u LD_LIBRARY_PATH QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
    XDG_CONFIG_HOME="$stage/config" QML_DISABLE_DISK_CACHE=1 \
    pw-jack "$stage/usr/bin/genvirtual-dj" --snapshot "$stage/console.png" 1366 768
```

## Prochaine décision de qualification

Tester à faible volume avec quatre sorties discrètes d’une seule Komplete Audio 6 MK2. Confirmer gauche et droite du casque 1–2, puis de la façade 3–4 avec volume en aval. Mesurer en boucle matérielle la latence médiane et p99 des gestes. Rejouer A seule en façade, B préécoutée, contrôler l’absence de B sur une capture externe du master. Répéter en changeant les volumes du casque. Surveiller les pertes lors d’une importation, d’un gel de deux secondes, du retrait MIDI puis des changements de routes. Contrôler le retour au silence si la façade disparaît. Répéter 60 minutes puis 4 heures avec capture active et compter les xruns et manques PCM. Ce sont ces résultats qui permettront de décider de l’usage en concert.

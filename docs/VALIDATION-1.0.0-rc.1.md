# GenVirtual DJ 1.0.0-rc.1 · validation

**30 décembre 2026 · candidate privée pour Ubuntu amd64.** Les tests numériques, le rendu Qt hors écran et les contrôles du paquet ont été exécutés. La qualification de scène reste ouverte. L’environnement isolé ne dispose ni de `/dev/snd` ni de `/dev/dri`. PipeWire est inaccessible. La Komplete ne figure pas dans les cartes visibles ici. Aucune valeur de latence analogique ou de xruns physiques n’a été mesurée.

## Référence et méthode

Ubuntu 26.04.1 LTS, Linux 7.0.0-48-generic, Core i7-11800H à 8 cœurs et 16 processeurs logiques, environ 31 Gio de RAM, SSD NVMe, profil de plateforme `performance`, gouverneur `powersave`. Intel UHD et NVIDIA RTX 3050 Ti recensés. Les tests emploient Qt hors écran en rendu logiciel, avec un essai du tracé vectoriel forcé. Données de test temporaires sur tmpfs. Charge du poste variable et caches système conservés.

Rust 1.99.0 stable, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, FFmpeg et ffprobe 8.0.1, Rubber Band 4.0.0, SQLite 3.54.1. Le dossier ne fournit pas de révision Git exploitable. L’empreinte SHA-256 du binaire de bureau livré est `3ad3952bbe4b689a1600742b23af003fc5a5ee558431ded98475480dce6440aa`. L’archive source contient le verrou Cargo et les validations précédentes.

Les [mesures d’intégration](proofs/integration-rc.json) regroupent l’inventaire des tests, les séries de recherche et de chargement, les résultats tonals, les empreintes des rendus et le résumé de l’heure accélérée. La suite ordinaire sans Qt a exécuté 135 tests avec 12 essais optionnels. La suite intégrale avec Qt a exécuté **148 tests, aucun échec, aucune exclusion**. Les cinq tests des contrats indépendants et les quatre tests Python du banc ont réussi. Formatage, Clippy strict et qmllint contrôlés. Le constructeur CXX-Qt émet un avertissement de détection d’éditeur de liens sur ce poste. Les deux profils se lient et démarrent.

## Résultats fonctionnels

| Essai | Observation |
|---|---|
| Oracle indépendant, 48 kHz, blocs de 128, 8 s, sans rampe | A en façade à gauche, B au casque à droite. Les deux autres canaux restent nuls. Demande à 23 940, départ à 24 000, décalage 64. Vitesse B 0,9375×. Boucle de 90 000 trames source ou 96 000 trames moteur. Aucun manque PCM sur 384 000 trames. |
| Synchronisation | Périodes fractionnaires sur 1 000 tours, cartes variables, repère modifié après demande, annulation à la frontière exacte, changement de référence, nudge et saturation de file. L’arrêt prime sur une ancienne vue ou une commande différée. |
| Préécoute et prise | PFL, Cue/Master et lecteur indépendant contrôlés. Master identique bit à bit avec les changements privés. Vérification du WAV, arrêts aux frontières de segment, saturation, erreur d’écriture et réparation vers un autre fichier. |
| Édition et reprise | Répétitions dans les listes, versions figées, refus d’un fichier différent, restauration d’une fiche modifiée, interruption simulée du concert, révision en conflit, archive altérée, absence des médias et refus d’écrasement. |
| Verrou tonal | [108 crêtes](PITCH.md) à la trame prévue sur neuf vitesses à 44,1 et 48 kHz. Écart maximal d’une trame sur les 36 crêtes du test à deux platines en boucle. Gestes et ancienne session exercés. |
| MIDI | Messages RawMIDI synthétiques, apprentissage silencieux, conflit d’affectation, rattrapage des curseurs, retrait du port, relâchements, pression de file et LED partielles. Aucun modèle matériel certifié. |
| Analyse | Le cas d’impulsions à 120 BPM est détecté à 120 BPM. Le contrôle de demi-tempo et de couverture est testé séparément. La tonalité n’a pas de signification musicale sur ces clics. `minimumCorpus` reste faux. |
| Banc de scène | Un WAV tronqué ou lié est conservé. Un extrait altéré est refusé. Simulation, retours de générations différentes et couples de temps incompatibles sont rejetés. |

## Temps de traitement

Le [banc du rappel](proofs/cb-rc.json.gz) passe dans le traitement JACK avec des tampons en mémoire. Les deux platines et le lecteur privé jouent, avec EQ, filtre, effet et capture temporaire du master. Cinq passages alternent l’ordre des huit profils. Chaque profil préchauffe 64 blocs puis traite environ une seconde. Les percentiles emploient le rang supérieur. Toutes les valeurs de durée du tableau sont en microsecondes. Les deux dernières colonnes donnent la part du budget.

| Hz / trames | Blocs | Médiane | p95 | p99 | p99,9 | Max | p99 % | p99,9 % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 44 100 / 64 | 3 450 | 19,846 | 23,014 | 31,397 | 40,531 | 46,902 | 2,163 | 2,793 |
| 44 100 / 128 | 1 725 | 39,850 | 43,153 | 52,060 | 70,122 | 76,272 | 1,794 | 2,416 |
| 44 100 / 256 | 865 | 79,394 | 86,731 | 102,277 | 122,800 | 122,800 | 1,762 | 2,115 |
| 44 100 / 512 | 435 | 158,571 | 169,385 | 257,990 | 309,238 | 309,238 | 2,222 | 2,664 |
| 48 000 / 64 | 3 750 | 13,267 | 14,487 | 19,831 | 27,652 | 36,572 | 1,487 | 2,074 |
| 48 000 / 128 | 1 875 | 26,778 | 29,233 | 34,327 | 43,874 | 45,205 | 1,287 | 1,645 |
| 48 000 / 256 | 940 | 53,146 | 87,301 | 101,364 | 125,221 | 125,221 | 1,901 | 2,348 |
| 48 000 / 512 | 470 | 106,639 | 123,918 | 178,108 | 223,121 | 223,121 | 1,670 | 2,092 |

Aucun des 13 510 blocs n’a dépassé son budget sur ce passage. Les cibles sont de 50 % au p99 et de 75 % au p99,9. Les mesures d’allocation couvrent le code Rust instrumenté du traitement. Elles ne couvrent pas les pilotes natifs.

**Minute cadencée.** Le test de transport optimisé à 48 kHz et 128 trames cadence réellement 22 500 blocs simulés. Deux verrous à 0,75× et 1,25×, effets, préécoute et enregistrement. Médiane 28,153 µs, p95 44,968 µs, p99 55,840 µs, p99,9 68,844 µs, maximum 90,804 µs pour un budget de 2 666,667 µs. Aucun dépassement de traitement ou d’échéance simulée, repli tonal ou manque PCM. Les 2 880 000 trames stéréo acceptées ont toutes été écrites et synchronisées.

**Heure accélérée.** Un passage du moteur optimisé, en mémoire, sans prise, traite 1 350 000 blocs de 128 à 48 kHz. Médiane 20,692 µs, p95 22,782 µs, p99 28,124 µs, p99,9 39,519 µs, maximum 225,312 µs. Maximum CPU du fil 91,483 µs. Aucun dépassement observé. La série `docs/proofs/hour-rc.json.gz` reste dans les sources. Ce scénario ne mesure ni une heure de temps mural ni la charge d’une répétition sur carte.

## Réactivité sur portable

| Scénario | Mesures | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| PFL, cadence de référence 28/33 ms | 150 | 42,242 ms | 62,897 ms | 71,815 ms | 72,917 ms |
| PFL, cadence de lecture 14/16 ms | 150 | 26,684 ms | 40,107 ms | 46,971 ms | 48,940 ms |
| Premier échantillon master, WAV indexé | 25 | 8,878 ms | 10,942 ms | 10,951 ms | 10,951 ms |
| Recherche SQLite à chaud, 50 000 titres | 25 | 5,323 ms | 8,720 ms | 8,799 ms | 8,799 ms |
| Disponibilité à chaud, 50 000 chemins absents | 25 | 0,495 ms | 0,580 ms | 0,591 ms | 0,591 ms |

La [sonde Qt](proofs/feedback-rc.json.gz) en profil de test alterne cinq paires de passages. Elle a observé les 300 changements de PFL jusqu’à la permutation d’image affichant l’état confirmé. En lecture, l’intervalle interne entre synchronisation et permutation atteint 2,559 ms au p95. Pendant les dix gels Qt de deux secondes, la platine A a progressé de 112 128 à 114 688 trames entre le relevé précédent et celui après reprise. Le traitement continue pendant le gel. L’affichage réel, les images perdues et le délai des convertisseurs restent à mesurer.

Les [30 processus de bureau](proofs/windows-rc.json.gz) ont ouvert, capturé et fermé la console à 1366 × 768. Pic RSS médian 130 604 Kio et maximum 131 104 Kio, 3 descripteurs initiaux et 5 en fin de parcours dont 2 eventfd. La durée médiane du parcours avec attente et capture est de 1 589 ms. Ces processus distincts ne mesurent pas la croissance mémoire d’une fenêtre ouverte plusieurs heures.

**Médias.** Un passage initial est séparé des cinq passages à chaud. La base synthétique comporte 50 000 préparations et 5 000 tags. Les premières vérifications de disponibilité sur 50 000 absents prennent 77,628 et 77,013 ms. Les WAV de quatre secondes sont indexés avant chronométrage. La mesure inclut le sondage du contrôleur toutes les deux millisecondes. Les cibles p95 sont de 50 ms pour le retour graphique, 250 ms pour le WAV indexé et 100 ms pour la recherche.

Les fenêtres MP3 et FLAC après saut sont comparées à un décodage continu. Le FLAC silencieux de 1 410 secondes à 96 kHz occupe 946 110 octets pour 1 082 880 000 octets de PCM. Comptage en 418,010 ms et saut à froid vers la fin en 29,715 ms, contre 345,1 ms dans le relevé antérieur sur la même référence. Le compteur Linux de données écrites est resté inchangé durant le décodage. Ce passage isolé est à répéter sur le disque de scène. Sur le banc paginé, dix sauts MP3 ont pris 595,304 ms cumulés et dix sauts FLAC 308,910 ms. Le temps de recherche sur un MP3 à débit variable peut croître avec la distance.

## Livraison locale

Le binaire et les ressources QML sont vérifiés après copie dans le paquet. Les 82 dépendances Cargo du profil bureau et de sa construction sont documentées hors ligne. Les lanceurs et métadonnées ont passé `desktop-file-validate` et `appstreamcli validate-tree --no-net`. `dpkg-shlibdeps` signale la redirection libc6 du chargeur sous Ubuntu. La résolution APT hors téléchargement du paquet local propose uniquement GenVirtual DJ sur cet hôte. Une liste tierce WineHQ était illisible pendant la simulation.

Les paquets 0.2.0-rc.1 et 1.0.0-rc.1 ont été extraits séparément sans installation. La console de la version précédente, puis celle de la candidate, ont ouvert le même profil temporaire à bibliothèque vide. Les processus ont été interrompus par le banc après trois secondes. La nouvelle commande de sauvegarde a exporté le profil avant et après ouverture par la candidate. La restauration dans deux dossiers neufs a passé `quick_check` et `foreign_key_check`. Les tests de données peuplées sont assurés séparément par la suite Rust. Une capture hors écran avec les bibliothèques système a terminé normalement.

## Essai physique sur la Komplete

Ce parcours reste à exécuter sur le portable Ubuntu. Noter le modèle, le serveur, la fréquence et le quantum effectifs, le profil d’alimentation, les entrées, les sorties et les gains choisis. Voir le [guide de scène](SCENE.md) pour les commandes, les essais d’endurance et le corpus annoté.

1. Démarrer avec `pw-jack genvirtual-dj --diagnostic`. Commencer à 48 kHz et 128 trames, niveaux au minimum. Choisir le profil Komplete et quatre sorties discrètes du même appareil. Casque intégré sur 1–2, commande INPUT/HOST côté HOST. Façade sur 3–4 avec volume en aval.
2. Tester les quatre canaux individuellement. Augmenter progressivement le niveau externe nécessaire au contrôle. Cliquer sur **Entendu ici** après avoir reconnu le bon côté et le bon bus. Une discordance impose de corriger les ports. Armer après les quatre confirmations.
3. Avec le crossfader vers A, lancer A et B. Sélectionner uniquement le PFL de B et placer le mélange vers Cue. Attendre A seule en façade, B seule au casque. Démarrer la préparation d’un autre titre. Vérifier la substitution au casque, le mélange Cue/Master, le retour au PFL à l’arrêt et la continuité de la façade. Contrôler une prise master. Réduire les niveaux, arrêter les lecteurs, terminer la prise et désarmer.
4. Couper la diffusion des enceintes, l’écoute directe et tout renvoi des entrées vers les sorties. Utiliser uniquement des sorties et entrées **ligne** de la même interface. Relier les sorties ligne 1–2 à deux entrées ligne distinctes. Dans **Test par câble**, sélectionner la paire 1–2 et les entrées gauche et droite, puis **Mesurer**. Attendre le résultat. Refaire le test sur les sorties 3–4 avec les mêmes entrées et gains. Les entrées servent uniquement à l’analyse. Enregistrer un **Rapport** avant de quitter la configuration.
5. Contrôler les cinq délais aller-retour par canal et au moins 60 dB de séparation. Sur cinq valeurs, le p99 est le maximum observé. Une saturation, une détection manquante, du bruit excessif, une confusion des côtés ou un xrun rendent le test non concluant. La latence entre le geste et la sortie analogique demande une acquisition externe distincte.
6. Retirer les retours, rétablir les enceintes à niveau réduit, retester chaque sortie et confirmer à nouveau. Vérifier la perte de la route casque, la disparition de la façade et la nécessité d’une reprise explicite. Le débranchement mécanique du casque peut être invisible à JACK.
7. Répéter à 44,1 et 48 kHz pour 64, 128, 256 et 512 trames selon les capacités du serveur. À 48 kHz et 128 trames, tenir 60 minutes puis 4 heures réelles avec EQ, inserts, deux verrous, préécoute, import et prise. Exiger zéro nouveau xrun, aucune perte PCM ou d’écriture et aucun repli tonal involontaire. Consigner chaque dépassement.

**Décision en attente.** Le passage à 1.0.0 stable dépend de ces essais, du corpus musical annoté, de l’écoute des deux platines et du parcours installé sur GNOME et Wayland, avec GPU, Orca, mise à niveau et désinstallation. Les contrôleurs MIDI disponibles seront qualifiés individuellement ensuite. Une décision de licence reste requise avant publication.

## Reproduire les essais

Depuis `app/`, après installation explicite du SDK et des dépendances de développement. Les répertoires de résultats doivent être neufs. La commande initiale `python3 -B ../outils/verifier.py` est disponible dans le dossier complet du projet. Les autres contrôles partent du workspace autonome.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace -- --test-threads=1
cargo test --locked --workspace --features ui-test -- --include-ignored --test-threads=1
qmllint -I target/cxxqt/qml_modules ui/*.qml
python3 -B tools/test_stage.py
cargo test --release --locked --test transport -- --ignored --nocapture --test-threads=1
cargo test --release --locked -p genvirtual-dj --lib native_live_path -- --ignored --nocapture
cargo test --release --locked -p gv-media --lib search_fifty_thousand_tracks -- --nocapture
cargo test --release --locked -p gv-media --lib ffmpeg_ -- --include-ignored --nocapture --test-threads=1
cargo test --release --locked -p genvirtual-dj --lib indexed_wav -- --ignored --nocapture
mesures=$(mktemp -d)
python3 -B tools/qualify.py callback "$mesures/rappel.json.gz"
cargo build --locked --features ui-test
python3 -B tools/qualify.py feedback "$mesures/qt.json.gz" --binary target/debug/genvirtual-dj
tools/build-release.sh
GVDJ_BENCH_CPU=1 python3 -B tools/qualify.py engine "$mesures/heure.json.gz" --seconds 3600 --runs 1
python3 -B tools/qualify.py windows "$mesures/fenetres.json.gz"
tools/package-deb.sh --check
tools/package-deb.sh
python3 -B tools/package-source.py
python3 -B tools/package-diagnostics.py
```

Le ZIP de diagnostic fournit les entrées d’impulsions et les deux rendus de référence. Depuis le dossier décompressé, exécuter `genvirtual-dj simulate --case inputs/cas.json --out nouvel-essai` et comparer les WAV et `report.json`. Le scénario numérique utilise l’ordre générique des paires. Le profil de scène Komplete affecte le casque à 1–2 et la façade à 3–4.

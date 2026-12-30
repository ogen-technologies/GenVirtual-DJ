# GenVirtual DJ 0.2.0-rc.1 · validation

**29 décembre 2026 · prototype privé, Ubuntu amd64.** La préparation, les playlists, le mix numérique, la capture et la fenêtre native ont été exercés. Le passage à la version de scène reste conditionné à la qualification du système audio réel. La session isolée ne donne pas accès à `/dev/snd`. `wpctl status` a échoué à joindre PipeWire. Aucun nombre de xruns physiques ni délai électrique n’a donc été mesuré.

## Poste et protocole

Ubuntu 26.04.1 LTS, Linux 7.0.0-48-generic, Core i7-11800H à 8 cœurs et 16 processeurs logiques, environ 31 Gio de RAM, SSD NVMe. Profil de plateforme `performance`, gouverneur `powersave`, Intel P-state. Intel UHD et NVIDIA RTX 3050 Ti recensés. Les essais Qt utilisent la plateforme hors écran et le rendu logiciel. Les médias synthétiques et les bases de test résident sur tmpfs. Les caches système restent en place. Charge du poste variable, aucune priorité temps réel revendiquée.

Rust stable 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, FFmpeg 8.0.1, PipeWire et PipeWire-JACK 1.6.2, ALSA 1.2.15.3, Rubber Band 4.0.0. Compilations hors ligne avec le verrou du workspace. Le binaire livré utilise la fonctionnalité `desktop`. La sonde de développement utilise `ui-test`. CXX-Qt signale un avertissement de détection de l’éditeur de liens en développement. L’édition de liens et les lancements ont réussi.

Le dossier ne fournit pas de commit Git exploitable. Empreinte SHA-256 du binaire optimisé livré, `2571f380b3fbff7134ce4ceda20bccd473f909ef4c84ba2972b963ee0843be1e`. Les mesures ont accompagné l’intégration. Les dernières corrections couvrent notamment les occurrences répétées, l’ouverture d’un fichier épinglé par son chemin et la conservation en mémoire des compteurs de la dernière session JACK. Les tests fonctionnels sont rejoués après intégration. Le bilan 0.1 reste disponible dans `docs/VALIDATION-0.1.md` des sources.

## Essais exécutés

Le profil sans Qt exécute **105 tests** et laisse six essais optionnels de côté. La suite intégrale exécute **112 tests sans échec ni exclusion**, dont la fenêtre Qt. Les cinq tests indépendants de `contrats/` passent aussi. Le contrôle `qmllint` des vues, avec le module GenVirtual généré par CXX-Qt, se termine sans avertissement. Le [relevé média et l’inventaire des tests](proofs/media-02.json) contiennent les séries, les noms des tests et les empreintes des deux WAV de diagnostic.

| Scénario | Résultat observé |
|---|---|
| Oracle indépendant, 48 kHz, 128 trames, 8 s, sans rampe | B demandée à 23 940, déclenchée à 24 000, décalage 64. Vitesse 0,9375×. Boucle de 90 000 trames source et 96 000 trames moteur. 16 impulsions de A positives à gauche en façade, 15 pics de B négatifs à droite au casque. Les deux autres canaux restent nuls. |
| Horloge et commandes | Frontières de bloc, périodes fractionnaires, 1 000 tours, cartes variables, changement de référence, nudge et commandes périmées. Arrêt prioritaire, saturation et relâchements clavier, souris et MIDI indépendants. |
| Casque et enregistrement | Façade identique bit à bit avec changements de PFL et préécoute, rampes et effets. WAV de prise contrôlé échantillon par échantillon. Frontière de segment à une trame près, saturation, erreur disque injectée et journal tronqué. Réparation dans un fichier neuf. |
| Rappel JACK sur mémoire | Quatre sorties, deux entrées simulées, deux permutations, validation canal par canal. Les deux paires de retour retrouvent le délai injecté de 512 trames à 48 kHz. Détection séparée du bruit, du mono dupliqué et des fuites retardées. Perte de route casque, de façade et changement de taux simulés. |
| Préparation | Même titre sur les trois lecteurs, enregistrement sans mutation des platines en lecture, application après arrêt, arrêt avant la fin du chargement. Saut à 4 200 000 trames sur un WAV paginé du lecteur privé avec A et B en lecture sans manque PCM. |
| Données | Migration avec WAL ouvert et historique, restauration du manifeste précédent, repli en mémoire, conflits de révision, annuler et rétablir, gel avec répétitions, filtres, M3U8 local avec prévisualisation et refus d’écrasement. |
| Qt | Fenêtre native, 35 étapes. Saisie, déplacements de faders, arrêt au clavier depuis un dialogue et un champ, édition, préécoute, playlist, redimensionnement et gel volontaire de deux secondes. |

**Régression corrigée.** Une répétition du scénario d’annulation puis lecture a expiré après le message « Platine A prête ». Le moteur peut confirmer l’adoption au début du bloc avant de publier sa nouvelle génération en fin de bloc. Le contrôleur attend maintenant de voir cette génération avant de présenter la platine comme prête. Un test remplit volontairement la file d’états puis vérifie la première lecture sur le nouveau plan. Lors d’un essai parallèle, le test de restauration a également demandé le remplacement du pilote avant confirmation de son inactivité. Il attend désormais cet accusé distinct au démarrage et après restauration. Le scénario de sauvegarde et réouverture a ensuite réussi 40 fois consécutives.

La [console de portable](console-02.png) utilise les positions médianes de la démo pour la capture. La [préparation](preparation.png), les [ancres à 720 × 450](ancres-compact.png) et le [diagnostic désarmé](diagnostic.png) proviennent du parcours de la sonde.

## Coût du rappel audio

Le [banc du rappel](proofs/callback-02.json.gz) appelle l’entrée réelle de traitement JACK avec des tampons en mémoire. Les deux platines et le lecteur privé jouent, avec EQ, filtre, effet et capture temporaire du master. Cinq passages alternent l’ordre des huit profils. Chaque profil préchauffe 64 blocs puis traite environ une seconde. Les percentiles utilisent le rang supérieur. Le temps couvre la préparation des sorties, le traitement et la copie des échantillons, avant publication des compteurs.

| Taux et bloc | Blocs | p99 en µs | p99,9 en µs | p99 du budget | p99,9 du budget |
|---|---:|---:|---:|---:|---:|
| 44,1 kHz · 64 | 3 450 | 27,550 | 35,822 | 1,898 % | 2,468 % |
| 44,1 kHz · 128 | 1 725 | 70,852 | 78,190 | 2,441 % | 2,694 % |
| 44,1 kHz · 256 | 865 | 108,203 | 127,571 | 1,864 % | 2,198 % |
| 44,1 kHz · 512 | 435 | 201,602 | 258,294 | 1,736 % | 2,225 % |
| 48 kHz · 64 | 3 750 | 21,765 | 35,360 | 1,632 % | 2,652 % |
| 48 kHz · 128 | 1 875 | 36,547 | 59,051 | 1,371 % | 2,214 % |
| 48 kHz · 256 | 940 | 90,896 | 113,551 | 1,704 % | 2,129 % |
| 48 kHz · 512 | 470 | 149,267 | 169,515 | 1,399 % | 1,589 % |

Aucun des 13 510 blocs de cette série courte n’a dépassé son budget. Les cibles sont 50 % au p99 et 75 % au p99,9. Le test d’allocateur Rust sur le fil observé compte zéro allocation et zéro libération pendant 230 blocs de 512 trames avec adoption et DSP. Les mesures sur mémoire excluent les échanges avec un serveur actif et les convertisseurs.

## Endurance accélérée du moteur

Deux essais de 3 600 secondes audio chacun, à 48 kHz et 128 trames. Le moteur calcule deux boucles de 32 temps, tempo synchronisé, graves, filtre, écho et crossfader au centre. Après 128 blocs de chauffe, l’horloge monotone entoure `Engine::process_block`. Ce scénario exclut JACK, la préécoute et l’écriture de fichier.

| Passage de 1 350 000 blocs | Médiane | p95 | p99 | p99,9 | Maximum | Hors délai |
|---|---:|---:|---:|---:|---:|---:|
| Temps écoulé | 28,578 µs | 42,808 µs | 49,118 µs | 120,401 µs | 15,067 ms | 174 |
| Temps écoulé avec sonde CPU | 35,430 µs | 43,040 µs | 50,052 µs | 103,627 µs | 3,622 ms | 7 |

**Zéro manque PCM sur les deux passages.** Le premier n’a aucune mesure CPU par bloc. Au deuxième, `CLOCK_THREAD_CPUTIME_ID` encadre en plus la mesure monotone. Le plus grand temps CPU observé sur l’ensemble vaut 728,252 µs. Sur les sept blocs hors délai il atteint au plus 156,676 µs. L’essentiel du retard de ces sept blocs survient alors que le fil ne consomme pas de CPU. La cause individuelle des 174 premiers dépassements reste inconnue. La différence de nombre entre les deux séries ne prouve aucun gain. Une exécution accélérée ne fournit pas le nombre de décrochages en direct.

Le [détail des dépassements](proofs/endurance-02.json) accompagne le paquet. Les séries intégrales `docs/proofs/hour-02.json.gz` et `docs/proofs/paired-hour-02.json.gz` sont réservées aux sources pour limiter l’occupation de la version installée.

## Réactivité et espace disque

| Essai | Observations | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Retour visuel PFL, cadence initiale | 150 | 46,467 ms | 66,117 ms | 68,908 ms | 69,827 ms |
| Retour visuel PFL, cadence en lecture | 150 | 26,619 ms | 38,009 ms | 40,473 ms | 42,640 ms |
| Recherche SQLite à chaud, 50 000 titres | 25 | 6,029 ms | 9,584 ms | 9,640 ms | 9,640 ms |
| WAV préindexé jusqu’au premier relevé master positif | 25 | 10,857 ms | 13,050 ms | 13,073 ms | 13,073 ms |
| Mémoire haute de la fenêtre hors écran | 30 | 121 544 Kio | 121 852 Kio | 121 944 Kio | 121 944 Kio |

**Interface.** Cinq paires alternées comparent les cadences contrôleur et Qt de 28/33 et 14/16 ms. La [sonde logicielle](proofs/feedback-02.json.gz) attend la première permutation d’image affichant l’état PFL confirmé. Les 300 gestes ont été confirmés. Sur dix gels Qt de deux secondes, A avance de 111 488 à 113 280 trames entre le relevé précédent et celui effectué environ 350 ms après la reprise. B continue de jouer. Les [30 ouvertures et fermetures](proofs/windows-02.json.gz) se terminent normalement, avec 3 descripteurs initiaux et 5 en fin de parcours, dont 2 eventfd. Chaque mesure utilise un nouveau processus. Le plateau mémoire d’une session longue et les images perdues sur écran physique restent à contrôler.

**Médias.** Un premier passage est séparé des cinq passages à chaud en ordre alterné. La base synthétique comporte 50 000 préparations et 5 000 tags. Le banc compte et lit 50 lignes au plus pour la vue entière, un artiste, un titre unique, une plage BPM et un terme absent. Les WAV locaux de quatre secondes sont indexés avant le chronométrage. La mesure inclut le sondage du contrôleur toutes les deux millisecondes. Elle ne prédit pas un import à froid depuis un disque lent.

**FLAC et MP3.** Le test optimisé compare des fenêtres après saut à un décodage continu, y compris à la dernière trame, avec renommage du fichier pendant la lecture. Un FLAC synthétique silencieux de 1 410 secondes à 96 kHz occupe 946 110 octets pour 1 082 880 000 octets de PCM stéréo. Comptage en 497,9 ms, saut à froid vers la fin en 345,1 ms dans ce passage. Le compteur Linux `write_bytes` du processus de test est resté inchangé durant le décodage. Le dossier contient seulement le FLAC. Les sauts éloignés peuvent être coûteux et une longue boucle sur source compressée froide demande encore une vérification en conditions de scène.

## Essai physique sur la Komplete

Ce parcours reste à exécuter sur le poste audio. Consigner le modèle, le serveur, la fréquence et le quantum effectifs, le profil d’alimentation, les entrées, les sorties et les gains choisis. Le [guide de la console](UI.md) explique la sélection des ports.

1. Démarrer avec `pw-jack genvirtual-dj --diagnostic`. Commencer à 48 kHz et 128 trames, niveaux au minimum. Choisir le profil Komplete et quatre sorties discrètes du même appareil. Casque intégré sur 1–2, commande INPUT/HOST côté HOST. Façade sur 3–4 avec volume en aval.
2. Tester les quatre canaux individuellement. Augmenter progressivement le niveau externe nécessaire au contrôle. Cliquer sur **Entendu ici** uniquement après avoir reconnu le bon côté et le bon bus. Une discordance impose de corriger les ports. Armer seulement après les quatre confirmations.
3. Avec le crossfader vers A, lancer A et B. Sélectionner uniquement le PFL de B et placer le mélange vers Cue. Attendre A seule en façade, B seule au casque. Démarrer la préparation d’un autre titre. Vérifier la substitution au casque, le mélange Cue/Master, le retour au PFL à l’arrêt et la continuité de la façade. Contrôler une prise master. Réduire les niveaux, arrêter les lecteurs, terminer la prise et désarmer.
4. Pour mesurer par câble, couper la diffusion des enceintes, l’écoute directe et tout renvoi des entrées vers les sorties. Utiliser uniquement des sorties et entrées **ligne** de la même interface. Relier d’abord les sorties ligne 1–2 à deux entrées ligne distinctes. Dans **Test par câble**, sélectionner la paire 1–2 et les entrées gauche et droite, puis **Mesurer**. Attendre le résultat. Refaire le test sur les sorties 3–4 avec les mêmes entrées et gains. Les entrées servent uniquement à l’analyse. Enregistrer un **Rapport** avant de quitter la configuration.
5. Le rapport donne cinq délais aller-retour par canal. Sur cinq valeurs, le p99 est le maximum observé. La cible de séparation est de 60 dB sur chaque canal. Une saturation, une détection manquante, du bruit excessif, une confusion des côtés ou un xrun rendent le test non concluant. La latence entre le geste et la sortie analogique demande une mesure externe distincte. Un rapport de simulation seul ne valide aucun câblage.
6. Retirer les retours, rétablir les enceintes à niveau réduit, retester chaque sortie et confirmer à nouveau. Vérifier la perte de la route casque, la disparition de la façade et la nécessité d’une reprise explicite. Un débranchement mécanique du casque peut rester invisible à JACK. Le champ `previousJack` conserve au plus la dernière session physique remplacée tant que la console reste ouverte.
7. Répéter à 44,1 et 48 kHz pour 64, 128, 256 et 512 trames selon les capacités du serveur. Pour le profil retenu, tenir 60 minutes puis 4 heures réelles avec EQ, effets, préécoute, import et prise. Vérifier l’espace libre avant chaque prise. À 48 kHz la capture seule occupe environ 1,29 Gio par heure ou 5,15 Gio pour quatre heures. Comparer les compteurs au départ et à la fin, conserver les rapports, vérifier chaque segment. Cible de zéro xrun attribuable à l’application, aucun manque PCM établi, aucune trame perdue à l’écriture.

**Décision en attente.** Le passage en version scène dépend des essais précédents. Restent aussi à contrôler le MIDI physique, le lecteur d’écran, le GPU et le regroupement GNOME après installation, mise à niveau et désinstallation. Le [verrou tonal](PITCH.md) reste expérimental, hors direct. Les exercices synthétiques ne fournissent aucune statistique fiable sur les demi-tempos, doubles tempos ou erreurs d’ancres d’un corpus musical annoté. Le choix de licence précède toute diffusion publique.

## Reproduire les essais

Depuis `app/`, avec Qt, FFmpeg, ffprobe et Rubber Band disponibles pour les essais facultatifs. Les commandes `../outils` correspondent aux oracles du dossier d’origine. Les tests Cargo fonctionnent aussi depuis l’archive source autonome. Utiliser des dossiers neufs et supprimer seulement les sorties de test dont on n’a plus besoin.

```sh
results=$(mktemp -d)
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --workspace --features ui-test -- --include-ignored --test-threads=1
python3 ../outils/verifier.py
cargo test --release --locked -p gv-media --lib search_fifty_thousand_tracks -- --nocapture --test-threads=1
cargo test --release --locked -p gv-media --lib ffmpeg_ -- --include-ignored --nocapture --test-threads=1
cargo test --release --locked -p genvirtual-dj --lib indexed_wav -- --ignored --nocapture --test-threads=1
python3 tools/qualify.py callback "$results/callback.json.gz"
python3 tools/qualify.py feedback "$results/feedback.json.gz" --binary target/debug/genvirtual-dj
tools/build-release.sh
python3 ../outils/fixtures.py "$results/cas"
target/release/genvirtual-dj simulate --case "$results/cas/cas.json" --out "$results/rendu"
python3 tools/qualify.py windows "$results/windows.json.gz"
python3 tools/qualify.py engine "$results/hour.json.gz" --seconds 3600 --runs 1
GVDJ_BENCH_CPU=1 python3 tools/qualify.py engine "$results/paired-hour.json.gz" --seconds 3600 --runs 1
```

Le nom de version Cargo est `0.2.0-rc.1`. Le paquet Debian utilise `0.2.0~rc.1` afin que la version finale se classe après la prépublication. Les contrôles ci-dessous n’installent aucun paquet. Les scripts vérifient les ressources Qt, les permissions, les dépendances ELF, le lanceur et AppStream hors réseau. Les notices couvrent 82 dépendances Cargo.

```sh
tools/package-deb.sh --check
tools/package-deb.sh
python3 tools/package-source.py
(cd dist && sha256sum --check genvirtual-dj_0.2.0~rc.1_amd64.deb.sha256)
stage=$(mktemp -d)
deb=dist/genvirtual-dj_0.2.0~rc.1_amd64.deb
dpkg-deb -x "$deb" "$stage"
dpkg-deb -e "$deb" "$stage/ctl"
(cd "$stage" && md5sum --check --quiet ctl/md5sums)
env -u LD_LIBRARY_PATH "$stage/usr/bin/genvirtual-dj" --version
apt-get -s -o Debug::NoLocking=1 install "./$deb"
```

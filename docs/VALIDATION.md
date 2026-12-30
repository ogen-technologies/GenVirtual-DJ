# GenVirtual DJ · validation

## Console de scène

**30 décembre 2026 · révision Ubuntu 2, base `c9c50fa`.** Le numéro applicatif reste `1.0.0-rc.5`. Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Core i7-11800H, profil `performance`, gouverneur `powersave`. Rust 1.99.0, CXX-Qt 0.10.0, Qt 6.10.2 et FFmpeg 8.0.1. Rendu logiciel Qt hors écran. Les deux exercices locaux utilisent 120 et 128 BPM. Simulation à 48 kHz par blocs de 128 trames. La sonde de comparaison Qt a pour SHA-256 `f56ed56fdfa44efc020c1921a94f16f71589bb58468542f5fdca66157bd8e033` et le programme optimisé `c80d6db678a2bbac30963b2e07b8dece3b91acd212e1468df9bdeed9d3cc0c84`.

**Résultat fonctionnel** · 218 tests du workspace réussis en série, dont 90 de la bibliothèque applicative, quatre parcours Qt, deux de simulation, 49 de transport, 42 de `gv-core` et 31 de `gv-media`. Le test du serveur PipeWire privé est isolé de cette série. Le test du pilote de substitution a réussi. L’environnement refuse la création du socket privé `AF_UNIX` (`EPERM`) avant le démarrage de PipeWire. Les cinq contrôles Python et les cinq essais des contrats de référence ont aussi réussi. Formatage, Clippy strict, qmllint et contrôle de la distribution locale ont réussi. L’extraction du paquet dans un profil temporaire vérifie le lanceur GNOME, ses deux actions, l’identité AppStream, l’icône à 32, 64 et 128 px et un démarrage Qt hors écran. La simulation de référence reproduit `master.wav`, `headphones.wav` et `report.json` à l’octet près.

| Lot | Vérification réalisée |
|---|---|
| P0 · gestes | Avant correction, STOP et CUE dans un même sondage produisaient deux commandes et deux PFL successifs laissaient le bouton actif. Les deux ordres STOP/CUE, un nouvel appui, les réglages FX, la perte de focus, la déconnexion MIDI simulée et le gel de Qt sont couverts. Les relâchements passent avec 0, 31, 32, 255 et 256 ordres ordinaires. Le banc couvre aussi le remplissage de la file Qt pendant sa lecture et l’ouverture de la sortie. |
| P0 · son | Cas de référence, annulation par séquence, ancienne échéance après remplacement, impulsions de part et d’autre d’une coupure de bloc et absence d’allocation ou de libération sur les chemins audio instrumentés. Une minute cadencée avec deux traitements de hauteur, préécoute, effets et prise. |
| P1 · [console](scene-depart.png) | À 1366 × 768 et 720 × 450, les sept commandes vérifiées gardent leurs rectangles. Cent clics sur la piste du crossfader et cent événements de molette sans focus par taille laissent les niveaux inchangés. Recherche, retour au crossfader, départ de B, réarmement de A, zoom hors champ, Échap et comparaison d’un repère après le mix. Le parcours passe aussi à 125 % avec Canvas et à 150 % avec Shape en rendu logiciel. |
| P1 · [point de préécoute](scene-casque-compact.png) | Pour des sources à 44,1 et 48 kHz, transfert vers A et vers B à 15 s + 0,375 trame avec 24 000 trames moteur de délai. CUE et curseur reprennent exactement la trame choisie. Les signaux du master et du casque sont identiques bit à bit au témoin avec les deux PFL sélectionnés. Le banc contrôleur retarde aussi la lecture de la réponse de 500 ms. Essais distincts sur WAV, MP3 et FLAC, voisinage du point, frontières et fin de fichier. |
| P1 · données | Occurrences 50 et 51, version commune et version concert, fichier déplacé, révision obsolète, brouillon modifié, conflit par champ, déplacement d’ancre, jetons de restauration en double et boucle musicale devenue trop longue. Une annulation reçue après adoption signale la platine déjà chargée. |

### Mesures et portée

[Relevés locaux compressés](proofs/scene-mix.json.gz) · Centiles au rang supérieur sur les observations groupées. Les mesures de la boucle Qt utilisent le binaire de développement avec la fonctionnalité `ui-test`. Les mesures du contrôleur, de SQLite, du premier signal et du rappel utilisent le profil optimisé. Les deux séries mesurent des parties différentes du trajet.

**Recherche et retour visuel** · 1366 × 768, Canvas, A, B et préécoute en lecture. Le banc ouvre 50 000 titres fictifs et deux exercices. Avant mesure, il vérifie le passage 50 → 51 → 50 et injecte une clé de sélection obsolète. Il alterne cinq passages par variante sur le même binaire. Chaque passage comporte quinze recherches validées par ↓ et quinze laissées au temporisateur. Chaque recherche d’artiste renvoie 100 lignes, dont 50 sur la première page. Le dernier événement de saisie fournit le point de départ automatique. La validation explicite est chronométrée depuis ↓. Le clic PFL B intervient à la validation ou 115 ms après la saisie. Les deux chronomètres s’arrêtent séparément au `frameSwapped` qui présente la bonne ligne ou la nouvelle sélection PFL. La préécoute reste active.

| Variante | Validation, p95 | Automatique, p95 | Recherches automatiques > 200 ms | PFL, p95 |
|---|---:|---:|---:|---:|
| Liste détaillée masquée mais alimentée, délai 115 ms | 98,246 ms | 238,718 ms | 21/75 | 38,503 ms |
| Liste détachée, délai 115 ms | 74,503 ms | 190,652 ms | 2/75 | 41,588 ms |
| **Scène retenue, liste détachée, délai 80 ms** | **80,874 ms** | **158,077 ms** | **0/75** | **38,468 ms** |

En Scène, la médiane automatique vaut 138,971 ms, le p99 et le maximum 160,413 ms. Maximum de 88,451 ms sur validation explicite et de 43,282 ms sur les 150 clics PFL. L’ajustement du délai vise la recherche automatique. Le délai des autres vues reste à 115 ms. L’affichage central utilise toujours les mêmes données et la même sélection que la bibliothèque. La référence est une variante du même binaire avec la même page Rust réutilisée. Les délais de ces trois variantes ne représentent donc pas une comparaison entre deux versions publiées.

**Charge combinée** · La sonde enrichie pour cet essai a pour SHA-256 `8f3cb39a2bda001abfff8d0b7e20cd1fac573645e0428b070d105be20947840b`. Cinq nouveaux passages en Scène, même catalogue et même alternance de recherches. Les deux platines en boucle tournent à 0,9375× et 1,125× avec verrou tonal demandé, égalisation, effets et lecteur de préparation. Chaque passage enregistre le master, lance l’import de douze WAV d’impulsions et effectue cinq glissements protégés sur l’onde de A pendant les recherches. Les trames de la vue confirment le retour direct pendant le geste et la reprise des deux traitements à la fin de chaque passage.

| Retour à l’image Qt | Nombre | Médiane | p95 | p99 | Maximum | Au-delà de la cible |
|---|---:|---:|---:|---:|---:|---:|
| Validation explicite | 75 | 57,348 ms | 73,714 ms | 92,278 ms | 92,278 ms | 0 au-delà de 100 ms |
| Automatique | 75 | 138,709 ms | 148,348 ms | 172,968 ms | 172,968 ms | 0 au-delà de 200 ms |
| PFL B | 150 | 25,727 ms | 40,842 ms | 42,877 ms | 47,266 ms | 0 au-delà de 50 ms |

Le verrou tonal est effectivement actif sur les deux platines au début de 125 recherches sur 150. L’import est en cours au début de 20 recherches, dont 15 avec les deux traitements actifs. Ces charges varient en cours de passage. Aucune rupture PCM signalée par la vue pendant les mesures. Les cinq prises totalisent 930 816 trames. Le banc vérifie l’en-tête, la taille et la frontière de bloc de chaque prise, calcule son empreinte et contrôle la présence d’un signal fini sur une seconde au centre. Il libère son répertoire temporaire après chaque passage. Cet essai court et la minute cadencée complètent la comparaison précédente.

**Projection Rust** · Même instantané logique, 50 lignes visibles, 1 024 titres dans la file et compteur de 50 000 titres. Six passages alternés par méthode, premier écarté, 500 observations par méthode. La suite compare aussi les valeurs JSON après réassemblage.

| Projection et sérialisation | Octets par vue | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Reconstruction à chaque vue | 24 206 | 345,586 µs | 496,912 µs | 541,480 µs | 581,480 µs |
| Page réutilisée | 3 692 | 51,460 µs | 82,406 µs | 88,166 µs | 104,737 µs |

Une page de 20 504 octets est transmise à part à chaque révision. La mesure exclut le temps de rendu et de recherche. Pour le catalogue seul, 25 recherches chaudes sur 50 000 lignes donnent 10,922 ms au p95. Cinq WAV préindexés, lus dans les deux ordres sur cinq passages après amorçage, atteignent la première crête master observée en 11,087 ms au p95, maximum 13,037 ms.

**Rappel audio** · Cinq passages par profil, 44,1 et 48 kHz, blocs de 64, 128, 256 et 512 trames, trois lecteurs, effets, prise et quatre tampons virtuels. 13 510 blocs mesurés après amorçage, aucun dépassement. Le p99 le plus élevé atteint 3,35 % du budget et le p99,9 le plus élevé 9,79 %. À 48 kHz / 128, 51,365 µs au p99 et 67,064 µs au p99,9. Ce banc utilise l’entrée du rappel avec des tampons en mémoire. La minute cadencée avec verrou tonal fait l’objet d’un test distinct.

**Mémoire** · Pour 30 ouvertures indépendantes de la fenêtre optimisée à 1366 × 768, pic de mémoire résidente médian de 143 224 Kio, p95 de 143 612 Kio et maximum de 143 640 Kio. Chaque processus commence avec trois descripteurs et termine avec cinq, dont deux `eventfd`. Sur un autre banc, un même contrôleur sans fenêtre effectue 30 chargements de WAV. Après chaque groupe de cinq, les six observations s’échelonnent de 22 916 à 25 312 Kio, de 10 à 12 descripteurs et de 11 à 12 fils d’exécution. Ces observations courtes incluent les variations d’activité des travailleurs et la fin du test.

### Reproduire le banc de scène

Rejouer les [contrôles généraux](#reproduire-les-contrôles-depuis-le-dépôt) puis, dans le même environnement, choisir un dossier neuf pour les mesures. Les commandes sont séquentielles pour éviter qu’un autre profil de compilation remplace le binaire pendant un parcours Qt.

```sh
out=$(mktemp -d) || exit 1
export XDG_RUNTIME_DIR="$out" GVDJ_WAVE_RENDERER=canvas
cargo build --locked --features ui-test
python3 -B tools/qualify.py search "$out/recherche.json.gz" --binary target/debug/genvirtual-dj --runs 5
python3 -B tools/qualify.py stress "$out/charge.json.gz" --binary target/debug/genvirtual-dj --runs 5
QT_SCALE_FACTOR=1.25 cargo test --locked --features ui-test --test native_ui live_search
GVDJ_WAVE_RENDERER=shape QT_SCALE_FACTOR=1.5 cargo test --locked --features ui-test --test native_ui live_search
cargo test --locked --release --lib benchmark_repeated_page -- --ignored --nocapture --test-threads=1
cargo test --locked --release --lib indexed_wav_to_first_master_sample -- --ignored --nocapture --test-threads=1
python3 -B tools/qualify.py reloads "$out/changements.json.gz"
cargo test --locked --release -p gv-media search_fifty_thousand_tracks -- --nocapture --test-threads=1
python3 -B tools/qualify.py callback "$out/rappel.json.gz"
tools/build-release.sh
python3 -B tools/qualify.py windows "$out/fenetres.json.gz" --binary target/release/genvirtual-dj --runs 30
tools/package-deb.sh --revision 2
/usr/bin/python3 -B tools/check-ubuntu.py --revision 2
```

**À vérifier avant qualification** · Le délai du son physique et la présentation par le moniteur restent à mesurer. Il reste à suivre la mémoire sur plusieurs heures, à vérifier le rendu accéléré, à répéter la transition avec des DJ et à exécuter le [protocole matériel](SCENE.md) sur Komplete, puis la séance Bureau avec casque USB. Les résultats ci-dessus concernent cette construction locale. Les rapports historiques suivants gardent leurs propres empreintes.

## Étude du mix en scène

**30 décembre 2026** · Sources examinées à `1fbe10d`, version applicative `1.0.0-rc.5`. Ubuntu 26.04.1 amd64, noyau 7.0.0-48-generic, Core i7-11800H, gouverneur `powersave`, Qt 6.10.2 hors écran avec rendu logiciel et ondes Canvas. Exercices synthétiques à 120 et 128 BPM, simulation 48 kHz / 128 trames. Les deux binaires locaux existaient avant l’étude. La sonde de développement `ui-test` a pour SHA-256 `5ca15c7503ea8513438c4465459e1ae2423fc5f9a2a51894f0fee5bbb973d331`. La mesure des fenêtres utilise le binaire optimisé de la révision Ubuntu 1 décrit ci-dessous.

**Retour visuel PFL B.** Cinq paires en ordre alterné, 30 appuis par passage. La sonde de `src/ui_probe.h` chronomètre l’envoi de P jusqu’à `frameSwapped` sur l’image où le bouton a changé. Les profils comparent deux cadences déjà présentes dans le programme, en millisecondes pour la publication Rust et le réveil QML. Les deux essais utilisent la même lecture simulée.

| Cadences Rust / QML | Appuis | Médiane | p95 | p99 | Maximum | Au-delà de 50 ms |
|---|---:|---:|---:|---:|---:|---:|
| Référence forcée 28 / 33 ms | 150 | 40,604 ms | 61,304 ms | 68,004 ms | 70,009 ms | 35 |
| Lecture 14 / 16 ms | 150 | 26,556 ms | 37,987 ms | 40,430 ms | 41,020 ms | 0 |

En lecture, le délai de l’appui à `beforeSynchronizing`, calculé appui par appui, vaut 36,295 ms au p95. La partie qui suit jusqu’à `frameSwapped` vaut 1,924 ms au p95. Il reste à isoler l’attente, le contrôle, la copie de la vue et les liaisons QML. Pendant le scénario de gel de Qt de deux secondes, A avance à chacun des dix passages. Le relevé inclut l’attente après le dégel. Ces données ne mesurent ni la latence du moniteur physique ni celle du son.

**Fenêtres.** Pour 30 processus indépendants avec capture à 1366 × 768, pic de mémoire résidente médian de 140 100 Kio, p95 de 140 540 Kio et maximum de 140 560 Kio. Les descripteurs passent de 3 à 5 dans chaque processus, dont deux `eventfd` à la fin. Il reste à vérifier le plateau dans une session prolongée. La durée du processus inclut l’attente volontaire de capture.

Pour refaire les mesures depuis la racine du dépôt avec le SDK configuré et les deux profils compilés, utiliser des sorties neuves dans un répertoire privé.

```sh
cargo build --locked --features ui-test -p genvirtual-dj
cargo build --release --locked -p genvirtual-dj
out=$(mktemp -d) || exit 1
export XDG_RUNTIME_DIR="$out" QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software
export QML_DISABLE_DISK_CACHE=1 GVDJ_WAVE_RENDERER=canvas
python3 -B tools/qualify.py feedback "$out/pfl.json.gz" --binary target/debug/genvirtual-dj --runs 5
python3 -B tools/qualify.py windows "$out/windows.json.gz" --binary target/release/genvirtual-dj --runs 30
```

**Portée.** La console Qt existante a aussi été capturée en 720 × 450, 1024 × 600, 1366 × 768 et 1920 × 1080. La maquette indépendante a été testée dans Firefox hors écran aux quatre tailles et en 390 × 800 pour la revue. Les sept états gardent les commandes principales aux mêmes coordonnées à taille constante. Le rendu Qt livré depuis cette étude est documenté dans les [nouveaux essais](#console-de-scène). Les essais avec des DJ, le rendu accéléré et les mesures sur sorties réelles restent à réaliser.

## Installation et premier mix · révision Ubuntu 1

**30 décembre 2026 · Ubuntu 26.04.1 LTS amd64.** Le paquet local `1.0.0~rc.5-1` utilise le binaire Rust 1.99.0, CXX-Qt 0.10.0 et Qt 6.10.2. Son numéro applicatif reste `1.0.0-rc.5`. Le SHA-256 du binaire optimisé est `f62852fa12e95b67d3391bfbefe2c12a5297993f06529e17ed2c69f1a1ee998f`. Les rapports des constructions précédentes restent associés à leurs propres binaires.

| Parcours | Résultat observé |
|---|---|
| [Premier lancement](premier-mix.png) | Les trois parcours Qt hors écran contrôlent aussi le nom de l’application, son identifiant de bureau et le rendu de l’icône dans Qt. La capture du profil vide utilise 1366 × 768 et le rendu logiciel. |
| Bureau Ubuntu | Validation du fichier desktop et d’AppStream sans réseau. Sur le paquet extrait dans un profil temporaire, GIO retrouve le lanceur et ses deux actions. GTK résout l’icône du paquet dans le thème hicolor. librsvg la rend à 32, 64 et 128 pixels. Le binaire extrait produit une capture hors écran avec les bibliothèques système. |
| APT et distribution | La simulation APT sur ce poste propose un ajout, aucune suppression et aucune mise à niveau. Le contrôle local compare le binaire, les guides et les sources entre le dépôt, le paquet et les archives. |
| Reconstruction locale | La date de la ressource `qmldir` et l’ordre des bibliothèques Qt modifiaient l’empreinte du binaire. Après correction, trois recompilations successives sur ce poste ont produit des binaires identiques octet par octet. La construction du paquet est contrôlée deux fois sur les mêmes sources. |
| Non-régression | 184 tests du workspace réussis avec les essais complémentaires hors serveur PipeWire privé. Les cinq tests Python du banc, le formatage, Clippy strict et qmllint passent. Le diagnostic direct identifie PipeWire-JACK et confirme que les sorties restent désarmées. |

Pour reproduire, suivre [la construction et les vérifications du paquet](INSTALLATION.md#paquet-ubuntu-et-archives), puis lancer `apt-get --simulate install ./dist/genvirtual-dj_1.0.0~rc.5-1_amd64.deb` à la racine du dépôt. Les vérifications locales laissent les paquets et les favoris du poste inchangés.

**Essai restant sur GNOME et Wayland.** Installer le paquet, chercher GenVirtual DJ, épingler l’icône et lancer depuis le dock. Vérifier qu’une seule icône regroupe les fenêtres, que le favori reste après fermeture et qu’il rouvre la bibliothèque. Tester les deux actions du clic droit. Vérifier ensuite une mise à niveau et le retrait sur un profil d’essai en contrôlant la conservation de la bibliothèque. Ces étapes complètent les [essais sur le portable](#prochaines-vérifications-sur-le-portable).

## Développement après la rc.5 · gestes et synchronisation

**30 décembre 2026.** Les 184 tests exécutés du workspace ont réussi, dont trois parcours Qt, 39 tests du moteur et 37 tests de transport. Les cinq contrôles Python du banc de scène ont réussi. L’épreuve PipeWire privée est séparée. Le système a refusé la création de son socket local avant tout démarrage du serveur. Aucun périphérique physique n’a été utilisé pour cette série.

Portable ASUS TUF Gaming F15, Core i7-11800H, Ubuntu 26.04.1, Linux 7.0.0-48, Rust 1.99.0, CXX-Qt 0.10.0 et Qt 6.10.2. Les deux exercices à 120 et 128 BPM sont lus par le pilote simulé à 48 kHz, par blocs de 128 trames. La sonde Qt utilise le rendu logiciel hors écran et de vrais événements souris et clavier.

| Vérification | Résultat |
|---|---|
| [Glissement](glissement.png) | Déplacements sur A et B, maintien en pause, Maj au dixième, Ctrl sur la grille, clic simple, deux butées, annulation et reprise du scratch en lecture. La correction sur la voie protégée reste dans la limite de 12 % et revient au tempo nominal. |
| [Départ](depart-mesure.png) | Position hors temps conservée, vitesse de B à 0,9375, calage dans les deux sens, marqueur sur la référence, décompte et annulation. Maj+Entrée ne réactive pas le bouton Lecture focalisé. Le contrôle compare les positions à la trame d’exécution, avec une tolérance de 0,01 trame source sur les trajets simulés à tempo constant. |
| Ordonnancement | Franchissement d’ancre, boucles fractionnaires, sortie exclusive, pression sur la file, arrêt, choix d’une autre référence, refus pendant CUE et invalidation d’une grille. Le test d’admission et de départ vérifie aussi l’absence d’allocation et de libération sur le fil audio. |
| Présentation | Le parcours de glissement passe aussi avec Canvas à 125 % et Shape à 150 % sur le moteur logiciel. Le binaire optimisé produit les captures à 720 × 450 et 1366 × 768 et le binaire de développement à 1100 × 700 avec les bibliothèques Qt du système. |

La [suite de contrôles](#reproduire-les-contrôles-depuis-le-dépôt) comprend le nouveau parcours. Pour le rejouer seul, utiliser `cargo test --locked --features ui-test --test native_ui waveform_drag_sync_and_scheduled_launch -- --exact`. Les variantes ajoutent `GVDJ_WAVE_RENDERER=canvas QT_SCALE_FACTOR=1.25` ou `GVDJ_WAVE_RENDERER=shape QT_SCALE_FACTOR=1.5` devant la commande. Formatage, Clippy strict, qmllint et vérification des sources réussis.

Le binaire de cette étape conserve le numéro Cargo de la rc.5. Son SHA-256 est `eafea3c2ef6748d1d3bd9ad7220b1b3cfd86f0154c6735c7565a5832723c7848`. Les archives et mesures de distribution suivantes concernent la construction antérieure. Il reste à écouter le geste et la correction progressive sur la carte, à mesurer la latence avec le retour physique et à vérifier le rendu accéléré sur le portable.

## Construction de référence 1.0.0-rc.5

**30 décembre 2026 · candidate Ubuntu 26.04 amd64.** 167 tests Rust réussis, cinq tests du banc de scène réussis. Une épreuve PipeWire isolée reste bloquée. La qualification physique, musicale et graphique sur le portable est en attente. Le [rapport de cette construction](proofs/integration-rc5.json) contient les noms des tests, les empreintes des rendus de référence et celle du binaire optimisé.

## Périmètre et méthode

Ubuntu 26.04.1 LTS, Linux 7.0.0-48-generic, Core i7-11800H, 30,6 Gio de mémoire visible, volume ext4. Profil de plateforme `performance`, gouverneur `powersave`. Rust stable 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, FFmpeg 8.0.1 et Rubber Band 4.0.0. Rendu Qt Quick logiciel hors écran et profils de test temporaires. Pas d’accès au GPU ou aux périphériques audio du bureau dans cet environnement.

La série identifie la construction par son empreinte avant le premier commit public. Le programme de bureau a pour SHA-256 `e2ddab0e5e5f1db354eff50b7cd97919390aa6071c7a93c0aace1290f369b75e`. La comparaison avec la [candidate précédente](VALIDATION-1.0.0-rc.4.md) conserve les essais et les séries de chronométrage propres à chaque version. Les anciens rapports mentionnent aussi les contrats du dossier de conception. Les cinq contrôles de ces contrats ont été rejoués séparément lors de l’intégration. Ils ne sont pas requis pour compiler ou tester le dépôt public.

| Scénario | Résultat et limites |
|---|---|
| Licence et version | Le texte renvoyé par `--license` contient la version, l’avis GPL-3.0-or-later et le fichier de licence complet. Le test du programme hors interface vérifie aussi l’absence de création de données. Le parcours **F1 → Licence** vérifie le texte et le défilement jusqu’en bas dans une fenêtre de 720 × 450. |
| Console Qt | Deux parcours natifs hors écran réussis. Navigation au clavier, gestes de fenêtre, gel de deux secondes, contrôles PFL, préécoute, listes et édition. Les [sorties simulées](bureau.png) et [l’état de perte du casque](perte-casque.png) restent des illustrations. |
| Moteur et enregistrement | Rendu de 384 000 trames à 48 kHz, A seule au master et B seule au casque, lancement à la trame 24 000 pour une demande à 23 940. Aucun manque PCM. Les WAV et le rapport correspondent octet par octet aux références. La minute cadencée avec deux verrous tonals, préécoute, effets et prise passe également. |
| Audio simulé | Un pilote C de substitution vérifie les destinations, le passage de la simulation à la stéréo, la reprise des platines en lecture et les quatre confirmations de Bureau. Une perte du casque préserve le master. La perte du master désarme les sorties. |
| Formats et données | Contrôles sur signaux synthétiques WAV, MP3 et FLAC, recherches et boucles sur fichiers longs, reprise après interruption, refus d’un export périmé et validation du corpus. Les épreuves numériques du [verrou tonal](PITCH.md) passent. |
| Construction | Formatage Rust, Clippy strict sur toutes les cibles et fonctionnalités, contrôle QML, validation du lanceur et d’AppStream, notices des 82 dépendances Cargo du bureau. CXX-Qt signale encore la détection de l’éditeur de liens en développement. La construction et le démarrage réussissent. |

Le [banc de rappel optimisé](proofs/cb-rc5.json.gz) passe cinq fois sur huit couples de fréquence et de taille de bloc en alternant l’ordre. Le rappel traite trois lecteurs et une prise sur des tampons en mémoire. Sur **13 510 blocs**, aucun dépassement. Le pire p99 atteint 3,215 % du budget et le pire p99,9 atteint 4,268 %. À 48 kHz et 128 trames, la médiane vaut 28,431 µs, le p95 39,360 µs, le p99 50,176 µs, le p99,9 71,566 µs et le maximum 72,838 µs. La latence jusqu’aux convertisseurs et les xruns du pilote exigent une mesure distincte.

## Vérification de la copie autonome

Une copie temporaire des seuls fichiers destinés à Git a été contrôlée en dehors du dossier de conception, avec le SDK et le cache Cargo locaux. Les tests courants passent avec Qt hors écran (155 tests), puis sans Qt (153 tests). Les quatre essais FFmpeg supplémentaires passent aussi. Ces passages recouvrent des tests de la suite complète. Ils ne s’ajoutent pas aux 167 résultats. Les commandes du workflow ont été contrôlées localement. L’exécution sur une machine hébergée par GitHub reste à observer après la mise en ligne.

## Limites du poste isolé

La Komplete Audio 6 MK2 et le Logitech PRO X apparaissent dans le relevé ALSA du poste. La commande `--audio-info` identifie PipeWire-JACK mais indique une session inaccessible et une erreur pilote 17. La création du socket du serveur PipeWire de test est refusée par l’environnement (`bind(AF_UNIX)`, EPERM). Son scénario Rust `isolated_pipewire` est le seul test exclu de la suite complète ci-dessous. Relancer le script séparément hors isolement. Aucun essai analogique ni aucune installation système ne sont comptés comme réussis.

## Prochaines vérifications sur le portable

1. Rejouer le test PipeWire privé depuis les sources, puis comparer le lancement direct, le double-clic et le lanceur de la session Ubuntu. Contrôler le nom de la sortie, le volume, **Écouter** avant et pendant la lecture, les deux appareils séparément et la perte d’une route. Confirmer l’absence de reprise spontanée.
2. En **Bureau**, sélectionner les enceintes sur Komplete 1–2 et la préécoute sur Logitech PRO X USB. Vérifier les quatre côtés à faible niveau, puis armer. Crossfader sur A, deux platines en lecture, PFL de B seul et mélange côté Cue. Attendre A sur les enceintes et B au casque. Vérifier la substitution temporaire du PFL par le lecteur de préparation. Réaliser [la séance séparée de 60 minutes](SCENE.md#séance-bureau-avec-deux-périphériques-usb), avec mesures de décalage entre les deux appareils. Débrancher le casque après le test chronométré.
3. Évaluer le [corpus annoté](SCENE.md#analyse-sur-des-morceaux-annotés) d’au moins huit titres réguliers et huit à tempo variable. Inclure WAV, MP3 et FLAC dans chaque groupe. Comparer les erreurs, les cas incertains et les écoutes du verrou tonal des deux platines sur la plage de −25 % à +25 %. Aucun corpus musical annoté n’a été fourni ici.
4. Sur GNOME et Wayland, essayer l’installation locale, la mise à niveau et la désinstallation avec données conservées. Vérifier le lanceur, le regroupement des fenêtres dans le dock, le GPU, les changements d’écran et d’échelle, le glissement, le redimensionnement, le plein écran, la navigation et la lecture par Orca.

## Essai physique sur la Komplete

Ce parcours reste à exécuter sur le portable Ubuntu. Noter le modèle, le serveur, la fréquence et le quantum effectifs, le profil d’alimentation, les entrées, les sorties et les gains choisis. Voir le [guide de scène](SCENE.md) pour les commandes, les essais d’endurance et le corpus annoté.

1. Démarrer avec `genvirtual-dj --diagnostic`. Commencer à 48 kHz et 128 trames, niveaux au minimum. Choisir le profil Komplete et quatre sorties discrètes du même appareil. Casque intégré sur 1–2, commande INPUT/HOST côté HOST. Façade sur 3–4 avec volume en aval.
2. Tester les quatre canaux individuellement. Augmenter progressivement le niveau externe nécessaire au contrôle. Cliquer sur **Entendu ici** après avoir reconnu le bon côté et le bon bus. Une discordance impose de corriger les ports. Armer après les quatre confirmations.
3. Avec le crossfader vers A, lancer A et B. Sélectionner uniquement le PFL de B et placer le mélange vers Cue. Attendre A seule en façade, B seule au casque. Démarrer la préparation d’un autre titre. Vérifier la substitution au casque, le mélange Cue/Master, le retour au PFL à l’arrêt et la continuité de la façade. Contrôler une prise master. Réduire les niveaux, arrêter les lecteurs, terminer la prise et désarmer.
4. Couper la diffusion des enceintes, l’écoute directe et tout renvoi des entrées vers les sorties. Utiliser uniquement des sorties et entrées **ligne** de la même interface. Relier les sorties ligne 1–2 à deux entrées ligne distinctes. Dans **Mesure par câble**, sélectionner la paire 1–2 et les entrées gauche et droite, puis **Mesurer**. Attendre le résultat. Refaire le test sur les sorties 3–4 avec les mêmes entrées et gains. Les entrées servent uniquement à l’analyse. Enregistrer un **Rapport** avant de quitter la configuration.
5. Contrôler les cinq délais aller-retour par canal et au moins 60 dB de séparation. Sur cinq valeurs, le p99 est le maximum observé. Une saturation, une détection manquante, du bruit excessif, une confusion des côtés ou un xrun rendent le test non concluant. La latence entre le geste et la sortie analogique demande une acquisition externe distincte.
6. Retirer les retours, rétablir les enceintes à niveau réduit, retester chaque sortie et confirmer à nouveau. Vérifier la perte de la route casque, la disparition de la façade et la nécessité d’une reprise explicite. Le débranchement mécanique du casque peut être invisible à JACK.
7. Répéter à 44,1 et 48 kHz pour 64, 128, 256 et 512 trames selon les capacités du serveur. À 48 kHz et 128 trames, tenir 60 minutes puis 4 heures réelles avec EQ, inserts, deux verrous, préécoute, import et prise. Exiger zéro nouveau xrun, aucune perte PCM ou d’écriture et aucun repli tonal involontaire. Consigner chaque dépassement.

**Décision en attente.** Le passage à 1.0.0 stable dépend de ces essais, de la séance Bureau, du corpus musical annoté, de l’écoute des deux platines et du parcours installé sur GNOME et Wayland, avec GPU, Orca, mise à niveau et désinstallation. Les contrôleurs MIDI disponibles seront qualifiés individuellement ensuite.

## Reproduire les contrôles depuis le dépôt

Partir du dossier contenant `Cargo.toml`, avec les dépendances décrites dans le [guide de compilation](INSTALLATION.md#construire). Les tests du pilote de substitution utilisent un compilateur C. Chaque relevé est écrit dans un nouveau dossier temporaire.

```sh
python3 -B tools/check-project.py
python3 -B tools/test_stage.py
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
mesures=$(mktemp -d)
GVDJ_UI_PROOFS="$mesures" cargo test --locked --workspace --features ui-test -- \
  --include-ignored --skip control::audio::tests::isolated_pipewire --test-threads=1
qt_lint=$(command -v qmllint || printf '%s' /usr/lib/qt6/bin/qmllint)
"$qt_lint" -I target/cxxqt/qml_modules ui/*.qml
tools/build-release.sh
target/release/genvirtual-dj --license
target/release/genvirtual-dj --audio-info
python3 -B tools/qualify.py callback "$mesures/callback.json.gz"
```

L’épreuve suivante utilise son propre serveur et deux destinations virtuelles. Elle nécessite le droit de créer un socket local. Elle ne valide pas les appareils USB.

```sh
python3 -B tools/pipewire-smoke.py --binary target/release/genvirtual-dj
```

## Vérifier la distribution

Le [guide du paquet Ubuntu](INSTALLATION.md#paquet-ubuntu-et-archives) décrit la construction et le contrôle d’une recompilation locale. Le ZIP de diagnostic fournit les entrées d’impulsions et les deux rendus de référence. Depuis le dossier décompressé, exécuter `genvirtual-dj simulate --case inputs/cas.json --out nouvel-essai` et comparer les WAV et `report.json`. Le scénario numérique utilise l’ordre générique des paires.

Pour la distribution de référence, rapprocher le paquet, les sources et le ZIP avec le programme mesuré. Les commandes suivantes vérifient les trois fichiers puis leur manifeste commun. Une autre compilation peut produire des octets différents. Conserver alors le contrôle `--local-build` et ne pas réutiliser les mesures d’un autre binaire.

```sh
python3 -B tools/check-release.py
(cd dist && sha256sum --check SHA256SUMS-1.0.0-rc.5)
```

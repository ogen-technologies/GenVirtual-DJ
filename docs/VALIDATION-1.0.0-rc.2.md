# GenVirtual DJ 1.0.0-rc.2 · validation

**30 décembre 2026 · candidate privée pour Ubuntu amd64.** La révision porte sur l’interface et la séparation des annulations. La suite intégrale passe avec **151 tests, aucun échec et aucune exclusion**. Les cinq tests des contrats indépendants et les quatre tests Python du banc passent également. Les [résultats structurés](proofs/integration-rc2.json) identifient chaque test et les empreintes des fichiers. Les chronométrages du moteur, des codecs et de la bibliothèque de la [première candidate](VALIDATION-1.0.0-rc.1.md) restent disponibles comme référence.

## Révision graphique du paquet Ubuntu

La révision Debian 2 du 30 décembre 2026 actualise le logo. Son exécutable optimisé porte l’empreinte SHA-256 `7759f42903ebe5cdfabe23a5008055a3670827eb6cc0124c9dcacba12f7440a7`. Le logiciel garde la version 1.0.0-rc.2. Les séries de mesures et les captures de référence de la construction initiale restent distinctes de ce contrôle graphique.

Les deux parcours de `cargo test --locked --features ui-test --test native_ui -- --test-threads=1` passent sous Qt 6.10.2 en rendu logiciel. Le contrôle de fenêtre vérifie le chargement de l’icône Qt, la sélection du SVG selon la largeur et le double-clic sur le logo. Le parcours de premier mix passe aussi à 125 % et à 150 %. Les cinq SVG ont été lus par librsvg et rendus par Qt. L’icône a été inspectée de 16 à 128 pixels sur fond clair et sombre. Clippy strict et qmllint passent. Le dock GNOME réel reste à vérifier.

Pour reproduire ce paquet, exécuter `tools/build-release.sh` puis `tools/package-deb.sh --revision 2` depuis `app/`. Voir [la planche](identite.png) et [le rendu de la fenêtre](console-identite.png).

## Poste et méthode de la construction initiale

Ubuntu 26.04.1 LTS, Linux 7.0.0-48-generic, Core i7-11800H, profil de plateforme `performance`, gouverneur `powersave`. Rust 1.99.0 stable en édition 2024, CXX-Qt 0.10.0, Qt 6.10.2 et FFmpeg 8.0.1. La plateforme Qt `offscreen` utilise le rendu logiciel avec des profils temporaires isolés. Le transport est simulé. Le poste isolé n’expose ni `/dev/dri` ni `/dev/snd`. Aucun essai analogique ou sur le bureau du musicien n’a été réalisé.

L’exécutable de bureau optimisé a pour empreinte SHA-256 `13c26800e26c10a87656e660c4cfeffd6bfd5dc9bdfc16edd5556b18b2325d05`. Le contrôle statique couvre les 28 fichiers QML. Le formatage Rust et Clippy strict sur le workspace avec toutes les fonctionnalités passent. Le constructeur CXX-Qt émet un avertissement de détection de l’éditeur de liens. Les profils de test et de bureau se lient et démarrent.

## Parcours vérifiés

| Scénario | Constat |
|---|---|
| Première ouverture | Bibliothèque vide, import disponible, menu F10 parcouru au clavier, refus du remplacement avec Entrée puis chargement volontaire des deux exercices. [Démarrage](demarrage-rc2.png) et [menu](menu-rc2.png). |
| Fenêtre | Drapeau sans décoration système, huit prises de redimensionnement en mode normal. Ordre, dimensions et absence de chevauchement des commandes vérifiés aux largeurs 720, 880, 1 000, 1 080, 1 100, 1 190, 1 340, 1 366 et 1 510. Double-clic sur le logo, maximisation, plein écran, retour maximisé, réduction et restauration exercés. |
| Affichage | Relecture des captures de 720 × 450 à 1 920 × 1 080 au cours de l’intégration. La sonde de premier mix passe aussi à 125 % et 150 % sur un écran virtuel de 2 560 × 1 440. Capture de 1 366 × 768 logiques en 1 708 × 960 et 2 049 × 1 152 pixels respectivement. |
| Saisie et sécurité | F2 sur le volume A, refus de 102 %, annulation sans changement, puis validation à 43,5 %. [Dialogue de saisie](saisie-rc2.png). Vitesse de B à −6,25 %, zoom avec Page précédente et Page suivante. La fermeture annulée pendant la lecture laisse A active. L’arrêt général fonctionne dans un champ et sous un dialogue. |
| Mix et préparation | [Mix](console-rc2.png), gel de Qt pendant deux secondes, PFL, préécoute indépendante, tags, annulation et rétablissement, playlist, réglage scratch et deux profils clavier. Contrôle du tracé [Shapes](ondes-shape.png) et Canvas avec le moteur logiciel. [Fiche](preparation-rc.png), [ancres à 720 px](ancres-rc.png), [routage](diagnostic-rc.png), [MIDI](midi-compact.png) et [analyse](suivi-compact.png). |
| Indexation | Les tests du contrôleur annulent le chargement d’une platine pendant l’indexation d’un WAV. Le titre reste disponible. Un second import simultané est refusé. Un ancien identifiant ne peut arrêter l’import suivant. Les tests de données couvrent les doublons, les fichiers absents et la confirmation M3U8. |
| Rendu de référence | Les deux WAV et le rapport correspondent octet par octet aux références. Sur 384 000 trames à 48 kHz, A seule en façade, B seule au casque, aucun manque PCM, départ B à 24 000 pour une demande à 23 940. Le profil de scène Komplete applique sa permutation physique séparément. |

## Temps de réponse graphique

Les [cinq paires de passages](proofs/feedback-rc2.json.gz) alternent la cadence de référence et celle de lecture. Un premier lot interrompu avant l’écriture du rapport a été écarté. La série complète a été reprise en trois lots de deux, deux et une paires sur le même exécutable. Les percentiles regroupent tous les relevés bruts. Le banc mesure la durée entre l’envoi de la touche de préécoute PFL et la permutation de l’image synchronisée avec l’état confirmé du bouton. Les mesures sont en millisecondes.

| Cadence interne | Appuis | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Référence 28/33 ms | 150 | 45,458 | 63,975 | 69,634 | 70,054 |
| Lecture 14/16 ms | 150 | 26,586 | 37,456 | 40,794 | 41,951 |

La cible de 50 ms au p95 est tenue en lecture. L’intervalle entre synchronisation et permutation de l’image atteint 1,570 ms au p95. Pendant les dix gels Qt de deux secondes, A avance de 111 360 à 113 280 trames entre les relevés encadrant le gel. L’affichage sur la dalle et les convertisseurs audio restent à mesurer.

Les [30 processus de bureau](proofs/windows-rc2.json.gz) ont ouvert, capturé et fermé la console à 1 366 × 768. Pic RSS médian de 138 408 Kio et maximum de 141 952 Kio. Médianes de 3 descripteurs initiaux et 5 en fin de parcours, dont 2 eventfd. La médiane de 1 665 ms inclut l’attente imposée de 1 200 ms et l’écriture du PNG. Le pic médian augmente de 7,6 Mio par rapport à la première candidate (130 604 Kio). Les deux séries ont été réalisées à des moments différents, sous une charge de poste variable. La croissance mémoire d’une seule session longue demande un essai distinct.

## Contrôle du bureau restant

Sur GNOME, vérifier le glissement depuis le logo, l’accrochage aux bords, le redimensionnement par les huit zones, le changement d’écran et d’échelle, la sortie du plein écran depuis Préparation et le retour du focus après un sélecteur de fichiers natif. Vérifier la lisibilité et l’ordre de lecture avec Orca. Répéter avec le GPU du portable. Contrôler le lanceur, le dock, la mise à niveau et la désinstallation sur un poste de test.

## Essai physique sur la Komplete

Ce parcours reste à exécuter sur le portable Ubuntu. Noter le modèle, le serveur, la fréquence et le quantum effectifs, le profil d’alimentation, les entrées, les sorties et les gains choisis. Voir le [guide de scène](SCENE.md) pour les commandes, les essais d’endurance et le corpus annoté.

1. Démarrer avec `pw-jack genvirtual-dj --diagnostic`. Commencer à 48 kHz et 128 trames, niveaux au minimum. Choisir le profil Komplete et quatre sorties discrètes du même appareil. Casque intégré sur 1–2, commande INPUT/HOST côté HOST. Façade sur 3–4 avec volume en aval.
2. Tester les quatre canaux individuellement. Augmenter progressivement le niveau externe nécessaire au contrôle. Cliquer sur **Entendu ici** après avoir reconnu le bon côté et le bon bus. Une discordance impose de corriger les ports. Armer après les quatre confirmations.
3. Avec le crossfader vers A, lancer A et B. Sélectionner uniquement le PFL de B et placer le mélange vers Cue. Attendre A seule en façade, B seule au casque. Démarrer la préparation d’un autre titre. Vérifier la substitution au casque, le mélange Cue/Master, le retour au PFL à l’arrêt et la continuité de la façade. Contrôler une prise master. Réduire les niveaux, arrêter les lecteurs, terminer la prise et désarmer.
4. Couper la diffusion des enceintes, l’écoute directe et tout renvoi des entrées vers les sorties. Utiliser uniquement des sorties et entrées **ligne** de la même interface. Relier les sorties ligne 1–2 à deux entrées ligne distinctes. Dans **Mesure par câble**, sélectionner la paire 1–2 et les entrées gauche et droite, puis **Mesurer**. Attendre le résultat. Refaire le test sur les sorties 3–4 avec les mêmes entrées et gains. Les entrées servent uniquement à l’analyse. Enregistrer un **Rapport** avant de quitter la configuration.
5. Contrôler les cinq délais aller-retour par canal et au moins 60 dB de séparation. Sur cinq valeurs, le p99 est le maximum observé. Une saturation, une détection manquante, du bruit excessif, une confusion des côtés ou un xrun rendent le test non concluant. La latence entre le geste et la sortie analogique demande une acquisition externe distincte.
6. Retirer les retours, rétablir les enceintes à niveau réduit, retester chaque sortie et confirmer à nouveau. Vérifier la perte de la route casque, la disparition de la façade et la nécessité d’une reprise explicite. Le débranchement mécanique du casque peut être invisible à JACK.
7. Répéter à 44,1 et 48 kHz pour 64, 128, 256 et 512 trames selon les capacités du serveur. À 48 kHz et 128 trames, tenir 60 minutes puis 4 heures réelles avec EQ, inserts, deux verrous, préécoute, import et prise. Exiger zéro nouveau xrun, aucune perte PCM ou d’écriture et aucun repli tonal involontaire. Consigner chaque dépassement.

**Décision en attente.** Le passage à 1.0.0 stable dépend de ces essais, du corpus musical annoté, de l’écoute des deux platines et du parcours installé sur GNOME et Wayland, avec GPU, Orca, mise à niveau et désinstallation. Les contrôleurs MIDI disponibles seront qualifiés individuellement ensuite. Une décision de licence reste requise avant publication.

## Reproduire les contrôles de cette révision

Depuis `app/` avec le SDK local. Le vérificateur de contrats nécessite le dossier complet du projet. Les autres contrôles partent du workspace autonome. Les résultats du banc sont créés dans un répertoire neuf.

```sh
python3 -B ../outils/verifier.py
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --features ui-test -- --include-ignored --test-threads=1
qmllint -I target/cxxqt/qml_modules ui/*.qml
python3 -B tools/test_stage.py
mesures=$(mktemp -d)
GVDJ_UI_PROOFS="$mesures" cargo test --locked --features ui-test --test native_ui -- --test-threads=1
python3 -B tools/qualify.py feedback "$mesures/qt.json.gz" --binary target/debug/genvirtual-dj
tools/build-release.sh
python3 -B tools/qualify.py windows "$mesures/fenetres.json.gz"
tools/package-deb.sh --check
tools/package-deb.sh
python3 -B tools/package-source.py
python3 -B tools/package-diagnostics.py
```

Le ZIP de diagnostic fournit les entrées d’impulsions et les deux rendus de référence. Depuis le dossier décompressé, exécuter `genvirtual-dj simulate --case inputs/cas.json --out nouvel-essai` et comparer les WAV et `report.json`. Le scénario numérique utilise l’ordre générique des paires.

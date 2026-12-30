# GenVirtual DJ 1.0.0-rc.4 · validation

**30 décembre 2026 · candidate privée Ubuntu amd64.** 166 tests du workspace réussis, cinq contrôles des contrats et cinq tests du banc de scène réussis. Une épreuve d’intégration PipeWire reste bloquée dans cet environnement. La qualification physique, musicale et graphique sur le portable reste ouverte. Le [rapport local](proofs/integration-rc4.json) recense les tests et les empreintes des rendus, du binaire et des séries de mesures.

## Pourquoi la démo pouvait rester muette

Les exercices démarraient en simulation. Le bouton Lecture faisait avancer les lecteurs et la détection inventoriait les ports sans les connecter au mix. Sur le poste examiné, le lancement direct pouvait aussi charger JACK natif et chercher un autre serveur que le lanceur Ubuntu. Enfin, la sélection de quatre voies exigeait auparavant un seul appareil, ce qui excluait le montage Komplete et Logitech.

Le lancement direct et le lanceur sélectionnent désormais PipeWire-JACK sur ce poste. Choisir **Écouter** pour envoyer le master seul vers la sortie Ubuntu affichée. Les platines en lecture reprennent leur position, le master démarre à 25 % au plus avec une montée de 250 ms. Sur une platine arrêtée, lancer la lecture avec **Alt+1** puis **Espace** pour A. Pour séparer la préécoute, arrêter les lecteurs, terminer la prise et déconnecter l’écoute rapide avant de configurer **Bureau**.

## Poste et méthode

Ubuntu 26.04.1 LTS, Linux 7.0.0-48-generic, Core i7-11800H, 30,6 Gio de mémoire visible, volume ext4. Profil de plateforme `performance`, gouverneur `powersave`. Rust stable 1.99.0, édition 2024, CXX-Qt 0.10.0, Qt 6.10.2, FFmpeg 8.0.1. Rendu Qt Quick logiciel hors écran et profils temporaires privés. Pas d’accès au GPU ou aux périphériques audio du bureau dans cet environnement. Le répertoire de travail ne comporte pas de révision Git. L’empreinte SHA-256 du programme de bureau est `2d7b93f7d386519ac85c98909961b95deb32ae62822d3935d81d566ebac08bbc`.

Les deux cartes USB figurent dans `/proc/asound/cards`. Le diagnostic `--audio-info` du binaire seul, avec l’environnement de bibliothèques neutralisé et sous `pw-jack`, indique dans les trois cas PipeWire-JACK, aucun armement, graphe inaccessible et erreur pilote 17. Le test séparé `tools/pipewire-smoke.py` s’arrête au contrôle du droit de créer son socket privé (`bind(AF_UNIX)`, EPERM). Son scénario Rust `isolated_pipewire` est le seul test exclu de la suite. Relancer ce script hors isolement avant le parcours matériel. La carte vue par Linux, un vumètre actif ou un bloc fourni au pilote ne prouvent pas que la sortie est audible.

## Parcours vérifiés

| Scénario | Résultat et limites |
|---|---|
| Détection et écoute | Ciblage du nœud par défaut actif et des deux ports ordonnés. Refus des ambigüités, d’une paire remplacée et des canaux surround. Arrêt pendant la connexion, choix d’un casque seul sans démarrage, reprise de A avec sa boucle et émission stéréo à gain réduit. Le test utilise un pilote C de substitution en processus séparé. |
| Bureau | Le même pilote impose quatre tests et confirmations avant armement. A alimente le master, B est sélectionnée en PFL. La perte du casque préserve la façade. La perte du master désarme. Le test numérique du profil Komplete vérifie indépendamment la permutation des sorties. |
| Interface | Les tests de fenêtre Qt vérifient les gestes, le clavier, les panneaux audio et les états de panne. Le parcours de premier mix passe à 100 %, 125 % et 150 % sur écran virtuel de 2 560 × 1 440. Les captures [écoute compacte](ecoute-compact.png), [sortie muette](sortie-muette.png), [Bureau](bureau.png) et [perte du casque](perte-casque.png) utilisent des périphériques fictifs. |
| Moteur et enregistrement | Rendu de 384 000 trames à 48 kHz, A seule au master et B seule au casque, lancement à la trame 24 000 pour une demande à 23 940. Aucun manque PCM. Les WAV et le rapport correspondent octet par octet aux références. La minute cadencée avec deux verrous tonals, préécoute, effets et prise passe également. |
| Formats et édition | Les tests WAV, MP3 et FLAC passent. Les tests des fichiers compressés comparent les boucles et les sauts éloignés au résultat d’un décodage linéaire. Les épreuves numériques du [verrou tonal](PITCH.md) passent. Le jugement des timbres et des attaques en continu reste à faire. |
| Récupération et analyse | Un titre absent reste rattaché à sa platine après deux sauvegardes et une interruption, puis peut être retrouvé. Un journal en échec bloque l’export périmé. Une comparaison d’analyse devient indisponible après changement de révision. Le contrôle du corpus refuse les copies identiques et impose les trois formats dans chaque groupe. |
| Outils | Formatage Rust, Clippy strict sur toutes les cibles et fonctionnalités, contrôle des 28 QML et vérificateur de contrats réussis. Le constructeur CXX-Qt signale encore la détection de l’éditeur de liens en développement. Les exécutables de test et de bureau sont liés et démarrent. |

## Temps de traitement et réaction visuelle

Le [banc de rappel optimisé](proofs/cb-rc4.json.gz) passe cinq fois sur huit couples de fréquence et de taille de bloc en alternant l’ordre. Le rappel traite trois lecteurs et une prise sur des tampons en mémoire. Sur **13 510 blocs**, aucun dépassement. Le pire p99 atteint 3,015 % du budget et le pire p99,9 atteint 4,273 %. À 48 kHz et 128 trames, la médiane vaut 28,336 µs, le p95 35,576 µs, le p99 44,536 µs, le p99,9 68,770 µs et le maximum 68,887 µs. La latence jusqu’aux convertisseurs et les xruns du pilote exigent une mesure distincte.

Les [30 ouvertures et fermetures](proofs/windows-rc4.json.gz) à 1 366 × 768 avec le binaire optimisé donnent un pic RSS médian de 138 920 Kio et maximal de 139 600 Kio. Les 30 processus comptent trois descripteurs initiaux et cinq à la fin, dont deux eventfd. La durée médiane de 1 718 ms inclut une attente imposée de 1 200 ms et la capture PNG. Cet essai ne mesure pas la croissance d’une session unique sur quatre heures.

Les [cinq paires de passages Qt](proofs/feedback-rc4.json.gz) en deux lots alternent les cadences de référence et de lecture. Chaque mesure part de l’envoi de la touche PFL et se termine à la permutation de l’image contenant l’état confirmé. Les temps sont exprimés en millisecondes. Le délai de la dalle reste inconnu.

| Cadence interne | Appuis | Médiane | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|---:|
| Référence 28/33 ms | 150 | 42,263 | 64,181 | 65,992 | 67,414 |
| Lecture 14/16 ms | 150 | 26,834 | 37,681 | 40,111 | 40,656 |

La cible de 50 ms au p95 est tenue en lecture. Le délai entre la synchronisation et la permutation de l’image atteint 2,305 ms au p95 en lecture. Pendant les dix gels Qt de deux secondes, le compteur de A a avancé de 111 488 à 114 944 trames entre les relevés encadrant le gel.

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

**Décision en attente.** Le passage à 1.0.0 stable dépend de ces essais, de la séance Bureau, du corpus musical annoté, de l’écoute des deux platines et du parcours installé sur GNOME et Wayland, avec GPU, Orca, mise à niveau et désinstallation. Les contrôleurs MIDI disponibles seront qualifiés individuellement ensuite. Une décision de licence reste requise avant publication.

## Reproduire les contrôles

Depuis `app/` avec le SDK local, un compilateur C pour le pilote de substitution, les dépendances décrites dans le guide de démarrage et le dossier complet pour les contrats. Le script PipeWire privé utilise son propre serveur et deux destinations virtuelles. Il nécessite le droit de créer un socket local. Il ne valide pas les appareils USB. Exécuter cette épreuve séparément sur le poste de test.

```sh
python3 -B ../outils/verifier.py
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
mesures=$(mktemp -d)
GVDJ_UI_PROOFS="$mesures" cargo test --locked --workspace --features ui-test -- \
  --include-ignored --skip control::audio::tests::isolated_pipewire --test-threads=1
for facteur in 1.25 1.5
do
  QT_SCALE_FACTOR="$facteur" cargo test --locked --features ui-test --test native_ui \
    frameless_window_and_first_mix -- --exact --test-threads=1
done
qmllint -I target/cxxqt/qml_modules ui/*.qml
python3 -B tools/test_stage.py
tools/build-release.sh
target/release/genvirtual-dj --audio-info
python3 -B tools/qualify.py callback "$mesures/callback.json.gz"
python3 -B tools/qualify.py windows "$mesures/fenetres.json.gz"
python3 -B tools/qualify.py feedback "$mesures/qt.json.gz" --binary target/debug/genvirtual-dj
python3 -B tools/pipewire-smoke.py --binary target/release/genvirtual-dj
```

La livraison de cette révision s’assemble localement avec les commandes suivantes. Le contrôle final exige les mêmes octets que le binaire mesuré. Une reconstruction différente demande une autre révision et son propre rapport de validation.

```sh
tools/package-deb.sh --check
tools/package-deb.sh
python3 -B tools/package-source.py
python3 -B tools/package-diagnostics.py
python3 -B tools/check-release.py
(cd dist && sha256sum --check SHA256SUMS-1.0.0-rc.4)
```

Le ZIP de diagnostic fournit les entrées d’impulsions et les deux rendus de référence. Depuis le dossier décompressé, exécuter `genvirtual-dj simulate --case inputs/cas.json --out nouvel-essai` et comparer les WAV et `report.json`. Le scénario numérique utilise l’ordre générique des paires. Les [résultats de la candidate précédente](VALIDATION-1.0.0-rc.2.md) sont conservés séparément.

# Préparer et qualifier un concert

## Avant la balance

Lancez GenVirtual DJ normalement. L’option `--demo` désactive le journal de session pour les exercices. Ouvrez **F10 → Sécurité et suivi** et vérifiez la mention **Journal automatique** avant de préparer le set. Utilisez **F11** pour retrouver la vue précédente. **Échap** ferme d’abord la saisie ou la recherche et peut ensuite annuler le départ affiché. Pour revenir au mix après une demande de fermeture involontaire, utilisez **Annuler** ou **Échap**.

1. **Sauvegarder.** Dans **… → Sécurité et suivi → Récupération**, créez une archive avec **Exporter les données…**. Elle contient les préparations, les listes, les révisions de sets et les préférences enregistrées. Les médias et les prises restent sur leur volume. L’archive révèle les chemins des titres. Gardez-la en privé. Pour contrôler la restauration, utilisez un dossier de données séparé et neuf.
2. **Contrôler les titres.** Importez les WAV, MP3 et FLAC. Pour un média absent, utilisez **Retrouver** et vérifiez le résultat. Préchargez les entrées, les boucles et les sauts distants, surtout sur les MP3 à débit variable. Écoutez les retours de boucle. En cas de manque PCM, arrêtez la préparation concernée et vérifiez le support.
3. **Préparer et figer.** Dans **Préparation**, corrigez grille, premier temps, tonalité, repères et boucles. L’onglet **Analyse** du suivi compare plusieurs passages. Toute proposition acceptée rejoint le brouillon. Pour un tempo variable, placez plusieurs ancres à l’oreille. Enregistrez puis figez le set dans **Listes → Sets**. Rouvrez-le et contrôlez les révisions chargées.
4. **Répéter.** Sélectionnez la disposition avec **F1**. Testez le [profil MIDI](MIDI.md) à l’arrêt. Écoutez séparément les deux platines puis les deux ensemble, avec et sans [verrou tonal](PITCH.md). Balayez la vitesse entre −25 % et +25 %. Écoutez les attaques, les graves, les voix, les effets et les retours après scratch, nudge et changements de tempo.
5. **Tester les sorties.** Suivez le [protocole de la Komplete](VALIDATION.md#essai-physique-sur-la-komplete). Après chaque changement de configuration, reprenez les tests à faible niveau. La commande **Ctrl+Maj+Espace** interrompt les trois lecteurs et les signaux de diagnostic. Vérifiez séparément que la prise est terminée.

## Mix puis revue des changements

En mode Scène, les gestes sur les repères et la grille restent associés à la platine et à la version chargée. Les mêmes protections de brouillon s’appliquent aux éditions admises en session JACK. Pour [préparer le prochain titre](UI.md#préécouter-et-transférer-un-point-en-scène), ouvrez **Ctrl+F**, passez aux résultats avec **↓** puis appuyez sur **Ctrl+P**. Dès qu’une platine est disponible, choisissez **Charger ce point** pour reprendre la position de préparation. Le titre reste en pause jusqu’au départ. Le gain de préparation est distinct du volume du casque. Le PFL sélectionné reprend à l’arrêt. La position Cue/Master reste active.

Après le mix, terminez la prise, arrêtez les lecteurs, quittez Scène et enregistrez ou écartez la fiche en cours. Ouvrez **… → Sécurité et suivi → Brouillons**. Sélectionnez une modification puis **Comparer**. Inspectez la fiche commune et les repères concernés. Pour chaque conflit, choisissez **Brouillon** ou **Commune**. Si la grille change, vérifiez que les boucles musicales restent dans le titre. **Appliquer au titre** crée une révision après confirmation. Si la fiche a changé, vérifiez le conflit et conservez le brouillon jusqu’à résolution. Le concert figé conserve ses versions. Travaillez sur une copie du set pour les actualiser.

Après une fermeture imprévue, vérifiez le journal restauré, les titres et les brouillons dans **Récupération**. Aucun départ ou armement automatique. Pour une prise incomplète, réparez le dernier segment dans un nouveau WAV. Les données qui n’ont jamais atteint le disque ne sont pas récupérables.

```sh
genvirtual-dj recover "concert.003.wav" "concert-reprise.wav"
mkdir -p .local/controle
genvirtual-dj backup .local/sauvegarde.gvdj
genvirtual-dj restore-backup .local/sauvegarde.gvdj .local/controle/genvirtual-dj
XDG_DATA_HOME="$PWD/.local/controle" genvirtual-dj
```

## Analyse sur des morceaux annotés

Constituez localement un petit corpus de titres distincts. Dans les exemples ci-dessous, le dossier `.local/` est privé et ignoré par Git. Placez-y les index, mesures et fichiers de travail. Le minimum requis pour cette candidate est de huit titres réguliers et huit à tempo variable. Les copies identiques sont refusées. Écartez manuellement les transcodages d’une même œuvre. Répartissez les trois formats sur les deux groupes. Relevez les temps à l’oreille, indépendamment des propositions. Le fichier UTF-8 suivant illustre le format pour deux extraits fictifs à 48 kHz. Les positions sont en trames du fichier original, à partir de zéro, et les temps sont des indices entiers croissants.

```json
{
  "version": 1,
  "tracks": [
    {"file":"regulier.flac","key":"Am","variable":false,
     "anchors":[{"frame":0,"beat":0},{"frame":96000,"beat":4}]},
    {"file":"variable.wav","key":"Dm","variable":true,
     "anchors":[{"frame":24000,"beat":0},{"frame":120000,"beat":4},{"frame":213000,"beat":8}]}
  ]
}
```

```sh
mkdir -p .local
genvirtual-dj corpus .local/index.json .local/mesures.json
```

Le bilan utilise des numéros de cas. Vérifiez l’erreur absolue de tempo, les demi-tempos et doubles tempos à 2 % près, la couverture des intervalles, l’écart des ancres au temps détecté le plus proche et la tonalité. Une confiance inférieure à 0,45 ou une zone non couverte signale un cas incertain. La comparaison de tonalité ignore la casse ASCII et conserve les distinctions d’orthographe. `minimumCorpus` exige aussi un WAV, un MP3 et un FLAC dans chacun des deux groupes. Le rapport donne les effectifs dans `formatCoverage`. Écoutez et examinez chaque erreur avant de décider de l’aptitude à la scène.

## Répétitions de 60 et 240 minutes

Ces commandes partent des sources, avec Python 3.11 ou supérieur et la version de bureau construite. Avec le paquet installé, utilisez les scripts de `/usr/share/doc/genvirtual-dj/tools/` et ajoutez `--binary /usr/bin/genvirtual-dj` à `stage.py`. Choisissez un volume de test local avec plus de 12 Gio libres. Les deux commandes s’exécutent successivement, après examen du premier bilan.

```sh
mkdir -p .local/mesures-scene
python3 -B tools/stage.py 60 .local/mesures-scene
python3 -B tools/stage.py 240 .local/mesures-scene
```

Chaque invocation réserve un sous-dossier privé et affiche son nom. Conservez le terminal ouvert. L’outil ouvre l’assistant désarmé. Il attend les actions suivantes.

1. Confirmez à l’écoute les quatre voies sur la Komplete à 48 kHz et 128 trames, puis armez les sorties. Vérifiez la carte réellement utilisée dans le graphe PipeWire.
2. Lancez des boucles assez longues sur A, B et la préécoute. Sélectionnez des vitesses différentes, activez les deux verrous tonals, les égaliseurs et un insert audible sur chaque platine. Attendez l’état actif des deux verrous.
3. Dans **… → Sécurité et suivi → Récupération**, choisissez **Démarrer le test de scène**. Le banc ouvre sa propre prise. Importez un dossier pendant le test, surveillez sa progression et vérifiez sa fin dans la console. Un import lancé pendant le test doit aboutir sans erreur avec au moins un titre indexé. Modifiez au moins une bande d’EQ sur chaque platine avant le début et maintenez les effets actifs.
4. Laissez les trois lecteurs en marche jusqu’au bilan du terminal. Inspectez les compteurs, le niveau de la prise et les extraits. Arrêtez les transports et fermez la fenêtre avant la répétition suivante. Un défaut de charge, un changement de graphe, un xrun, un manque PCM, une perte d’écriture ou un repli tonal impose d’examiner l’essai.

Un WAV de 30 minutes occupe environ 659 Mio à 48 kHz. Le contrôleur peut clôturer un dernier segment court après la frontière de durée. Chaque segment clôturé est contrôlé, mesuré et résumé par son empreinte et jusqu’à une seconde d’extrait central avant la libération du WAV temporaire. Le journal, les preuves, les extraits, `session.json` et `bilan.json` restent disponibles. Les tests interrompus laissent en place tout segment non validé. Les enregistrements ordinaires sont conservés intégralement.

## Rapprocher les preuves physiques

Relevez séparément au moins 100 couples de déclenchement et d’apparition du son pour chaque profil, sur une même horloge externe monotone. Enregistrez un CSV UTF-8 avec l’en-tête `rate,quantum,trigger_ns,sound_ns`, en hertz, trames et nanosecondes entières. Espacez les gestes pour que chaque réponse précède le déclenchement suivant. Utilisez le rapport désarmé contenant les deux paires de retours de la même configuration.

```sh
python3 -B tools/check-stage.py .local/retours.json .local/qualification.json \
    --events .local/gestes.csv --hour .local/mesures-scene/gvdj-test-60EXEMPLE \
    --concert .local/mesures-scene/gvdj-test-240EXEMPLE
```

Remplacez les deux dossiers d’exemple par ceux affichés au lancement. Le rapport donne les délais des retours ligne, les médianes et p99 externes et vérifie la cohérence des deux répétitions. Pour les autres profils, omettez `--hour` et `--concert` ensemble. Gardez les versions du pilote, le profil d’alimentation, le câblage, les niveaux et les impressions d’écoute avec le bilan. L’audit informatique seul ne peut confirmer le modèle connecté ou la qualité de l’écoute.


## Séance Bureau avec deux périphériques USB

Réserver une séance distincte d’une heure à 48 kHz et 128 trames. Les enceintes utilisent les sorties 1–2 de la Komplete, le casque est le Logitech PRO X USB. Sélectionner **Bureau**, confirmer les quatre côtés à l’oreille, puis suivre les étapes du banc ci-dessus. La perte du casque doit laisser la façade active. Faire ce contrôle de débranchement après la séance chronométrée.

```sh
python3 -B tools/stage.py 60 .local/mesures-scene --profile desktop
```

Pour mesurer le décalage entre les deux sorties, régler temporairement Cue/Master sur Master afin d’observer le même signal des deux côtés. Relever les instants d’une même attaque sur les deux sorties avec une horloge d’acquisition externe commune. Garder au moins 100 couples répartis sur au moins 55 minutes. Le CSV UTF-8 porte l’en-tête `rate,quantum,speaker_ns,headset_ns`. Une valeur positive du décalage indique un casque en retard. Examiner sa médiane, l’évolution entre le début et la fin et le p99 de l’écart à la médiane avec le résultat de l’écoute.

Ajouter `--desktop DOSSIER_BUREAU --desktop-events .local/bureau.csv` à la commande de rapprochement à 48 kHz et 128 trames. Le bilan vérifie les segments, le profil et l’identité de version. Les résultats de Bureau sont indépendants des essais sur la Komplete seule.

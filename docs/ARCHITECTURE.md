# Architecture de GenVirtual DJ

Pour suivre le trajet d’un clic jusqu’aux haut-parleurs, prenons un geste de mixage. A joue à 120 BPM. Vous positionnez B sur une attaque et cliquez sur **Mesure**. L’entrée doit rester au point choisi, même si la fenêtre prend du retard pendant le décompte.

## Du clic à la première note

1. **La console demande un départ.** Dans `ui/SyncStrip.qml`, **Mesure** appelle `Studio.launch`. Le pont CXX-Qt de `src/desktop.rs` transmet `launchBar` pour la platine B. `src/control/front.rs` rattache le geste à l’état que la console présentait au moment du clic.
2. **Le contrôleur vérifie la demande.** `src/control/admission.rs` écarte les actions périmées, par exemple si le titre a changé depuis ce clic. `src/control/sync.rs` vérifie que la référence joue, que B est à l’arrêt et que la grille permet ce départ. Une commande indisponible expose son motif à l’interface.
3. **Le moteur choisit le moment.** `src/runtime.rs` ordonne les commandes. Dans `core/src/deck.rs`, la prochaine frontière correspond à un temps ou à un début de mesure sur la grille de A. La position de B reste celle du geste. Avec les exercices à tempo constant, passer de 128 à 120 BPM donne un rapport de vitesse de `120 / 128 = 0,9375`.
4. **L’interface suit le son.** `src/control/view.rs` prépare la vue renvoyée par `Bridge.snapshot()`. `ui/Timeline.qml` dessine le marqueur sur A. Le moteur déclenche B en suivant les trames audio, même si une image arrive en retard.

La position d’un repère se mesure en **trames du fichier source**. L’instant d’exécution se mesure en **trames de sortie**. À 48 kHz, une seconde de sortie représente 48 000 trames stéréo. Les fichiers peuvent avoir une autre fréquence et chaque platine sa propre vitesse.

## Trois lecteurs et deux sorties

- **Master**. Les deux platines traversent le mixeur. La sortie qui va au public alimente aussi la file du module d’enregistrement `src/record.rs`. Le travail d’écriture des WAV se fait hors du fil audio.
- **Casque**. La sélection PFL permet d’écouter les platines avant leurs curseurs de volume. Pendant la préparation, le troisième lecteur remplace temporairement cette sélection. Le mélange Cue/Master et le volume du casque s’appliquent ensuite. La préécoute privée reste hors du master.
- **Routage**. `src/outputs.rs` présente les destinations et `src/jack.rs` relie les sorties aux ports du pilote. Le mode stéréo rapide envoie le master seul. La simulation et le pilote physique partagent le même moteur de rendu.

## Où intervenir

| Besoin | Point de départ | Contrôle associé |
|---|---|---|
| Geste, lisibilité, clavier | `ui/`, `src/desktop.rs` et `src/window.h` | `tests/native_ui.rs` sur une vraie fenêtre Qt hors écran |
| Action de transport, rythme, mixage | `src/control/`, `src/runtime.rs`, `core/` | `tests/transport.rs` et tests de `gv-core` |
| Lecture, indexation, analyse et stockage | `media/`, FFmpeg et SQLite | Tests de `gv-media` sur fichiers temporaires |
| Bureau Ubuntu | `packaging/`, icône SVG dans `resources/` et identité Qt | `tools/check-ubuntu.py` sur le paquet extrait |

Le moteur `gv-core` reste indépendant de Qt et des codecs. L’interface et le contrôleur peuvent allouer de la mémoire, gérer la base et travailler avec des processus médias. Le rappel audio utilise des files bornées et des données préparées, sans accès disque ni verrou bloquant. Les [décisions d’intégration](DECISIONS.md) détaillent les générations, les capacités et les chemins de reprise.

Pour modifier ce parcours, commencez par les [contrôles locaux](../CONTRIBUTING.md#contrôles-locaux). Les [essais sur matériel](VALIDATION.md) complètent les tests logiciels. Les gestes visibles sont décrits dans le [guide de mixage](UI.md#placer-et-lancer-un-titre).

## Contrat QML et Rust

Le module QML `GenVirtual` expose un seul objet CXX-Qt `Bridge`, créé dans `Main.qml`. Les composants et l’icône sont intégrés dans les ressources Qt. `Studio` partage la palette, le focus logique, la banque de pads, les gestes et le dernier état confirmé.

- `bridge.command(name, deck, value, text)` prend une chaîne, un entier 0 ou 1, un nombre fini et une chaîne. Les actions globales passent par le canal 0. Les chemins sont des URL locales ou des chemins absolus. La commande est rattachée à l’état présenté à l’utilisateur. Le contrôleur vérifie l’époque et les générations concernées avant admission. Les résultats d’une recherche remplacée et les gestes précédant un arrêt ne peuvent pas déclencher un nouveau chargement par inadvertance.
- `bridge.snapshot()` renvoie un instantané JSON immuable. Le contrôleur publie à intervalles minimaux de 14 ms en lecture ou capture et de 28 ms au repos. Le temporisateur Qt demande un état à intervalles nominaux de 16 ou 33 ms. La cadence effective dépend du système.
- `bridge.page()` lit le tableau de résultats de la présentation ouverte par `snapshot()`. `Studio` le demande au premier affichage et quand `libraryRev` change. `Front` conserve la même vue jusqu’au prochain instantané, même si le contrôleur publie une autre page entre les deux appels. `querySeq` identifie la recherche. Un échec courant publie une page vide. Une réponse ancienne est ignorée.
- `bridge.wave(0)`, `bridge.wave(1)` et `bridge.wave(2)` fournissent les enveloppes des deux platines et de la fiche. Les hauteurs linéaires sont comprises entre 0 et 1. La clé `wave` distingue les générations. Les tuiles d’onde réutilisent les crêtes à plusieurs résolutions. En mode graphique, Qt Quick Shapes utilise CurveRenderer. Le mode logiciel sélectionne Canvas. La variable `GVDJ_WAVE_RENDERER` accepte `shape` ou `canvas` pour comparer les rendus. Le zoom, les repères, la grille et les bornes de la boucle déclenchent un nouveau tracé. L’enveloppe réduite limite le détail aux forts grossissements.

| Champ partagé | Signification |
|---|---|
| `decks[0..1]`, `preview` | Identifiant du titre, version, position, lecture et chargement. Les platines précisent `live`, `held`, `pending`, `underruns` |
| `pos`, `first`, `len`, `cue`, `cues[0..7]`, `loopIn`, `loopStart`, `loopEnd` | Trames source. Un point absent est nul. La fin de boucle est exclue. Une entrée manuelle seule a une longueur nulle |
| `beat`, `anchors`, `extrapolate`, `loops` | Temps courant éventuellement absent, couples `frame` et `beat`, extension autorisée, huit emplacements de boucle facultatifs |
| `syncIssue`, `beatIssue`, `barIssue` | Motif d’indisponibilité de chaque commande ou valeur nulle |
| `pendingActions` | `seq` désigne le départ à annuler et reste une chaîne. `launch` vaut `beat` ou `bar` pour un départ dédié. `referenceFrame` se lit en trames source de la référence et `frame` en trames de sortie estimées |
| `rate`, `bpm`, `speed`, `key`, `lock`, `slip` | Hz, tempo natif, rapport de vitesse, tonalité, verrou rythmique et reprise virtuelle |
| `keyLock`, `keyActive`, `keyStatus` | Demande de maintien de hauteur, voie réellement consommée, motif du mode courant |
| `preview.dirty`, `saving`, `canUndo`, `canRedo`, `suggestion` | Brouillon, écriture en cours, historique local et proposition d’ancre |
| `eq`, `gain`, `filter`, `fx`, `wet`, `pfl`, `fader`, `peak` | Trois bandes à gain neutre 1, filtre centré sur zéro, insert 0 à 4, mélange, préécoute, volume et pics stéréo |
| `master`, `headphones`, `blend`, `cross`, `sharp` | Gains et positions normalisés, sélection de la courbe scratch |
| `masterPeak`, `phonesPeak`, `reduction`, `load`, `xruns` | Pics linéaires, réduction en dB, charge de traitement en pourcentage du bloc et compteur du pilote |
| `mode`, `profile`, `independent`, `ports`, `selectedPorts`, `inputs` | Mode de diffusion, profil, indépendance du casque et noms de ports JACK |
| `audio` | Destinations disponibles, identifiant du défaut Ubuntu, révision, état de détection, écoute rapide, pilote, routage stable, erreur et aide contextuelle |
| `diagnostic`, `testChannel`, `testedMask`, `heardMask`, `loopbackActive` | Ouverture initiale du panneau, numéro du test actif ou −1, masques émis puis confirmés dans l’ordre physique et état de mesure |
| `protected`, `quantize`, `reference`, `recording`, `notice`, `error` | Protection des remplacements et déplacements, synchronisation et état de session |
| `libraryRev`, `total`, `pageOffset`, `pageSize`, `readOnly` | Révision de page, pagination et indicateur de bibliothèque temporaire |
| `rowKey`, `revision`, `origin`, `versionLabel` | Identité opaque de la ligne, révision en texte, provenance et libellé de la version exposés par `page()` |
| `preview.transferIssues`, `preview.reposition` | Motif du refus par platine et présence de la même version sur la cible |
| `importId`, `exerciceSession` | Numéro d’import actif exprimé en chaîne ou valeur nulle. L’indicateur booléen désigne le lancement avec les exercices et le journal désactivé |
| `playlists`, `m3u`, `sets`, `setId`, `setName`, `frozen` | Collections, bilan d’import local et set ouvert |

## Commandes

| Groupe | Noms et paramètres |
|---|---|
| Transport | `play`, `cue` avec 1 puis 0, `seek` en trames, `speed` en ratio, `jump` en temps, `slip`, `scratch` en trames puis −1, `nudge` en écart de ratio puis 0. Le texte `pointer` identifie les gestes de souris de CUE, nudge et scratch, relâchement compris |
| Repères et boucles | `hot`, `setHot`, `clearHot`, `recallRange` avec indice 0 à 7. `loop` en temps ou zéro pour sortir, `loopIn` et `loopOut` aux positions courantes |
| Synchronisation | `sync`, `launchBeat`, `launchBar`, `cancelLaunch`, `tempo`, `phase`, `lock`, `keyLock`, `reference`, `quantize` |
| Mixage | `gain`, `low`, `mid`, `high` de 0 à 2. `filter` de −1 à 1. `fx` de 0 à 4. `wet`, `fader`, `cross`, `blend`, `headphones`, `master` de 0 à 1. `curve` 0 ou 1. `cutIn` de 0 à 0,25. `pfl` bascule |
| Bibliothèque | `library`, `search`, `page`, `load`, `open`, `favorite`, `queue` avec numéro à partir de 1 en vue file et 0 ailleurs, `import` pour le dossier, `cancelImport` avec le numéro d’import affiché en texte, `cancel` pour le chargement de la seule platine visée |
| Playlists | `library` avec `list:ID`, `listCreate` avec nom et 1 pour un filtre, `listDelete`, `listAppend`, `listRemove` par occurrence, `listMove` par occurrence et indice absolu à partir de zéro, `listQueue`, `m3uPreview`, `m3uImport`, `m3uExport` |
| Préécoute | `previewLoad` avec clé de ligne ou identifiant et 1 pour démarrer, `previewPlay`, `previewStop`, `previewSeek` en trames, `previewGain` de 0 à 1, `previewTransfer` avec indice de la platine |
| Fiche | `previewTags`, `previewKey`, `previewSave`, `previewDiscard`, `previewUndo`, `previewRedo`, `previewRevert`, `previewApply` sur la platine cible |
| Grille | `previewGrid` avec BPM et première trame en texte, `previewAnchor` avec trame et numéro de temps signé en texte, `previewRemove` par indice, `previewSuggest` à la trame du curseur, `previewExtrapolate` 0 ou 1 |
| Repères de préparation | `previewHot`, `previewSetHot`, `previewClearHot`, `previewIn`, `previewOut`, `previewLoop`, `previewRange` avec indice et nom, `previewRecall`, `previewDelete` |
| Session | `stop`, `protect`, `record`, `undo`, `redo`, `save`, `restore`, `demo`, `saveAs`, `freeze`, `openSet` |
| Suivi | `draftInspect`, `draftAdopt`, `previewAnalyse`, `acceptAnalysis`, `recoverSession`, `recoverTake`, `exportData` |
| Périphériques | `keyboardSave`, `midiSetup`, `midiConnect`, `midiDisconnect`, `midiLearn`, `midiAssign`, `midiRemove`, `midiImport`, `midiExport`, `midiReset`, `midiSave` |
| Routage | `connect` avec profil, `ports` avec tableau JSON de noms, `test` puis `heard` par numéro à partir de zéro, `cancelTest`, `loopback` avec paire 0 ou 1 et deux noms d’entrée JSON, `report` vers un fichier neuf, `arm`, `disconnect` |

## Préécoute et adoption

1. `src/control/transfer.rs` résout la sélection validée. `Front` fixe la position affichée à la commande `previewTransfer`. Les millisecondes du libellé restent réservées à la lecture humaine.
2. `Input::Exact` associe le titre à sa version et à la trame source. Le travailleur média précharge les pages du nouveau lecteur. Une fiche modifiée ou une version commune devenue obsolète bloque le transfert.
3. `src/runtime/transfer.rs` revérifie les deux lecteurs et les ordres concurrents. `core` prend la source et le point en un seul changement à la frontière audio. Le reçu distingue adoption et refus. Le chargement ordinaire de `previewApply` conserve son comportement depuis le début.
4. Après le mix, `draftInspect` compare les révisions. `draftAdopt` porte le jeton en valeur et un objet JSON en texte, par exemple `{"version":"5","choices":["common","draft"]}`. L’ordre suit les lignes de comparaison. `src/control/safety/review.rs` préserve les champs non concernés.

## Vérifier le parcours hors écran

Le parcours `--ui-stage` mesure la stabilité des commandes en 1366 × 768 et 720 × 450, vérifie le passage bibliothèque, casque, platine et annulation puis compare le brouillon. `tools/qualify.py search` lui fournit un catalogue temporaire de 50 000 titres fictifs pour la mesure séparée des [délais sous charge](VALIDATION.md#console-de-scène).

Depuis le workspace de l’application, exécuter `cargo test --locked --features ui-test --test native_ui -- --nocapture`. Les quatre sondes agissent sur une fenêtre Qt réelle avec plateforme hors écran, rendu logiciel, données privées et transport simulé. Le premier parcours teste le démarrage sans titre, les boutons et dimensions du bandeau, les exercices, le menu, la saisie de valeurs, le zoom et la fermeture protégée. Le second contrôle notamment le gel de Qt pendant deux secondes, les gestes de mixage, l’arrêt depuis une recherche et un panneau, la lecture indépendante pendant l’édition des tags, l’annulation et le rétablissement, le retour au PFL, les onglets compacts et la création d’une playlist. Les 30 relevés PFL mesurent un retour graphique logiciel. Le troisième parcours utilise des événements de souris et de clavier sur les deux grandes bandes. Il compare le déplacement visible à la position confirmée, mesure la correction temporaire en façade et vérifie le départ depuis un point entre deux temps ainsi que son annulation.

Pour conserver les captures du parcours, définir `GVDJ_UI_PROOFS` avec le chemin absolu d’un dossier existant et neuf. Les parcours créent leurs images en mode exclusif, notamment `glissement.png`, `depart-mesure.png`, `vide.png`, `menu.png`, `saisie.png`, `mix.png`, `preparation.png`, `ancres-compact.png`, `diagnostic.png`, `platine-compact.png`, `midi-compact.png`, `suivi-compact.png` et `ondes-shape.png`. Le diagnostic capturé reste désarmé. Le câblage, les niveaux physiques et les canaux entendus demandent un essai sur la carte. La variable `GVDJ_REFERENCE_UI=1` réserve la cadence 28/33 ms au banc comparatif.

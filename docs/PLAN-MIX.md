# Passer au titre suivant sans quitter la scène

**Suivi de l’intégration** · Les priorités P0, P1 et P2 ont donné lieu à une première intégration. Pour la console disponible dans les sources, voir le [parcours de scène](UI.md#préécouter-et-transférer-un-point-en-scène), les [décisions](DECISIONS.md) et les [résultats du banc](VALIDATION.md#console-de-scène). Le texte qui suit conserve la proposition initiale, ses hypothèses et ses critères. Les essais en cabine et les mesures sur matériel restent ouverts.

**Plan d’intégration proposé le 30 décembre 2026** · Examen de `1fbe10d`, version applicative `1.0.0-rc.5`. Les vues illustrent une proposition. Le [guide de mixage](UI.md#placer-et-lancer-un-titre) décrit les commandes disponibles aujourd’hui.

À 120 BPM, seize mesures de quatre temps laissent **32 secondes**. Pendant que A joue en façade, le DJ doit pouvoir trouver un titre, entendre la bonne version au casque, choisir une attaque et lancer B au bon moment. S’il change d’avis, un seul geste doit suffire pour annuler le départ annoncé.

**Décision proposée** — Garder les deux grandes ondes, les deux platines et le mixeur à faders verticaux. Réserver une ligne sous les ondes à la prochaine action. Laisser les mains du DJ à la même place entre recherche, préécoute, lancement et mix. Donner la priorité aux erreurs qui peuvent s’entendre en salle.

[Parcours DJ](#une-transition-à-répéter-en-cabine) · [Risques](#ce-que-révèle-la-console-actuelle) · [Commandes](#une-seule-cible-par-geste) · [Console](#lire-et-agir-dun-coup-dœil) · [Transfert casque](#un-transfert-conditionnel-et-indivisible) · [Ordre des travaux](#ordre-dintégration-et-responsabilités) · [Essais](#décider-avec-les-dj-et-sur-le-matériel)

![Proposition à 1366 × 768. A joue, B entrera dans trois temps. Le clavier pilote A et le bouton Annuler B reste visible.](plan-scene.png)

*Exemple de lecture.* La platine A est au deuxième temps de la mesure 93. B attend à 00:15,000. Il reste trois temps, soit 1,50 s, avant le premier temps de la mesure 94. Le DJ a repris A au clavier. Échap doit toujours annuler **B**.

## Une transition à répéter en cabine

Les six premières étapes forment un exercice. La septième vérifie un incident dans un autre profil. Refaire le parcours en inversant A et B.

| Situation | Geste proposé | Ce que le DJ doit pouvoir vérifier immédiatement |
|---|---|---|
| 1 · Chercher | En Scène, Ctrl+F, saisir « nuit », puis flèche bas | A reste en façade. B joue encore au casque. La ligne indique « Nuit parallèle · Concert v3 · 128 BPM · La min ». |
| 2 · Écouter | Depuis la sélection, Ctrl+P | « Prépa + 25 % de mix · PFL B suspendu ». La préécoute remplace le retour des platines. Les volumes, la diffusion et la prise restent inchangés. |
| 3 · Placer | Mettre B en pause, placer l’attaque sur la petite onde de préparation, choisir **Charger ce point sur B** | Le titre entre en pause à 00:15,000 sur B. La préécoute continue jusqu’à Ctrl+P, puis rend le casque aux PFL actuellement sélectionnés. |
| 4 · Caler | Vérifier le point sur la grande onde de B, puis choisir **Mesure** ou Maj+Entrée | « B sur A · 128 → 120 BPM · −6,25 % au départ ». Aucune obligation d’appuyer sur SYNC avant de partir. |
| 5 · Décider | Réarmer A, observer le compte à rebours. Lors d’un second passage, essayer Échap puis redemander le départ sur B | La cible et l’instant sont explicites, y compris si le marqueur sort du zoom. Annulation confirmée ou « B joue déjà ». |
| 6 · Mixer | À l’oreille, ouvrir B au crossfader et travailler les graves | Les temps et les débuts de mesure ont deux indications distinctes. Le DJ décide de la durée du fondu et du passage de relais. |
| 7 · Perte du casque | En profil Bureau, retirer le casque pendant une préécoute | « Logitech indisponible · Komplete 1–2 maintenue ». Retour privé coupé. Vérification des sorties avant toute reprise. |

![Étude compacte à 720 × 450. B est maintenant en pause. Le DJ peut y transférer le point écouté sans toucher à A.](plan-casque.png)

## Ce que révèle la console actuelle

| Priorité | Point de départ vérifiable | Conséquence pour le mix |
|---|---|---|
| P0 | `ui/Main.qml` traite Échap avec `desk.armed`. `ui/Studio.qml` connaît déjà les départs de chaque platine. | Après avoir armé A, Échap peut quitter Scène alors que B attend encore. |
| P0 | `src/midi.rs` et `src/control.rs` traitent plusieurs messages dans un tour. `src/runtime.rs` admet jusqu’à 32 commandes ordinaires par bloc, sur 256 places. | Risque de traiter un CUE après l’arrêt général dans le même lot. Un relâchement derrière 255 réglages peut attendre sept blocs complets, soit 18,7 ms à 48 kHz / 128, plus la phase d’arrivée. |
| P0 | `ui/Parameter.qml` accepte le clic sur la piste et la molette au survol. `ui/SyncStrip.qml` mesure la phase modulo un temps. | Un geste involontaire peut modifier le niveau. Deux morceaux décalés d’un temps entier peuvent afficher « Calé ». |
| P1 | `ui/Studio.qml` ramène la recherche en Console. `ui/Main.qml` gère le plein écran et la petite bibliothèque. | Ctrl+F interrompt Scène. Le contexte des corrections suivantes peut changer en simulation. Les brouillons existants restent conservés. |
| P1 | `src/catalog.rs`, `src/control/safety.rs` et `media/src/library/search.rs` distinguent préparation commune et version figée. `previewApply` dans `src/control/editor.rs` repart au début. | Un même titre peut correspondre à deux préparations. Le DJ doit pouvoir transférer l’entrée exacte qu’il vient de contrôler. |
| P2 | `src/control/view.rs` et `ui/Studio.qml` font circuler une vue étendue au rythme du transport. | Le coût de la bibliothèque, du pont et du rendu sous charge reste à isoler. Sans recherche simultanée, le retour visuel du PFL respecte déjà la cible en lecture. |

Les risques d’ordonnancement viennent de la lecture du code. Les reproduire dans un banc déterministe avant correction. Les [mesures de cette étude](VALIDATION.md#étude-du-mix-en-scène) portent sur la console existante en simulation.

## Lot 1 · Pouvoir se fier aux commandes

### Une seule cible par geste

- **Échap** traite une seule intention par appui. Fermer d’abord la saisie ou le dialogue actif, abandonner le geste temporaire, fermer la recherche, annuler le départ visible, puis seulement permettre de quitter Scène. Chaque niveau consomme l’événement. Le bouton **Annuler B** reste directement accessible pendant la recherche. Le libellé de la touche reflète son action réelle.
- Conserver le départ affiché avec sa cible, sa séquence, la génération du chargement, la révision de grille et la session audio. Réutiliser la voie d’annulation prioritaire du moteur. Une annulation tardive renvoie l’état réel. Elle ne doit ni suspendre une platine déjà partie ni annuler la demande suivante. Si plusieurs actions coexistent, montrer une action d’annulation par départ et exiger une cible explicite en cas d’ambiguïté.
- **Ctrl+Maj+Espace** reste réservé à l’arrêt général, y compris dans les champs et dialogues internes. Garder la prise indépendante. Distinguer une perte de focus, qui libère les gestes, d’une demande d’arrêt général.

**Premier test à écrire** — Entrer en Scène, lancer A, demander Mesure sur B, armer A par Alt+1, appuyer sur Échap. Attendre le premier temps suivant. A continue, B reste arrêtée, le plein écran et l’armement A sont intacts. Refaire avec la souris, puis juste après l’échéance et enfin avec une nouvelle demande sur B. Ajouter ce cas à la sonde Qt, dont le parcours compact est aujourd’hui partiel dans `src/wave_probe.h`.

### Un arrêt qui tient sous charge

1. Dans `src/midi.rs`, `src/control.rs` et `src/control/audio.rs`, fixer une barrière d’arrêt par génération. Invalider les intentions ordinaires du lot interrompu et les gestes encore tenus. Exiger un nouveau front valide après relâchement. Préserver les événements de libération utiles et la reprise volontaire au lot suivant.
2. Dans `src/runtime.rs`, réserver un traitement borné des fins de CUE, jog et correction temporaire par origine dès la prochaine frontière de bloc admissible. Invalider les anciens débuts encore en file. Garantir un reçu terminal par intention acceptée. Une souris relâchée ne doit pas annuler une touche encore tenue.
3. Distinguer commandes incrémentales et valeurs absolues. Appliquer dans l’ordre deux bascules PFL ou un réglage d’effet suivi d’un changement de dosage. Éviter de recalculer deux valeurs à partir du même état présenté.
4. Si un bloc est découpé par un départ, agréger les crêtes des voies sur tous les segments avant publication. Injecter une impulsion au début, à la coupure et à la dernière trame. Comparer les vumètres et les échantillons de sortie au bloc témoin.

**Critères bloquants** — Files à 0, 31, 32, 255 et 256 éléments, arrêt avant et après CUE, perte de Note Off, débranchement MIDI, perte de focus et gel de Qt pendant 2 s. Aucun redémarrage involontaire, geste bloqué, reçu perdu ou dépassement du budget. Vérifier le silence après la rampe et une reprise volontaire. Continuer à appliquer le [contrat MIDI](MIDI.md).

**Test MIDI discriminant** — Charger une platine à son point CUE, page prête. Injecter STOP puis CUE enfoncé dans un seul sondage. Envoyer le relâchement au sondage suivant. Vérifier que la platine est arrêtée et qu’aucun geste ne reste tenu. Dans un second essai, faire arriver l’appui neuf au sondage suivant STOP et vérifier que le CUE fonctionne normalement.

## Lot 2 · Garder ses repères sur le portable

### Lire et agir d’un coup d’œil

| Zone | Contenu permanent | Adaptation proposée |
|---|---|---|
| En-tête | Profil, façade, casque, prise et arrêt | Dire « Simulation silencieuse », « Stéréo · mix seul », « Bureau » ou « Scène ». Séparer le mode d’affichage de la configuration des sorties. |
| Ondes | Lettres A et B, tête commune, vitesse effective, attaque, mesure et temps si connus | Conserver glisser, Maj pour affiner, Ctrl pour viser le temps et molette pour zoomer. Hors champ, placer une flèche au bord avec la lettre et le délai. Garder la protection des ondes en diffusion. |
| Ligne sous les ondes | Une intention principale et sa cible | Incident de sortie en priorité, puis départ, préécoute, sélection. Pendant une recherche explicite, conserver le départ sur l’onde et son annulation sur la platine. Aucun changement de cible sous un pointeur enfoncé. |
| Platines et mixeur | Lecture, CUE, PFL, repères, niveaux des voies, crossfader | Conserver la géométrie des commandes. En Scène protégée, déplacement relatif depuis la valeur courante, molette seulement après prise de focus explicite. Maintenir Maj fin, F2 et la reprise progressive MIDI. |
| Pied | Platine du clavier, retour effectivement routé, incident et état du moteur | Distinguer « PFL B sélectionné », « B en pause », « Prépa à zéro », « Mix seul » et « Casque coupé ». Utiliser l’état validé du routage et les niveaux, sans garantir ce qui sort physiquement. |

**Recherche.** En Scène, Ctrl+F ouvre un champ et un résultat parcourable dans l’espace réservé. Réutiliser la bibliothèque et sa pagination. Entrée valide le texte, les flèches déplacent le focus vers les résultats, Ctrl+P agit sur la sélection hors édition. Afficher la portée, le rang, la version et les cibles explicites A et B. Une liste détaillée peut recouvrir temporairement le détail des ondes, en laissant tête, délai et annulation visibles. Aucun changement de `mode`, de `stage`, d’armement ou de brouillon. À la fermeture, rétablir le focus précédent ou la console si l’élément a disparu.

**Préécoute.** Dans la même ligne, montrer le titre, sa version, sa position et une petite onde verte pilotée par le lecteur casque. Réutiliser les gestes de placement de la fiche. Conserver un accès direct à son volume et à l’arrêt même lorsque la cible est indisponible. En stéréo seule, expliquer la nécessité d’une seconde sortie et laisser le DJ préparer visuellement son point. Aucun basculement automatique du son vers le public.

**Gabarits.** Concevoir d’abord en 1366 × 768 logiques, ligne de 48 px incluse dans la zone des ondes. À 1024 × 600, abréger les compléments. À 720 × 450, viser deux bandes de 35 px et une ligne de 36 px. Masquer les ornements du jog avant de réduire les cibles. À 1920 × 1080, donner l’espace aux ondes. Vérifier 100, 125 et 150 % selon la surface logique disponible, textes longs, clavier AZERTY et QWERTY. A bleu et B ambre gardent leur lettre, quel que soit leur rôle. Chiffres tabulaires, focus marqué, contraste des textes visé à 4,5:1 et cibles principales d’au moins 32 px de haut. Donner un nom accessible à chaque action, annoncer les changements d’état une fois et éviter la lecture vocale de chaque trame.

**Preuves Qt.** Dans `ui/Main.qml`, `Library.qml`, `Studio.qml`, `Parameter.qml`, `WindowHeader.qml` et `StatusStrip.qml`, enregistrer les centres des commandes avant et après Ctrl+F, sélection, perte casque, annulation et retour. Déplacement nul à taille constante, zéro commande parasite sur 100 clics simples hors poignée ou défilements au survol sans focus. Vérifier que saisir « cue 128 » reste sans effet sur les platines. Conserver le mode direct en Console.

Tester aussi F11, focus sur le crossfader, B armée, Ctrl+F, saisie, Échap vers la liste puis Échap vers le crossfader. Livrer un résultat tardif après fermeture. Vérifier que le focus ne revient pas à la recherche et qu’aucun ordre `stage=0` n’a été émis. Refaire en simulation et sous JACK sur un set figé.

### Expliquer le départ sans imposer la synchronisation

- **Lecture** part du point choisi selon la quantification courante. **SYNC** reprend le tempo et, si les deux jouent, corrige la phase. **Temps** et **Mesure** combinent déjà tempo et départ. Avant validation, montrer la référence, la vitesse prévue et l’entrée. Après validation, suivre le départ confirmé dans `pendingActions`. Ne jamais arrondir en silence l’attaque choisie.
- Dans `ui/SyncStrip.qml` et `ui/Timeline.qml`, distinguer **tempo égal** (écart ≤ 0,05 BPM), **temps alignés** (en plus, écart ≤ 10 ms) et **mesures ensemble** (premiers temps vérifiés sur les deux grilles). Tester le décalage d’un temps entier. Si les origines manquent, proposer **Premier temps ici**. En cas de demi ou double tempo suspect, laisser écouter et corriger dans la fiche.
- Calculer le décompte sur l’horloge moteur. Afficher les temps restants selon la grille de référence et les secondes selon l’échéance confirmée. Pour la fin du morceau à vitesse constante, diviser les trames source restantes par la fréquence source et la vitesse. Ainsi, 15 s à 0,9375× donnent 16 s estimées. En boucle ou sans donnée fiable, afficher « Boucle » ou « Fin inconnue ».
- **Essai ultérieur** — Donner à un repère choisi par le DJ le rôle facultatif de sortie. Afficher « Sortie A dans 16 mesures » si le repère et la grille le permettent. Comparer les erreurs d’entrée avec et sans cette aide. Laisser au DJ l’interprétation des phrases et le geste de mix.

## Lot 3 · Charger exactement ce qui a été écouté

### Une sélection pour la liste, le casque et la platine

Résoudre ensemble l’identité du titre, sa révision, l’origine commune ou figée, le set et sa révision éventuelle, l’occurrence et la révision de la file. Associer chaque réponse à la requête et à sa portée. Partager ce résultat entre liste, historique, comparaison, préécoute et chargement. Après comparaison, distinguer **Concert v3** et **Commune v5** même si le fichier est le même. Si l’identité change, montrer « Version modifiée · réécouter » avant tout transfert.

Éprouver les lignes 50 et 51, deux occurrences du même titre, un changement de set pendant le décodage, une réponse tardive, un fichier déplacé et une fiche non enregistrée. Conserver l’ancienne platine. Proposer selon le cas de retrouver le fichier, ignorer ou consulter en lecture seule. Ne jamais substituer la préparation commune à une révision figée manquante.

### Un transfert conditionnel et indivisible

| Étape | Contrat à intégrer à l’[architecture existante](ARCHITECTURE.md#contrat-qml-et-rust) |
|---|---|
| Clic | Capturer la trame source **affichée** du lecteur de préparation, finie et comprise dans `[0, longueur[`, avec le titre résolu, les générations et révisions des lecteurs, la session et un identifiant de demande. Transporter une position en trames avec sa fraction. Les millisecondes servent à l’affichage. |
| Admission | Dans `src/control/editor.rs`, distinguer ce geste de `previewApply`. Exiger une version enregistrée, une cible disponible, hors diffusion, sans lecture, charge, geste, CUE tenu, boucle ou suivi dans l’un ou l’autre sens. Refuser toute action en attente visant cette platine ou la prenant pour référence. Indiquer la cause du refus. Conserver les modifications en cours. |
| Préparation | Via `Input::Pinned` et `src/catalog/budget.rs`, ouvrir la version exacte sur un lecteur indépendant. Précharger les pages autour du point avec les voisins requis par l’interpolation, dans les limites du fichier. Réutiliser la forme d’onde compatible, jamais le curseur du décodeur actif. Garder trois lecteurs et un remplacement à 32 Mio chacun, soit 128 Mio de pages PCM. Ce plafond exclut le reste du processus. |
| Validation | Vérifier à nouveau identité, révisions et mouvements. La progression naturelle de la préécoute reste permise. Un déplacement explicite, une nouvelle charge, un arrêt général ou un changement de route invalide la demande. Sérialiser la révocation avec l’adoption, y compris si une commande arrive dans le même bloc. |
| Adoption | Étendre `Plan` dans `src/runtime.rs`. À la frontière audio, recontrôler l’état réel et les invalidations avant l’échange. Adopter en une fois source, position, CUE de transport, pause et boucle inactive. Préserver PFL A/B, mélange casque, niveaux et repères sauvegardés. Renvoyer l’ancien lecteur au travailleur. |
| Résultat | Un reçu confirme « B prête · 00:15,000 » ou explique le refus. Si la même révision est déjà chargée et disponible, proposer explicitement de la repositionner. En cas d’échec, garder l’ancien titre, son curseur et le brouillon. Aucune lecture, écriture de fiche ou avancée de file automatique. |

**Essai de raccord** — Décaler volontairement le décodage de 500 ms après le clic à 00:15,000. À 48 kHz source, B doit recevoir la trame 720 000 à une trame près. Refaire à 44,1 kHz, en bord de page, sur WAV, MP3 et FLAC. Insérer un CUE, un STOP, une perte de périphérique et une révision concurrente juste avant l’adoption. Vérifier master et prise bit à bit face à un témoin à gestes de façade identiques. Pendant la préécoute, comparer aussi le casque au témoin. Après Ctrl+P, vérifier les PFL courants, y compris une double sélection.

**Pourquoi distinguer ce transfert du chargement courant ?** Le chargement de B peut libérer le suivi de A dans `core/src/lib.rs` et remettre le PFL de B à zéro dans `core/src/deck.rs`. Avec deux PFL sélectionnés, cela changerait le niveau de A au retour casque. Vérifier ce cas sur un MP3 long avec une entrée éloignée et fractionnaire.

**Après le set.** Dans `ui/SafetyPanel.qml` et `src/control/safety.rs`, comparer Base, Scène et Commune par repère et boucle. Garder grille et ancres ensemble. Appliquer les choix sur la révision attendue dans une transaction. En cas de conflit, conserver le brouillon récupérable et présenter les deux versions. Le set figé reste intact.

## Lot 4 · Dépenser le temps de calcul au bon endroit

Sur 150 appuis PFL en lecture simulée, le retour visuel atteint **38,0 ms au 95e centile**. Cela laisse environ 12 ms par rapport à la cible de 50 ms pour ce seul scénario. La priorité est de répéter la mesure pendant une recherche, un import et un geste continu. Le temps d’affichage physique et la latence audio demandent leurs propres mesures.

1. **Mesurer dès le premier lot.** Chronométrer séparément événement, admission, exécution, publication Rust, copie vers Qt, analyse JSON, mise à jour des propriétés, synchronisation et présentation. Corréler les étapes d’un même événement. Relever taille des messages, réveils, temps processeur, images manquées, mémoire résidente et files. Collecter hors du fil audio.
2. **Tester les charges qui se cumulent.** Deux platines avec verrou tonal et effets, lecteur casque, prise, glissement sur une onde et recherche parmi 50 000 titres fictifs. Distinguer cache froid et chaud, Canvas logiciel et rendu accéléré. Rejouer au moins cinq paires dans l’ordre alterné AB puis BA sur le même binaire avec et sans variante. Conserver médiane, p95, p99, maximum et dépassements.
3. **Intervenir selon la mesure.** Si la vue domine, garder transport, échéances et niveaux fréquents, publier les blocs bibliothèque, appareils, ancres et sets uniquement sur changement. Si le dessin domine, étudier d’abord les invalidations des tuiles et le zoom sous le pointeur. Si la recherche domine, profiler requête, tri et appartenance à la file avant de changer l’index.
4. **Préserver une vue cohérente.** Dans `src/control/front.rs`, `src/control/view.rs`, `src/desktop.rs` et `ui/Studio.qml`, associer à chaque présentation un instantané immuable et les révisions de ses blocs. Onde et commande utilisent cette même observation. En cas de manque, reprendre une vue complète. Seules les images intermédiaires peuvent être remplacées. Aucun reçu, changement de route ou refus ne peut disparaître. Garder la frontière C++ petite.

| Scénario | Cible de passage proposée |
|---|---|
| Réaction à une commande en lecture, puis sous charge | p95 ≤ 50 ms du geste à l’image Qt. Mesurer aussi annulation et repère. Aucun geste perdu. |
| Recherche, 50 000 titres, pages de 50 | p95 ≤ 100 ms de la requête à la page visible. Viser ≤ 200 ms depuis la dernière frappe. Mesurer séparément la temporisation actuelle de 115 ms dans `ui/Library.qml` et l’ajuster si nécessaire. |
| Premier son d’un WAV local préindexé | p95 ≤ 250 ms. Mesurer séparément transfert, décodage et amorçage des pages pour les trois formats. |
| Traitement audio préchauffé | p99 ≤ 50 % et p99,9 ≤ 75 % du bloc. À 48 kHz / 128, respectivement 1,33 et 2,00 ms. Zéro dépassement, allocation, libération, verrou ou accès fichier sur le fil audio. |
| Ressources | Refaire 30 ouvertures, puis 30 changements de titre dans un même processus. Vérifier le plateau mémoire, les descripteurs, les lecteurs retirés et le quota de cache. |

Conserver une optimisation si le gain sur la mesure visée est reproductible au-delà de la variabilité du témoin et si les autres seuils tiennent à qualité égale. Garder le chemin de vue complète comme repli pendant la comparaison. Écarter une réécriture du moteur ou un changement de boîte à outils sans mesure qui les justifie.

## Ordre d’intégration et responsabilités

Les charges indiquent un ordre de grandeur en jours de travail par lot, à réviser après les premiers tests. Les répétitions sur matériel dépendent du poste et du corpus disponibles.

| Ordre | Charge indicative | Travail coordonné et condition pour avancer |
|---|---|---|
| 0 · Référence | 1 à 2 j | L’intégrateur fixe les données, unités, erreurs et tests de raccord. Capturer la transition actuelle et les scénarios d’échec. Démarrer l’instrumentation du lot 4. |
| 1 · Priorité scène | 3 à 5 j | Console et moteur travaillent en parallèle sur Échap et les commandes tenues. L’intégrateur vérifie les reçus, le MIDI et l’ordre des événements à l’échéance. |
| 2 · Console | 3 à 5 j | Livrer recherche Scène, statut casque, protection des faders et départ lisible sur les données existantes. En parallèle, le responsable médias prépare la sélection par version du lot 3. Tous les cas P0 doivent passer avant les essais avec les DJ. |
| 3 · Casque vers platine | 5 à 8 j | Brancher le résolveur, le préchargement, l’adoption conditionnelle puis le bouton. Exposer uniquement après preuve qu’un refus garde l’ancien titre. Livrer la revue des brouillons séparément. |
| 4 · Performance | 2 à 5 j | Intégrer séparément les seuls changements justifiés par les profils. Rejouer les lots 1 à 3 après chacun. |
| 5 · Répétition | Selon essais | Comparaison avec les DJ, paquet Ubuntu local, qualification numérique puis physique. Décider sur les résultats consignés. |

**Un seul auteur par module pendant chaque tranche.** L’intégrateur garde `Cargo.lock`, les types, `src/control.rs`, `src/runtime.rs`, le pont Qt, JACK et l’assemblage. Le responsable moteur possède `core/` et les scénarios temporels. Le responsable médias possède `media/`, `src/catalog` et les traitements de préparation. Le responsable console possède `ui/` et les scénarios d’entrée Qt. Les changements à la frontière passent par un test commun avant raccord. Garder un répertoire Cargo partagé et sérialiser les constructions lourdes.

Une livraison intermédiaire peut s’arrêter à la recherche et au départ améliorés. En cas de défaut du transfert, retirer son action et conserver l’écoute et le chargement actuels. Tout essai de nouvelle présentation doit pouvoir revenir à la console précédente en conservant les corrections de sûreté. Garder les données et formats actuels tant qu’aucune migration n’est nécessaire.

## Décider avec les DJ et sur le matériel

- **Prise en main.** Faire essayer à cinq DJ la version actuelle et la proposition, dans un ordre alterné et avec deux paires de titres comparables. Demander « Qu’entend le public, qu’entends-tu au casque, que fera Échap ? ». Chronométrer du début de recherche au départ confirmé, compter gestes, erreurs de cible, recours à l’aide et sorties de Scène. Viser quatre premières transitions sur cinq sans aide en seize mesures, aucune erreur audible et aucune perte de travail. Examiner chaque échec individuellement.
- **Précision.** Boucles sur 1 000 tours avec écart maximal d’une trame. Corpus local annoté d’au moins huit titres réguliers et huit variables avec WAV, MP3 et FLAC dans chaque groupe. Vérifier attaques, demi et double tempo, points d’ancrage, tonalité, incertitude et correction manuelle. Pour le [verrou tonal](PITCH.md), distinguer vitesse unité, traitement réel et retour direct dans `core/src/key.rs`, `src/control/trial.rs` et `tools/stage.py`. Tester ensemble 0,9375× et 1,125×, balayer 0,75× à 1,25× sur A et B et contrôler le retour direct signalé pendant les gestes ou hors plage.
- **Scène.** Suivre le [protocole matériel](SCENE.md) sur portable Ubuntu. Komplete Audio 6 MK2 seule, casque intégré 1–2, façade 3–4 avec volume en aval. Vérifier à faible niveau les quatre côtés, l’identité physique des retours dans `src/jack.rs` et une séparation d’au moins 60 dB. Refuser toute qualification si l’identité est inconnue ou change. Mesurer au moins 100 déclenchements externes par profil à 44,1 et 48 kHz, blocs de 64, 128, 256 et 512. Puis 60 min et 4 h à 48 kHz / 128 sans xrun, manque PCM, dépassement ou perte de prise.
- **Bureau.** Séance distincte de 60 min avec enceintes Komplete 1–2 et casque Logitech USB. Mesurer la dérive des deux horloges. Débrancher le casque après l’essai. La préécoute doit rester privée, la façade continuer et le retour demander un réarmement explicite. Tester séparément le retrait de l’interface principale et la reprise silencieuse.
- **Livraison.** Rejouer les [contrôles du dépôt](VALIDATION.md#reproduire-les-contrôles-depuis-le-dépôt), tester le paquet local depuis le dock GNOME, les contrôleurs MIDI disponibles et la restauration des brouillons après interruption. Vérifier chaque segment de capture à sa clôture. Garder mesures et courts extraits, puis retirer uniquement les temporaires vérifiés du banc. Documenter l’empreinte du binaire testé et les échecs restants avant toute décision de stabilité.

**Point de départ recommandé** — Écrire le test Échap sur B après réarmement de A et le test STOP suivi de CUE dans le même lot MIDI. Ce sont deux corrections bornées dont le bénéfice est vérifiable avant tout changement visuel.

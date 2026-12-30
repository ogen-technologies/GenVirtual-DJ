# Guide de mixage de GenVirtual DJ

[Installer et épingler](INSTALLATION.md) · [Première transition](../README.md#votre-première-transition) · [Raccourcis](#repères-pour-le-mix) · [Préparer un titre](#préparer-un-titre) · [Retrouver son travail](#enregistrer-et-récupérer) · [Régler le son](#diagnostic-des-sorties)

## Lire la console

| À l’écran | À quoi ça sert |
|---|---|
| A en bleu et B en orange | Chaque platine lit un morceau. La platine « armée » reçoit les raccourcis du clavier. |
| BPM, temps et mesure | Le tempo se compte en battements par minute. À 120 BPM, on compte deux battements par seconde. La console groupe quatre temps par mesure. |
| Grille et repère | La grille marque les temps sur l’onde. Un repère mémorise un passage pour y revenir en une touche. |
| Curseur A/B ou crossfader | À gauche, on entend A. Au centre, les deux titres se mélangent. À droite, on entend B. |
| Master ou façade | Le son envoyé au public et enregistré dans le fichier WAV. |
| PFL et Cue/Master | PFL envoie une platine au casque avant le réglage de son volume de diffusion. Cue/Master dose cette écoute privée et le mix du public. |
| Set | Une session de mixage avec ses platines, sa file et son historique. On peut en figer une version pour la scène. |

## Démarrer et piloter la fenêtre

Le lancement normal ouvre la bibliothèque locale avec les sorties désarmées. Sur une bibliothèque vide, choisir **Importer un dossier**, ouvrir un titre directement sur A ou B, ou essayer les exercices intégrés. Le menu **F10 → Charger les exercices** reste disponible après l’import, quand les lecteurs sont à l’arrêt. L’option de lancement `--demo` ouvre directement les deux exercices et suspend le journal automatique pendant cette session. Le panneau **Sécurité et suivi** indique l’état du journal.

![Premier lancement avec les choix Importer un dossier, Ouvrir sur A ou B et Exercices](premier-mix.png)

Pour entendre la musique, baisser le volume externe et choisir **Écouter** sur la sortie Ubuntu affichée. Appuyer ensuite sur **Lecture** sur la platine A. Si les ondes avancent en silence, suivre le [diagnostic des sorties](#diagnostic-des-sorties).

Le bandeau porte l’identité du set et les commandes de mix. Les indicateurs **MASTER** et **CASQUE** suivent les sources actives. L’état audio coloré ouvre les sorties. Le cadenas du menu dans le bandeau indique une version figée. Les cadenas des platines commandent le verrou tonal. Le bouclier protège la diffusion. **Couper** arrête les lecteurs, y compris la préparation et les essais de sortie. **REC** gère la prise du master séparément.

| Geste | Effet |
|---|---|
| Glisser le logo ou le fond libre du bandeau | Demander le déplacement de la fenêtre au bureau |
| Double-clic sur le logo ou bouton carré | Agrandir ou restaurer la fenêtre |
| Glisser un bord ou un coin | Redimensionner la fenêtre hors plein écran et hors maximisation |
| F10, clic sur **…** ou clic droit sur le logo | Ouvrir le menu. Parcourir les actions disponibles avec les flèches, Début ou Fin, puis valider avec Entrée |
| F11 | Ouvrir la scène en plein écran ou retrouver la vue précédente |
| Échap | Traiter une seule action. Quitter la saisie ou le panneau, abandonner le geste, fermer la recherche, annuler le départ affiché ou le chargement de la platine armée. Une fois la console libre, sortir de Scène |
| Alt+F4 ou croix | Demander la fermeture. Quand une activité ou un brouillon exige confirmation, **Annuler** reçoit le focus |

![Menu de l’application et sélection au clavier](menu-rc2.png)

## Repères pour le mix

Les modes Console, Préparation et Scène conservent les deux platines, le mixeur et l’arrêt général. L’indicateur de préparation reste dans la barre du bas quand la préécoute joue ou se charge. Un clic sur son carré arrête la préécoute. Les boutons de brouillon et d’erreur de prise ouvrent directement la bonne page du suivi.

Sur un portable, commencer en Console. Sélectionner la platine avec Alt+1 ou Alt+2. Ctrl+F donne le focus à la recherche. Descendre dans les résultats, choisir un titre puis utiliser Entrée. Les boutons A et B de la ligne désignent explicitement la destination. En Console, sous 575 pixels de hauteur, Ctrl+F ouvre la bibliothèque à la place des bandes supérieures. En Scène, la recherche utilise la ligne sous les ondes jusqu’à la taille minimale de 720 × 450 pixels logiques.

En **Scène avec le bouclier actif**, un clic sur la piste d’un fader donne le focus. Glisser pour monter ou baisser depuis sa valeur actuelle. La molette agit sur le réglage qui a le focus. Garder **Maj** pour affiner et double-cliquer sur la poignée pour rétablir sa valeur initiale. **F6** donne directement la main sur le crossfader.

| Geste par défaut | Résultat |
|---|---|
| Espace, C maintenu, P | Lire ou suspendre la platine armée, tenir CUE, basculer son PFL |
| Y | Reprendre le tempo de l’autre platine. Si les deux titres jouent, aligner aussi les temps |
| Maj+Espace ou Maj+Entrée | Lancer au prochain temps ou au début de la prochaine mesure, depuis la position choisie |
| L, J et K sur AZERTY ou [ et ] sur QWERTY | Basculer la boucle, diviser ou doubler sa longueur |
| I puis O | Fixer IN puis OUT à la position de la platine. IN annule une entrée en attente |
| 1 à 8 | Poser ou rappeler un repère. Si la banque des boucles est ouverte sur la platine armée, rappeler la boucle correspondante |
| Ctrl+Maj+1 à 8 ou clic droit sur un repère | Demander confirmation avant d’effacer le repère |
| Ctrl+O | Choisir un titre pour la platine armée |
| Ctrl+P | Écouter la sélection ou la fiche. Une préécoute en cours ou en chargement est arrêtée en priorité |
| Ctrl+S | Enregistrer la fiche visible en Préparation, sinon le set |
| Ctrl+Z et Ctrl+Maj+Z | Annuler et rétablir dans le brouillon visible, sinon sur la platine armée à l’arrêt |
| F et Q dans une liste | Favori et file du set |
| Alt+Haut et Alt+Bas dans une playlist ordonnée | Déplacer une occurrence après avoir effacé la recherche |
| Maj + glisser, double-clic | Affiner un réglage, revenir à sa valeur par défaut |
| Molette ou Page précédente et Page suivante sur l’onde principale | Zoomer ou dézoomer. Avec la molette, le point visé reste sous le pointeur dans les limites de la vue |
| F2 ou clic droit sur un curseur ou un potentiomètre | Ouvrir la saisie exacte en pourcentage. Le point, la virgule et le signe − sont admis. Échap conserve la valeur initiale |
| F1 | Consulter ou remapper les touches de transport et de boucle |
| **Ctrl+Maj+Espace** | **Arrêter A, B, la préécoute et les signaux de diagnostic, y compris depuis un champ ou un dialogue interne** |

Une vitesse de `−6,25` % transforme 128 BPM en 120 BPM. Le dialogue refuse une valeur hors plage. Si une autre commande modifie la valeur ou remplace le titre pendant la saisie, le dialogue empêche de valider la saisie périmée.

![Saisie précise du volume A](saisie-rc2.png)

## Placer et lancer un titre

1. Lancer A. Sur la grande bande de B, attraper une attaque et la faire glisser sous le trait blanc. Vers la gauche, le morceau avance. Vers la droite, il recule. Un clic seul rejoint directement le point visé. La petite onde de chaque platine reste une vue d’ensemble pour les grandes distances.
2. Affiner avec **Maj** ou fixer un temps avec **Ctrl**. La position s’affiche à la milliseconde. La molette agrandit la zone visée et le clic du milieu recentre la tête. À l’arrêt, le déplacement prend effet au relâchement. **Échap** abandonne le geste.
3. Pour partir directement au bon BPM, cliquer sur **Temps** ou **Mesure** sur B. La commande prend A pour référence et adopte sa vitesse musicale au départ. Elle conserve le point exact de B, même entre deux temps. Pour aligner deux attaques, placer au préalable celle de B sur la tête, au besoin avec Ctrl. **Mesure** vise le premier des quatre temps de A. Si le début de mesure est incertain, vérifier la grille de A dans Préparation ou placer sa tête puis choisir **… → Premier temps ici**.
4. Le repère **▶ B** sur l’onde de A indique le point de départ. Hors du zoom, une flèche le situe au bord de l’onde. La ligne sous les ondes montre le délai, la référence et le point d’entrée. Pour renoncer, cliquer sur **Annuler B** ou, hors saisie et hors geste, appuyer sur **Échap**. Même après Alt+1, cette touche vise le départ annoncé de B. En cas de cibles multiples, choisir le bouton de la platine voulue. Si la référence s’arrête, saute ou change de grille, le moteur annule la demande.

![B attend le premier temps de A. La ligne sous les ondes permet encore d’annuler son départ alors que le clavier contrôle A.](scene-depart.png)

![Glissement libre de A, avec tête fixe et position à la milliseconde](glissement.png)

**En diffusion**, le bouclier actif transforme le glissement en correction temporaire de vitesse, jusqu’à ±12 %. Le tempo nominal revient au relâchement. Pour déplacer librement une platine, la mettre en pause, la retirer de la façade ou désactiver explicitement le bouclier. En lecture libre, la tête suit le geste en scratch. Échap libère le disque à la position déjà entendue et évite le saut final.

**SYNC** prépare le tempo sans démarrer. Lorsque les deux titres jouent, il corrige aussi la phase. La correction est progressive sur la voie audible. **Même tempo** indique un écart de 0,05 BPM au plus. **Temps alignés** demande aussi un décalage de 10 ms au plus. Un morceau peut encore avoir un temps d’avance sur l’autre. **Mesures ensemble** exige deux origines de mesure vérifiées et concordantes. En cas de doute, lisez **Mesure à confirmer** et vérifiez le premier temps à l’oreille. Le choix de la phrase musicale vous appartient. **Suivi** maintient le calage. **SYNC**, **Temps** et **Mesure** sont des actions ponctuelles qui libèrent un éventuel suivi de la cible.

**…** ouvre les outils de platine avec **Tempo seul**, **Phase seule** et **Suivi** pour travailler sur la référence du drapeau. Le **Verrou tonal** maintient la hauteur dans la plage de vitesse de 75 à 125 %. L’état indique la disponibilité, la préparation, le traitement effectif ou le retour direct. **Quantifier** agit sur les commandes ordinaires de lecture, de boucle, de saut et de repère. Les départs **Temps** et **Mesure** fonctionnent indépendamment de ce réglage.

![Outils de platine en mode compact](platine-compact.png)

**F1** conserve une table de raccourcis par disposition AZERTY ou QWERTY. Le profil de contrôle est enregistré avec les préférences locales. Le bouton **…** de la fenêtre permet d’ouvrir [MIDI](MIDI.md) ou **Sécurité et suivi**. Les trois onglets donnent accès aux changements en attente, à la comparaison des résultats de l’analyse et à la récupération de session. Voir le [parcours de concert](SCENE.md).

![Brouillons et suivi de session](suivi-compact.png)

Le clavier de transport reste attaché à la platine armée pendant la préparation. Les champs de texte et dialogues internes suspendent les raccourcis ordinaires. L’arrêt général conserve son raccourci fixe. Les dialogues natifs du système peuvent prendre la main sur le clavier. Les commandes de souris et de clavier pour CUE et le jog ont des origines distinctes. La perte de focus de la fenêtre libère les gestes temporaires.

## Préécouter et transférer un point en scène

1. Une fois les sorties vérifiées, passez en Scène avec **F11**. Pendant que A joue, ouvrez **Ctrl+F**, saisissez le nom du prochain titre puis appuyez sur **↓** ou **Entrée** pour rejoindre les résultats. Parcourez-les avec les flèches. Vérifiez le titre et la version affichée. Dans les résultats, une nouvelle pression sur Entrée charge directement la platine armée.
2. Avec une sortie casque indépendante, choisissez **Ctrl+P** pour écouter. La ligne affiche le lecteur privé. Le PFL sélectionné reste en attente, le dosage Cue/Master reste actif. **Ctrl+P** donne toujours priorité à l’arrêt d’une écoute en cours. En simulation, le lecteur défile en silence. Avec le master stéréo seul, **Placer** permet de choisir le point visuellement.
3. Cliquez dans la petite onde pour placer l’attaque. Vous pouvez suspendre la préécoute pour affiner. Sur l’onde, les flèches déplacent d’un temps et **Maj** affine par pas de 10 ms. La valeur de volume de cette ligne concerne uniquement la préparation.
4. Dès que B est libre et à l’arrêt, choisissez **Charger ce point sur B** ou **Point → B** en vue compacte. Si la même version occupe déjà B, le bouton indique **Repositionner B** ou **Recaler B**. Attendez la confirmation. B reste en pause, son CUE de transport rejoint le point affiché lors du clic, même si la préécoute a continué. Le titre reste dans la file. Les huit repères enregistrés sont conservés.
5. Rendez le casque aux PFL actuels avec **Ctrl+P**. Vérifiez l’entrée sur la grande onde de B, puis choisissez **Mesure B**. Au clavier, utilisez **Alt+2** puis **Maj+Entrée**. La commande ajuste le tempo au départ.

![Sur petit écran, la préécoute de Ligne d’azur peut être transférée sur B. La simulation reste muette et le PFL de B est suspendu.](scene-casque-compact.png)

**Bouton indisponible** · Survolez le bouton ou rejoignez-le avec Tab pour lire la raison. Vérifiez la lecture, les boucles, le suivi entre les deux platines, les départs programmés et les corrections en cours. Si la version a changé, choisissez à nouveau le titre et réécoutez la version voulue. Un déplacement du point pendant le chargement peut annuler le transfert. La platine garde alors son état précédent.

**Revenir au mix** · Échap quitte le champ, puis les résultats, et rend le clavier au réglage précédent s’il reste disponible. Un départ en attente garde son bouton d’annulation pendant la recherche.

## Préparer un titre

Pour choisir la suite pendant une transition, sélectionner un titre de la bibliothèque et appuyer sur **Ctrl+P**. Le lecteur de préparation a son propre volume. Un deuxième **Ctrl+P** rend le casque aux PFL sélectionnés. La préécoute laisse les deux platines, l’historique de diffusion et l’enregistrement du master intacts.

![Fiche de préparation indépendante avec écoute au casque](preparation-rc5.png)

1. Dans la bibliothèque, choisir une ligne puis **Préparer**. En mode Préparation, Entrée ou un double-clic sur une ligne ouvre directement cette fiche. Le bouton **Bibliothèque** donne accès à la bibliothèque sans perdre le brouillon. Changer la sélection seule laisse la fiche et le transport en place.
2. Dans la fiche, le casque possède une lecture, un arrêt et un volume propres. La préécoute se substitue au PFL avant le mélange Cue/Master. Les boutons PFL des platines restent modifiables. Au retour, le casque reprend leur sélection courante. Régler aussi le mélange et le niveau du casque. En simulation la lecture est silencieuse. Sur une sortie stéréo seule, les corrections de fiche restent accessibles sans préécoute.
3. Dans **Fiche**, séparer les tags par des virgules. Saisir une correction de tonalité. Effacer la valeur et enregistrer pour rétablir l’analyse. Valider chaque champ avec Entrée ou en le quittant. La correction concerne la fiche du titre et la recherche. Elle ne transpose pas le son.
4. Dans **Grille**, placer le curseur sur la bande, ajuster par pas d’une milliseconde et vérifier le tempo. La bande de détail zoome autour du curseur. La vue globale permet un déplacement plus long quand la hauteur le permet. **Fixer la grille** adopte le tempo constant dans le brouillon après confirmation si des ancres sont présentes.
5. Pour une grille variable, ouvrir **Ancres**. Le temps 0 sert d’origine. Choisir au moins deux couples trame et numéro de temps dans l’ordre croissant. **Suggérer** place une proposition près du curseur. Vérifier la position et le numéro signé avant **Ancrer**. Réutiliser un numéro pour déplacer son ancre. **Extrapoler** autorise le prolongement selon la pente de chaque segment extrême.
6. Dans **Boucles**, sélectionner un emplacement de 1 à 8. Utiliser IN et OUT pour des bornes manuelles ou choisir une longueur musicale en temps. Mémoriser la boucle courante. Les bornes manuelles restent fixées en trames source, la durée musicale suit la grille approuvée. Le bouton de banque près des pads d’une platine apparaît lorsqu’elle dispose de boucles mémorisées. Dans **Repères**, choisir un emplacement puis fixer ou rappeler le point.
7. Enregistrer avec Ctrl+S. Une platine chargée conserve sa propre version. Utiliser **Appliquer** pour adopter la fiche depuis le début. Le remplacement d’un autre titre demande confirmation. Pour reprendre à l’endroit écouté, sélectionner à nouveau la version enregistrée puis utiliser **Charger ce point**. Une commande de lancement en attente bloque l’adoption.

## Playlists, fichiers locaux et sets

Choisir **Importer** pour indexer un dossier de WAV, MP3 et FLAC en arrière-plan. Pour un seul fichier, le glisser sur A ou B ou utiliser **Ctrl+O**. Si un saut lointain est refusé, laisser la zone se charger et réessayer. Pour un MP3, le décodeur peut avoir besoin de repartir du début. Vérifier les boucles avant le concert.

Les résultats s’affichent par pages de 50. Utiliser **Ctrl+F** pour chercher un artiste, puis **Entrée** pour charger la sélection. Un seul import de dossier ou de M3U8 peut être actif. Utiliser **× Import en cours** dans la barre du bas puis confirmer pour l’arrêter. Les titres indexés restent disponibles. Le bouton d’annulation de la platine et Échap dans la console laissent cet import continuer.

**Listes** ouvre la gestion des playlists. Une liste ordonnée accepte les répétitions. La sélection et le déplacement identifient chaque occurrence. Une liste dynamique utilise le filtre actif à sa création. Combiner par exemple `bpm:120-128 key:Am tag:soir disponible:oui`. La recherche prend aussi en charge `énergie:0.2-0.8`, `favori:non` et plusieurs tags. L’envoi dans la file demande confirmation avant remplacement.

Dans **M3U8**, examiner une liste locale en UTF-8. Vérifier les exemples, absences et répétitions avant l’import. Pour exporter, choisir d’abord la playlist puis un nouveau chemin. Le menu **F10 → Gérer les sets** ouvre également **Sets**. **Figer pour la scène** fixe les révisions pour le concert. Utiliser **Copie de travail** pour continuer les modifications. Conserver les médias d’origine. Le bandeau de lecture seule signale une bibliothèque temporaire et la sauvegarde des sets est alors indisponible.

L’export M3U8 écrit les chemins absolus, sans copier les morceaux. **Alt+↑** et **Alt+↓** déplacent une occurrence dans une liste ordonnée sans recherche active.

Envoyez la liste dans la file et attendez **File préparée**. En Console, **Ctrl+S** conserve les titres des platines, la file, l’historique, la référence et la quantification. Dans **Listes → Sets**, **Figer pour la scène** crée un set de concert qui conserve l’ordre et la préparation de chaque titre des platines et de la file. Utilisez des fichiers locaux pour cette opération. **Copie de travail** permet de poursuivre le travail sans toucher au concert.

À la réouverture, les transports sont arrêtés et les sorties désarmées. Utilisez **Retrouver** pour proposer un nouvel emplacement à vérifier, ou ignorez les absents. Une base inaccessible ouvre une bibliothèque temporaire en mémoire. Les nouvelles corrections sont alors volatiles et la sauvegarde des sets est bloquée.

### Données locales

Le dossier de travail est `$XDG_DATA_HOME/genvirtual-dj/` ou, par défaut, `~/.local/share/genvirtual-dj/`. Au premier démarrage, l’application migre la bibliothèque 0.1 sur une copie cohérente et conserve les données précédentes. Les bibliothèques v2 de la 0.2 restent en place. Conservez une sauvegarde avant une mise à niveau. Quittez la console avant une sauvegarde manuelle du dossier complet. La nouvelle bibliothèque se trouve dans `v2/library.sqlite`, le set actif est identifié par `v2/current` et les manifestes sont dans `v2/sets/<id>/set.json` et `previous.json`. Les fichiers audio restent à leur emplacement d’origine.

### Pendant le concert et après le mix

Les changements de repères ou de grille effectués sur les platines en Scène restent dans un brouillon. Après le mix, arrêtez les lecteurs et la prise, quittez Scène et ouvrez **… → Sécurité et suivi → Brouillons**. Cliquez sur **Comparer**. Chaque ligne présente la valeur de départ et les choix **Brouillon** et **Commune**. Si les deux versions ont changé, choisissez explicitement celle à garder. La grille et ses ancres restent groupées. **Appliquer au titre** demande confirmation avant de créer une révision commune. Si vous écartez toutes les corrections, gardez le brouillon pour plus tard ou utilisez **Écarter**. Le set figé garde sa préparation. L’onglet **Analyse** propose les corrections de tempo et de tonalité à valider. **Récupération** permet de revoir la session et d’exporter les données.

Pour connecter un contrôleur à l’arrêt, utilisez **… → MIDI**. Les gestes et procédures de contrôle sont détaillés dans le [guide de scène](SCENE.md).

## Enregistrer et récupérer

Le bouton d’enregistrement demande un nom de sortie neuf. Le WAV stéréo flottant 32 bits contient exclusivement le master. Un journal `.wav.segments` accompagne la prise. Les fichiers suivants portent les suffixes `.002.wav`, `.003.wav` et ainsi de suite, par tranches de 30 minutes. À 48 kHz, prévoir environ 691 Mo par tranche. En cas d’interruption, fermez d’abord la session puis réparez le dernier segment dans un autre fichier.

```sh
genvirtual-dj recover "prise.wav" "prise récupérée.wav"
```

La commande vérifie l’en-tête du format produit par l’application et récupère les trames stéréo complètes encore présentes. Elle conserve l’original, y compris si le journal est incomplet.

Un journal de session conserve une révision précédente. Après interruption, contrôlez les titres récupérés avant de réarmer le son. Pour une sauvegarde compacte, utilisez **Exporter les données…** ou les commandes suivantes. Le dossier final de restauration doit être neuf. Les médias, prises et formes d’onde calculées restent en dehors de l’archive. Les chemins et les métadonnées sont privés.

```sh
mkdir -p .local/essai
genvirtual-dj backup .local/profil.gvdj
genvirtual-dj restore-backup .local/profil.gvdj .local/essai/genvirtual-dj
XDG_DATA_HOME="$PWD/.local/essai" genvirtual-dj
```

## Diagnostic des sorties

Le bouton **Écouter** active uniquement le master à niveau réduit sur la sortie Ubuntu nommée. Si une platine joue déjà en simulation, la position et la boucle suivent la transition. Les lecteurs arrêtés attendent un clic sur **Lecture**. Le master démarre à 25 % au plus avec une montée de 250 ms. Le bouton voisin ouvre le choix des périphériques. **Actualiser** relit la configuration sans changer les réglages du bureau. **Ctrl+Maj+Espace** annule aussi une ouverture en cours.

Le mode de diagnostic ouvre le panneau sans démarrer de lecteur. Pour changer le routage après activation, arrêter les lecteurs, terminer la prise, puis déconnecter la configuration précédente.

| Profil | Master | Casque |
|---|---|---|
| Bureau | Komplete 1–2 | Logitech PRO X en USB |
| Komplete Audio 6 MK2 | Façade 3–4 avec niveau contrôlé en aval | Casque intégré 1–2 |
| Quatre sorties génériques | Façade 1–2 | Casque indépendant 3–4 |
| Master stéréo seul | Paire choisie | Indisponible |

[Écoute compacte](ecoute-compact.png) · [Sortie en sourdine](sortie-muette.png) · [Affectation Bureau](bureau.png) · [Casque déconnecté](perte-casque.png). Ces captures Qt utilisent des destinations fictives sans émission sonore.

Baisser les niveaux avant les essais. Sur la Komplete, placer le réglage INPUT/HOST côté HOST. Détecter les sorties, contrôler les ports physiques proposés et corriger dans **Modifier les ports** si nécessaire. Pour chaque canal, **Tester** émet un signal à faible niveau. Attendre la fin puis confirmer **Entendu ici** uniquement si le canal et le côté correspondent. Un nouvel essai du canal exige une nouvelle confirmation. Les contrôles du graphe JACK ne garantissent pas la présence d’une fiche dans une prise physique.

Le test facultatif par câble nécessite quatre sorties et deux entrées ligne distinctes. Choisir la paire de sorties et les deux entrées correspondantes avec l’écoute directe coupée. Rebrancher la configuration de diffusion et refaire les vérifications auditives. Quitter le panneau en cours d’essai envoie une annulation. **Armer les sorties** attend toutes les confirmations et le reçu du contrôleur. **Rapport** écrit un nouveau fichier JSON local.

Pour contrôler la séparation, lancer A et B et laisser le curseur de mixage à gauche. Activer uniquement **PFL** sur B et tourner Cue/Master vers Cue. Attendre A sur les enceintes et B dans le casque. Le côté Cue est silencieux sans PFL ni préécoute.

Pour la Komplete seule, sélectionner si nécessaire le profil Pro Audio dans Ubuntu afin de disposer de quatre sorties distinctes. Les canaux central et graves d’une configuration cinéma ne forment pas une seconde paire stéréo. Consulter le [routage Native Instruments](https://support.native-instruments.com/support/solutions/articles/69000879982-native-instruments-using-the-direct-monitoring-feature-on-my-komplete-audio-interface) et le [protocole de mesure par câble](VALIDATION.md#essai-physique-sur-la-komplete). Le serveur fixe la fréquence et la taille de bloc. Le réglage initial du banc est de 48 kHz et 128 trames. Le master et le casque du profil séparé démarrent respectivement à 50 % et 25 % de gain linéaire.

La disparition de la route casque coupe la préécoute. Une modification de la route de façade ou la perte du pilote désarme la session. Vérifiez le graphe, arrêtez les transports, déconnectez et refaites les tests. Une déconnexion physique du casque analogique peut être invisible au pilote. **La séparation électrique et la latence sur la carte restent à mesurer.**

### Si la console reste muette

1. Vérifier le volume et la sortie par défaut dans Ubuntu. Dans **Sorties**, choisir **Actualiser** puis la paire souhaitée. La console laisse les réglages d’Ubuntu inchangés. Si une paire disparaît, la sélectionner à nouveau une fois reconnectée.
2. Vérifier que la platine joue, que son volume est ouvert et que le curseur A/B laisse passer cette platine. Au lancement il est sur A. En stéréo seule, le bouton **PFL** et le lecteur privé ne passent pas dans les enceintes.
3. Depuis le terminal de la session Ubuntu, lancer `genvirtual-dj --diagnostic` pour retrouver l’assistant ou `genvirtual-dj --audio-info` pour examiner les sorties sans émettre de son. Les champs `graphError` et `driverError` précisent les échecs. Avec un binaire compilé localement, remplacer `genvirtual-dj` par `./target/release/genvirtual-dj`.
4. Le lancement direct et le lanceur GNOME privilégient PipeWire-JACK. Si un serveur JACK natif est déjà configuré, `GVDJ_JACK=native genvirtual-dj` permet le routage manuel.

## Version et licence

Ouvrir **F1 → Licence** pour consulter la version, les droits de redistribution, l’absence de garantie et le texte complet de la GNU GPL. Les flèches et les touches de page font défiler le texte. Début et Fin rejoignent ses extrémités. Échap ferme l’aide. L’arrêt général reste disponible.

## Identité de la console

Le G reprend le contour d’un vinyle. Le centre ambre et le bras de lecture incliné permettent de reconnaître l’application dans le lanceur. La console affiche le nom entier à partir de 880 pixels logiques. Sous ce seuil, seul le symbole reste visible. La zone du logo conserve les mêmes gestes.

![Logo de GenVirtual DJ, icône du bureau et variantes sur fond clair](identite.png)

[Voir la console pendant un départ programmé](depart-mesure.png). Les captures de parcours des versions précédentes peuvent montrer des commandes ou un emblème plus anciens.

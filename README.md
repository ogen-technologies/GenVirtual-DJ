<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="resources/genvirtual-dj.svg">
    <img src="resources/genvirtual-dj-light.svg" width="360" alt="GenVirtual DJ">
  </picture>
</p>

# Mixez deux morceaux. Préparez déjà le suivant au casque.

**GenVirtual DJ** transforme votre portable Ubuntu en console de mixage. Choisissez où le deuxième morceau commence, lancez-le au rythme du premier et faites glisser le curseur de A vers B. Avec une sortie casque indépendante, vous pouvez déjà écouter un troisième titre pendant que les deux platines jouent.

Le clavier et la souris suffisent pour commencer. Deux rythmes sont inclus pour essayer. Vous pouvez aussi brancher un contrôleur MIDI et mixer vos propres fichiers **WAV, MP3 et FLAC**.

**[Installer sur Ubuntu](docs/INSTALLATION.md)** · **[Réussir sa première transition](#votre-première-transition)** · [Guide de la console](docs/UI.md) · [Contribuer](CONTRIBUTING.md) · [English](#english-quick-start)

![A continue à 120 BPM. La ligne sous les ondes annonce le départ de B et permet encore de l’annuler.](docs/scene-depart.png)

*Le trait blanc indique la position de lecture. Le repère orange annonce l’entrée de B sur la prochaine mesure de A. Vous avez changé d’avis ? Un clic sur **Annuler B** laisse A jouer.*

**Ubuntu 26.04 LTS · amd64 · interface en français · logiciel libre [GPL-3.0-or-later](LICENSE)**

La version **1.0.0-rc.5** est en phase de test. La vérification des sorties physiques et l’essai de quatre heures en conditions de concert restent à faire. [Consulter les essais](docs/VALIDATION.md)

## Votre première transition

Après [installation du paquet Ubuntu](docs/INSTALLATION.md#installer-le-paquet), cherchez **GenVirtual DJ** dans les applications. Un clic droit sur l’icône permet de l’épingler au dock et d’ouvrir **Essayer avec deux morceaux**. Ce raccourci suspend la reprise automatique le temps de l’exercice. Depuis la console, utilisez **F10 → Charger les exercices** pour garder la reprise active.

1. **Écoutez A.** Baissez le volume de vos enceintes ou de votre casque. Cliquez sur **Écouter** pour la sortie Ubuntu affichée, puis sur **Lecture** sur A. Cliquez sur **4 temps** pour répéter la boucle pendant que vous préparez B.
2. **Choisissez l’entrée de B.** Sur la grande bande orange du haut, glissez le morceau vers la gauche pour avancer ou vers la droite pour reculer. Amenez le son voulu sous le trait blanc. Maintenez **Ctrl** pour viser un temps ou **Maj** pour affiner.
3. **Lancez B au bon moment.** Cliquez sur **Mesure** sur B. Au début du prochain groupe de quatre temps de A, B démarre à l’endroit choisi et passe de 128 à 120 battements par minute (BPM). Pour partir dès le prochain battement, choisissez **Temps**. Les deux boutons règlent le tempo pour vous.
4. **Passez de A à B.** Faites glisser lentement le curseur horizontal sous le mixeur, de la gauche vers la droite. Au milieu, les deux morceaux se mélangent. Tout à droite, vous entendez B seul.

**Pour arrêter les lecteurs**, cliquez sur **Couper** ou appuyez sur **Ctrl+Maj+Espace**. Si vous enregistrez, terminez la prise avec **REC**.

**Les bandes défilent en silence ?** La console démarre avec le son coupé. Dans **Sorties**, choisissez **Actualiser**, vérifiez la sortie et son volume dans Ubuntu, puis cliquez sur **Écouter**. Le mix reprend à sa position avec une montée progressive du volume. [Aide audio](docs/UI.md#diagnostic-des-sorties)

## Avec votre musique

| Vous voulez… | Essayez ceci |
|---|---|
| Retrouver un passage | Glissez un fichier sur une platine et posez un repère avec les touches **1 à 8**. La même touche vous y ramène. |
| Rattraper un décalage | Cliquez sur **SYNC**. À l’arrêt, le tempo se règle sans lancer le titre. En lecture sur les deux platines, les temps s’alignent aussi. [Voir les gestes](docs/UI.md#placer-et-lancer-un-titre) |
| Écouter le prochain titre en privé | Configurez une [sortie casque indépendante](docs/UI.md#diagnostic-des-sorties). Sélectionnez un titre dans la bibliothèque et appuyez sur **Ctrl+P**. Une deuxième pression rend le casque aux platines. |
| Garder le point trouvé au casque | En plein écran, cherchez avec **Ctrl+F**, passez aux résultats avec **↓** et écoutez avec **Ctrl+P**. Visez une attaque sur la petite onde et choisissez **Charger ce point sur B**. B attend à cet endroit jusqu’au départ. [Voir le parcours en scène](docs/UI.md#préécouter-et-transférer-un-point-en-scène) |
| Préparer un concert | Organisez vos [playlists et sets](docs/UI.md#playlists-fichiers-locaux-et-sets). Figez l’ordre des titres, les repères et les boucles pour garder une version prête à rejouer. |
| Réécouter votre mix | **REC** enregistre en WAV ce que reçoit le public. La préécoute privée reste dans le casque. [Enregistrement et sauvegarde](docs/UI.md#enregistrer-et-récupérer) |

Vos morceaux restent sur votre ordinateur, à leur emplacement d’origine. Une seule sortie stéréo suffit pour le mix. Pour écouter un titre différent au casque, il faut une seconde paire de sorties.

## Participez à GenVirtual DJ

Un bouton vous a fait hésiter pendant le mix ? [Racontez le geste que vous vouliez faire](https://github.com/ogen-technologies/GenVirtual-DJ/issues/new/choose). Les retours d’usage, les corrections de documentation et les contributions au code sont les bienvenus en français ou en anglais.

- **Mixer** · [Commandes et raccourcis](docs/UI.md) · [MIDI](docs/MIDI.md) · [Préparer la scène](docs/SCENE.md)
- **Développer** · [Architecture Rust et Qt Quick](docs/ARCHITECTURE.md) · [Contribuer et tester](CONTRIBUTING.md) · [Historique](CHANGELOG.md)
- **Partager** · [Licence](LICENSE) · [Ressources et dépendances](docs/LICENCES.md) · [Signaler une faille en privé](SECURITY.md)

Copyright © 2026 les contributeurs de GenVirtual DJ. Logiciel libre sous GNU GPL version 3 ou ultérieure, sans garantie. La licence est aussi disponible avec **F1 → Licence**.

## English quick start

GenVirtual DJ is free, open-source DJ software for Ubuntu 26.04 amd64 with a French interface. This release candidate still needs hardware and endurance testing.

1. [Install the local Debian package or build from source](docs/INSTALLATION.md). Run `genvirtual-dj --demo` to load two practice tracks. This session skips automatic recovery.
2. Lower the volume, click **Écouter** for the selected output and press **Lecture** on A. Click **4 temps** to loop four beats.
3. Drag B’s upper waveform to your starting point. Click **Mesure** to start B on A’s next bar at the same tempo. Move the crossfader from A to B.
4. With [separate headphone routing](docs/UI.md#diagnostic-des-sorties), use **Ctrl+F**, **↓** and **Ctrl+P** to find and preview a track in full screen. Click **Charger ce point sur B** to cue an idle deck at the displayed position. Press **Ctrl+P** again to stop previewing. **Ctrl+Shift+Space** stops all three players.

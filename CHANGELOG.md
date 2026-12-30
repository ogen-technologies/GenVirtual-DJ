# Historique de GenVirtual DJ

## En développement · mix en scène

- **Ctrl+F** cherche dans la bibliothèque sans quitter Scène. Le titre et sa version restent identifiables de la recherche au [transfert du point de préécoute](docs/UI.md#préécouter-et-transférer-un-point-en-scène).
- La ligne sous les ondes indique l’entrée, les BPM et le temps restant avant le départ. Échap peut annuler B après avoir redonné le clavier à A. Le bouclier protège aussi les réglages à la souris en Scène.
- Le mixeur distingue les PFL choisis du retour en cours. Après le mix, chaque repère ou boucle du brouillon peut être retenu séparément.
- Un arrêt MIDI neutralise les autres appuis reçus dans le même lot. Les relâchements gardent des places réservées sous charge. Les crêtes des deux voies couvrent tout le bloc audio.
- La console réutilise la page de résultats tant que sa révision reste identique. Un banc Qt mesure la recherche et la réaction du PFL avec trois lecteurs en marche.

### Premier mix, installation et synchronisation

- Sur Ubuntu, le clic droit sur l’icône de GenVirtual DJ donne accès aux deux morceaux d’exercice et à l’assistant audio. Le [guide d’installation](docs/INSTALLATION.md) explique comment installer le paquet et garder son icône dans le dock.
- Le premier écran et le [parcours de prise en main](README.md#votre-première-transition) accompagnent la première transition, du choix de la sortie au passage de A à B.
- La commande `tools/package-deb.sh --build` compile et prépare le paquet local. Une même révision identifie son archive source et son kit de diagnostic.

- Les deux grandes formes d’onde se déplacent à la souris. Maj affine le geste et Ctrl vise un temps. La protection de façade conserve un calage temporaire de la vitesse.
- **SYNC** reprend le tempo de l’autre platine. Quand les deux titres jouent, la commande corrige aussi le décalage entre les temps.
- **Temps** et **Mesure** lancent le titre au point choisi. Un marqueur indique la cible sur l’autre onde et un compte à rebours permet d’annuler avant le départ.

## 1.0.0-rc.5 · 30 décembre 2026

Première candidate destinée à la publication du code source. Le [bilan de qualification](docs/VALIDATION.md) décrit les limites des essais de scène.

- Distribution des sources sous GNU GPL version 3 ou ultérieure. Les métadonnées descriptives AppStream conservent leur licence CC0.
- Licence et version disponibles hors ligne dans **F1 → Licence** et avec `genvirtual-dj --license`.
- Instructions pour compiler depuis un dépôt autonome, contrôles GitHub et vérification des trois archives.
- Protection des sauvegardes, titres et mesures locales contre les ajouts Git accidentels.

## 1.0.0-rc.4 · 30 décembre 2026

- Écoute progressive du master sur la sortie Ubuntu sélectionnée, avec reprise du mix simulé.
- Profil Bureau pour les enceintes sur interface audio et un casque USB séparé.
- Récupération des titres absents, contrôle des exports et mesures du banc de scène.

## Étapes précédentes

Les [premières candidates](docs/VALIDATION-1.0.0-rc.1.md) et la [révision de la console](docs/VALIDATION-1.0.0-rc.2.md) documentent la préparation des sets, le verrou tonal à deux platines, l’interface et les premiers essais numériques.

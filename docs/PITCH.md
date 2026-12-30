# Verrou tonal des deux platines

Sur chaque platine, le cadenas de tonalité ou le bouton **Verrou tonal** du menu permet de régler la vitesse de 75 à 125 % en conservant la hauteur. **Verrou** à côté de **Phase** sert à la synchronisation rythmique. Ces réglages sont indépendants. Vérifier la mention d’activité avant de se fier au maintien de hauteur. L’écoute de véritables titres sur la Komplete reste à faire.

## Traitement et retour direct

La commande demande un résultat pour une génération de titre, une position source, une boucle éventuelle et un rapport de vitesse. Chaque platine dispose de son propre fil de calcul. Il lit la source à vitesse unitaire en convertissant sa fréquence vers celle du moteur, puis applique Rubber Band 4 R3 à une durée inversement proportionnelle à la vitesse. La sortie est consommée à 1×. Une modulation conjointe des deux canaux préserve les attaques détectées, avec une courte portion du signal direct centrée sur la crête et des transitions progressives.

Les files contiennent au plus 96 paquets stéréo de 128 trames par platine. Il faut une réserve initiale de 4 096 trames utiles. La tête du transport continue pendant le préchauffage. La correspondance avec le jeton et la position attendue est vérifiée avant lecture. Un déplacement, un scratch, un nudge ou une vitesse hors plage déclenche le retour direct signalé. La voie traitée reprend lorsque le plan est à jour, la vitesse stabilisée et la réserve suffisante. À défaut de bibliothèque compatible ou de qualification, la platine reste utilisable en direct.

## Qualification numérique de référence · 1.0.0-rc.1 du 30 décembre 2026

Le banc évalue chaque fréquence autorisée à neuf vitesses, de 0,75 à 1,25 par pas de 0,0625. Il exige un écart de crête maximal d’une trame, une erreur de fréquence strictement inférieure à 1 Hz et un déficit inférieur à la réserve. La protection des attaques doit rester sous un huitième du rendu de test. L’état d’un moteur à 44,1 kHz est distinct de celui à 48 kHz.

- Les 108 crêtes synthétiques, isolées ou sur son soutenu, arrivent à la trame prévue. L’écart maximal sur 440 et 660 Hz est de 0,773 Hz par arrondi supérieur. Le déficit maximum est de 2 987 trames et la portion protégée atteint au plus 9,06 %.
- Deux lecteurs à 0,75× et 1,25× avec conversion de fréquence et boucles fractionnaires donnent un écart maximal d’une trame sur 36 attaques. La réserve minimale observée pour cet essai particulier vaut 11 777 trames à 44,1 kHz et 11 393 à 48 kHz.
- Sur la minute cadencée à 48 kHz et 128 trames, les deux voies sont actives sur 22 500 blocs chacune. Aucun repli, manque PCM ou retard de traitement observé. La [preuve numérique](proofs/integration-rc.json) conserve les séries et la [validation](VALIDATION.md) décrit les limites du banc.

Les neuf points couvrent les bornes, le centre et six valeurs intermédiaires. Écouter encore les balayages continus, les voix, les graves prolongés, les attaques rapprochées et les reprises après geste. Un alignement de crêtes ne permet pas de juger les artefacts de timbre.

```sh
cargo test --locked --release -p genvirtual-dj --lib native_live_path -- --ignored --nocapture
cargo test --locked --release --test transport -- --ignored --nocapture --test-threads=1
```

## Référence antérieure avec R3 seul

Le banc initial ci-dessous rend compte du décalage qui a motivé la protection des attaques. Il concerne la sortie brute du processeur.

### Rejouer la référence

Depuis le workspace, la première commande valide l’amorce, les lectures partielles, la coupe finale et les erreurs avec un substitut Rust. La deuxième exécute explicitement le test natif, ignoré par défaut. Elle exige `librubberband.so.3` et produit une ligne JSON par essai. Aucun périphérique ni morceau utilisateur n’est utilisé.

```sh
cargo test --locked -p genvirtual-dj --lib pitch::
cargo test --locked -p genvirtual-dj --lib pitch:: -- --ignored --nocapture
```

Le thread crée et détruit un étireur stéréo R3. Le profil combine traitement temps réel, fenêtre courte et canaux liés, sans parallélisme interne. Les symboles et options proviennent de [l’interface C de Rubber Band 4.0.0](https://raw.githubusercontent.com/breakfastquay/rubberband/v4.0.0/rubberband/rubberband-c.h). La durée demandée vaut `1 / vitesse`, le facteur de hauteur vaut 1.

Le pilote de test ajoute l’amorce silencieuse demandée, retire le retard annoncé et lit les trames disponibles après chaque appel, y compris au vidage. Il conserve exactement la durée cible arrondie et signale une sortie trop courte. Les deux tampons applicatifs sont limités à 128 trames stéréo chacun. Aucune piste complète n’est stockée. Voir les [consignes d’intégration de Rubber Band](https://www.breakfastquay.com/rubberband/integration.html).

### Résultats du 29 décembre 2026

Ubuntu 26.04.1 LTS amd64, noyau 7.0.0-48-generic, Intel Core i7-11800H, Rust 1.99.0, profil Cargo test, paquet `librubberband3` 4.0.0+dfsg-2ubuntu1. Exécution locale sans JACK, sans rendu et sans mesure de latence physique.

L’empreinte SHA-256 du module `src/pitch.rs` lors de la mesure était `6411a7f6439baea9884570a3d920f05c65da831af674292fc44a29858bd4dfea`.

Signal déterministe de 144 000 trames à 48 kHz. Une impulsion stéréo à la trame 12 000 précède deux sinusoïdes de 440 et 660 Hz à partir de la trame 24 000. La fréquence est estimée par passages ascendants interpolés au milieu du rendu. Le décalage compare la position du pic de l’impulsion à `arrondi(12 000 / vitesse)`. Une valeur négative signifie que le pic arrive trop tôt.

Les cinq passages alternent les ordres croissant et décroissant. Les quinze relevés donnent trois séries de valeurs distinctes, chaque série répétée cinq fois à l’identique. Les mesures de disponibilité sont des décomptes de trames ou d’appels, indépendants du temps écoulé sur la machine.

| Vitesse | Ratio de durée | Trames brutes | Trames conservées | Fréquences G et D en Hz | Décalage en trames |
|---|---|---|---|---|---|
| 0,9375× | 1,066667 | 157 184 | 153 600 | 440,00013 et 659,94999 | −1 |
| 1× | 1 | 147 456 | 144 000 | 440,00000 et 660,00000 | 0 |
| 1,0625× | 0,941176 | 139 567 | 135 529 | 440,00009 et 660,01505 | −34 |

| Vitesse | Entrée avant première sortie utile | Écart maximal entre livraisons en entrée | Déficit maximal en sortie | Lot maximal courant | Vidage final | Appels sans sortie |
|---|---|---|---|---|---|---|
| 0,9375× | 2 304 | 512 | 2 612 | 512 | 4 608 | 836 |
| 1× | 2 304 | 512 | 2 432 | 512 | 4 608 | 855 |
| 1,0625× | 2 432 | 640 | 2 482 | 494 | 4 930 | 861 |

Dans les trois cas, Rubber Band demande 1 280 trames d’amorce et 1 280 trames à retrancher. La demande instantanée maximale de l’étireur atteint 2 560 trames d’entrée. La première sortie utile désigne la première livraison après retrait du retard, hors amorce dans le compteur d’entrée. L’écart entre livraisons exclut le vidage final. Le déficit mesure le plus grand écart positif entre la durée théoriquement due après chaque appel et les trames utiles déjà disponibles.

Le test natif vérifie une erreur de fréquence inférieure à 1 Hz et une erreur d’impulsion limitée à un bloc. Il passe à ces trois vitesses. Le décalage de −34 trames à 1,0625× dépasse en revanche la cible d’alignement d’une trame du transport. Le déficit de 2 612 trames représente 54,42 ms de programme à 48 kHz. Cette valeur ne renseigne ni sur le délai du convertisseur ni sur la disponibilité du processeur sous charge.

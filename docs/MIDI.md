# Contrôleurs MIDI sous Ubuntu

L’accès au contrôleur est facultatif. Le menu **F10 → Contrôleur MIDI** et l’option de lancement `--midi` permettent de connecter un port ALSA RawMIDI. Le pilote audio et l’armement des sorties restent indépendants. Après ouverture, choisissez **F10 → Charger les exercices** pour vérifier les commandes en simulation avant d’armer les sorties réelles.

## Choisir un port

Arrêtez les lecteurs, ouvrez **F10 → Contrôleur MIDI** et choisissez **Détecter**, puis un port et **Connecter**. Pour apprendre une commande, activez **Apprendre**, manipulez le contrôle, vérifiez le canal et le numéro, choisissez la cible puis **Affecter**. Une source déjà occupée nécessite un remplacement explicite. Une cible continue accepte un seul curseur. La fermeture du panneau et la perte du port annulent l’écoute en cours.

**Mémoriser** conserve le profil dans `v2/midi.json`. **Importer…** charge une table de travail et **Exporter…** en crée une copie locale. Appuyez sur **Reconnecter** à l’arrêt pour activer la nouvelle table. Rechargez **Profil initial** pour repartir des valeurs intégrées.

![Édition du profil MIDI](midi-compact.png)

En ligne de commande, relevez le numéro de carte et le périphérique avec `amidi -l` si cet outil est disponible. L’exemple ci-dessous utilise la carte 1 et le périphérique 0. Remplacez-les par les numéros du contrôleur. Un troisième nombre peut désigner le sous-périphérique.

```sh
genvirtual-dj --midi hw:1,0
genvirtual-dj --midi hw:1,0 --mapping "controleur.json"
```

Le pilote charge `libasound.so.2` et demande le mode non bloquant. Il faut un accès en lecture au port. Pour le retour lumineux, autorisez également l’écriture et désactivez tout renvoi matériel des LED vers l’entrée MIDI. Si le port est déjà utilisé, fermez la connexion correspondante dans l’autre application. Sans sortie disponible, les boutons et curseurs restent utilisables en entrée seule.

## Affectations intégrées

Utilisez le canal MIDI 1 pour A et 2 pour B. Les numéros du tableau sont décimaux.

| Message | Numéro | Geste |
|---|---|---|
| Note | 36, 37, 38 | Lecture/pause, CUE maintenu, PFL |
| Note | 39, 40, 41 | Tempo, phase, verrou |
| Note | 42, 43 | Boucle de quatre temps, Slip |
| Note | 44 | Verrou tonal de la platine, LED active lorsque la voie étirée est audible |
| Note sur le canal 1 | 45, 46 | Lecture de la fiche et arrêt du lecteur de préparation |
| Note | 48 à 55 | Rappeler les huit repères |
| CC | 1, 2 | Fader, gain |
| CC | 3, 4, 5, 6 | Graves, médiums, aigus, filtre |
| CC | 7, 8 | Vitesse de 75 à 125 %, niveau d’effet |
| CC relatif | 9 | Nudge momentané par pas de 0,5 % |
| CC sur le canal 1 | 16, 17, 18, 19, 20 | Crossfader, mélange Cue/Master, volume casque, niveau master, gain de préparation |

Rattrapez la position affichée du curseur avant de reprendre le contrôle. Le premier mouvement qui atteint ou traverse cette valeur engage le réglage. Le cran 64 est neutre pour le gain, l’EQ, le filtre et la vitesse. Les LED suivent uniquement les états confirmés. Un repère allumé indique qu’il est défini.

## Personnaliser les commandes

Un fichier JSON UTF-8 de 64 Kio au maximum remplace la table intégrée. Cet exemple associe la préécoute momentanée de A, son fader, les mouvements du disque B et un bouton de boucle B.

```json
{
  "version": 1,
  "controls": [
    {"type":"note", "channel":1, "number":37, "deck":0, "command":"cue", "led":true},
    {"type":"cc", "channel":1, "number":1, "deck":0, "command":"fader"},
    {"type":"jog", "channel":2, "number":9, "deck":1, "command":"scratch", "value":96},
    {"type":"ccButton", "channel":2, "number":42, "deck":1, "command":"loop", "value":8}
  ]
}
```

Déclarez de 1 à 128 affectations. Le canal va de 1 à 16, le numéro de 0 à 127. `deck` vaut 0 pour A ou les commandes globales, 1 pour B. Chaque source MIDI est unique. Une note et un CC peuvent partager le même numéro et le même canal.

| Type | Commandes disponibles |
|---|---|
| `note`, `ccButton` | `play`, `cue`, `pfl`, `tempo`, `phase`, `lock`, `slip`, `reference`, `keyLock`, `previewPlay`, `previewStop`, `stop`, `hot`, `loop`, `jump`, `fx`, `nudge` |
| `cc` | `fader`, `gain`, `low`, `mid`, `high`, `filter`, `speed`, `wet`, `cross`, `blend`, `headphones`, `master`, `previewGain` |
| `jog` | `nudge`, `scratch` |

- Un bouton `note` se relâche sur Note Off ou vélocité nulle. Un `ccButton` est enfoncé à partir de 64. Réservez `stop` à un bouton dédié protégé. Il coupe les trois lecteurs et laisse la prise indépendante. Si CUE et STOP arrivent ensemble, l’arrêt l’emporte, quel que soit leur ordre. Relâchez puis appuyez de nouveau pour reprendre le geste.
- Pour les boutons, `value` désigne le repère de 0 à 7 pour `hot`, la durée en temps pour `loop` (4 par défaut), le saut signé en temps pour `jump` et le facteur temporaire signé entre −0,5 et +0,5 pour `nudge`. Pour `fx`, les indices de 0 à 4 sélectionnent le son sec, Echo, Delay, Reverb ou Flanger.
- Un `jog` envoie des CC relatifs en complément à deux. Les valeurs 1 à 63 avancent et 65 à 127 reculent. 0 et 64 relâchent le geste. Après 80 ms sans mouvement, le contrôleur logiciel demande aussi le relâchement. `value` règle la sensibilité par cran en trames source pour `scratch` (1 à 4 096) ou en variation de vitesse pour `nudge` (0,0001 à 0,5).
- `led` est facultatif et vaut `false` par défaut. Pour `play`, `cue`, `pfl`, `loop`, `slip`, `lock`, `keyLock`, `previewPlay`, `hot` ou `fx`, le retour reprend le canal et le numéro du bouton et émet 0 ou 127.

## En cas de perte

Le retrait du port, une nouvelle génération de titre ou la saturation de la file réinitialisent la reprise des curseurs et neutralisent les gestes temporaires concernés. L’arrêt général a une voie prioritaire. Les anciens appuis sont ignorés. Le retrait du port n’arrête pas un titre lancé normalement.

Le pilote tente de retrouver le même port si les identifiants USB et le numéro de série concordent. Les identifiants restent en mémoire, localement. Si le système réattribue le numéro ALSA ou si l’identité ne peut être vérifiée, sélectionnez le bon port puis reconnectez à l’arrêt. Le débranchement d’un câble DIN laissant l’interface USB connectée peut rester invisible.

## Validation

Depuis le workspace, exécutez `cargo test --locked -p genvirtual-dj --lib midi::`. Les tests en mémoire couvrent le décodage, les commandes obsolètes, la perte du port, la saturation, les gestes, la reprise des valeurs et les écritures LED partielles. Les messages sont traités par le contrôleur applicatif, sans horodatage MIDI à la trame du pilote.

La qualification sur matériel reste à effectuer. En simulation, vérifier d’abord le rattrapage des faders, les LED, la vitesse neutre, puis le retrait USB pendant un maintien CUE ou un nudge. Contrôler que l’autre platine continue, que les gestes sont relâchés et que la reconnexion ne déplace aucun réglage. Mesurer ensuite la latence sur le profil audio réel à faible niveau.

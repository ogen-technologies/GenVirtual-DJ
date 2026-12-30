# Contribuer à GenVirtual DJ

Vous pouvez aider dès votre première transition. Les contributions en français et en anglais sont bienvenues. Feedback and pull requests in English are welcome.

| Votre point de départ | Une première contribution utile |
|---|---|
| Vous découvrez le mix | Suivez le [premier essai](README.md#votre-première-transition). Dites-nous à quel moment vous avez hésité et ce que vous cherchiez à faire. |
| Vous mixez déjà | Essayez un raccourci, une transition ou un [profil audio](docs/UI.md#diagnostic-des-sorties). Décrivez le résultat attendu au casque et sur les enceintes. |
| Vous écrivez ou traduisez | Corrigez un terme peu clair ou une étape qui manque dans le [guide de mixage](docs/UI.md). |
| Vous développez | [Construisez la console](docs/INSTALLATION.md#construire) et suivez le [trajet d’un clic dans le moteur](docs/ARCHITECTURE.md). Les exercices permettent de tester sans carte son ni bibliothèque personnelle. |

## Signaler un problème

Cherchez d’abord dans les [tickets existants](https://github.com/ogen-technologies/GenVirtual-DJ/issues). Indiquez la version, le mode de lancement, les étapes, le résultat attendu et le résultat observé. Reproduisez le défaut avec les exercices intégrés si possible. Pour une faille de sécurité, suivez la [procédure confidentielle](SECURITY.md).

Pour [suggérer une amélioration](https://github.com/ogen-technologies/GenVirtual-DJ/issues/new/choose), partez d’un moment concret du mix. Un exemple utile serait « Pendant que A joue, je veux vérifier le premier temps de B sans détourner les yeux des deux ondes. »

## Proposer une modification

Partez de `main` et gardez un changement cohérent par demande. Une correction gagne à inclure un test reproduisant le défaut. Pour une évolution du moteur, décrivez le scénario, la fréquence, le quantum et les mesures avant et après. Distinguez les résultats simulés des observations sur matériel.

- `core/` contient le moteur Rust sans Qt ni codec. Le rappel audio reste sans allocation, verrou bloquant ou accès disque.
- `media/` prend en charge les formats locaux, l’analyse et la bibliothèque. Les médias d’origine sont conservés.
- `src/` contient le contrôleur, les pilotes, les outils en ligne de commande et le pont Qt. `ui/` porte l’interface QML et `resources/` les SVG.
- `tests/` vérifie les parcours entre composants. `packaging/` et `tools/` servent à tester et à produire les archives.

Gardez le verrou Cargo à jour si les dépendances changent. Documentez les décisions d’architecture dans [DECISIONS.md](docs/DECISIONS.md) et les contrôles de référence dans [VALIDATION.md](docs/VALIDATION.md).

## Contrôles locaux

Pour commencer sans Qt, essayez `cargo test --locked -p gv-core`. La commande `cargo test --locked --workspace -- --test-threads=1` étend le contrôle au catalogue et à l’application sans interface.

Pour le bureau, exécutez les commandes suivantes à la racine du dépôt avec les dépendances du guide installées. Le premier contrôle fonctionne sans réseau. Il rapproche le périmètre Git des sources distribuées, y compris les nouveaux fichiers non ignorés.

```sh
python3 -B tools/check-project.py
python3 -B tools/test_stage.py
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --features ui-test -- --test-threads=1
/usr/lib/qt6/bin/qmllint -I target/cxxqt/qml_modules ui/*.qml
cargo test --locked -p gv-media -- --ignored --test-threads=1
```

Le parcours Qt utilise un écran virtuel et des répertoires isolés. Le test du pilote construit une petite bibliothèque C dans un dossier temporaire où le chargement de code doit être autorisé. Pour un changement du lanceur, de l’icône ou des guides distribués, vérifiez [le paquet et ses archives](docs/INSTALLATION.md#paquet-ubuntu-et-archives). Les essais longs et matériels suivent le [protocole de validation](docs/VALIDATION.md).

## Données et droits

Avant envoi, relisez `git diff --cached` et la liste des fichiers. Placez les essais personnels hors du dépôt ou sous `.local/`. Retirez les noms de personnes, chemins privés et identifiants des captures. Les rapports locaux et playlists peuvent contenir ces informations.

Les contributions originales suivent la [GNU GPL version 3 ou ultérieure](LICENSE), avec l’exception de métadonnées expliquée dans les [notices](docs/LICENCES.md). N’ajoutez que des éléments que vous pouvez partager sous ces conditions. Documentez l’origine et les licences de toute nouvelle dépendance.

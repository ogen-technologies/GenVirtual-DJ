# Installer GenVirtual DJ sur Ubuntu

Le paquet cible **Ubuntu 26.04 LTS sur PC 64 bits (amd64)**. Il installe l’application, son icône, le lanceur du bureau, la fiche AppStream et les guides hors ligne. APT gère les dépendances, les mises à jour locales et le retrait.

Consultez les [versions sur GitHub](https://github.com/ogen-technologies/GenVirtual-DJ/releases). Quand un paquet est proposé avec une version, choisissez le fichier qui se termine par `_amd64.deb`. Si seuls les fichiers source sont disponibles, suivez le parcours de compilation ci-dessous.

- **Vous avez un fichier `.deb` de GenVirtual DJ** → [Installer le paquet](#installer-le-paquet).
- **Vous avez téléchargé le code depuis GitHub** → [Construire le paquet](#construire). Le ZIP du code source contient le projet à compiler.
- **Vous avez déjà installé GenVirtual DJ** → [Épingler au dock et essayer](#épingler-au-dock-et-essayer).

## Installer le paquet

**Avec la souris.** Dans **Fichiers**, ouvrez le `.deb` avec le **Centre d’applications** si Ubuntu vous le propose. Vérifiez le nom GenVirtual DJ et sélectionnez **Installer**. Une fois l’installation terminée, [retrouvez l’icône dans les applications](#épingler-au-dock-et-essayer).

**Avec le terminal.** Dans le dossier du `.deb`, faites un clic droit sur le fond, puis **Ouvrir dans un terminal**. Utilisez le nom exact du fichier reçu. Par exemple, pour la révision locale 2 de la rc.5, tapez la commande suivante.

```sh
sudo apt install ./genvirtual-dj_1.0.0~rc.5-2_amd64.deb
```

Pour une autre révision, tapez `sudo apt install ./genvirtual-dj_` puis utilisez **Tab** pour compléter le nom. Le préfixe `./` indique à APT de lire le fichier local. Vérifiez le nom du paquet et les changements proposés avant de confirmer. Si le fichier `.deb.sha256` correspondant est fourni, vous pouvez contrôler le téléchargement au préalable avec `sha256sum --check genvirtual-dj_1.0.0~rc.5-2_amd64.deb.sha256`.

## Épingler au dock et essayer

1. Appuyez sur **Super** (la touche avec le logo du système) et cherchez **GenVirtual DJ** dans les applications.
2. Faites un clic droit sur l’icône du disque bleu avec le centre orange. Choisissez **Épingler au dock**. Selon le bureau GNOME, l’action peut s’appeler **Épingler au Dash**.
3. Cliquez sur l’icône pour ouvrir votre bibliothèque. Le clic droit offre aussi les actions **Essayer avec deux morceaux** et **Vérifier les sorties audio**.
4. Pour un premier essai, choisissez **Essayer avec deux morceaux**. Baissez le volume, vérifiez la sortie affichée, cliquez sur **Écouter**, puis sur **Lecture** sur A. [Faites votre première transition](../README.md#votre-première-transition).

Le raccourci d’exercice ouvre une session sans reprise automatique, comme `genvirtual-dj --demo`. Pour garder le journal de session, lancez normalement l’application et passez par **F10 → Charger les exercices**. Pour votre musique, glissez un titre sur une platine ou choisissez **Importer un dossier**.

**L’icône manque ou apparaît en double ?** Fermez les fenêtres de test. Vérifiez l’installation avec `dpkg-query -W genvirtual-dj`. Relancez depuis le menu Applications. Si un ancien favori ouvrait une copie du binaire, désépinglez-le et épinglez l’entrée de ce menu. Le simple lancement depuis `target/release/` ne crée aucune entrée de bureau.

**Vous ne trouvez pas la sortie voulue ?** Le [guide audio](UI.md#diagnostic-des-sorties) détaille les profils stéréo, casque USB et quatre sorties.

## Mettre à jour ou désinstaller

Avant la mise à jour, terminez toute prise, utilisez **Exporter les données…** et quittez GenVirtual DJ. Installez le nouveau `.deb` avec la même commande APT et son nouveau nom. Le paquet local ne configure aucun dépôt de mises à jour.

Pour retirer le programme et son lanceur, utilisez `sudo apt remove genvirtual-dj`. La [bibliothèque et les sets](UI.md#données-locales) restent dans votre profil. Vos morceaux et vos enregistrements restent à leur emplacement.

## Construire

Ces étapes concernent uniquement la construction depuis les sources. Sur Ubuntu 26.04 avec le dépôt Universe activé, préparez les outils dans un terminal.

```sh
sudo apt update
sudo apt install git ca-certificates build-essential pkg-config lld python3 \
  qt6-declarative-dev qt6-qpa-plugins qt6-svg-plugins qt6-wayland fonts-ubuntu \
  ffmpeg librubberband3 libasound2t64 pipewire-bin pipewire-jack wireplumber \
  dpkg-dev binutils desktop-file-utils appstream tzdata xz-utils
```

Utilisez [rustup](https://rustup.rs/) pour Rust 1.99.0. Sur un poste sans Rust, Ubuntu propose `sudo apt install rustup`. Vérifiez d’abord les changements proposés par APT si une chaîne Rust ou une configuration audio existe déjà. Le dépôt fixe Rust, Rustfmt et Clippy dans `rust-toolchain.toml`.

```sh
git clone https://github.com/ogen-technologies/GenVirtual-DJ.git
cd GenVirtual-DJ
```

Depuis un dossier déjà téléchargé, commencez directement dans le répertoire contenant `Cargo.toml` et `tools/`. Les commandes suivantes produisent le paquet et son empreinte dans `dist/`. Lancez-les avec votre compte habituel.

```sh
rustup show active-toolchain
rustc --version
qmake6 -query QT_VERSION
cargo fetch --locked --target x86_64-unknown-linux-gnu
tools/package-deb.sh --build --revision 2
```

À la fin, le programme affiche la commande APT adaptée au fichier créé. Pour cette révision, depuis la racine du dépôt, utilisez `sudo apt install ./dist/genvirtual-dj_1.0.0~rc.5-2_amd64.deb`. Passez ensuite à [l’épinglage au dock](#épingler-au-dock-et-essayer).

Pour essayer le binaire avant installation, utilisez `./target/release/genvirtual-dj --demo`. Pour compiler uniquement le binaire, utilisez `tools/build-release.sh`. Si le système manque de modules QML pour un lancement direct, installez le paquet construit afin qu’APT résolve les dépendances d’exécution.

La construction de référence utilise Qt 6.10.2, CXX-Qt 0.10, FFmpeg 8 et Python 3.11 ou supérieur. Sur une machine avec plusieurs versions de Qt, définissez `QMAKE` sur le chemin de `qmake6`. Après téléchargement des dépendances, `CARGO_NET_OFFLINE=true` permet de réutiliser le cache.

## Paquet Ubuntu et archives

Pour les personnes qui distribuent ou testent une révision, les commandes suivantes vérifient l’intégration au bureau, préparent les sources correspondantes et contrôlent les trois archives. Le test du bureau utilise les paquets `python3-gi`, `python3-gi-cairo`, `gir1.2-gtk-3.0`, `gir1.2-rsvg-2.0` et `hicolor-icon-theme`. Il extrait le paquet dans un dossier temporaire et lance la console hors écran avec les bibliothèques du système.

```sh
python3 -B tools/check-project.py
tools/package-deb.sh --check
/usr/bin/python3 -B tools/check-ubuntu.py --revision 2
python3 -B tools/package-source.py --revision 2
python3 -B tools/package-diagnostics.py --revision 2
python3 -B tools/check-release.py --local-build --revision 2
```

Gardez le même numéro de révision pour le paquet et les archives. Si les fichiers de la révision 2 existent avec un contenu différent, passez à 3 pour toute la série. La création préserve les fichiers existants. Pour assembler un binaire déjà compilé, omettez `--build`. Le contrôle `--check` valide les ressources et les notices à partir du cache Cargo sans fabriquer de paquet.

Le contrôle local compare le binaire recompilé à celui du paquet. Le contrôle de [la livraison de référence](VALIDATION.md#vérifier-la-distribution) utilise les noms sans suffixe de révision et compare aussi l’empreinte au rapport de qualification. Distribuez le paquet avec ses [sources et notices](LICENCES.md) correspondantes. Pour travailler sur le moteur sans interface graphique, consultez le [guide de contribution](../CONTRIBUTING.md).

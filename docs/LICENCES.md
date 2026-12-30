# GenVirtual DJ · licences et provenance

## Licence du projet

Copyright © 2026 les contributeurs de GenVirtual DJ.

GenVirtual DJ est un logiciel libre. Vous pouvez le redistribuer et le modifier selon les termes de la licence publique générale GNU publiée par la Free Software Foundation, dans sa version 3 ou toute version ultérieure à votre choix (`GPL-3.0-or-later`). Le programme est fourni sans garantie, y compris sans garantie implicite de qualité marchande ou d’adéquation à un usage particulier.

Le [texte intégral de la licence](../LICENSE) est aussi disponible avec `genvirtual-dj --license` et dans **F1 → Licence**. La version anglaise de la licence fait foi. Dans le paquet Ubuntu, elle se trouve sous `/usr/share/doc/genvirtual-dj/LICENSE`.

| Élément | Provenance et conditions |
|---|---|
| Code et outils | Rust, C++, C, QML, scripts, tests et fichiers de construction propres à GenVirtual DJ sous GPL-3.0-or-later. |
| Identité et démonstration | Les SVG de `resources/`, les exercices synthétiques générés par `src/demo.rs`, les signaux de diagnostic et les autres éléments originaux du projet suivent la même licence. |
| Documentation | Guides, captures de la console, cas de référence et rapports numériques fournis ici sous la même licence. Les mentions de prototypes privés dans les rapports datés décrivent l’état des versions précédentes. |
| AppStream | Métadonnées descriptives du fichier `*.metainfo.xml.in` sous [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/). Le champ `project_license` décrit la licence de l’application. |
| Éléments tiers | Les licences et mentions d’origine des dépendances restent applicables à chacune. Les noms de matériels et de logiciels tiers identifient les produits concernés. |

Les références graphiques de GenJey Studio ont servi à étudier les usages. Ses captures, son fichier de thème et ses logos ne font pas partie de cette distribution. Les images du dépôt montrent la console GenVirtual DJ et ses propres exercices. Les médias importés, les prestations enregistrées et les données de l’utilisateur restent hors du dépôt.

## Redistribution

Pour distribuer un binaire, conservez les mentions et le texte de la licence. Fournissez le code source correspondant, avec le verrou Cargo et les scripts de construction. Le processus du projet prévoit de joindre à chaque paquet Ubuntu son archive source de même version et leurs sommes de contrôle. Pour une version modifiée, documentez les changements et leur date, mettez à jour les notices et fournissez les sources correspondant exactement au binaire modifié. Consultez notamment les sections 4 à 6 de la GPL.

Les conditions de [Rubber Band](https://breakfastquay.com/rubberband/license.html) permettent l’usage sous GNU GPL version 2 ou ultérieure. Le projet retient la voie GPL et utilise les composants libres de [Qt](https://doc.qt.io/qt-6/licensing.html). Si vous redistribuez vous-même des bibliothèques ou des exécutables normalement fournis par Ubuntu, vérifiez aussi les obligations propres à ces composants et à leur configuration.

## Inventaire hors ligne

Dans le paquet installé, le répertoire `/usr/share/doc/genvirtual-dj/` contient cette notice sous le nom `copyright`. Les fichiers complémentaires sont générés depuis le verrou Cargo et la chaîne utilisés pour l’édition de bureau Linux amd64. Le paquet local utilise une adresse non distribuable dans son champ Maintainer pour ne pas exposer d’adresse personnelle. Le [suivi du projet](https://github.com/ogen-technologies/GenVirtual-DJ/issues) reçoit les rapports ordinaires.

| Fichier | Contenu |
|---|---|
| `cargo-licences.tsv` | Nom, version, rôle et expression de licence de chaque dépendance Cargo retenue |
| `notices.txt.gz` | Notices et textes fournis par les archives, mentions de SQLite et en-têtes SPDX lorsqu’une archive ne contient pas de texte autonome |
| `rust-library.html.gz` | Notice originale des bibliothèques standard de la chaîne Rust |

Le script `tools/package-deb.sh` interroge Cargo hors ligne, avec le verrou et la fonctionnalité `desktop`. Le rôle `normal` désigne le graphe hors macros procédurales. Le rôle `build` regroupe le complément nécessaire à la construction. Un graphe décrit les dépendances sélectionnées et ne mesure pas la présence de chaque fonction dans le binaire optimisé. Les textes en amont restent applicables à leurs composants respectifs.

## Dépendances Cargo de la version 1.0.0-rc.5

Les tableaux regroupent les expressions équivalentes. Le fichier TSV du paquet conserve les versions et libellés exacts. La bibliothèque standard de Rust 1.99.0 est accompagnée de sa propre liste d’exceptions et de composants tiers.

| Licence déclarée | Dépendances normales |
|---|---|
| MIT OR Apache-2.0 | anyhow, bitflags, block-buffer, cfg-if, cpufeatures, crypto-common, cxx, cxx-qt, cxx-qt-lib, digest, fallible-iterator, fallible-streaming-iterator, fastrand, getrandom, hashbrown, hashlink, itoa, libc, link-cplusplus, num-complex, num-integer, num-traits, once_cell, primal-check, rtrb, rustfft, serde, serde_core, serde_json, sha2, smallvec, static_assertions, strength_reduce, tempfile, thiserror, transpose, typenum |
| MIT | generic-array, libsqlite3-sys, rusqlite, zmij |
| Apache-2.0 | hound |
| ISC | libloading |
| Zlib | foldhash |
| Unlicense OR MIT | memchr |
| Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux-raw-sys, rustix |

| Licence déclarée | Construction et macros |
|---|---|
| MIT OR Apache-2.0 | autocfg, cc, clang-format, cxx-gen, cxx-qt-build, cxx-qt-gen, cxx-qt-macro, cxxbridge-flags, cxxbridge-macro, equivalent, find-msvc-tools, indexmap, indoc, jobserver, pkg-config, proc-macro2, qt-build-utils, quote, semver, serde_derive, shlex, syn 2 et 3, thiserror-impl, unicode-segmentation, unicode-width 0.1 et 0.2, vcpkg, version_check |
| Apache-2.0 | codespan-reporting 0.11 et 0.13 |
| MIT | convert_case, which |
| Unlicense OR MIT | termcolor |
| (MIT OR Apache-2.0) AND Unicode-3.0 | unicode-ident |

Les archives CXX-Qt 0.10.0 identifient Klarälvdalens Datakonsult AB, membre du groupe KDAB. Le collecteur conserve leurs mentions SPDX. Pour les archives sans texte autonome qui proposent Apache-2.0, il joint le texte fourni par Ubuntu. SQLite 3.54.1 est compilé depuis l’amalgame C inclus dans libsqlite3-sys 0.39.1. La déclaration des auteurs de cet amalgame figure séparément de la licence MIT des liaisons Rust.

## Composants fournis par Ubuntu

Les bibliothèques partagées, les modules QML et les exécutables suivants sont fournis par les paquets système. Le paquet applicatif embarque son binaire, ses ressources et ses notices. Il ne contient aucune copie privée des bibliothèques Qt ou de FFmpeg. Les indications ci-dessous viennent des notices Debian des paquets locaux de référence. Les variantes par fichier et les licences des dépendances transitives restent détaillées dans `/usr/share/doc/<paquet>/copyright`.

| Composants | Liaison et mentions principales |
|---|---|
| Qt 6.10.2, Quick, Shapes, QML, Controls, Dialogs, Layouts, SVG, QPA et Wayland | Liaison dynamique et modules installés. Notices des familles Qt Base, Declarative, SVG et Wayland, notamment LGPL-3 ou GPL-2, avec exceptions et composants tiers |
| PipeWire-JACK | Bibliothèque JACK chargée à l’exécution. Le lanceur du bureau ouvre directement le binaire. Notices Expat et LGPL-2.1+ du paquet `pipewire-jack` |
| `pw-dump` | Lecture locale des métadonnées et ports via le programme du paquet Ubuntu `pipewire-bin`. Licence et notices dans `/usr/share/doc/pipewire-bin/copyright` |
| JACK natif, sur demande | Bibliothèque cliente système, notamment LGPL-2.1+ dans `libjack-jackd2-0` |
| Rubber Band 4.0.0 | Chargement dynamique de `librubberband.so.3` pour le verrou tonal. La notice `/usr/share/doc/librubberband3/copyright` indique GPL-2+ pour le composant principal de Chris Cannam et Particular Programs Ltd, avec des mentions supplémentaires selon les fichiers. |
| ALSA MIDI | Chargement dynamique de `libasound.so.2`, paquet `libasound2t64`, LGPL-2.1+ |
| FFmpeg et ffprobe 8 | Processus locaux séparés. Le paquet Ubuntu de référence active les composants GPL. Vérifier sa notice, qui distingue notamment LGPL-2.1+ et GPL-2+ |
| libc6, libgcc-s1 et libstdc++6 | Bibliothèques d’exécution système. Voir les mentions glibc et GCC, dont les exceptions applicables aux bibliothèques d’exécution |

Pour consulter les textes communs hors ligne, Ubuntu fournit notamment `/usr/share/common-licenses/Apache-2.0`, `/usr/share/common-licenses/LGPL-3` et `/usr/share/common-licenses/GPL-3`.

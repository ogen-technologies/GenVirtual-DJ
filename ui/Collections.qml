pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts

Sheet {
    id: panel
    objectName: "collections"
    width: Math.min(714, parent.width - 28)
    height: Math.min(parent.height - 24, frame.implicitHeight + 2 * padding)
    padding: parent.width < 850 ? 14 : 18
    readonly property var state: studio.state
    readonly property bool writable: !state.readOnly
    readonly property string readOnlyReason: writable ? "" : "Bibliothèque en lecture seule"
    readonly property var list: studio.playlists[chooser.currentIndex] || null
    readonly property var set: studio.sets[setChooser.currentIndex] || null
    readonly property bool dynamic: list?.query != null
    readonly property bool stable: !studio.pageBusy && !studio.pageError && query === state.queryText
        && mode === state.library && offset === state.pageOffset
    readonly property bool canAppend: stable && !!track && studio.tracks.some(t => t.id === track.id)
    readonly property string appendReason: readOnlyReason || (!list ? "Créer une playlist ordonnée"
        : dynamic ? "Une playlist dynamique suit ses filtres"
        : !track ? "Sélectionner un titre dans la bibliothèque"
        : exercise(track.id) ? "Sélectionner un fichier local pour l’ajouter à une playlist"
        : !canAppend ? "Vérifier la sélection dans la bibliothèque" : "")
    readonly property string saveReason: readOnlyReason || (studio.preview.dirty || studio.preview.saving
        ? "Enregistrer ou abandonner le brouillon de la fiche"
        : state.decks.some(d => d.loading) ? "Attendre la fin du chargement des platines" : "")
    readonly property string freezeReason: saveReason || (state.decks.some(d => exercise(d.id))
        ? "Pour figer le set, remplacer les exercices des platines et de la file par des titres locaux." : "")
    readonly property string openReason: saveReason || (!set ? "Aucun set à ouvrir"
        : set.revision === 0 ? "Set illisible · restaurer une sauvegarde"
        : state.recording ? "Terminer la prise avant d’ouvrir un set"
        : studio.previewActive || state.decks.some((d, i) => d.playing || studio.busy(i))
          ? "Arrêter les platines et la préécoute, puis attendre la fin des commandes" : "")
    readonly property string token: state.m3uToken ?? ""
    readonly property var m3u: checking && token && token !== formerToken ? state.m3u : null
    readonly property int importable: m3u ? m3u.total - m3u.missing : 0
    readonly property string notice: state.error ? state.notice : studio.hint || state.notice
    property int page: 0
    property var track: null
    property string query: ""
    property string mode: ""
    property int offset: 0
    property bool checking: false
    property string formerToken: ""
    property string formerNotice: ""
    property var creating: null
    property string copyName: ""
    onPageChanged: scroll.contentItem.contentY = 0
    function exercise(id) {
        return id === "demo-a" || id === "demo-b"
    }
    function showPage(setsPage, track, query) {
        this.track = track
        this.query = query
        mode = state.library
        offset = state.pageOffset
        page = setsPage ? 1 : 0
        checking = false
        creating = null
        copyName = ""
        formerNotice = notice
        listName.clear()
        setName.clear()
        chooser.currentIndex = Math.max(0, studio.playlists.indexOf(studio.playlist))
        chooseCurrentSet()
        scroll.contentItem.contentY = 0
        open()
    }
    function chooseCurrentSet() {
        setChooser.currentIndex = Math.max(0, studio.sets.findIndex(s => s.id === state.setId))
    }
    function create(dynamicFilter) {
        const name = listName.text.trim()
        creating = {name, filter: dynamicFilter ? query : null, ids: studio.playlists.map(p => p.id)}
        studio.send("listCreate", 0, dynamicFilter ? 1 : 0, name)
    }
    function saveCopy(freeze) {
        copyName = setName.text.trim()
        studio.send(freeze ? "freeze" : "saveAs", 0, 0, copyName)
    }
    function reveal(item) {
        const pane = scroll.contentItem as Flickable
        if (!pane) return
        const top = item.mapToItem(body, 0, 0).y
        if (top < pane.contentY) pane.contentY = Math.max(0, top - 4)
        else if (top + item.height > pane.contentY + scroll.availableHeight)
            pane.contentY = Math.max(0, top + item.height - scroll.availableHeight)
    }
    // Une création force un rafraîchissement du catalogue. Retrouver la
    // nouvelle liste par son identifiant, même si deux noms sont identiques.
    Connections {
        target: panel.studio
        function onPlaylistsChanged() {
            if (!panel.visible || !panel.creating) return
            const job = panel.creating
            const index = panel.studio.playlists.findIndex(p => !job.ids.includes(p.id)
                && p.name === job.name && p.query === job.filter)
            if (index < 0) return
            panel.creating = null
            if (listName.text.trim() === job.name) listName.clear()
            const id = panel.studio.playlists[index].id
            Qt.callLater(() => chooser.currentIndex = panel.studio.playlists.findIndex(p => p.id === id))
        }
        function onSetsChanged() {
            if (!panel.visible || !panel.copyName || panel.state.setName !== panel.copyName) return
            if (setName.text.trim() === panel.copyName) setName.clear()
            panel.copyName = ""
            Qt.callLater(panel.chooseCurrentSet)
        }
    }
    FileDialog {
        id: source
        title: "Examiner une playlist locale"
        nameFilters: ["Playlist UTF-8 (*.m3u8 *.M3U8)", "Tous les fichiers (*)"]
        onAccepted: {
            panel.formerToken = panel.token
            panel.formerNotice = panel.notice
            panel.checking = true
            panel.studio.send("m3uPreview", 0, 0, selectedFile)
        }
    }
    FileDialog {
        id: output
        property real listId: -1
        fileMode: FileDialog.SaveFile
        title: "Exporter vers un nouveau fichier"
        defaultSuffix: "m3u8"
        nameFilters: ["Playlist UTF-8 (*.m3u8)"]
        onAccepted: panel.studio.send("m3uExport", 0, listId, selectedFile)
    }
    component Action: Btn {
        id: action
        onActiveFocusChanged: if (activeFocus) panel.reveal(action)
    }
    component Input: Field {
        id: input
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        maximumLength: 96
        Accessible.name: placeholderText
        enabled: panel.writable
        onActiveFocusChanged: if (activeFocus) panel.reveal(input)
    }
    component Choice: ComboBox {
        id: choice
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.preferredWidth: 200
        Layout.preferredHeight: 32
        leftPadding: 8
        rightPadding: 26
        textRole: "name"
        enabled: count > 0
        onActiveFocusChanged: if (activeFocus) panel.reveal(choice)
        background: Rectangle {
            radius: 4
            border.color: choice.visualFocus ? panel.studio.accent : panel.studio.border
            color: choice.hovered && choice.enabled ? panel.studio.raised : panel.studio.well
        }
        indicator: Glyph {
            width: 15
            height: width
            x: choice.width - width - 8
            y: (choice.height - height) / 2
            name: "down"
            ink: panel.studio.muted
        }
        contentItem: Tx { text: choice.displayText; dim: !choice.enabled; strong: choice.enabled }
    }
    component Note: Tx {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        wrapMode: Text.Wrap
        size: 12
        dim: true
    }
    component Section: Tx {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        strong: true
        size: 14
    }
    component Rule: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: panel.studio.grid
    }
    contentItem: ColumnLayout {
        id: frame
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            Repeater {
                model: ["Playlists", "Sets", "M3U8"]
                Btn {
                    required property int index
                    required property string modelData
                    objectName: "collectionPage" + index
                    text: modelData
                    symbol: ["list", "mix", "folder"][index]
                    active: index === panel.page
                    toggle: true
                    flat: true
                    onClicked: panel.page = index
                }
            }
            Item { Layout.fillWidth: true }
            Tx {
                text: panel.readOnlyReason
                color: panel.studio.amber
                size: 12
                visible: !panel.writable
            }
            Btn { symbol: "close"; flat: true; tip: "Fermer · Échap"; onClicked: panel.close() }
        }
        Rule {}
        ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: body.implicitHeight
            Layout.minimumHeight: 0
            contentWidth: availableWidth
            clip: true
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ColumnLayout {
                id: body
                width: scroll.availableWidth
                spacing: 10
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: panel.page === 0
                    spacing: 9
                    RowLayout {
                        Section { text: panel.list ? (panel.dynamic ? "Playlist dynamique" : "Playlist ordonnée") : "Aucune playlist" }
                        Tx {
                            text: panel.track ? "Sélection  ·  " + panel.track.title : "Aucun titre sélectionné"
                            color: panel.track ? panel.studio.accent : panel.studio.muted
                            Layout.maximumWidth: panel.width * 0.58
                        }
                    }
                    RowLayout {
                        Choice {
                            id: chooser
                            objectName: "listChooser"
                            Accessible.name: "Playlist"
                            model: panel.studio.playlists
                            displayText: count ? currentText : "Créer une première playlist ci-dessous"
                        }
                        Action {
                            objectName: "showList"
                            text: "Afficher"
                            enabled: !!panel.list
                            disabledReason: "Choisir une playlist à afficher"
                            onClicked: {
                                panel.studio.send("library", 0, 0, "list:" + panel.list.id)
                                panel.close()
                            }
                        }
                        Action {
                            objectName: "listAppend"
                            text: "Ajouter le titre"
                            symbol: "plus"
                            enabled: !panel.appendReason
                            disabledReason: panel.appendReason
                            filled: enabled
                            onClicked: if (panel.studio.validRow(panel.state.querySeq, panel.track.id))
                                panel.studio.send("listAppend", 0, panel.list.id, panel.track.id)
                        }
                    }
                    Note {
                        text: panel.dynamic ? "Filtre  ·  " + panel.list.query
                            : !panel.list ? "Une liste ordonnée garde les répétitions. Un filtre suit les changements de la bibliothèque."
                            : panel.exercise(panel.track?.id) ? "Pour ajouter un titre à la playlist, sélectionner un fichier local dans la bibliothèque."
                            : "Les répétitions sont conservées. Pour déplacer un titre, effacer la recherche puis utiliser Alt + ↑ ou ↓."
                        maximumLineCount: 2
                    }
                    RowLayout {
                        visible: !!panel.list
                        Action {
                            text: "Envoyer dans la file"
                            symbol: "queue"
                            enabled: !!panel.list && !panel.state.frozen
                            disabledReason: "Créer une copie de travail du set pour remplacer la file"
                            onClicked: {
                                const list = panel.list
                                panel.studio.question("Remplacer la file ?", "La file sera remplacée par « " + list.name
                                    + " ». Les platines continueront à jouer.", "Remplacer", () => panel.studio.send("listQueue", 0, list.id))
                            }
                        }
                        Item { Layout.fillWidth: true }
                        Action {
                            text: "Supprimer la playlist"
                            flat: true
                            enabled: !!panel.list && panel.writable
                            disabledReason: panel.readOnlyReason
                            onClicked: {
                                const list = panel.list
                                panel.studio.question("Supprimer cette playlist ?", "« " + list.name + " » sera supprimée. Les fichiers audio restent intacts.",
                                    "Supprimer", () => panel.studio.send("listDelete", 0, list.id))
                            }
                        }
                    }
                    Rule {}
                    Section { text: "Nouvelle playlist" }
                    RowLayout {
                        Layout.fillWidth: true
                        Input {
                            id: listName
                            objectName: "listName"
                            placeholderText: "Nom de la playlist"
                            onAccepted: if (newList.enabled) newList.click()
                        }
                        Action {
                            id: newList
                            objectName: "listCreate"
                            text: "Créer une liste"
                            enabled: panel.writable && !!listName.text.trim()
                            disabledReason: panel.readOnlyReason || "Donner un nom à la playlist"
                            filled: enabled && !panel.query
                            onClicked: panel.create(false)
                        }
                        Action {
                            objectName: "listFilter"
                            text: "Mémoriser le filtre"
                            enabled: newList.enabled && !!panel.query && panel.stable
                            disabledReason: panel.readOnlyReason || (!panel.query ? "Filtrer d’abord la bibliothèque"
                                : !panel.stable ? "Attendre les résultats de la recherche" : "Donner un nom au filtre")
                            filled: enabled
                            onClicked: panel.create(true)
                        }
                    }
                    Note {
                        text: panel.query ? "Recherche à mémoriser  ·  " + panel.query
                            : "Exemples de recherche   bpm:120-128 tag:soir     key:Am     énergie:0.2-0.8     disponible:oui     favori:non"
                        maximumLineCount: 2
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: panel.page === 1
                    spacing: 9
                    RowLayout {
                        Section { text: "Set courant  ·  " + (panel.state.setName || "Sans titre") }
                        Tx {
                            text: panel.state.frozen ? "Version figée" : "Version de travail"
                            color: panel.state.frozen ? panel.studio.amber : panel.studio.accent
                            strong: true
                        }
                        Action {
                            objectName: "saveCurrent"
                            symbol: "save"
                            text: "Enregistrer"
                            visible: !!panel.state.setId && !panel.state.frozen
                            enabled: !panel.saveReason
                            disabledReason: panel.saveReason
                            onClicked: panel.studio.send("save")
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 16
                        Repeater {
                            model: 2
                            Tx {
                                required property int index
                                text: panel.studio.letter(index) + "   " + (panel.state.decks[index].title || "Aucun titre")
                                color: panel.studio.deckColor(index)
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Layout.preferredWidth: 1
                            }
                        }
                    }
                    Rule {}
                    Section { text: "Nouvelle version" }
                    RowLayout {
                        Input {
                            id: setName
                            objectName: "setName"
                            placeholderText: "Nom du nouveau set"
                            onAccepted: if (copyButton.enabled) copyButton.click()
                        }
                        Action {
                            id: copyButton
                            text: "Copie de travail"
                            objectName: "saveAs"
                            enabled: !panel.saveReason && !!setName.text.trim()
                            disabledReason: panel.saveReason || "Donner un nom à la copie"
                            filled: enabled
                            onClicked: panel.saveCopy(false)
                        }
                        Action {
                            text: "Figer pour la scène"
                            objectName: "freeze"
                            symbol: "lock"
                            enabled: copyButton.enabled && !panel.freezeReason
                            disabledReason: panel.freezeReason || "Donner un nom à la version figée"
                            onClicked: panel.saveCopy(true)
                        }
                    }
                    Note {
                        text: panel.freezeReason || "Une copie de travail suit les fiches communes. Un set figé garde les versions des platines et de la file. Conserver les fichiers audio à leur emplacement."
                        color: panel.freezeReason ? panel.studio.amber : panel.studio.muted
                    }
                    Rule {}
                    Section { text: "Sets enregistrés" }
                    RowLayout {
                        Choice {
                            id: setChooser
                            objectName: "setChooser"
                            Accessible.name: "Set à ouvrir"
                            model: panel.studio.sets
                            displayText: panel.set ? panel.set.name + (panel.set.revision ? " · rév. " + panel.set.revision
                                + (panel.set.frozen ? " · figé" : "") : " · illisible") : "Aucun set enregistré"
                        }
                        Action {
                            objectName: "openSet"
                            text: "Ouvrir le set"
                            enabled: !panel.openReason
                            disabledReason: panel.openReason
                            onClicked: {
                                const set = panel.set
                                panel.studio.question("Ouvrir « " + set.name + " » ?",
                                    "Le set courant sera remplacé et les sorties seront désarmées. Enregistrer ses changements avant de continuer.",
                                    "Ouvrir", () => { panel.close(); panel.studio.send("openSet", 0, 0, set.id) })
                            }
                        }
                    }
                    Note {
                        visible: !!panel.set && !!panel.openReason && !panel.saveReason
                        color: panel.studio.amber
                        text: panel.openReason
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: panel.page === 2
                    spacing: 9
                    RowLayout {
                        Section { text: "Importer une playlist locale" }
                        Action {
                            objectName: "m3uPreview"
                            text: "Examiner un M3U8"
                            symbol: "folder"
                            filled: !panel.m3u
                            onClicked: source.open()
                        }
                    }
                    Note {
                        text: panel.m3u ? panel.importable + " sur " + panel.m3u.total + " entrées disponibles   ·   "
                            + panel.m3u.missing + " ignorées   ·   " + panel.m3u.duplicates + " répétées"
                            : panel.checking ? panel.state.error ? "Aperçu indisponible. Choisir un autre fichier ou réessayer." : "Vérification des fichiers…"
                            : "Choisir un fichier M3U8 pour vérifier les titres avant l’import. L’ordre et les répétitions sont conservés."
                        color: panel.m3u ? panel.m3u.missing ? panel.studio.amber : panel.studio.accent : panel.studio.muted
                    }
                    Tx {
                        visible: !!panel.m3u
                        text: (panel.m3u?.examples || []).slice(0, 4).join("\n")
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        maximumLineCount: 4
                        mono: true
                        size: 12
                    }
                    RowLayout {
                        visible: !!panel.m3u
                        Input {
                            id: importName
                            objectName: "m3uName"
                            readonly property string sourceName: panel.m3u?.name || ""
                            text: sourceName
                            onSourceNameChanged: text = sourceName
                            placeholderText: "Nom de la playlist importée"
                            onAccepted: if (importButton.enabled) importButton.click()
                        }
                        Action {
                            id: importButton
                            objectName: "m3uImport"
                            text: "Importer"
                            filled: enabled
                            enabled: panel.writable && !panel.state.importId && panel.importable > 0 && !!importName.text.trim()
                            disabledReason: panel.state.importId ? "Terminez l’import en cours ou arrêtez-le depuis la barre du bas."
                                : panel.readOnlyReason || (panel.importable ? "Nommer la playlist" : "Aucun fichier audio local disponible")
                            onClicked: {
                                panel.studio.send("m3uImport", 0, 0, JSON.stringify({name: importName.text.trim(), token: panel.token}))
                                panel.checking = false
                            }
                        }
                    }
                    Rule {}
                    Section { text: "Exporter une playlist" }
                    RowLayout {
                        Tx {
                            text: panel.list ? panel.list.name : "Choisir une playlist dans le premier onglet"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            color: panel.list ? panel.studio.accent : panel.studio.muted
                        }
                        Action {
                            objectName: "m3uExport"
                            text: "Exporter en M3U8"
                            symbol: "save"
                            enabled: !!panel.list
                            disabledReason: "Choisir une playlist à exporter"
                            onClicked: { output.listId = panel.list.id; output.open() }
                        }
                    }
                    Note { text: "Choisir un nouveau fichier. Seuls les chemins des titres sont exportés." }
                }
            }
        }
        Note {
            visible: !!panel.notice && (panel.notice !== panel.formerNotice || panel.state.error)
            text: panel.notice
            color: panel.state.error ? panel.studio.danger : panel.studio.muted
            maximumLineCount: 3
        }
    }
}

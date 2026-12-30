pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: library
    objectName: "catalogue"
    required property Studio studio
    // La sélection appartient à la page. Les délégués détaillés, parfois
    // coûteux à créer, ne servent que dans la bibliothèque visible.
    property bool detailedResults: !studio.stageMode
    property int stageDelay: 80
    readonly property var state: studio.state
    readonly property bool compact: width < 1040
    readonly property bool slim: width < 890
    readonly property bool compactHeader: width < 1250
    readonly property bool tight: height < 130
    readonly property bool shortHeader: width < 1150 || preparing && studio.prepared && width < 1340
    readonly property bool paginated: state.total > pageSize
    readonly property bool firstRun: !waiting && studio.tracks.length === 0 && !query && state.library === "all"
    readonly property bool hasTracks: studio.tracks.length > 0
    readonly property bool hasContext: height >= 237 && hasTracks
    readonly property string destination: preparing ? "Fiche" : "Platine " + studio.letter(studio.armed)
    readonly property string mode: state.library || "all"
    readonly property string scope: studio.playlist?.name || ({all:"Bibliothèque", favorite:"Favoris",queue:"File",history:"Historique"})[mode] || "Titres"
    readonly property int dataHeight: Math.max(0, height - header.height - columns.height - context.height)
    readonly property int pageSize: state.pageSize ?? 50
    readonly property int offset: state.pageOffset ?? 0
    readonly property int rowHeight: {
        const rows = Math.max(1, Math.floor(dataHeight / (dataHeight < 120 ? 30 : 34)))
        return Math.max(30, Math.min(42, Math.floor(dataHeight / rows)))
    }
    property int pendingRow: -1
    property string selected: ""
    // Deux vues, une seule requête, une seule sélection et la même pagination.
    // La ligne de scène n'instancie ni seconde liste ni second temporisateur.
    property Item stageResult: null
    readonly property Item resultFocus: stageResult || list
    readonly property int selectedIndex: selection ? studio.tracks.indexOf(selection) : -1
    readonly property string query: search.text.trim()
    readonly property bool waiting: debounce.running || studio.pageBusy || studio.pageError
        || query !== (state.queryText ?? "")
    readonly property string confirmedText: state.queryText ?? ""
    onConfirmedTextChanged: {
        if (!debounce.running && !studio.requestedPage && search.text !== confirmedText)
            search.text = confirmedText
    }
    onWaitingChanged: {
        if (waiting) {
            if (chip.Drag.active) chip.Drag.cancel()
        } else {
            // La réponse et les nouveaux délégués arrivent sur deux tours.
            Qt.callLater(library.focusResult)
        }
    }
    function focusResult() {
        if (waiting) return
        if (!hasTracks) {
            list.currentIndex = -1
            pendingRow = -1
            return
        }
        const index = studio.tracks.findIndex(t => library.identity(t) === library.selected)
        if (pendingRow >= 0) {
            select(Math.min(pendingRow, studio.tracks.length - 1))
            pendingRow = -1
        } else if (index >= 0) select(index)
        else if (!selected && resultFocus.activeFocus) select(0)
        else list.currentIndex = -1
    }
    function changePage(delta) {
        const nextOffset = offset + pageSize * delta
        if (waiting || nextOffset < 0 || nextOffset >= state.total) return
        pendingRow = delta > 0 ? 0 : pageSize - 1
        studio.send("page", 0, nextOffset)
        resultFocus.forceActiveFocus()
    }
    function step(delta) {
        if (waiting || !hasTracks) return
        const index = detailedResults ? list.currentIndex : selectedIndex
        if (index < 0) {
            select(delta > 0 ? 0 : studio.tracks.length - 1)
            return
        }
        const next = index + delta
        if (next < 0 || next >= studio.tracks.length) changePage(delta)
        else select(next)
    }
    function clearQuery() {
        debounce.stop()
        search.clear()
        selected = ""
        pendingRow = -1
        studio.send("search", 0, 0, "")
        search.forceActiveFocus()
    }
    function editQuery(text) {
        if (search.text !== text) search.text = text
        selected = ""
        pendingRow = -1
        debounce.restart()
    }
    function arm(deck) {
        studio.armed = deck
        resultFocus.forceActiveFocus()
    }
    function submitSearch() {
        // Entrée ou ↓ sélectionne une ligne de la réponse confirmée.
        // Seule une nouvelle validation explicite peut la charger.
        if (debounce.running || studio.pageError || query !== confirmedText) {
            studio.send("search", 0, 0, query)
            debounce.stop()
        }
        if (!selection) selected = ""
        resultFocus.forceActiveFocus()
        focusResult()
    }
    readonly property bool preparing: studio.mode === 1
    readonly property bool ordered: studio.playlist !== null && studio.playlist.query == null
    readonly property var selection: waiting ? null : studio.tracks.find(t => identity(t) === selected) || null
    function identity(track) {
        if (!track) return ""
        if (track.rowKey) return track.rowKey
        return track.entry != null ? mode + ":" + track.entry + ":" + track.id : track.id
    }
    function toggleQueue(track) {
        if (waiting || state.frozen) return
        studio.send("queue", 0, state.library === "queue" ? (track.entry ?? 0) : 0, track.id)
    }
    function prepare(play, openEditor = !play) {
        const t = selection
        if (!t || t.missing) { studio.info("Sélectionner un titre disponible"); return }
        studio.prepare(t.id, play, openEditor, t)
    }
    function activate(index) {
        if (waiting || index < 0 || index >= studio.tracks.length) return
        select(index)
        if (preparing && !studio.tracks[index].missing) prepare(false)
        else load(index, studio.armed)
    }
    function move(index, direction) {
        const t = studio.tracks[index]
        if (waiting || query || t?.entry == null || !ordered) return
        const destination = offset + index + direction
        if (destination < 0 || destination >= state.total) return
        select(index)
        studio.send("listMove", 0, destination, String(t.entry))
    }
    color: studio.panel
    clip: true
    function findTitle() {
        search.forceActiveFocus()
        search.selectAll()
    }
    function select(index) {
        if (waiting || index < 0 || index >= studio.tracks.length) return
        selected = identity(studio.tracks[index])
        if (!detailedResults) return
        list.currentIndex = index
        list.positionViewAtIndex(index, ListView.Contain)
    }
    function load(index, deck) {
        if (waiting || index < 0 || index >= studio.tracks.length) return
        const t = studio.tracks[index]
        select(index)
        if (t.missing) {
            if (studio.live(deck) || studio.busy(deck)) {
                studio.info("Retrouver le titre sur une platine hors façade et sans commande en attente")
                return
            }
            const previous = state.decks[deck].wave
            const sequence = state.querySeq
            studio.question("Fichier introuvable",
                "Choisir le fichier d’origine de « " + t.title + " ». Après vérification de son identité, le nouveau chemin sera conservé et le titre remplacera la platine " + studio.letter(deck) + ", lecture à l’arrêt.",
                "Retrouver et charger " + studio.letter(deck), () => {
                    if (!studio.validRow(sequence, t.id, t.rowKey)) return
                    if (state.decks[deck].wave !== previous || studio.live(deck) || studio.busy(deck))
                        studio.info("La platine a changé · opération annulée")
                    else studio.relocate(deck, t.id, t.title)
                }, "Ignorer")
        } else studio.requestLoad(deck, t.id, false, t.rowKey)
    }
    Timer {
        id: debounce
        objectName: "libraryDebounce"
        interval: library.studio.stageSearching ? library.stageDelay : 115
        onTriggered: library.studio.send("search", 0, 0, library.query)
    }
    component Tool: Btn {
        size: 12
        iconSize: 16
        Layout.preferredHeight: library.tight ? 30 : 32
        Layout.minimumWidth: 30
    }
    Rectangle {
        id: header
        width: parent.width
        height: library.tight ? 38 : library.height < 172 ? 40 : 44
        color: library.studio.raised
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: library.slim ? 5 : 9
            anchors.rightMargin: anchors.leftMargin
            spacing: library.compactHeader ? 4 : 7
            RowLayout {
                spacing: 2
                Repeater {
                    model: ["Bibliothèque", "Favoris", "File", "Historique"]
                    Tool {
                        required property int index
                        required property string modelData
                        readonly property string filter: ["all", "favorite", "queue", "history"][index]
                        objectName: "libraryView" + index
                        symbol: ["list", "star", "queue", "history"][index]
                        text: library.shortHeader && !active ? "" : index === 0 && library.compact ? "Titres" : modelData
                        tip: modelData
                        flat: true
                        active: library.mode === filter
                        toggle: true
                        onClicked: {
                            library.pendingRow = -1
                            library.studio.send("library", 0, 0, filter)
                        }
                    }
                }
            }
            Tool {
                objectName: "lists"
                symbol: "menu"
                text: library.slim && !active ? "" : library.studio.playlist?.name || "Listes"
                tip: "Playlists, sets et fichiers M3U8" + (library.studio.playlist ? " · " + library.studio.playlist.name : "")
                active: !!library.studio.playlist
                Layout.maximumWidth: library.slim ? 80 : library.compactHeader ? 108 : 145
                onClicked: library.studio.collections(false)
            }
            Rectangle { width: 1; height: 20; color: library.studio.border }
            Field {
                id: search
                objectName: "search"
                Layout.fillWidth: true
                Layout.preferredWidth: 265
                Layout.minimumWidth: library.slim ? 110 : 150
                Layout.preferredHeight: library.tight ? 30 : 32
                leftPadding: 30
                rightPadding: clearButton.visible ? 32 : 8
                Accessible.name: "Rechercher un titre, artiste, tempo, tonalité ou tag"
                placeholderText: width < 185 ? "Ctrl+F" : width < 315 ? "Rechercher · Ctrl+F" : "Titre, artiste, bpm:120-128, tag:soir…"
                maximumLength: 2048
                Component.onCompleted: text = library.confirmedText
                onTextEdited: library.editQuery(text)
                onAccepted: library.submitSearch()
                Keys.onDownPressed: library.submitSearch()
                Keys.onEscapePressed: list.forceActiveFocus()
                Glyph {
                    anchors.verticalCenter: parent.verticalCenter
                    x: 8
                    name: "search"
                    ink: search.activeFocus ? library.studio.accent : library.studio.muted
                    width: 16; height: 16
                }
                Btn {
                    id: clearButton
                    objectName: "clearSearch"
                    visible: search.text.length > 0
                    symbol: "close"
                    iconSize: 14
                    flat: true
                    tip: "Effacer la recherche"
                    height: 26
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    onClicked: library.clearQuery()
                }
            }
            Tool {
                objectName: "importFolder"
                enabled: !library.studio.state.importId
                disabledReason: "Terminez l’import en cours ou arrêtez-le depuis la barre du bas."
                text: library.shortHeader || library.paginated ? "" : "Importer"
                symbol: "folder"
                tip: "Importer un dossier local · WAV, MP3 et FLAC"
                onClicked: library.studio.folder()
            }
            Tool {
                objectName: "prepare"
                text: library.slim ? "" : "Préparer"
                symbol: "grid"
                enabled: !!library.selection && !library.selection.missing
                tip: "Ouvrir la fiche sans remplacer une platine · Ctrl+Entrée"
                disabledReason: library.selection?.missing ? "Retrouver le fichier avant de préparer le titre"
                    : "Sélectionner un titre disponible dans la liste"
                onClicked: library.prepare(false)
            }
            Tool {
                objectName: "backToPreview"
                visible: library.preparing && library.studio.prepared
                text: library.shortHeader ? "" : "Ma fiche"
                tip: "Retrouver « " + (library.studio.preview.title || "") + " »"
                symbol: "prev"
                onClicked: library.studio.browsing = false
            }
            RowLayout {
                visible: !library.preparing
                spacing: 3
                Tx {
                    visible: !library.slim
                    text: "Entrée"
                    dim: true; size: 11
                }
                Repeater {
                    model: 2
                    Tool {
                        required property int index
                        objectName: "destination" + library.studio.letter(index)
                        text: library.studio.letter(index)
                        toggle: true
                        active: library.studio.armed === index
                        filled: active
                        hue: library.studio.deckColor(index)
                        foreground: active ? library.studio.ink : hue
                        strong: true
                        Layout.preferredWidth: 32
                        tip: "Choisir la platine " + text + " pour Entrée · Alt+" + (index + 1)
                        onClicked: library.arm(index)
                    }
                }
            }
            RowLayout {
                spacing: 2
                visible: library.paginated
                Tool {
                    objectName: "previousPage"
                    symbol: "prev"
                    tip: "Page précédente · Page haut"
                    enabled: !library.waiting && library.offset > 0
                    disabledReason: library.waiting ? "Attendre la recherche" : "Première page"
                    onClicked: library.changePage(-1)
                }
                Tx {
                    visible: !library.slim
                    mono: true
                    size: 12
                    text: (Math.floor(library.offset / library.pageSize) + 1) + "/" + Math.ceil(library.state.total / library.pageSize)
                }
                Tool {
                    objectName: "nextPage"
                    symbol: "next"
                    tip: "Page suivante · Page bas"
                    enabled: !library.waiting && library.offset + library.pageSize < library.state.total
                    disabledReason: library.waiting ? "Attendre la recherche" : "Dernière page"
                    onClicked: library.changePage(1)
                }
            }
        }
    }

    component DataRow: Item {
        id: row
        property int rowIndex: -1
        property var track: null
        readonly property bool heading: !track
        enabled: heading || !library.waiting
        Accessible.ignored: heading || !enabled
        Accessible.role: Accessible.ListItem
        Accessible.selectable: !heading
        readonly property bool chosen: !heading && library.selected === library.identity(track)
        Accessible.selected: chosen
        Accessible.name: heading ? "" : [track.title, library.studio.version(track), track.artist, track.bpm ? track.bpm.toFixed(1) + " BPM" : "",
            track.key, library.studio.clock(track.duration), track.missing ? "Fichier absent" : "",
            track.favorite ? "Favori" : "", track.queued ? "Dans la file" : ""].filter(v => !!v).join(", ")
        Accessible.description: library.preparing ? "Ouvrir en préparation" : "Charger sur " + library.studio.letter(library.studio.armed)
        Accessible.onPressAction: if (!heading && enabled) library.activate(rowIndex)
        readonly property bool inA: !heading && library.state.decks[0].id === track.id
        readonly property bool inB: !heading && library.state.decks[1].id === track.id
        readonly property color label: heading ? library.studio.muted : library.studio.text
        readonly property int pointSize: heading ? 11 : library.slim ? 12 : 13
        width: library.width
        height: heading ? 24 : library.rowHeight
        Rectangle {
            anchors.fill: parent
            color: row.heading ? library.studio.ruler : row.chosen ? library.studio.selected
                    : pointer.containsMouse ? library.studio.raised : row.rowIndex % 2 ? Qt.alpha(library.studio.well, 0.43) : "transparent"
            border.width: row.chosen && list.activeFocus ? 1 : 0
            border.color: library.studio.accent
        }
        Rectangle {
            visible: !row.heading && (row.chosen || row.inA || row.inB)
            width: 3
            height: parent.height
            color: row.chosen || (row.inA && row.inB) ? library.studio.accent
                : row.inA ? library.studio.blue : library.studio.amber
        }
        MouseArea {
            id: pointer
            enabled: !row.heading
            hoverEnabled: true
            anchors.fill: parent
            property point start
            onPressed: e => {
                library.select(row.rowIndex)
                list.forceActiveFocus(Qt.MouseFocusReason)
                start = Qt.point(e.x, e.y)
            }
            onPositionChanged: e => {
                if (!pressed || row.track.missing) return
                if (!chip.Drag.active && Math.hypot(e.x - start.x, e.y - start.y) < 8) return
                const p = pointer.mapToItem(chip.parent, e.x, e.y)
                chip.x = p.x - 12
                chip.y = p.y - 12
                if (!chip.Drag.active) {
                    chip.trackId = row.track.id
                    chip.rowKey = row.track.rowKey || ""
                    chip.title = row.track.title
                    chip.Drag.active = true
                }
            }
            onReleased: if (chip.Drag.active) chip.Drag.drop()
            onCanceled: chip.Drag.cancel()
            onDoubleClicked: library.activate(row.rowIndex)
        }
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 8
            anchors.rightMargin: 12
            spacing: library.compact ? 5 : 10
            Item {
                Layout.preferredWidth: 30
                Layout.fillHeight: true
                Glyph {
                    anchors.centerIn: parent
                    visible: row.heading
                    name: "star"
                    ink: library.studio.muted
                    width: 13; height: width
                }
                Btn {
                    anchors.centerIn: parent
                    visible: !row.heading
                    activeFocusOnTab: false
                    symbol: row.track?.favorite ? "favorite" : "star"
                    foreground: row.track?.favorite ? library.studio.amber : library.studio.muted
                    iconSize: 16
                    flat: true
                    tip: (row.track?.favorite ? "Retirer des favoris · " : "Ajouter aux favoris · ") + (row.track?.title || "")
                    height: 28
                    onClicked: library.studio.send("favorite", 0, 0, row.track.id)
                }
            }
            Tx {
                Layout.preferredWidth: library.state.total >= 10000 ? 48 : 34
                visible: !library.slim
                text: row.heading ? "N°" : String(row.rowIndex + library.offset + 1).padStart(2, "0")
                dim: true
                size: 12
                mono: true
            }
            Tx {
                text: row.heading ? "TITRE   ·   " + library.state.total
                    : (row.track.missing ? "Absent · " : "") + row.track.title + (library.slim && row.track.artist ? "  ·  " + row.track.artist : "")
                ToolTip.visible: pointer.containsMouse && (truncated || !!row.track?.tags?.length)
                ToolTip.delay: 650
                ToolTip.text: (row.track?.title || "") + (row.track?.artist ? " · " + row.track.artist : "")
                    + (library.studio.version(row.track) ? " · " + library.studio.version(row.track) : "")
                    + (row.track?.tags?.length ? " · " + row.track.tags.join(", ") : "")
                color: row.track?.missing ? library.studio.danger : row.inA && row.inB ? library.studio.accent
                    : row.inA ? library.studio.blue : row.inB ? library.studio.amber : row.label
                size: row.pointSize
                strong: !row.heading
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 240
            }
            Tx {
                visible: !library.slim
                text: row.heading ? "ARTISTE" : row.track.artist || "—"
                dim: true
                size: row.pointSize
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 170
            }
            Tx {
                visible: library.width >= 1050
                Layout.preferredWidth: library.width >= 1300 ? 105 : 88
                text: row.heading ? "VERSION" : library.studio.version(row.track)
                color: row.track?.origin === "concert" ? library.studio.accent : library.studio.muted
                size: row.heading ? 11 : 12
            }
            Tx {
                Layout.preferredWidth: library.slim ? 49 : 62
                text: row.heading ? "DURÉE" : library.studio.clock(row.track.duration)
                dim: true
                mono: !row.heading
                size: row.pointSize
            }
            Tx {
                Layout.preferredWidth: library.slim ? 50 : 63
                text: row.heading ? "BPM" : row.track.bpm > 0 ? row.track.bpm.toFixed(1) : "—"
                color: row.label
                mono: !row.heading
                strong: !row.heading
                size: row.heading ? row.pointSize : 14
            }
            Tx {
                Layout.preferredWidth: library.slim ? 52 : 75
                text: row.heading ? (library.slim ? "TON." : "TONALITÉ") : row.track.key || "—"
                size: row.pointSize
                color: row.label
            }
            Tx {
                visible: library.width >= 1240
                Layout.preferredWidth: Math.min(196, library.width * 0.104)
                Layout.minimumWidth: 60
                text: row.heading ? "TAGS" : row.track.tags?.length ? row.track.tags.join(" · ") : "—"
                dim: true
                size: row.heading ? 11 : 12
            }
            Item {
                visible: !library.compact && !library.ordered
                Layout.preferredWidth: 74
                Layout.fillHeight: true
                Tx { visible: row.heading; anchors.verticalCenter: parent.verticalCenter; text: "ÉNERGIE"; dim: true; size: 11 }
                Row {
                    visible: !row.heading
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2
                    Repeater {
                        model: 10
                        Rectangle {
                            required property int index
                            width: 5; height: 10; radius: 1
                            color: index < Math.round((row.track?.energy || 0) * 10) ? library.studio.accent : library.studio.border
                        }
                    }
                }
            }
            RowLayout {
                visible: library.ordered
                spacing: 2
                Layout.preferredWidth: 94
                Tx {
                    visible: row.heading
                    text: "ORDRE"
                    dim: true; size: 11
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                }
                Btn {
                    visible: !row.heading
                    text: "↑"
                    enabled: !library.query && row.rowIndex + library.offset > 0
                    tip: "Monter d’une place · Alt+Haut"
                    disabledReason: library.query ? "Effacer le filtre pour déplacer les titres" : "Premier titre de la liste"
                    Layout.preferredHeight: 27
                    onClicked: library.move(row.rowIndex, -1)
                }
                Btn {
                    visible: !row.heading
                    text: "↓"
                    tip: "Descendre d’une place · Alt+Bas"
                    disabledReason: library.query ? "Effacer le filtre pour déplacer les titres" : "Dernier titre de la liste"
                    enabled: !library.query && row.rowIndex + library.offset + 1 < library.state.total
                    Layout.preferredHeight: 27
                    onClicked: library.move(row.rowIndex, 1)
                }
                Btn {
                    symbol: "close"
                    visible: !row.heading
                    flat: true
                    tip: "Retirer cette occurrence de la playlist"
                    Layout.preferredHeight: 27
                    onClicked: library.studio.send("listRemove", 0, row.track.entry)
                }
            }
            Item {
                Layout.preferredWidth: 32
                Layout.fillHeight: true
                Glyph {
                    name: "headphones"
                    visible: row.heading
                    anchors.centerIn: parent
                    width: 14; height: width
                    ink: library.studio.muted
                }
                Btn {
                    anchors.centerIn: parent
                    visible: !row.heading
                    objectName: "listen" + row.rowIndex
                    activeFocusOnTab: false
                    symbol: active ? "stop" : "headphones"
                    active: library.studio.previewActive && library.studio.previewMatches(row.track)
                    enabled: active || (!row.track?.missing && library.studio.canListen)
                    disabledReason: row.track?.missing ? "Retrouver le fichier avant de le préécouter" : "Configurer une sortie casque indépendante"
                    tip: (active ? "Arrêter la préécoute" : (library.studio.simulation ? "Simuler sans son « " : "Préécouter « ") + (row.track?.title || "") + " »") + " · Ctrl+P"
                    flat: true
                    height: 28
                    onClicked: {
                        library.select(row.rowIndex)
                        if (active) library.studio.send("previewStop")
                        else library.prepare(true)
                    }
                }
            }
            Item {
                Layout.preferredWidth: 32
                Layout.fillHeight: true
                Tx { text: "FILE"; visible: row.heading; anchors.centerIn: parent; dim: true; size: 11 }
                Btn {
                    anchors.centerIn: parent
                    visible: !row.heading
                    activeFocusOnTab: false
                    enabled: !library.state.frozen
                    disabledReason: "Dupliquer le set figé pour modifier sa file"
                    symbol: row.track?.queued ? "check" : "queue"
                    active: !!row.track?.queued
                    toggle: true
                    tip: (row.track?.queued ? "Retirer de la file · " : "Ajouter à la file · ") + (row.track?.title || "")
                    flat: true
                    height: 28
                    onClicked: library.toggleQueue(row.track)
                }
            }
            Repeater {
                model: 2
                Item {
                    required property int index
                    readonly property bool blocked: row.track?.missing
                        ? library.studio.live(index) || library.studio.busy(index)
                        : library.studio.blocked(index)
                    Layout.preferredWidth: library.compact ? 46 : 94
                    Layout.fillHeight: true
                    Tx {
                        anchors.centerIn: parent
                        visible: row.heading
                        text: (library.compact ? "" : "PLATINE ") + library.studio.letter(parent.index)
                        color: library.studio.deckColor(parent.index)
                        size: 11; strong: true
                    }
                    Btn {
                        objectName: "load" + library.studio.letter(parent.index) + row.rowIndex
                        anchors.centerIn: parent
                        width: parent.width
                        height: 27
                        visible: !row.heading
                        enabled: !row.heading && !parent.blocked
                        disabledReason: "Platine " + library.studio.letter(parent.index) + " en façade ou en attente"
                        activeFocusOnTab: false
                        symbol: row.track?.missing ? "folder" : ""
                        iconSize: 14
                        text: (library.compact ? "" : row.track?.missing ? "Trouver " : active ? "Sur " : "Charger ") + library.studio.letter(parent.index)
                        tip: (row.track?.missing ? "Retrouver et charger à l’arrêt " : "Charger ") + (row.track?.title || "") + " sur " + library.studio.letter(parent.index)
                        size: 12
                        hue: library.studio.deckColor(parent.index)
                        foreground: hue
                        active: parent.index ? row.inB : row.inA
                        onClicked: library.load(row.rowIndex, parent.index)
                    }
                }
            }
        }
    }
    DataRow {
        id: columns
        anchors.top: header.bottom
        visible: !library.tight && library.hasTracks
        height: visible ? (library.height < 172 ? 21 : 24) : 0
    }
    ListView {
        id: list
        objectName: "tracks"
        anchors.top: columns.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: context.top
        clip: true
        activeFocusOnTab: true
        keyNavigationEnabled: false
        model: library.detailedResults ? library.studio.tracks : null
        opacity: library.waiting ? 0.23 : 1
        interactive: !library.waiting
        Accessible.role: Accessible.List
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { width: 8 }
        Accessible.name: "Titres · Entrée pour " + (library.preparing ? "préparer" : "charger") + ", Ctrl+P pour préécouter, F pour les favoris, Q pour la file"
        onModelChanged: Qt.callLater(library.focusResult)
        onActiveFocusChanged: if (activeFocus) library.focusResult()
        Keys.onDownPressed: event => event.modifiers & Qt.AltModifier ? library.move(currentIndex, 1) : library.step(1)
        Keys.onUpPressed: event => event.modifiers & Qt.AltModifier ? library.move(currentIndex, -1) : library.step(-1)
        function validate(event) {
            if (event.isAutoRepeat || library.waiting) return
            const mods = event.modifiers & ~Qt.KeypadModifier
            if (mods === Qt.ControlModifier) library.prepare(false)
            else if (!mods) library.activate(currentIndex)
        }
        Keys.onReturnPressed: event => validate(event)
        Keys.onEnterPressed: event => validate(event)
        Keys.onPressed: event => {
            if (library.waiting || event.modifiers || event.isAutoRepeat || currentIndex < 0 || currentIndex >= count) return
            const track = library.studio.tracks[currentIndex]
            switch (event.key) {
            case Qt.Key_F: library.studio.send("favorite", 0, 0, track.id); break
            case Qt.Key_Q: library.toggleQueue(track); break
            case Qt.Key_PageUp: library.changePage(-1); break
            case Qt.Key_PageDown: library.changePage(1); break
            case Qt.Key_Home: library.select(0); break
            case Qt.Key_End: library.select(count - 1); break
            case Qt.Key_Left: if (library.preparing) return; library.arm(0); break
            case Qt.Key_Right: if (library.preparing) return; library.arm(1); break
            default: return
            }
            event.accepted = true
        }
        delegate: DataRow {
            required property int index
            required property var modelData
            track: modelData
            rowIndex: index
        }
    }
    Rectangle {
        id: context
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        visible: library.hasContext
        height: visible ? 29 : 0
        color: library.studio.ruler
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 12
            Tx {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: library.selection
                    ? [library.selection.title, library.selection.artist].concat(library.selection.tags || []).filter(v => !!v).join("   ·   ")
                    : library.scope + "   ·   " + library.state.total + (library.state.total === 1 ? " titre" : " titres")
                color: library.selection ? library.studio.text : library.studio.muted
                size: 12
            }
            Tx {
                text: (library.compact ? "" : "F   Favori       Q   File       ") + "Ctrl+P   Préécoute"
                dim: true; size: 12
            }
            Tx {
                text: "Entrée    " + library.destination
                color: library.preparing ? library.studio.accent : library.studio.deckColor(library.studio.armed)
                strong: true; size: 12
            }
        }
    }
    Rectangle {
        anchors.fill: list
        visible: library.waiting || !library.hasTracks
        color: library.waiting ? Qt.alpha(library.studio.well, 0.82) : library.studio.well
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: library.slim ? 10 : 20
            anchors.rightMargin: anchors.leftMargin
            spacing: library.slim ? 6 : 10
            Glyph {
                visible: !library.slim
                name: library.firstRun ? "folder" : "search"
                ink: library.studio.pageError ? library.studio.amber : library.studio.accent
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: 4
                Tx {
                    objectName: "queryStatus"
                    color: library.studio.pageError ? library.studio.amber : library.studio.text
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    size: library.compact ? 14 : 16
                    strong: true
                    text: library.studio.pageError ? "Recherche interrompue" : library.waiting ? "Recherche en cours…"
                        : library.query ? "Aucun résultat dans " + library.scope
                        : library.firstRun ? "Votre premier mix" : library.mode === "favorite" ? "Aucun favori"
                        : library.mode === "history" ? "Historique vide" : library.mode === "queue" ? "File vide" : "Playlist vide"
                }
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    size: 12
                    dim: true
                    visible: parent.parent.height >= 48 && text !== ""
                    text: library.studio.pageError ? "Vérifiez les filtres ou relancez la recherche."
                        : library.waiting ? ""
                        : library.query ? "Modifiez les termes ou effacez le filtre."
                        : library.firstRun ? library.compact ? "WAV, MP3 ou FLAC" : "Glissez un WAV, MP3 ou FLAC sur une platine ou essayez les deux rythmes fournis."
                        : library.mode === "favorite" ? "Utilisez l’étoile ou la touche F sur un titre."
                        : library.mode === "queue" ? "Ajoutez des titres avec Q ou envoyez une playlist dans la file."
                        : library.mode === "history" ? "Les titres lus dans ce set apparaîtront ici."
                        : library.studio.playlist?.query != null ? "Aucun titre ne satisfait le filtre enregistré." : "Sélectionnez un titre puis ouvrez Listes pour l’ajouter."
                }
            }
            Tool {
                objectName: "importEmpty"
                enabled: !library.studio.state.importId
                disabledReason: "Terminez l’import en cours ou arrêtez-le depuis la barre du bas."
                visible: library.firstRun
                symbol: "folder"
                text: library.slim ? "Importer" : "Importer un dossier"
                tip: "Ajouter des titres locaux sans modifier les originaux"
                filled: true
                onClicked: library.studio.folder()
            }
            Repeater {
                model: 2
                Tool {
                    required property int index
                    objectName: "openEmpty" + library.studio.letter(index)
                    visible: library.firstRun
                    text: (library.slim ? "Ouvrir " : "Ouvrir sur ") + library.studio.letter(index)
                    tip: "Choisir un fichier à charger sur la platine " + library.studio.letter(index)
                    hue: library.studio.deckColor(index)
                    foreground: hue
                    enabled: !library.studio.blocked(index)
                    disabledReason: "Platine en façade ou en attente"
                    onClicked: library.studio.files(index)
                }
            }
            Tool {
                objectName: "exerciseEmpty"
                text: "Exercices"
                symbol: library.slim ? "" : "deck"
                visible: library.firstRun
                tip: "Essayer une transition avec deux rythmes à 120 et 128 BPM"
                enabled: !library.studio.demoReason
                disabledReason: library.studio.demoReason
                onClicked: library.studio.exercises()
            }
            Tool {
                visible: library.studio.pageError
                text: "Réessayer"
                onClicked: library.submitSearch()
            }
            Tool {
                visible: !library.waiting && !!library.query
                text: "Effacer le filtre"
                symbol: "close"
                onClicked: library.clearQuery()
            }
            Tool {
                visible: !library.waiting && !library.query && !library.firstRun
                text: "Voir la bibliothèque"
                symbol: "list"
                onClicked: library.studio.send("library", 0, 0, "all")
            }
        }
    }
    Rectangle {
        id: chip
        property string trackId: ""
        property string rowKey: ""
        property string title: ""
        parent: Overlay.overlay
        Drag.hotSpot.x: 12
        Drag.hotSpot.y: 12
        visible: Drag.active
        width: 215; height: 30; radius: 4
        color: library.studio.button
        border.color: library.studio.accent
        Tx { anchors.centerIn: parent; width: parent.width - 16; text: chip.title }
    }
}

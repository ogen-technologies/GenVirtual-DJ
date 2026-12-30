pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Bibliothèque condensée de scène. La rangée visible consulte exclusivement
// la page déjà acquittée par Library, même aux frontières 50/51.
RowLayout {
    id: view
    required property Studio studio
    required property Library catalogue
    readonly property Item resultItem: result
    readonly property bool slim: width < 820
    readonly property bool shortView: width < 1070
    readonly property bool waiting: catalogue.waiting || catalogue.pendingRow >= 0
    readonly property bool stale: !waiting && !!catalogue.selected && catalogue.selectedIndex < 0
    readonly property int index: waiting || stale || !catalogue.hasTracks ? -1 : Math.max(0, catalogue.selectedIndex)
    readonly property var row: index < 0 ? null : studio.tracks[index] || null
    readonly property bool current: !!row && studio.previewMatches(row) && studio.previewActive
    readonly property string queryToken: JSON.stringify([studio.stopSequence, studio.state.querySeq,
        row ? catalogue.identity(row) : "", catalogue.mode])
    spacing: slim ? 3 : 7
    function findTitle() {
        field.text = catalogue.query
        field.forceActiveFocus(Qt.ShortcutFocusReason)
        field.selectAll()
    }
    function listen() {
        if (!row) {
            studio.info(waiting ? "Attendez la réponse de la bibliothèque" : "Sélectionnez un titre disponible")
            return
        }
        catalogue.select(index)
        if (current) studio.send("previewStop")
        else catalogue.prepare(studio.canListen, false)
    }
    function choose(deck) {
        if (!row) return
        catalogue.load(index, deck)
    }
    function valid(token) {
        if (row && token === queryToken) return true
        studio.info("Sélection modifiée · vérifiez le titre avant de continuer")
        return false
    }
    Tx {
        visible: !view.shortView
        text: view.catalogue.scope
        strong: true
        color: view.studio.accent
        Layout.maximumWidth: 130
    }
    Field {
        id: field
        objectName: "stageSearch"
        Layout.preferredWidth: Math.max(118, Math.min(290, view.width * (view.slim ? 0.21 : 0.24)))
        Layout.minimumWidth: 100
        Layout.preferredHeight: 32
        placeholderText: view.shortView ? view.catalogue.scope : "Titre, BPM, tonalité, tag…"
        leftPadding: 29
        Accessible.name: "Rechercher dans " + view.catalogue.scope
        Accessible.description: "Entrée ou flèche bas pour les résultats, Échap pour quitter le champ"
        Glyph {
            name: "search"
            x: 7
            width: 16
            height: width
            ink: view.studio.accent
            anchors.verticalCenter: parent.verticalCenter
        }
        onTextEdited: view.catalogue.editQuery(text)
        onAccepted: view.catalogue.submitSearch()
        Keys.onDownPressed: view.catalogue.submitSearch()
        Keys.onEscapePressed: event => {
            if (!event.isAutoRepeat) result.forceActiveFocus(Qt.BacktabFocusReason)
            event.accepted = true
        }
    }
    Btn {
        symbol: "prev"
        tip: "Titre précédent · ↑"
        flat: true
        Layout.preferredHeight: 32
        Layout.preferredWidth: 32
        enabled: view.stale && view.catalogue.hasTracks || !!view.row && view.index + view.catalogue.offset > 0
        onClicked: result.moveBy(-1)
    }
    Rectangle {
        id: result
        objectName: "stageResult"
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        Layout.preferredWidth: 380
        Layout.preferredHeight: 32
        activeFocusOnTab: true
        color: view.studio.well
        border.color: activeFocus ? view.studio.accent : view.studio.grid
        border.width: activeFocus ? 2 : 1
        radius: 4
        clip: true
        readonly property string rank: view.row ? (view.index + view.catalogue.offset + 1) + "/" + view.studio.state.total : ""
        readonly property string title: view.studio.pageError ? "Recherche interrompue · Entrée pour réessayer"
            : view.waiting ? "Recherche en cours…" : view.stale && view.catalogue.hasTracks ? "Sélection modifiée · ↓ pour choisir"
            : !view.row ? "Aucun titre"
            : (view.row.missing ? "Absent · " : "") + view.row.title
        readonly property string details: view.row ? [view.studio.version(view.row),
            view.row.bpm > 0 ? Number(view.row.bpm.toFixed(2)) + " BPM" : "",
            view.row.key, view.row.artist].filter(Boolean).join("  ·  ") : ""
        readonly property string description: view.catalogue.scope + " · " + rank + " · " + title + " · " + details
        Accessible.role: Accessible.ListItem
        Accessible.name: description
        Accessible.description: "Flèches pour parcourir, Ctrl+P pour préécouter, Entrée charge sur "
            + view.studio.letter(view.studio.armed) + ". Échap revient au mix."
        Accessible.focusable: true
        HoverHandler { id: hover }
        ToolTip.visible: hover.hovered
        ToolTip.delay: 450
        ToolTip.text: description + "\n" + Accessible.description
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 7
            anchors.rightMargin: 7
            spacing: 7
            Tx {
                visible: !!view.row
                text: result.rank
                size: 12
                mono: true
                dim: true
            }
            Column {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.alignment: Qt.AlignVCenter
                Tx {
                    text: result.title
                    width: parent.width
                    color: view.studio.pageError || view.row?.missing ? view.studio.amber : view.studio.text
                    strong: true
                    size: view.slim ? 12 : 13
                }
                Tx {
                    visible: !!view.row && view.shortView
                    width: parent.width
                    text: result.details
                    size: 11
                    dim: true
                }
            }
            Tx {
                visible: !view.shortView && !!view.row
                Layout.preferredWidth: Math.min(view.width * 0.21, implicitWidth)
                text: result.details
                dim: true
                size: 12
            }
        }
        TapHandler { onTapped: result.forceActiveFocus(Qt.MouseFocusReason) }
        function moveBy(step) {
            if (!view.row && !(view.stale && view.catalogue.hasTracks)) return
            if (view.row) view.catalogue.select(view.index)
            forceActiveFocus(Qt.ShortcutFocusReason)
            view.catalogue.step(step)
        }
        onActiveFocusChanged: if (activeFocus && view.visible) view.catalogue.focusResult()
        Keys.onPressed: event => {
            if (event.modifiers & ~Qt.KeypadModifier) return
            switch (event.key) {
            case Qt.Key_Down:
            case Qt.Key_Right: moveBy(1); break
            case Qt.Key_Up:
            case Qt.Key_Left: moveBy(-1); break
            case Qt.Key_PageUp: view.catalogue.changePage(-1); break
            case Qt.Key_PageDown: view.catalogue.changePage(1); break
            case Qt.Key_Home: view.catalogue.select(0); break
            case Qt.Key_End: view.catalogue.select(view.studio.tracks.length - 1); break
            case Qt.Key_Enter:
            case Qt.Key_Return:
                if (!event.isAutoRepeat) {
                    if (view.studio.pageError) view.catalogue.submitSearch()
                    else view.choose(view.studio.armed)
                }
                break
            default: return
            }
            event.accepted = true
        }
    }
    Btn {
        symbol: "next"
        tip: "Titre suivant · ↓"
        flat: true
        Layout.preferredHeight: 32
        Layout.preferredWidth: 32
        enabled: view.stale && view.catalogue.hasTracks || !!view.row && view.index + view.catalogue.offset + 1 < view.studio.state.total
        onClicked: result.moveBy(1)
    }
    Btn {
        objectName: "stageListen"
        property string token: ""
        property bool stopping: false
        symbol: view.current ? "stop" : view.studio.canListen ? "headphones" : "audio"
        text: view.slim ? "" : view.current ? "Arrêter" : !view.studio.canListen ? "Placer"
            : view.studio.simulation ? "Simuler" : "Écouter"
        tip: view.current ? "Arrêter la préécoute · Ctrl+P"
            : !view.studio.canListen ? "Placer le point sans son · une paire casque est nécessaire pour écouter"
            : (view.studio.simulation ? "Simuler sans son" : "Préécouter au casque") + " · Ctrl+P"
        enabled: !!view.row && !view.row.missing
        disabledReason: view.row?.missing ? "Retrouver le titre avant de le préécouter" : "Sélectionner un titre"
        filled: enabled
        Layout.preferredHeight: 32
        Layout.minimumWidth: 32
        onPressed: { token = view.queryToken; stopping = view.current }
        onClicked: if (view.valid(token) && stopping === view.current) view.listen()
    }
    Repeater {
        model: 2
        Btn {
            required property int index
            readonly property string letter: view.studio.letter(index)
            property string token: ""
            property string wave: ""
            objectName: "stageLoad" + letter
            text: view.shortView ? letter : "Charger " + letter
            tip: "Charger le titre sur " + letter + (view.row?.missing ? " après localisation" : "")
            disabledReason: !view.row ? "Sélectionner un titre"
                : view.studio.blocked(index) ? "Platine " + letter + " en façade ou en attente" : ""
            enabled: !disabledReason
            hue: view.studio.deckColor(index)
            foreground: hue
            strong: true
            Layout.preferredHeight: 32
            Layout.minimumWidth: 32
            onPressed: { token = view.queryToken; wave = view.studio.state.decks[index].wave }
            onClicked: {
                if (!view.valid(token)) return
                if (wave !== view.studio.state.decks[index].wave) view.studio.info("Platine modifiée · vérifiez le titre")
                else view.choose(index)
            }
        }
    }
    Btn {
        objectName: "stageClose"
        symbol: "close"
        tip: "Fermer la recherche et revenir au mix"
        Layout.preferredHeight: 32
        Layout.preferredWidth: 32
        onClicked: view.studio.closeSearch()
    }
}

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Sheet {
    id: menu
    objectName: "consoleMenu"
    required property bool editingTrack
    required property bool live
    signal cutRequested()
    readonly property var snapshot: studio.state
    readonly property bool compact: parent.height < 500
    readonly property bool readOnly: !!snapshot.readOnly
    readonly property bool frozen: !!snapshot.frozen
    readonly property string current: snapshot.setName || "Set sans titre"
    readonly property bool busy: live || studio.previewActive || !!studio.preview.dirty
        || !!studio.preview.saving || snapshot.decks.some(deck => deck.loading)
    anchors.centerIn: null
    padding: 7
    width: 338
    x: parent.width - width - 8
    onOpened: sets.forceActiveFocus(Qt.TabFocusReason)

    component Rule: Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 8
        Layout.rightMargin: 8
        Layout.topMargin: 2
        Layout.bottomMargin: 2
        implicitHeight: 1
        color: menu.studio.border
    }
    component Entry: Btn {
        id: action
        property string keyHint: ""
        signal chosen()
        flat: true
        implicitWidth: 140
        implicitHeight: menu.compact ? 28 : 33
        Layout.fillWidth: true
        Accessible.role: Accessible.MenuItem
        Accessible.name: text
        Accessible.description: !enabled ? disabledReason : [tip, keyHint].filter(Boolean).join(" · ")
        foreground: active ? menu.studio.accent : menu.studio.text
        contentItem: RowLayout {
            spacing: 10
            Glyph {
                Layout.leftMargin: 10
                width: 16
                height: 16
                name: action.symbol
                ink: action.active ? menu.studio.accent : menu.studio.muted
            }
            Tx {
                text: action.text
                Layout.fillWidth: true
                color: action.foreground
                strong: action.active
            }
            Tx {
                Layout.rightMargin: 10
                Layout.maximumWidth: 152
                text: action.keyHint
                dim: true
                size: 12
            }
        }
        onClicked: {
            menu.close()
            chosen()
        }
    }

    contentItem: ColumnLayout {
        id: column
        spacing: 1
        // Keyboard navigation only visits enabled menu commands. In
        // particular a hidden scratch adjustment cannot steal Enter.
        Keys.onPressed: event => {
            const k = event.key
            if (k !== Qt.Key_Down && k !== Qt.Key_Up && k !== Qt.Key_Home && k !== Qt.Key_End) return
            const items = []
            let pos = 0
            for (let i = 0; i < column.children.length; ++i) {
                const child = column.children[i]
                if (!(child instanceof Btn) || !child.visible || !child.enabled) continue
                if (child.activeFocus) pos = items.length
                items.push(child)
            }
            if (!items.length) return
            pos = k === Qt.Key_Home ? 0 : k === Qt.Key_End ? items.length - 1
                : (pos + items.length + (k === Qt.Key_Down ? 1 : -1)) % items.length
            items[pos].forceActiveFocus(Qt.TabFocusReason)
            event.accepted = true
        }
        RowLayout {
            Layout.leftMargin: 10
            Layout.rightMargin: 9
            Layout.preferredHeight: menu.compact ? 26 : 32
            Tx { Layout.fillWidth: true; text: menu.current; strong: true; size: 14 }
            Glyph { visible: menu.frozen; name: "lock"; ink: menu.studio.amber }
            Tx {
                text: menu.frozen ? "Figé" : menu.readOnly ? "Lecture seule" : "F10"
                color: menu.frozen || menu.readOnly ? menu.studio.amber : menu.studio.muted
                size: 11
            }
        }
        Rule {}
        Entry {
            id: sets
            objectName: "sets"
            symbol: "list"
            text: "Gérer les sets"
            tip: menu.current
            onChosen: menu.studio.collections(true)
        }
        Entry {
            objectName: "saveSet"
            enabled: !menu.readOnly && !menu.frozen
            disabledReason: menu.frozen ? "Créez une copie dans Gérer les sets pour l’enregistrer." : "Bibliothèque en lecture seule"
            symbol: "save"
            text: "Enregistrer le set"
            keyHint: menu.editingTrack ? "" : "Ctrl+S"
            onChosen: menu.studio.send("save")
        }
        Entry {
            symbol: "history"
            enabled: !menu.readOnly && !menu.busy
            disabledReason: menu.readOnly ? "Bibliothèque en lecture seule" : "Arrêtez les lecteurs et terminez les modifications en cours."
            text: "Restaurer le dernier set"
            onChosen: menu.studio.question("Restaurer le dernier set ?",
                "Les platines actuelles seront remplacées. Les sorties resteront désarmées.",
                "Restaurer", () => menu.studio.send("restore"))
        }
        Rule {}
        Entry {
            symbol: "undo"
            text: menu.editingTrack ? "Annuler dans la fiche" : "Annuler l’édition"
            keyHint: "Ctrl+Z"
            enabled: !menu.editingTrack || !!menu.studio.preview.canUndo
            disabledReason: "Aucune modification de la fiche à annuler"
            onChosen: menu.studio.send(menu.editingTrack ? "previewUndo" : "undo", menu.editingTrack ? 0 : menu.studio.armed)
        }
        Entry {
            symbol: "redo"
            text: menu.editingTrack ? "Rétablir dans la fiche" : "Rétablir l’édition"
            keyHint: "Ctrl+Maj+Z"
            enabled: !menu.editingTrack || !!menu.studio.preview.canRedo
            disabledReason: "Aucune modification de la fiche à rétablir"
            onChosen: menu.studio.send(menu.editingTrack ? "previewRedo" : "redo", menu.editingTrack ? 0 : menu.studio.armed)
        }
        Entry {
            objectName: "curve"
            active: !!menu.snapshot.sharp
            symbol: "mix"
            text: "Crossfader"
            keyHint: active ? "Coupe scratch" : "Puissance égale"
            tip: active ? "Passer en puissance égale" : "Passer à la courbe de coupe scratch"
            onChosen: {
                const sharp = !menu.snapshot.sharp
                const switchCurve = () => menu.studio.send("curve", 0, sharp ? 1 : 0)
                if (menu.live && menu.snapshot.cross > 0 && menu.snapshot.cross < 1)
                    menu.studio.question("Changer de courbe en direct ?",
                        "Le niveau en façade peut varier au passage en " + (sharp ? "coupe scratch." : "puissance égale."),
                        "Changer la courbe", switchCurve)
                else switchCurve()
            }
        }
        Entry {
            objectName: "cutMenu"
            visible: !!menu.snapshot.sharp
            symbol: "mix"
            text: "Zone muette"
            keyHint: ((menu.snapshot.cutIn ?? 0.02) * 100).toFixed(1) + " %"
            onChosen: menu.cutRequested()
        }
        Rule {}
        Entry {
            objectName: "midiMenu"
            text: "Contrôleur MIDI"
            symbol: "mix"
            onChosen: menu.studio.midi()
        }
        Entry {
            objectName: "safetyMenu"
            text: "Sécurité et suivi"
            symbol: "shield"
            onChosen: menu.studio.safety()
        }
        Entry {
            objectName: "exercisesMenu"
            text: "Charger les exercices"
            keyHint: "120 / 128 BPM"
            symbol: "deck"
            enabled: !menu.studio.demoReason
            disabledReason: menu.studio.demoReason
            onChosen: menu.studio.exercises()
        }
        Entry {
            objectName: "helpMenu"
            text: "Raccourcis et gestes"
            keyHint: "F1"
            symbol: "help"
            onChosen: menu.studio.help()
        }
    }
}

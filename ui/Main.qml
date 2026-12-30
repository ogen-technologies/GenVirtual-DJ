pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import GenVirtual 1.0

ApplicationWindow {
    id: win
    objectName: "GenVirtualDJ"
    flags: Qt.Window | Qt.FramelessWindowHint
    title: state.setName ? state.setName + " · GenVirtual DJ" : "GenVirtual DJ"
    visible: true
    width: Math.min(1440, Math.max(minimumWidth, Screen.desktopAvailableWidth - 48))
    height: Math.min(900, Math.max(minimumHeight, Screen.desktopAvailableHeight - 80))
    minimumWidth: 720
    minimumHeight: 450
    color: desk.bg
    font.family: "Ubuntu"
    font.pixelSize: 13
    palette.window: desk.panel
    palette.windowText: desk.text
    palette.text: desk.text
    palette.placeholderText: desk.muted
    palette.buttonText: desk.text
    palette.button: desk.button
    palette.mid: desk.border
    palette.dark: desk.bg
    palette.highlight: desk.accent
    palette.highlightedText: desk.ink
    palette.base: desk.well
    palette.alternateBase: desk.raised
    palette.toolTipBase: desk.raised
    palette.toolTipText: desk.text
    readonly property var state: desk.state
    readonly property bool compact: width < 1040
    readonly property bool tiny: height < 575
    readonly property bool editing: activeFocusItem instanceof TextInput || activeFocusItem instanceof TextEdit
    readonly property bool popup: desk.modalCount > 0
    readonly property bool live: state.decks.some((d, i) => d.playing || desk.busy(i)) || state.recording
    readonly property int drafts: state.draftCount ?? 0
    readonly property bool preparing: desk.mode === 1
    readonly property bool editingTrack: preparing && !desk.browsing
    readonly property bool diagnostic: !!state.diagnostic
    onDiagnosticChanged: if (diagnostic) Qt.callLater(() => routes.open())
    Component.onCompleted: {
        if (diagnostic) Qt.callLater(() => routes.open())
        if (desk.mode === 2) desk.send("stage", 0, 1)
    }
    property string waveRenderer: "auto"
    property bool closingAccepted: false
    property bool miniLibrary: false
    property int priorMode: 0
    property bool priorLibrary: false
    property bool priorBrowser: false
    property bool wasMaximized: false
    property Item searchReturn: null
    function sceneSearch() {
        if (!desk.stageMode || popup) return
        if (!desk.stageSearching) {
            searchReturn = activeFocusItem
            desk.release()
            desk.stageSearching = true
        }
        cueStrip.findTitle()
    }
    function dismissSearch() {
        if (!desk.stageSearching) return
        desk.stageSearching = false
        const target = searchReturn
        searchReturn = null
        if (target && target.visible && target.enabled)
            target.forceActiveFocus(Qt.ShortcutFocusReason)
        else stage.forceActiveFocus()
    }

    function toggleWindowSize() {
        if (popup || visibility === Window.FullScreen) return
        desk.release()
        if (visibility === Window.Maximized) showNormal()
        else showMaximized()
    }
    function enterStage() {
        wasMaximized = visibility === Window.Maximized
        priorMode = desk.mode === 2 ? 0 : desk.mode
        priorBrowser = desk.browsing
        priorLibrary = miniLibrary
        desk.changeMode(2)
        showFullScreen()
    }
    function leaveStage() {
        const full = visibility === Window.FullScreen
        desk.changeMode(full ? priorMode : 0)
        if (full && priorMode === 1) desk.browsing = priorBrowser || !desk.prepared
        if (full && priorMode === 0) miniLibrary = priorLibrary && tiny
    }

    Bridge { id: bridge }
    Studio {
        id: desk
        objectName: "studio"
        bridge: bridge
        keyMap: keys
        vectorWaves: win.waveRenderer === "shape" || (win.waveRenderer === "auto"
            && stage.GraphicsInfo.api !== GraphicsInfo.Software && stage.GraphicsInfo.api !== GraphicsInfo.Unknown
            && stage.GraphicsInfo.api !== GraphicsInfo.Null)
        onFiles: deck => {
            if (blocked(deck)) { info("Platine " + letter(deck) + " en façade ou en attente · chargement protégé"); return }
            sourceFile.deck = deck
            release()
            sourceFile.open()
        }
        onRelocate: (deck, trackId, title) => {
            release()
            replacement.deck = deck
            replacement.wave = state.decks[deck].wave
            replacement.querySeq = state.querySeq
            replacement.trackId = trackId
            replacement.title = "Retrouver « " + title + " »"
            replacement.open()
        }
        onFolder: { release(); folderDialog.open() }
        onRecording: {
            if (state.recording)
                question("Terminer l’enregistrement ?", "La prise du master sera finalisée. La diffusion continue.",
                    "Terminer la prise", () => send("record"))
            else { release(); outputFile.open() }
        }
        onSetup: routes.open()
        onExercises: confirmExercises()
        onHelp: keys.open()
        onMidi: midiPanel.open()
        onSafety: safetyPanel.open()
        onSafetyAt: page => safetyPanel.showPage(page)
        onTools: channel => deckTools.show(channel)
        onCollections: setsPage => manager.showPage(setsPage, library.selection, library.waiting ? "" : library.query)
        onCloseSearch: win.dismissSearch()
        onSearch: {
            if (stageMode) {
                win.sceneSearch()
                return
            }
            if (mode === 1) browsing = true
            else {
                changeMode(0)
                win.miniLibrary = win.tiny
            }
            Qt.callLater(() => { if (!desk.stageMode && library.visible && !win.popup) library.findTitle() })
        }
        onConfirmation: (heading, detail, verb, action, dismiss) => {
            dialog.dismiss = dismiss
            dialog.heading = heading
            dialog.detail = detail
            dialog.verb = verb
            dialog.action = action
            dialog.open()
        }
        onChangeMode: index => {
            release()
            if (stageSearching) win.dismissSearch()
            if (mode === 2 && index !== 2 && win.visibility === Window.FullScreen) {
                if (win.wasMaximized) win.showMaximized()
                else win.showNormal()
            }
            mode = index
            if (mode === 1) browsing = !prepared && !preview.loading
            win.miniLibrary = false
            stage.forceActiveFocus()
        }
    }
    Timer {
        interval: win.state.frameInterval ?? 33
        triggeredOnStart: true
        repeat: true
        running: true
        onTriggered: desk.refresh()
    }
    onActiveChanged: if (!active) desk.release()
    onEditingChanged: if (editing) desk.release()
    onClosing: event => {
        if (closingAccepted || (!live && !desk.preview.dirty && !desk.previewActive && !drafts && !state.importId)) return
        event.accepted = false
        if (dialog.visible) return
        desk.question("Fermer GenVirtual DJ ?", (state.recording
            ? "La lecture s’arrêtera et la prise du master sera finalisée."
            : live ? "La fermeture interrompra les lectures et lancements en attente." : "La session de préparation sera fermée.")
            + (state.importId ? " L’import en cours sera interrompu." : "")
            + (desk.preview.dirty ? " Le brouillon de préparation n’est pas enregistré." : "")
            + (drafts ? " Les brouillons de scène ne sont pas appliqués à la bibliothèque." : ""), "Arrêter et fermer", () => {
                closingAccepted = true
                desk.stopAll()
                win.close()
            })
    }
    onTinyChanged: if (!tiny) miniLibrary = false

    FileDialog {
        id: sourceFile
        property int deck: 0
        title: "Ouvrir sur la platine " + desk.letter(deck)
        nameFilters: ["Fichiers audio (*.wav *.wave *.mp3 *.flac *.WAV *.WAVE *.MP3 *.FLAC)", "Tous les fichiers (*)"]
        onAccepted: desk.requestLoad(deck, selectedFile, true)
    }
    FileDialog {
        id: replacement
        property int deck: 0
        property string trackId: ""
        property string wave: ""
        property string querySeq: ""
        nameFilters: sourceFile.nameFilters
        onAccepted: {
            if (!desk.validRow(querySeq, trackId)) return
            if (wave !== win.state.decks[deck].wave || desk.live(deck) || desk.busy(deck)) {
                desk.info("La platine a changé ou est en façade · fichier non remplacé")
                return
            }
            desk.send("relocate", deck, 0, JSON.stringify({id: trackId, path: String(selectedFile)}))
        }
    }
    FolderDialog {
        id: folderDialog
        title: "Importer un dossier de musique"
        onAccepted: desk.send("import", 0, 0, selectedFolder)
    }
    FileDialog {
        id: outputFile
        title: "Enregistrer le master dans un nouveau fichier"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "wav"
        nameFilters: ["Fichier WAV (*.wav)"]
        onAccepted: desk.send("record", 0, 0, selectedFile)
    }

    FocusScope {
        id: stage
        anchors.fill: parent
        focus: true
        Keys.onReleased: event => {
            if (!event.isAutoRepeat && desk.cueDeck >= 0 && keys.command(event.key) === "cue") {
                desk.releaseCue()
                event.accepted = true
            }
        }
        Keys.onPressed: event => {
            if (win.popup || win.editing) return
            const ctrl = event.modifiers & Qt.ControlModifier
            const alt = event.modifiers & Qt.AltModifier
            const shift = event.modifiers & Qt.ShiftModifier
            const d = desk.armed
            const keystroke = event.key
            const n = keys.number(keystroke, !!(ctrl && shift))
            if (event.isAutoRepeat || (ctrl && alt) || event.modifiers & (Qt.MetaModifier | Qt.GroupSwitchModifier)) return
            if (shift && keystroke === Qt.Key_Space) return
            if (alt && (n === 1 || n === 2)) desk.armed = n - 1
            else if (ctrl && shift && n >= 1 && n <= 8) desk.pad(d, n - 1, true)
            else if (ctrl || alt) return
            else if (n >= 1 && n <= 8) desk.pad(d, n - 1)
            else if (keystroke === Qt.Key_Escape) {
                // Les champs, les dialogues et les gestes locaux consomment
                // déjà leur Échap. Ne traiter ici qu'une intention restante.
                if (desk.gestureActive()) desk.release()
                else if (desk.stageSearching) win.dismissSearch()
                else if (win.miniLibrary) { win.miniLibrary = false; stage.forceActiveFocus() }
                else if (desk.launchCount) desk.cancelVisibleDeparture()
                else if (win.state.decks[d].loading) desk.send("cancel", d)
                else if (desk.stageMode) win.leaveStage()
            } else {
                const cmd = keys.command(keystroke)
                switch (cmd) {
                case "play": desk.play(d); break
                case "cue": desk.holdCue(d); break
                case "pfl": desk.send("pfl", d); break
                case "tempo": desk.send("sync", d); break
                case "loop": desk.toggleLoop(d); break
                case "loopIn": desk.manualLoop(d, true); break
                case "loopOut": desk.manualLoop(d, false); break
                case "less": desk.resizeLoop(d, 0.5); break
                case "more": desk.resizeLoop(d, 2); break
                default: return
                }
            }
            event.accepted = true
        }
        ColumnLayout {
            anchors.fill: parent
            spacing: 4
            WindowHeader {
                id: titleBar
                host: win
                studio: desk
                live: win.live
                menuOpen: options.visible
                Layout.fillWidth: true
                Layout.preferredHeight: implicitHeight
                onOpenMenu: options.open()
                onToggleSize: win.toggleWindowSize()
                onRestoreStage: win.leaveStage()
            }
            ColumnLayout {
                id: waveArea
                Layout.fillWidth: true
                Layout.fillHeight: false
                Layout.leftMargin: 5
                Layout.rightMargin: 5
                spacing: 2
                readonly property int lineHeight: win.tiny ? 36 : win.height < 700 ? 40 : 48
                Layout.preferredHeight: {
                    if (win.preparing) return Math.round(Math.min(168, win.height * 0.145))
                    if (win.tiny) return 110
                    if (win.miniLibrary) return 0
                    if (desk.stageMode) return Math.round(win.height * 0.32)
                    if (win.height < 675) return 124
                    return Math.round(Math.min(330, win.height * (win.height < 760 ? 0.212 : 0.235)))
                }
                visible: !win.miniLibrary && (!win.preparing || win.height >= 730)
                Timeline {
                    studio: desk
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.minimumHeight: 72
                }
                CueStrip {
                    id: cueStrip
                    objectName: "cueStrip"
                    visible: !win.preparing
                    studio: desk
                    catalogue: library
                    editing: win.editing
                    Layout.fillWidth: true
                    Layout.preferredHeight: waveArea.lineHeight
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 213
                Layout.leftMargin: 5
                Layout.rightMargin: 5
                spacing: 5
                Deck { Layout.fillWidth: true; Layout.preferredWidth: 390; Layout.minimumWidth: 210; Layout.fillHeight: true; studio: desk; channel: 0 }
                Mixer {
                    id: mixer
                    studio: desk
                    Layout.preferredWidth: Math.round(Math.min(468, win.width * (win.compact ? 0.331 : 0.302)))
                    Layout.fillHeight: true
                }
                Deck { Layout.fillWidth: true; Layout.preferredWidth: 390; Layout.minimumWidth: 210; Layout.fillHeight: true; studio: desk; channel: 1 }
            }
            Library {
                id: library
                studio: desk
                stageResult: desk.stageSearching ? cueStrip.searchResult : null
                visible: (desk.mode === 0 && (!win.tiny || win.miniLibrary)) || (win.preparing && desk.browsing)
                Layout.fillWidth: true
                Layout.leftMargin: 5
                Layout.rightMargin: 5
                Layout.preferredHeight: win.preparing ? editor.Layout.preferredHeight
                    : Math.round(Math.max(100, Math.min(375, (win.height - 460) * 0.49)))
            }
            Preparation {
                id: editor
                studio: desk
                visible: win.editingTrack
                Layout.fillWidth: true
                Layout.leftMargin: 5
                Layout.rightMargin: 5
                Layout.preferredHeight: Math.round(Math.max(150, Math.min(350, win.height - 300, win.height * 0.36)))
            }
            StatusStrip {
                studio: desk
                Layout.fillWidth: true
                Layout.preferredHeight: 30
                Layout.leftMargin: 11
                Layout.rightMargin: 9
            }
        }
    }
    WindowFrame { anchors.fill: parent; host: win; enabled: !win.popup; z: 1 }

    function spaceOnButton(event, down) {
        if (popup || editing) return false
        // Une touche de transport non assignée ne doit jamais déclencher le
        // bouton focalisé (par exemple Couper ou REC). Entrée reste explicite.
        if (down && !event.modifiers && !event.isAutoRepeat && keys.command(Qt.Key_Space) === "play")
            desk.play(desk.armed)
        return true
    }
    Shortcut { sequence: "Ctrl+F"; enabled: !win.popup; onActivated: desk.search() }
    Shortcut {
        sequence: "Ctrl+P"
        autoRepeat: false
        enabled: !win.popup && !win.editing
        onActivated: {
            if (desk.previewActive) desk.send("previewStop")
            else if (desk.stageSearching) cueStrip.listen()
            else if (library.visible && library.waiting) desk.info("Attendre la réponse de la bibliothèque")
            else if (library.visible && library.selection) library.prepare(true)
            else if (desk.prepared) desk.prepare(desk.preview.id, true, false)
            else desk.search()
        }
    }
    Shortcut { sequence: "Ctrl+S"; enabled: !win.popup && !win.editing; onActivated: desk.send(win.editingTrack ? "previewSave" : "save") }
    Shortcut { sequence: "Ctrl+Z"; enabled: !win.popup && !win.editing; onActivated: desk.send(win.editingTrack ? "previewUndo" : "undo", win.editingTrack ? 0 : desk.armed) }
    Shortcut { sequence: "Ctrl+Shift+Z"; enabled: !win.popup && !win.editing; onActivated: desk.send(win.editingTrack ? "previewRedo" : "redo", win.editingTrack ? 0 : desk.armed) }
    Shortcut { sequence: "Ctrl+O"; enabled: !win.popup && !win.editing; onActivated: desk.files(desk.armed) }
    Shortcut { sequence: "Shift+Space"; autoRepeat: false; enabled: !win.popup && !win.editing; onActivated: desk.launch(desk.armed, "beat") }
    Shortcut { sequences: ["Shift+Return", "Shift+Enter"]; autoRepeat: false; enabled: !win.popup && !win.editing; onActivated: desk.launch(desk.armed, "bar") }
    Shortcut { sequence: "Ctrl+Shift+Space"; autoRepeat: false; context: Qt.ApplicationShortcut; onActivated: desk.stopAll() }
    Shortcut { sequence: "F1"; enabled: !win.popup; onActivated: desk.help() }
    Shortcut { sequence: "F6"; autoRepeat: false; enabled: !win.popup && !win.editing; onActivated: mixer.focusCross() }
    Shortcut {
        sequence: "F10"
        autoRepeat: false
        enabled: !win.popup || options.visible
        onActivated: if (options.visible) options.close(); else options.open()
    }
    Shortcut {
        sequence: "F11"
        autoRepeat: false
        enabled: !win.popup && !win.editing
        onActivated: if (win.visibility === Window.FullScreen) win.leaveStage(); else win.enterStage()
    }
    AudioSetup { id: routes; studio: desk }
    Collections { id: manager; studio: desk }
    KeySheet { id: keys; studio: desk }
    MidiPanel { id: midiPanel; studio: desk }
    SafetyPanel { id: safetyPanel; studio: desk }
    DeckTools { id: deckTools; studio: desk }
    Sheet {
        id: cutPanel
        width: 410
        studio: desk
        property real amount: 0.02
        onAboutToShow: amount = win.state.cutIn ?? 0.02
        contentItem: ColumnLayout {
            spacing: 12
            Tx { text: "Coupe scratch · zone muette"; size: 16; strong: true }
            Tx {
                text: "Définir la course silencieuse à chaque extrémité du crossfader. Le changement prend effet à la validation."
                Layout.fillWidth: true
                dim: true
                wrapMode: Text.Wrap
            }
            RowLayout {
                Layout.fillWidth: true
                Fader {
                    objectName: "cutIn"
                    studio: desk
                    Layout.fillWidth: true
                    title: "Zone muette du crossfader"
                    value: cutPanel.amount
                    display: (value * 100).toFixed(1) + " %"
                    low: 0; high: 0.25; step: 0.001; home: 0.02
                    onEdit: value => cutPanel.amount = Math.round(value * 1000) / 1000
                }
                Tx { text: (cutPanel.amount * 100).toFixed(1) + " %"; mono: true; strong: true }
            }
            RowLayout {
                Btn { text: "Par défaut"; onClicked: cutPanel.amount = 0.02 }
                Item { Layout.fillWidth: true }
                Btn { text: "Annuler"; onClicked: cutPanel.close() }
                Btn {
                    objectName: "applyCut"
                    text: "Appliquer"
                    filled: true
                    enabled: !!win.state.sharp
                    onClicked: {
                        const value = cutPanel.amount
                        cutPanel.close()
                        const change = () => desk.send("cutIn", 0, value)
                        if (win.live && win.state.cross > 0 && win.state.cross < 1)
                            desk.question("Ajuster la coupe en direct ?", "La modification peut faire varier le niveau en façade.", "Ajuster", change)
                        else change()
                    }
                }
            }
        }
    }
    Sheet {
        id: dialog
        objectName: "confirmation"
        studio: desk
        onOpened: dismissAction.forceActiveFocus(Qt.TabFocusReason)
        property string heading: ""
        property string detail: ""
        property string verb: ""
        property string dismiss: ""
        property var action
        function apply(callback) {
            close()
            callback()
        }
        width: 440
        contentItem: ColumnLayout {
            spacing: 14
            Tx { Layout.fillWidth: true; text: dialog.heading; strong: true; size: 16 }
            Tx { Layout.fillWidth: true; text: dialog.detail; wrapMode: Text.Wrap; maximumLineCount: 10 }
            RowLayout {
                Item { Layout.fillWidth: true }
                Btn { id: dismissAction; objectName: "dismissConfirmation"; text: dialog.dismiss; onClicked: dialog.close() }
                Btn {
                    objectName: "acceptConfirmation"
                    text: dialog.verb
                    alert: dialog.dismiss !== "Ignorer"
                    filled: !alert
                    hue: alert ? desk.danger : desk.accent
                    onClicked: dialog.apply(dialog.action)
                }
            }
        }
    }
    ConsoleMenu {
        id: options
        studio: desk
        y: titleBar.height
        editingTrack: win.editingTrack
        live: win.live
        onCutRequested: cutPanel.open()
    }
}

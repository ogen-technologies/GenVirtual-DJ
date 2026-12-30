pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: editor
    required property Studio studio
    readonly property var track: studio.preview
    readonly property bool ready: studio.prepared && !track.loading
    readonly property string lockReason: !ready ? "Choisir un titre dans la bibliothèque"
        : studio.state.frozen ? "Créer une copie de travail du set pour modifier la fiche"
        : studio.state.readOnly ? "Bibliothèque en lecture seule"
        : track.saving ? "Enregistrement de la fiche en cours" : ""
    readonly property bool writable: !lockReason
    readonly property bool compact: width < 960
    readonly property bool small: height < 190
    readonly property bool spacious: width >= 1120
    readonly property bool detail: height >= 220
    readonly property bool expanded: height >= 252
    readonly property int controlHeight: small ? 26 : expanded ? 34 : 31
    readonly property bool grid: page === 1 || page === 2
    readonly property int rate: track.rate || 1
    // L’enveloppe peut arriver pendant l’édition. Son dernier numéro
    // change sans que la génération du lecteur ou la fiche aient changé.
    readonly property string source: (track.wave || "").split("-").slice(0, 2).join("-")
    readonly property bool hasWave: !!studio.shapes[2]?.[0]?.length
    readonly property bool simulated: studio.state.mode === "simulation"
    readonly property bool demo: track.id === "demo-a" || track.id === "demo-b"
    readonly property bool analyzing: !!track.analyzing
    readonly property bool analyzed: !!track.analyzed
    readonly property string status: studio.state.frozen ? studio.version(track) || "Set figé"
        : studio.state.readOnly ? "Lecture seule" : track.saving ? "Enregistrement…"
        : track.dirty ? "Brouillon" : studio.version(track) || "Rév. " + (track.revision ?? 0)
    readonly property var points: studio.anchorMaps[2]
    readonly property var range: track.loops?.[slot] || null
    readonly property real marker: track.cues?.[slot] ?? -1
    readonly property real first: track.first || 0
    readonly property string tempoLabel: Number((track.bpm || 0).toFixed(3)).toString()
    readonly property string section: ["Fiche commune", "Grille fixe", "Grille variable", "Boucles mémorisées", "Repères mémorisés"][page]
    readonly property string summary: {
        if (!ready) return ""
        if (page === 0) return analyzing ? "Analyse en cours…" : analyzed ? "Analyse prête à comparer"
            : demo ? "Exercice intégré" : "Métadonnées"
        if (page === 1) return "Premier temps   " + studio.clock(first / rate, true)
        if (page === 2) return points.length > 1 ? points.length + " ancres"
            : points.length === 1 ? "Seconde ancre requise" : "Deux ancres minimum"
        const slots = (page === 3 ? track.loops : track.cues) || []
        return slots.filter(item => item != null).length + " / 8"
    }
    onTempoLabelChanged: bpm.text = tempoLabel
    readonly property string suggestion: JSON.stringify(track.suggestion || null)
    property real proposal: 0
    property int page: 0
    property int slot: 0
    property real span: 8
    color: studio.panel
    clip: true
    onSourceChanged: {
        proposal = first
        slot = 0
        span = 8
        number.text = "0"
        bpm.text = tempoLabel
        tags.text = tags.committed
        tonality.text = tonality.committed
        loopName.text = loopName.committed
    }
    onSlotChanged: loopName.text = loopName.committed
    onFirstChanged: if (page === 1) proposal = first
    onSuggestionChanged: {
        if (page !== 2 || !track.suggestion) return
        propose(track.suggestion.frame)
        number.text = String(track.suggestion.beat)
    }
    function propose(frame) {
        proposal = Math.max(0, Math.min(track.len - 1, Math.round(frame)))
    }
    function pick(frame) {
        if (!ready) return
        if (grid) propose(frame)
        else studio.send("previewSeek", 0, frame)
    }
    function ask(heading, detail, action, callback) {
        const wave = source
        const revision = track.revision
        studio.question(heading, detail, action, () => {
            if (source !== wave || revision !== track.revision) studio.info("La fiche a changé · action annulée")
            else callback()
        })
    }
    function tempo(factor) {
        const value = Number(bpm.text.replace(",", ".")) * factor
        if (!Number.isFinite(value) || value < 20 || value > 400) {
            studio.info("Choisir un tempo entre 20 et 400 BPM")
            return 0
        }
        return value
    }
    function scaleTempo(factor) {
        const value = tempo(factor)
        if (value) bpm.text = String(Number(value.toFixed(3)))
    }
    function saveGrid() {
        if (!writable) return
        const value = tempo(1)
        if (!value) return
        const frame = proposal
        const apply = () => studio.send("previewGrid", 0, value, String(frame))
        if (points.length > 0)
            ask("Remplacer la grille variable ?", "Le tempo saisi s’appliquera à tout le titre. Les ancres intermédiaires seront retirées du brouillon.", "Remplacer", apply)
        else apply()
    }
    function setAnchor() {
        if (!writable) return
        const beat = Number(number.text)
        if (!number.text.trim() || !Number.isSafeInteger(beat)) { studio.info("Saisir un numéro de temps entier"); return }
        studio.send("previewAnchor", 0, proposal, String(beat))
    }
    function saveLoop() {
        if (!writable || !(track.loop > 0)) return
        const n = slot
        const name = loopName.text.trim()
        const storeLoop = () => studio.send("previewRange", 0, n, name)
        if (range) ask("Remplacer la boucle " + (n + 1) + " ?", "La boucle courante remplacera « " + range.name + " » dans le brouillon.", "Remplacer", storeLoop)
        else storeLoop()
    }
    component Action: Btn {
        size: editor.compact || editor.small ? 12 : 13
        Layout.preferredHeight: editor.controlHeight
        Layout.minimumWidth: 29
        iconSize: 15
        disabledReason: editor.lockReason || tip
    }
    component Input: Field {
        Layout.preferredHeight: editor.controlHeight
        Layout.fillWidth: true
        Layout.minimumWidth: 45
        Layout.preferredWidth: 90
        property string whenFocused: ""
        onActiveFocusChanged: if (activeFocus) whenFocused = text
        Keys.onEscapePressed: {
            text = whenFocused
            editor.forceActiveFocus()
        }
    }
    component Note: Tx {
        visible: editor.height >= 210
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 16
        Layout.minimumWidth: 0
        color: editor.studio.muted
        wrapMode: Text.Wrap
        maximumLineCount: editor.height > 242 ? 3 : 1
        size: editor.expanded ? 13 : 12
    }
    component Status: Tx {
        text: editor.status
        strong: true
        size: 12
        color: editor.track.dirty || editor.lockReason ? editor.studio.amber : editor.studio.accent
    }
    component MetaField: Input {
        required property string committed
        required property string command
        property string source: ""
        enabled: editor.writable
        text: committed
        onCommittedChanged: if (!activeFocus || text === whenFocused) text = committed
        onAccepted: editor.forceActiveFocus()
        onActiveFocusChanged: if (activeFocus) source = editor.source
        onEditingFinished: {
            if (!editor.writable || source !== editor.source || text === whenFocused) return
            whenFocused = text
            editor.studio.send(command, 0, 0, text.trim())
        }
    }
    RowLayout {
        anchors.fill: parent
        anchors.margins: editor.compact || editor.small ? 6 : 10
        spacing: editor.compact ? 7 : 12
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumWidth: 0
            spacing: 5
            RowLayout {
                Layout.fillWidth: true
                spacing: 5
                Action {
                    objectName: "browse"
                    symbol: "list"
                    text: editor.compact ? "" : "Bibliothèque"
                    tip: "Choisir un titre dans la bibliothèque · Ctrl+F"
                    onClicked: editor.studio.search()
                }
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: editor.track.loading ? "Chargement…" : editor.track.title || "Sélectionner un titre"
                    strong: true
                    color: editor.studio.text
                    size: editor.compact ? 12 : 15
                    HoverHandler { id: headingHover }
                    ToolTip.visible: headingHover.hovered && truncated
                    ToolTip.text: text
                }
                Tx {
                    text: editor.grid ? (editor.proposal * 1000 / editor.rate).toFixed(1) + " ms"
                        : editor.studio.pointTime(editor.track)
                    size: editor.compact ? 12 : 15
                    color: editor.studio.accent
                    mono: true
                    visible: editor.ready
                }
                Action { symbol: "minus"; tip: "Dézoomer la fiche"; enabled: editor.ready && editor.span < 64; onClicked: editor.span *= 2 }
                Tx {
                    visible: editor.spacious
                    text: editor.span < 1 ? editor.span * 1000 + " ms" : editor.span + " s"
                    mono: true
                    dim: true
                    size: 12
                    horizontalAlignment: Text.AlignHCenter
                    Layout.preferredWidth: 42
                }
                Action { symbol: "plus"; tip: "Zoomer la fiche"; enabled: editor.ready && editor.span > 0.125; onClicked: editor.span /= 2 }
            }
            RowLayout {
                visible: editor.detail && editor.ready
                spacing: 10
                Status {}
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: editor.tempoLabel + " BPM   ·   " + (editor.track.key || "Tonalité inconnue")
                        + (editor.points.length ? "   ·   " + editor.points.length + (editor.points.length === 1 ? " ancre" : " ancres") : "")
                    dim: true
                    size: 12
                }
                Tx {
                    visible: !editor.compact
                    text: editor.grid ? "Curseur de grille · écoute indépendante"
                        : "Durée  " + editor.studio.clock(editor.track.len / editor.rate, true)
                    dim: true
                    size: 12
                }
            }
            WaveBand {
                objectName: "previewWave"
                studio: editor.studio
                channel: 2
                gridEditor: editor.grid
                seconds: editor.span
                enabled: editor.ready
                target: editor.grid ? editor.proposal : head
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 28
                onPick: frame => editor.pick(frame)
                Tx {
                    anchors.centerIn: parent
                    visible: !editor.ready || !editor.hasWave
                    dim: true
                    text: editor.track.loading ? "Préparation du titre…" : !editor.ready ? "Choisir un titre · Ctrl+F"
                        : "Forme d’onde indisponible"
                }
            }
            WaveBand {
                objectName: "previewOverview"
                studio: editor.studio
                channel: 2
                visible: editor.height >= 202
                overview: true
                enabled: editor.ready
                Layout.fillWidth: true
                Layout.preferredHeight: editor.height > 255 ? 35 : 23
                onPick: frame => editor.pick(frame)
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                enabled: editor.ready
                Action {
                    objectName: "previewPlay"
                    symbol: editor.track.playing ? "pause" : "play"
                    text: !editor.studio.canListen ? "Muet" : editor.compact ? "" : editor.track.playing ? "Pause" : editor.simulated ? "Simuler" : "Préécouter"
                    tip: editor.simulated ? "Lecture ou pause de la simulation muette" : "Lecture ou pause de la fiche au casque"
                    disabledReason: !editor.ready ? "Sélectionner un titre" : "Édition silencieuse · configurer une sortie casque"
                    active: !!editor.track.playing
                    filled: editor.studio.canListen
                    enabled: editor.studio.canListen
                    onClicked: editor.studio.send("previewPlay")
                }
                Action {
                    symbol: "stop"
                    enabled: editor.studio.previewActive || editor.track.pos > 0
                    tip: "Arrêter la préécoute et rendre le casque au PFL"
                    onClicked: editor.studio.send("previewStop")
                }
                Action {
                    symbol: "prev"
                    tip: "Reculer le curseur d’une seconde"
                    onClicked: editor.pick(Math.max(0, (editor.grid ? editor.proposal : editor.track.pos) - editor.rate))
                }
                Action {
                    symbol: "next"
                    tip: "Avancer le curseur d’une seconde"
                    onClicked: editor.pick(Math.min(editor.track.len - 1, (editor.grid ? editor.proposal : editor.track.pos) + editor.rate))
                }
                Glyph { name: "headphones"; ink: editor.studio.accent; width: 16; height: 16 }
                Fader {
                    objectName: "previewGain"
                    studio: editor.studio
                    Layout.fillWidth: true
                    Layout.minimumWidth: 36
                    Layout.preferredHeight: 24
                    title: "Volume de la préparation avant mélange casque"
                    value: editor.track.gain ?? 0
                    home: 0.25
                    onEdit: value => editor.studio.send("previewGain", 0, value)
                }
                Tx {
                    text: Math.round((editor.track.gain || 0) * 100) + " %"
                    mono: true
                    dim: true
                    size: 12
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 5
                Tx {
                    visible: editor.grid
                    objectName: "transferClock"
                    text: (editor.compact ? "Éc. " : "Écoute  ") + editor.studio.pointTime(editor.track)
                    mono: true
                    size: editor.compact ? 11 : 13
                    color: editor.studio.accent
                    Accessible.name: "Point de préécoute à transférer · " + editor.studio.pointTime(editor.track)
                }
                Repeater {
                    model: 2
                    TransferButton {
                        required property int index
                        studio: editor.studio
                        channel: index
                        buttonName: "editorTransfer" + letter
                        abbreviated: editor.width < (editor.grid ? 1100 : 940)
                        Layout.fillWidth: true
                        Layout.minimumWidth: 75
                        Layout.preferredWidth: 1
                        Layout.preferredHeight: editor.small ? 28 : 32
                    }
                }
            }
        }
        Rectangle { Layout.fillHeight: true; width: 1; color: editor.studio.grid }
        ColumnLayout {
            Layout.preferredWidth: Math.min(720, Math.max(395, editor.width * 0.50))
            Layout.minimumWidth: 395
            Layout.fillWidth: false
            Layout.fillHeight: true
            enabled: editor.ready
            spacing: editor.small ? 4 : 7
            RowLayout {
                Layout.fillWidth: true
                spacing: 2
                Repeater {
                    model: ["Fiche", "Grille", "Ancres", "Boucles", "Repères"]
                    Action {
                        required property string modelData
                        required property int index
                        objectName: "editorTab" + index
                        text: modelData
                        flat: true
                        toggle: true
                        active: editor.page === index
                        Layout.fillWidth: true
                        Layout.preferredWidth: editor.compact ? [42, 44, 52, 58, 60][index] : implicitWidth
                        onClicked: {
                            editor.page = index
                            if (index === 1) editor.propose(editor.first)
                            if (index === 2) {
                                editor.propose(editor.track.pos)
                                number.text = String(Math.round(editor.track.beat ?? 0))
                            }
                        }
                    }
                }
                Action {
                    symbol: "undo"
                    tip: "Annuler dans le brouillon · Ctrl+Z"
                    disabledReason: editor.lockReason || "Aucune modification à annuler"
                    enabled: editor.writable && !!editor.track.canUndo
                    onClicked: editor.studio.send("previewUndo")
                }
                Action {
                    symbol: "redo"
                    tip: "Rétablir dans le brouillon · Ctrl+Maj+Z"
                    disabledReason: editor.lockReason || "Aucune modification à rétablir"
                    enabled: editor.writable && !!editor.track.canRedo
                    onClicked: editor.studio.send("previewRedo")
                }
                Action {
                    objectName: "previewSave"
                    symbol: "save"
                    tip: editor.points.length === 1 ? "Ajouter une seconde ancre avant d’enregistrer"
                        : "Enregistrer la fiche en bibliothèque · Ctrl+S"
                    text: editor.spacious ? "Enregistrer" : ""
                    enabled: editor.writable && !!editor.track.dirty && editor.points.length !== 1
                    filled: enabled
                    disabledReason: editor.lockReason || (editor.points.length === 1 ? tip : "Fiche à jour")
                    onClicked: editor.studio.send("previewSave")
                }
            }
            Rectangle { Layout.fillWidth: true; height: 1; color: editor.studio.grid }
            RowLayout {
                visible: editor.expanded
                Layout.fillWidth: true
                Tx {
                    text: editor.section
                    strong: true
                    size: 14
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                }
                Tx {
                    text: editor.summary
                    size: 12
                    color: editor.page === 2 && editor.points.length === 1 ? editor.studio.amber : editor.studio.accent
                }
            }
            ColumnLayout {
                visible: editor.page === 0
                Layout.fillHeight: true
                Layout.fillWidth: true
                spacing: editor.detail ? 8 : 4
                RowLayout {
                    Tx { text: "Tags"; Layout.preferredWidth: 66; dim: true }
                    MetaField {
                        id: tags
                        objectName: "previewTags"
                        Accessible.name: "Tags séparés par des virgules"
                        placeholderText: editor.compact ? "soir, calme" : "Ex. soir, calme, ouverture"
                        committed: editor.track.tags || ""
                        command: "previewTags"
                    }
                    Action {
                        objectName: "previewAnalyse"
                        text: editor.compact ? "" : editor.analyzing ? "En cours…" : "Analyser"
                        symbol: "grid"
                        tip: "Estimer le tempo et la tonalité sans modifier la fiche"
                        disabledReason: editor.lockReason || (editor.demo ? "Choisir un titre local pour lancer une analyse" : "Analyse en cours")
                        enabled: editor.writable && !editor.demo && !editor.analyzing
                        active: editor.analyzing
                        onClicked: editor.studio.send("previewAnalyse")
                    }
                    Action {
                        objectName: "previewCompare"
                        text: editor.compact ? "" : "Comparer"
                        symbol: editor.compact ? "mix" : ""
                        tip: "Comparer les résultats de l’analyse à la fiche"
                        disabledReason: editor.analyzing ? "Analyse en cours" : "Lancer une analyse pour comparer les propositions"
                        active: editor.analyzed
                        enabled: editor.analyzed
                        onClicked: editor.studio.safetyAt(1)
                    }
                }
                RowLayout {
                    Tx { text: "Tonalité"; Layout.preferredWidth: 66; dim: true }
                    MetaField {
                        id: tonality
                        objectName: "previewKey"
                        Accessible.name: "Tonalité corrigée"
                        placeholderText: "Automatique"
                        maximumLength: 16
                        committed: editor.track.key || ""
                        command: "previewKey"
                    }
                    Status { visible: !editor.detail }
                    Action {
                        text: editor.track.dirty ? "Annuler tout" : editor.compact ? "Version préc." : "Version précédente"
                        enabled: editor.writable && (editor.track.dirty || (editor.track.revision || 0) > 0)
                        tip: editor.track.dirty ? "Abandonner le brouillon de cette fiche" : "Revenir à la version précédente de la fiche"
                        disabledReason: editor.lockReason || "Aucune version précédente"
                        onClicked: {
                            if (editor.track.dirty)
                                editor.ask("Abandonner le brouillon ?", "Toutes les modifications non enregistrées de la fiche seront perdues.", "Abandonner", () => editor.studio.send("previewDiscard"))
                            else editor.ask("Revenir à la version précédente ?", "La version enregistrée de cette fiche sera remplacée.", "Revenir", () => editor.studio.send("previewRevert"))
                        }
                    }
                }
                RowLayout {
                    Tx { text: "Au début"; Layout.preferredWidth: 66; dim: true }
                    Repeater {
                        model: 2
                        Action {
                            required property int index
                            readonly property var deck: editor.studio.state.decks[index]
                            readonly property bool same: deck.id === editor.track.id
                            objectName: "previewApply" + editor.studio.letter(index)
                            Layout.fillWidth: true
                            text: (same ? "Actualiser " : "Charger ") + editor.studio.letter(index)
                            hue: editor.studio.deckColor(index)
                            foreground: hue
                            strong: true
                            enabled: editor.writable && !editor.track.dirty && !deck.playing && !deck.loading && !editor.studio.busy(index) && !deck.held && !deck.live
                            tip: "Adopter la fiche au début du titre sur " + editor.studio.letter(index) + " à l’arrêt"
                            disabledReason: editor.lockReason || (editor.track.dirty ? "Enregistrer la fiche avant de l’appliquer"
                                : deck.playing || deck.held || deck.live ? "Arrêter la platine et la retirer de la façade"
                                : "Attendre la fin de la commande sur cette platine")
                            onClicked: {
                                const wave = deck.wave
                                const target = index
                                if (deck.loaded && !same)
                                    editor.ask("Remplacer la platine " + editor.studio.letter(target) + " ?",
                                        "« " + editor.track.title + " » remplacera « " + deck.title + " » à l’arrêt.", "Remplacer", () => {
                                            if (editor.studio.state.decks[target].wave === wave) editor.studio.send("previewApply", target)
                                            else editor.studio.info("La platine a changé · action annulée")
                                        })
                                else editor.studio.send("previewApply", target)
                            }
                        }
                    }
                }
                Note {
                    text: editor.lockReason || (editor.track.dirty ? "Enregistrer la fiche avec Ctrl+S avant de l’appliquer à une platine à l’arrêt."
                        : "Les platines gardent leur version jusqu’à l’application de la fiche. Séparer les tags par des virgules.")
                }
            }
            ColumnLayout {
                visible: editor.grid
                Layout.fillHeight: true
                Layout.fillWidth: true
                spacing: editor.detail ? 8 : 4
                RowLayout {
                    visible: editor.page === 1
                    Tx { text: "BPM"; dim: true }
                    Input {
                        id: bpm
                        objectName: "bpm"
                        text: editor.tempoLabel
                        enabled: editor.writable
                        maximumLength: 10
                        inputMethodHints: Qt.ImhFormattedNumbersOnly
                        Accessible.name: "Tempo de la fiche"
                        onAccepted: { editor.saveGrid(); editor.forceActiveFocus() }
                    }
                    Action { text: "÷2"; enabled: editor.writable; tip: "Diviser le tempo proposé par deux"; onClicked: editor.scaleTempo(0.5) }
                    Action { text: "×2"; enabled: editor.writable; tip: "Doubler le tempo proposé"; onClicked: editor.scaleTempo(2) }
                    Action { text: "Premier temps"; tip: "Revenir au premier temps de la grille"; onClicked: editor.propose(editor.first) }
                }
                RowLayout {
                    visible: editor.page === 2
                    ComboBox {
                        id: anchorsBox
                        objectName: "anchorsBox"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 80
                        Layout.preferredWidth: 130
                        Layout.preferredHeight: editor.controlHeight
                        leftPadding: 8
                        rightPadding: 26
                        Accessible.name: "Ancre à modifier"
                        model: editor.points.map(p => "Temps " + p.beat + " · " + editor.studio.clock(p.frame / editor.rate, true))
                        displayText: count ? currentText : "Aucune ancre"
                        enabled: count > 0
                        background: Rectangle {
                            radius: 4
                            color: anchorsBox.hovered && anchorsBox.enabled ? editor.studio.raised : editor.studio.well
                            border.color: anchorsBox.visualFocus ? editor.studio.accent : editor.studio.border
                        }
                        indicator: Glyph {
                            name: "down"
                            ink: editor.studio.muted
                            width: 15; height: width
                            x: anchorsBox.width - width - 8
                            y: (anchorsBox.height - height) / 2
                        }
                        contentItem: Tx { text: anchorsBox.displayText; dim: !anchorsBox.enabled; size: 12 }
                        onActivated: index => {
                            const a = editor.points[index]
                            editor.propose(a.frame)
                            number.text = String(a.beat)
                        }
                    }
                    Action {
                        symbol: "close"
                        tip: "Retirer l’ancre sélectionnée"
                        enabled: editor.writable && anchorsBox.currentIndex >= 0
                        disabledReason: editor.lockReason || "Choisir l’ancre à retirer"
                        onClicked: editor.studio.send("previewRemove", 0, anchorsBox.currentIndex)
                    }
                    Action {
                        text: "Extrapoler"
                        tip: "Prolonger la grille au-delà des ancres extrêmes"
                        active: !!editor.track.extrapolate
                        toggle: true
                        disabledReason: editor.lockReason || "Placer au moins deux ancres"
                        enabled: editor.writable && editor.points.length >= 2
                        onClicked: editor.studio.send("previewExtrapolate", 0, active ? 0 : 1)
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Action { text: editor.compact ? "Position" : "Tête de lecture"; tip: "Placer le curseur à la position de préécoute"; Layout.fillWidth: true; onClicked: editor.propose(editor.track.pos) }
                    Action { text: "−1 ms"; enabled: editor.proposal > 0; Layout.fillWidth: true; onClicked: editor.propose(editor.proposal - editor.rate / 1000) }
                    Action { text: "+1 ms"; enabled: editor.proposal < editor.track.len - 1; Layout.fillWidth: true; onClicked: editor.propose(editor.proposal + editor.rate / 1000) }
                    Action {
                        text: "Suggérer"
                        visible: editor.page === 2
                        tip: "Demander une ancre candidate, puis la vérifier avant validation"
                        Layout.fillWidth: true
                        onClicked: editor.studio.send("previewSuggest", 0, editor.proposal)
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Tx { text: "Temps"; visible: editor.page === 2; dim: true }
                    Input {
                        id: number
                        visible: editor.page === 2
                        objectName: "anchorBeat"
                        Accessible.name: "Numéro de temps signé, zéro au premier temps"
                        text: "0"
                        enabled: editor.writable
                        inputMethodHints: Qt.ImhFormattedNumbersOnly
                        onAccepted: editor.setAnchor()
                    }
                    Action {
                        text: editor.simulated ? "Simuler ici" : "Écouter ici"
                        tip: "Placer la tête de préécoute au curseur et lancer la lecture"
                        disabledReason: "Configurer une sortie casque indépendante"
                        enabled: editor.studio.canListen
                        onClicked: {
                            editor.studio.send("previewSeek", 0, editor.proposal)
                            if (!editor.track.playing) editor.studio.send("previewPlay")
                        }
                    }
                    Action {
                        objectName: "commitGrid"
                        enabled: editor.writable
                        text: editor.page === 1 ? "Fixer la grille" : "Ancrer"
                        tip: editor.page === 1 ? "Appliquer ce tempo et le premier temps au brouillon"
                            : "Ajouter ou déplacer le temps sélectionné dans le brouillon"
                        Layout.fillWidth: true
                        filled: enabled
                        onClicked: editor.page === 1 ? editor.saveGrid() : editor.setAnchor()
                    }
                }
                Note {
                    color: editor.page === 2 && editor.points.length === 1 ? editor.studio.amber : editor.studio.muted
                    text: editor.page === 2 && editor.points.length === 1 ? "Ajouter une seconde ancre avant d’enregistrer la grille variable."
                        : editor.page === 1 ? "Placer le premier temps sur l’onde. Le tempo choisi s’appliquera à tout le titre."
                        : "Le premier temps porte le numéro 0. Placer l’ancre sur l’onde, vérifier son numéro puis valider."
                }
            }
            ColumnLayout {
                Layout.fillHeight: true
                Layout.fillWidth: true
                visible: editor.page >= 3
                spacing: editor.detail ? 8 : 4
                RowLayout {
                    spacing: 4
                    Layout.fillWidth: true
                    Repeater {
                        model: 8
                        Action {
                            required property int index
                            objectName: (editor.page === 3 ? "savedLoop" : "savedCue") + index
                            readonly property string label: editor.page === 3 ? editor.track.loops?.[index]?.name || ""
                                : editor.track.cues?.[index] != null ? editor.studio.clock(editor.track.cues[index] / editor.rate, true) : ""
                            text: String(index + 1)
                            tip: (editor.page === 3 ? "Boucle " : "Repère ") + text + " · " + (label || "Libre")
                            active: !!label
                            strong: active || filled
                            filled: editor.slot === index
                            Layout.fillWidth: true
                            onClicked: editor.slot = index
                        }
                    }
                }
                RowLayout {
                    visible: editor.page === 3
                    Layout.fillWidth: true
                    spacing: 4
                    Action {
                        text: "IN"
                        tip: "Entrée à la position de préécoute"
                        active: editor.track.loopIn != null
                        onClicked: editor.studio.send("previewIn")
                    }
                    Action {
                        text: "OUT"
                        tip: "Sortie à la position de préécoute"
                        enabled: editor.track.loopIn != null && !editor.track.loop
                        disabledReason: editor.track.loop ? "Sortir de la boucle en cours" : "Définir l’entrée avec IN"
                        onClicked: editor.studio.send("previewOut")
                    }
                    Repeater {
                        model: [1, 2, 4, 8]
                        Action {
                            required property int modelData
                            text: String(modelData)
                            tip: "Boucle de " + text + " temps"
                            active: editor.track.loop === modelData
                            toggle: true
                            Layout.fillWidth: true
                            onClicked: editor.studio.send("previewLoop", 0, modelData)
                        }
                    }
                    Action {
                        text: "Sortir"
                        disabledReason: "Aucune boucle active"
                        enabled: editor.track.loop > 0 || editor.track.loopIn != null
                        onClicked: editor.studio.send("previewLoop", 0, 0)
                    }
                }
                RowLayout {
                    visible: editor.page === 3
                    Layout.fillWidth: true
                    spacing: 4
                    Input {
                        id: loopName
                        objectName: "loopName"
                        placeholderText: "Boucle " + (editor.slot + 1)
                        readonly property string committed: editor.range?.name || ""
                        text: committed
                        onCommittedChanged: text = committed
                        enabled: editor.writable
                        maximumLength: 64
                        Accessible.name: "Nom de la boucle"
                        onAccepted: if (store.enabled) store.click()
                    }
                    Action {
                        id: store
                        text: editor.range ? "Remplacer" : "Mémoriser"
                        enabled: editor.writable && editor.track.loop > 0
                        disabledReason: editor.lockReason || "Activer une boucle avant de la mémoriser"
                        filled: enabled
                        onClicked: editor.saveLoop()
                    }
                    Action { text: "Rappeler"; enabled: !!editor.range; disabledReason: "Emplacement libre"; onClicked: editor.studio.send("previewRecall", 0, editor.slot) }
                    Action {
                        symbol: "close"
                        enabled: editor.writable && !!editor.range
                        tip: "Supprimer la boucle mémorisée"
                        disabledReason: editor.lockReason || "Emplacement libre"
                        onClicked: {
                            const n = editor.slot
                            editor.ask("Effacer la boucle " + (n + 1) + " ?", "La boucle sera retirée du brouillon.", "Effacer", () => editor.studio.send("previewDelete", 0, n))
                        }
                    }
                }
                Tx {
                    visible: editor.page === 4
                    text: "Repère " + (editor.slot + 1) + "   ·   " + (editor.marker < 0 ? "Libre" : editor.studio.clock(editor.marker / editor.rate, true))
                    mono: true
                    color: editor.studio.accent
                }
                RowLayout {
                    visible: editor.page === 4
                    Layout.fillWidth: true
                    Action { text: "Fixer ici"; Layout.fillWidth: true; filled: enabled; enabled: editor.writable && editor.marker < 0; disabledReason: editor.lockReason || "Effacer le repère ou choisir une case libre"; onClicked: editor.studio.send("previewSetHot", 0, editor.slot) }
                    Action { text: "Rejoindre"; Layout.fillWidth: true; filled: enabled; enabled: editor.marker >= 0; disabledReason: "Emplacement libre"; onClicked: editor.studio.send("previewHot", 0, editor.slot) }
                    Action {
                        text: "Effacer"
                        Layout.fillWidth: true
                        enabled: editor.writable && editor.marker >= 0
                        disabledReason: editor.lockReason || "Emplacement libre"
                        onClicked: {
                            const n = editor.slot
                            editor.ask("Effacer le repère " + (n + 1) + " ?", "Le repère sera retiré du brouillon.", "Effacer", () => editor.studio.send("previewClearHot", 0, n))
                        }
                    }
                }
                Note {
                    text: editor.page === 4 ? "Choisir un emplacement, déplacer la tête de préécoute puis fixer le repère. Les touches 1–8 restent dédiées aux platines."
                        : editor.range ? "Boucle " + (editor.slot + 1) + " · " + editor.range.name + " · " + editor.studio.clock(editor.range.start / editor.rate, true) + " → " + editor.studio.clock(editor.range.end / editor.rate, true)
                        : "Tracer une boucle avec IN et OUT ou choisir une longueur en temps, puis lui donner un nom."
                }
            }
        }
    }
}

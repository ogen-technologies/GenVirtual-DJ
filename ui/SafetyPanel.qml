pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

Sheet {
    id: panel
    objectName: "safetyPanel"
    width: Math.min(800, parent.width - 24)
    height: Math.min(516, parent.height - 20)
    padding: 14
    readonly property var state: studio.state
    readonly property var data: state.safety || ({})
    readonly property var preview: studio.preview
    readonly property string rows: JSON.stringify(data.drafts || [])
    readonly property var drafts: JSON.parse(rows)
    readonly property string proposals: JSON.stringify(data.analysis || null)
    readonly property var analysis: JSON.parse(proposals)
    readonly property var recording: data.record || ({})
    property int page: 0
    property int requestedPage: -1
    property int selected: 0
    property double selectedToken: -1
    readonly property var draft: drafts[selected] || null
    readonly property bool compactReview: height < 490 && !!draft
    readonly property var changes: draft?.changes || []
    readonly property string comparisonId: JSON.stringify([draft?.token, draft?.current])
    // Keep an explicit decision for each conflicting field. A new draft or
    // shared revision always starts a separate comparison.
    property var decisions: ({})
    onComparisonIdChanged: decisions = ({})
    readonly property var choices: changes.map((item, index) =>
        decisions[index] || (item.conflict ? "" : "draft"))
    function choose(index, choice) {
        const copy = Object.assign({}, decisions)
        copy[index] = choice
        decisions = copy
    }
    readonly property bool idle: !state.recording && !studio.previewActive
        && !state.decks.some(d => d.playing || d.loading || d.held || !!d.pending || !!d.pendingActions?.length)
    readonly property string idleHint: "Arrêtez les platines, la préécoute et la prise. Attendez la fin des effets."
    readonly property string waitReason: !idle ? idleHint : preview.dirty || preview.saving ? "Terminez la préparation en cours." : ""
    readonly property string adoptReason: waitReason || (studio.mode === 2 ? "Quittez le mode Scène avant d’appliquer un brouillon."
        : !draft?.current ? "Comparez le brouillon à la version commune avant de l’appliquer."
        : choices.includes("") ? "Conflit · choisissez la valeur à garder sur chaque ligne en ambre."
        : !choices.includes("draft") ? "Aucune correction retenue. Vous pouvez conserver ou écarter le brouillon." : "")
    readonly property bool demo: ["demo-a", "demo-b"].includes(preview.id)
    readonly property string analyseReason: data.analyzing ? "Analyse en cours. Les résultats apparaîtront ici."
        : preview.loading ? "Chargement de la fiche en cours."
        : !preview.loaded || demo ? "Ouvrez un fichier audio local dans Préparation pour lancer une analyse." : ""
    readonly property string proposalReason: state.frozen ? "Dupliquez le set figé pour modifier cette fiche."
        : studio.mode === 2 ? "Quittez le mode Scène pour retenir une proposition."
        : preview.loading || preview.saving ? "Attendez la fin de l’opération sur la fiche." : ""
    readonly property string gridReason: proposalReason || (preview.anchors?.length ? "Grille variable conservée. Ajustez ses ancres dans Préparation." : "")
    readonly property bool canRecover: !data.busy && !state.recording
    readonly property var trial: data.trial || null
    readonly property string trialProfile: trial?.profile === "desktop" ? "Bureau" : "Komplete"
    readonly property int indexed: trial?.indexed || 0
    readonly property string loadReason: {
        if (!trial) return ""
        if (!studio.physical || !state.independent || state.profile !== trial.profile || state.rate !== 48000 || state.quantum !== 128)
            return "Armez les quatre sorties du profil " + trialProfile + " à 48 kHz et 128 trames."
        const missing = []
        if (!preview.playing) missing.push("préécoute")
        for (let i = 0; i < 2; ++i) {
            const deck = state.decks[i]
            const letter = studio.letter(i)
            if (!deck.playing) missing.push("lecture " + letter)
            if (!deck.keyActive) missing.push("verrou tonal " + letter)
            if (!deck.fx || !(deck.wet > 0)) missing.push("effet dosé sur " + letter)
            if (!deck.eq.some(x => Math.abs(x - 1) > 0.001)) missing.push("égaliseur " + letter)
        }
        return missing.length ? "À régler · " + missing.join(", ") + "." : ""
    }
    readonly property string trialReason: !trial ? "" : trial.started ? trial.running
        ? "Test en cours." : "Test terminé. Consultez le rapport."
        : state.recording || data.take || state.captureError ? "Terminez la prise et vérifiez les alertes."
        : loadReason
    function showPage(index) {
        requestedPage = index
        open()
    }
    onClosed: studio.send("safetySetup")
    onOpened: {
        studio.send("safetySetup", 0, 1)
        selected = 0
        selectedToken = -1
        page = requestedPage >= 0 ? requestedPage : state.captureError ? 2 : state.draftCount ? 0 : preview.loaded ? 1 : 2
        requestedPage = -1
        scroll.contentItem.contentY = 0
    }
    onDraftsChanged: {
        const match = drafts.findIndex(d => d.token === selectedToken)
        selected = Math.max(0, match)
        if (match < 0) selectedToken = -1
    }
    onPageChanged: scroll.contentItem.contentY = 0
    function bpm(value) {
        return value ? Number(value).toFixed(2).replace(".", ",") + " BPM" : "Tempo inconnu"
    }
    function count(value) {
        return Number(value || 0).toLocaleString(Qt.locale("fr_FR"), "f", 0)
    }
    function reveal(item) {
        const pane = scroll.contentItem as Flickable
        if (!pane) return
        const top = item.mapToItem(body, 0, 0).y
        if (top < pane.contentY) pane.contentY = Math.max(0, top - 4)
        else if (top + item.height > pane.contentY + scroll.availableHeight)
            pane.contentY = Math.max(0, top + item.height - scroll.availableHeight)
    }
    component Action: Btn {
        id: action
        onActiveFocusChanged: if (activeFocus) panel.reveal(action)
    }
    component ReviewRow: RowLayout {
        id: row
        required property int index
        required property var modelData
        Layout.fillWidth: true
        spacing: 6
        readonly property string choice: panel.choices[index] || ""
        ColumnLayout {
            Layout.preferredWidth: 140
            Layout.minimumWidth: 110
            spacing: 1
            Tx {
                Layout.fillWidth: true
                text: row.modelData.label + (row.choice ? "" : " · conflit")
                color: row.choice ? panel.studio.text : panel.studio.amber
                strong: true
            }
            Tx {
                Layout.fillWidth: true
                text: "Base · " + row.modelData.base
                size: 12
                dim: true
                HoverHandler { id: hover }
                ToolTip.visible: hover.hovered
                ToolTip.text: text
            }
        }
        Repeater {
            model: ["draft", "common"]
            Action {
                id: option
                required property string modelData
                readonly property string source: modelData === "draft" ? "Brouillon" : "Commune"
                objectName: "review" + modelData + row.index
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 180
                Layout.preferredHeight: 40
                toggle: true
                active: row.choice === modelData
                symbol: active ? "check" : ""
                text: source + " · " + row.modelData[modelData]
                tip: row.modelData.label + " · " + text + " · Base " + row.modelData.base
                hue: modelData === "draft" ? panel.studio.accent : panel.studio.blue
                onClicked: panel.choose(row.index, modelData)
            }
        }
    }
    component Note: Tx {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        wrapMode: Text.Wrap
        size: 12
        dim: true
    }
    component Rule: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: panel.studio.border
    }
    function confirmDiscard() {
        const d = draft
        studio.question("Écarter ce brouillon ?", d.title + " · La préparation enregistrée sera conservée.",
                        "Écarter", () => studio.send("draftDiscard", 0, d.token))
    }
    FileDialog {
        id: archive
        title: "Exporter les données locales"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "gvdj"
        nameFilters: ["Sauvegarde GenVirtual DJ (*.gvdj)"]
        onAccepted: panel.studio.send("exportData", 0, 0, selectedFile)
    }
    FileDialog {
        id: repair
        title: "Créer une copie de la prise interrompue"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "wav"
        nameFilters: ["Audio WAV (*.wav)"]
        onAccepted: panel.studio.send("recoverTake", 0, 0, selectedFile)
    }
    contentItem: ColumnLayout {
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Glyph { name: "shield"; ink: panel.studio.accent; width: 21; height: 21 }
            Tx { text: "Sécurité et suivi"; size: 17; strong: true; Layout.fillWidth: true }
            Tx {
                text: panel.state.exerciceSession ? "Exercices   ·   Journal inactif" : panel.data.journal ? "Journal automatique" : "Journal inactif"
                color: panel.data.journal ? panel.studio.green : panel.studio.amber
                size: 12
            }
            Btn { objectName: "closeSafety"; symbol: "close"; flat: true; tip: "Fermer le suivi de session"; onClicked: panel.close() }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: ["Brouillons", "Analyse", "Récupération"]
                Btn {
                    required property int index
                    required property string modelData
                    objectName: "safetyTab" + index
                    text: modelData + (index === 0 ? "   " + (panel.state.draftCount ?? panel.drafts.length) : index === 2 && panel.state.captureError ? "   ·   Alerte" : "")
                    active: panel.page === index
                    toggle: true
                    alert: index === 2 && !!panel.state.captureError
                    hue: alert ? panel.studio.danger : panel.studio.accent
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    onClicked: panel.page = index
                }
            }
        }
        Rule {}
        ScrollView {
            id: scroll
            Layout.fillHeight: true
            Layout.fillWidth: true
            Layout.minimumHeight: 60
            contentWidth: availableWidth
            contentHeight: body.implicitHeight
            clip: true
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ColumnLayout {
                id: body
                width: Math.max(0, scroll.availableWidth - 14)
                spacing: 10
                ColumnLayout {
                    visible: panel.page === 0
                    Layout.fillWidth: true
                    spacing: panel.compactReview ? 6 : 9
                    Tx {
                        visible: !panel.compactReview
                        Layout.fillWidth: true
                        text: panel.draft ? "Choisir une correction" : "Aucun brouillon en attente"
                        strong: true
                        size: 14
                    }
                    Note {
                        visible: !panel.compactReview
                        text: "Pendant le mix, vos repères et votre grille restent privés jusqu’à validation. Les sets figés conservent leur version."
                    }
                    ComboBox {
                        id: picker
                        visible: !!panel.draft
                        Accessible.name: "Brouillon · " + currentText
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.preferredWidth: 100
                        implicitHeight: 34
                        model: panel.drafts.map(d => panel.studio.letter(d.deck) + "   ·   " + d.title)
                        currentIndex: panel.selected
                        onActivated: {
                            panel.selected = currentIndex
                            panel.selectedToken = panel.draft?.token ?? -1
                        }
                        onActiveFocusChanged: if (activeFocus) panel.reveal(picker)
                        ToolTip.visible: hovered && !popup.visible && currentText.length > 65
                        ToolTip.text: currentText
                    }
                    Rectangle {
                        visible: !!panel.draft
                        Layout.fillWidth: true
                        implicitHeight: comparison.implicitHeight + 20
                        color: panel.studio.well
                        radius: 4
                        GridLayout {
                            id: comparison
                            anchors.fill: parent
                            anchors.margins: 10
                            columns: 3
                            columnSpacing: 14
                            rowSpacing: panel.compactReview ? 5 : 8
                            Tx { text: "Version de départ"; dim: true }
                            Tx { text: "v" + (panel.draft?.base ?? "—"); mono: true; Layout.maximumWidth: 140 }
                            Tx { text: panel.bpm(panel.draft?.before); Layout.fillWidth: true; Layout.minimumWidth: 0 }
                            Tx { text: "Votre brouillon"; strong: true; color: panel.studio.accent }
                            Tx { text: panel.studio.letter(panel.draft?.deck ?? 2); color: panel.studio.deckColor(panel.draft?.deck ?? 2); strong: true }
                            Tx {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                strong: true
                                text: panel.bpm(panel.draft?.bpm) + "   ·   " + (panel.draft?.key || "Tonalité inconnue")
                            }
                            Tx { text: "Version commune"; dim: true }
                            Tx { text: panel.draft?.current ? "v" + panel.draft.current : "—"; mono: true; Layout.maximumWidth: 140 }
                            Tx {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                text: panel.draft?.current ? panel.bpm(panel.draft.currentBpm) : "À comparer"
                            }
                            Tx { text: "Repères modifiés"; dim: true }
                            Tx { Layout.columnSpan: 2; Layout.fillWidth: true; text: panel.draft?.cues || "Aucun" }
                        }
                    }
                    Repeater {
                        model: panel.changes
                        delegate: ReviewRow {}
                    }
                    Note {
                        visible: !!panel.draft
                        text: panel.adoptReason || "Seules les valeurs choisies seront conservées. Les platines chargées et le set figé gardent leur version."
                        color: panel.choices.includes("") ? panel.studio.amber : panel.studio.muted
                    }
                    RowLayout {
                        visible: !!panel.draft
                        Layout.fillWidth: true
                        Action {
                            objectName: "compareDraft"
                            text: "Comparer"
                            enabled: !panel.waitReason
                            disabledReason: panel.waitReason
                            filled: enabled && !panel.draft?.current
                            onClicked: panel.studio.send("draftInspect", 0, panel.draft.token)
                        }
                        Action {
                            objectName: "adoptDraft"
                            text: "Appliquer au titre"
                            enabled: !!panel.draft && !panel.adoptReason
                            disabledReason: panel.adoptReason
                            filled: enabled
                            onClicked: {
                                const d = panel.draft
                                const request = JSON.stringify({ version: d.current, choices: panel.choices })
                                const count = panel.choices.filter(c => c === "draft").length
                                panel.studio.question("Mettre à jour la préparation commune ?",
                                    d.title + " · " + count + " sur " + panel.choices.length
                                    + " modifications retenues. Le brouillon sera retiré après l’enregistrement.",
                                    "Appliquer", () => panel.studio.send("draftAdopt", 0, d.token, request))
                            }
                        }
                        Item { Layout.fillWidth: true }
                        Action {
                            text: "Écarter"
                            alert: true
                            hue: panel.studio.danger
                            tip: "Écarter ce brouillon en conservant la préparation enregistrée"
                            onClicked: panel.confirmDiscard()
                        }
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: panel.page === 1
                    spacing: 9
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 68
                        color: panel.studio.well
                        radius: 4
                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 12
                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                spacing: 5
                                Tx {
                                    strong: true
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    size: 14
                                    text: panel.preview.title || "Aucun titre en préparation"
                                    HoverHandler { id: titleHover }
                                    ToolTip.visible: titleHover.hovered && truncated
                                    ToolTip.text: text
                                }
                                Tx {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    color: panel.studio.accent
                                    text: panel.preview.loaded ? "Fiche   ·   " + panel.bpm(panel.preview.bpm) + "   ·   " + (panel.preview.key || "Tonalité inconnue")
                                        : "Choisissez un titre dans la bibliothèque."
                                }
                            }
                            Action {
                                objectName: "analyseTitle"
                                text: panel.data.analyzing ? "Analyse en cours…" : panel.analysis ? "Relancer l’analyse" : "Analyser le titre"
                                enabled: !panel.analyseReason
                                filled: enabled && !panel.analysis
                                disabledReason: panel.analyseReason
                                onClicked: panel.studio.send("previewAnalyse")
                            }
                        }
                    }
                    Note {
                        text: panel.analyseReason || panel.gridReason || "Comparez les passages et vérifiez les ancres à l’oreille. Une proposition retenue rejoint le brouillon de la fiche."
                        color: panel.gridReason || panel.demo ? panel.studio.amber : panel.studio.muted
                    }
                    ColumnLayout {
                        visible: !panel.analysis && !panel.data.analyzing
                        Layout.fillWidth: true
                        spacing: 8
                        Tx { strong: true; text: "Comment utiliser les propositions" }
                        Repeater {
                            model: ["Lancez l’analyse pour estimer le tempo et la tonalité sur plusieurs passages.",
                                "Retenez la grille globale ou celle d’un passage fiable. La tonalité se choisit séparément.",
                                "Vérifiez les temps en préécoute puis enregistrez la fiche dans Préparation."]
                            RowLayout {
                                id: instruction
                                required property int index
                                required property string modelData
                                Layout.fillWidth: true
                                spacing: 8
                                Tx { text: String(instruction.index + 1).padStart(2, "0"); mono: true; strong: true; color: panel.studio.accent; Layout.preferredWidth: 22 }
                                Note { text: instruction.modelData }
                            }
                        }
                    }
                    RowLayout {
                        visible: !!panel.analysis
                        Layout.fillWidth: true
                        Tx {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            strong: true
                            text: "Estimation   ·   " + panel.bpm(panel.analysis?.bpm) + "   ·   " + (panel.analysis?.key || "Inconnue")
                        }
                        Action {
                            text: "Retenir la grille"
                            enabled: !panel.gridReason && panel.analysis?.confidence > 0
                            disabledReason: panel.gridReason || "Confiance insuffisante. Préférez un réglage manuel."
                            onClicked: panel.studio.send("acceptAnalysis", 0, -1)
                        }
                        Action {
                            text: "Retenir la tonalité"
                            enabled: !!panel.analysis?.key && !panel.proposalReason
                            disabledReason: panel.proposalReason || "Aucune tonalité n’a été détectée."
                            onClicked: panel.studio.send("acceptAnalysis", 0, 0, "key")
                        }
                    }
                    Rule { visible: !!panel.analysis }
                    Repeater {
                        model: panel.analysis?.zones || []
                        Rectangle {
                            id: zone
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            implicitHeight: 38
                            radius: 3
                            color: index % 2 ? panel.studio.panel : panel.studio.well
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 8
                                anchors.rightMargin: 4
                                Tx { mono: true; text: panel.studio.clock(zone.modelData.start / Math.max(1, panel.preview.rate || 1)); Layout.preferredWidth: 64 }
                                Tx {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: panel.bpm(zone.modelData.bpm) + "   ·   " + (zone.modelData.key || "—")
                                }
                                Tx { text: "Confiance " + Math.round(100 * zone.modelData.confidence) + " %"; dim: true; size: 12 }
                                Action {
                                    text: "Retenir ce passage"
                                    enabled: !panel.gridReason && zone.modelData.confidence > 0
                                    disabledReason: panel.gridReason || "Estimation incertaine pour ce passage."
                                    tip: "Utiliser la grille de ce passage dans le brouillon"
                                    onClicked: panel.studio.send("acceptAnalysis", 0, zone.index)
                                }
                            }
                        }
                    }
                }
                ColumnLayout {
                    visible: panel.page === 2
                    Layout.fillWidth: true
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        Tx { strong: true; size: 14; text: "Prise master" }
                        Tx {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            elide: Text.ElideMiddle
                            color: panel.state.captureError ? panel.studio.danger : panel.state.recording ? panel.studio.green : panel.studio.muted
                            text: panel.data.take || (panel.state.recording ? "En cours" : "À l’arrêt")
                            HoverHandler { id: takeHover }
                            ToolTip.visible: takeHover.hovered && truncated
                            ToolTip.text: text
                        }
                        Tx { mono: true; text: panel.studio.clock(panel.state.captureSeconds || 0); strong: true }
                        Tx { dim: true; text: panel.state.captureAvailable != null ? (panel.state.captureAvailable / 1073741824).toFixed(2).replace(".", ",") + " Gio libres" : "Espace libre inconnu" }
                    }
                    Note {
                        visible: !!panel.state.captureError
                        text: panel.state.captureError || ""
                        color: panel.studio.danger
                    }
                    RowLayout {
                        visible: !!panel.state.captureError
                        Layout.fillWidth: true
                        Action {
                            objectName: "recoverTake"
                            text: "Récupérer une copie…"
                            symbol: "save"
                            filled: enabled
                            enabled: panel.canRecover && !!panel.data.take
                            disabledReason: !panel.data.take ? "Aucun segment de prise disponible." : "Attendez la fin de l’opération."
                            onClicked: repair.open()
                        }
                        Action {
                            text: "Acquitter l’alerte"
                            enabled: panel.canRecover
                            disabledReason: "Attendez la fin de l’opération."
                            onClicked: panel.studio.question("Acquitter l’alerte de prise ?",
                                "Vérifiez la copie avant de continuer. Les fichiers sont conservés mais le raccourci de récupération sera retiré.",
                                "Acquitter", () => panel.studio.send("captureAck"))
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 4
                        Repeater {
                            model: ["accepted", "written", "synced", "lost"]
                            Rectangle {
                                id: statistic
                                required property int index
                                required property string modelData
                                Layout.fillWidth: true
                                Layout.preferredWidth: 1
                                implicitHeight: 49
                                radius: 3
                                color: panel.studio.well
                                Column {
                                    anchors.centerIn: parent
                                    spacing: 3
                                    Tx { anchors.horizontalCenter: parent.horizontalCenter; size: 11; dim: true; text: ["Trames reçues", "Écrites", "Synchronisées", "Perdues"][statistic.index] }
                                    Tx {
                                        anchors.horizontalCenter: parent.horizontalCenter
                                        mono: true
                                        strong: true
                                        size: 15
                                        text: panel.count(panel.recording[statistic.modelData])
                                        color: statistic.index === 3 && panel.recording.lost ? panel.studio.danger : panel.studio.text
                                    }
                                }
                            }
                        }
                    }
                    Rule {}
                    Tx { text: "Bibliothèque et session"; strong: true; size: 14 }
                    Note { text: "L’archive contient vos corrections, listes, profils et sets. Les fichiers audio restent à leur emplacement." }
                    RowLayout {
                        Layout.fillWidth: true
                        Action {
                            objectName: "exportData"
                            text: "Exporter les données…"
                            symbol: "save"
                            enabled: !panel.data.busy && !panel.state.readOnly && !panel.preview.saving
                            disabledReason: panel.state.readOnly ? "Bibliothèque en lecture seule." : "Attendez la fin de l’écriture en cours."
                            onClicked: archive.open()
                        }
                        Action {
                            text: "Reprendre la session précédente"
                            symbol: "history"
                            enabled: !!panel.data.resume && !panel.waitReason
                            disabledReason: !panel.data.resume ? "Aucune session antérieure disponible." : panel.waitReason
                            onClicked: panel.studio.question("Reprendre la session ?", "Les platines seront arrêtées et les sorties désarmées.", "Reprendre", () => panel.studio.send("recoverSession"))
                        }
                    }
                    Rule { visible: !!panel.data.trial }
                    Action {
                        objectName: "beginTrial"
                        visible: !!panel.trial
                        text: (panel.trial?.running ? "Test de scène   ·   " + panel.studio.clock(panel.trial?.elapsed || 0)
                            : panel.trial?.started ? "Test de scène terminé"
                            : "Démarrer le test de scène   ·   " + ((panel.trial?.seconds || 0) / 60) + " min") + "   ·   " + panel.trialProfile
                        enabled: !!panel.data.trial && !panel.trialReason
                        disabledReason: panel.trialReason
                        onClicked: panel.studio.send("beginTrial")
                    }
                    Note {
                        objectName: "trialStatus"
                        visible: !!panel.trial
                        text: panel.trial?.running ? (panel.loadReason ? panel.loadReason + " " : "")
                            + (panel.indexed > 0 ? panel.count(panel.indexed) + (panel.indexed > 1 ? " titres indexés pendant le test." : " titre indexé pendant le test.")
                                : "Importez un dossier pendant le test. L’import doit se terminer avant la fin de la prise.")
                            : panel.trial?.started ? panel.trialReason + " Titres indexés pendant le test · " + panel.count(panel.indexed)
                            : panel.trialReason || "Le test démarre une prise sur les sorties confirmées. Importez un dossier pendant la prise."
                        color: panel.trial?.running && panel.loadReason ? panel.studio.amber : panel.studio.muted
                    }
                }
            }
        }
        Rule {}
        Tx {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            maximumLineCount: 2
            wrapMode: Text.Wrap
            size: 12
            text: panel.state.error ? panel.state.notice : panel.data.busy ? "Opération en cours…"
                : panel.data.warning || (panel.state.exerciceSession && panel.page === 1 && panel.demo
                    ? "Ce mode d’exercice désactive la reprise automatique de session." : panel.state.notice)
            color: panel.state.error || panel.data.warning ? panel.studio.amber : panel.studio.muted
            HoverHandler { id: noticeHover }
            ToolTip.visible: noticeHover.hovered && truncated
            ToolTip.text: text
        }
    }
}

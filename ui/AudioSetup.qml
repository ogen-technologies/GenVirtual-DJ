pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts

Sheet {
    id: panel
    objectName: "audioSetup"
    width: Math.min(780, parent.width - 24)
    height: Math.min(parent.height - 20, quick ? 296 : connected && !armed ? 556 : armed ? 456 : localChoice ? 490 : 340)
    readonly property bool compact: parent.height < 515
    padding: compact ? 10 : 14
    readonly property var state: studio.state
    readonly property var audio: studio.audio
    readonly property bool opening: !!audio.opening
    readonly property bool connected: !opening && (armed || !!state.testable || (!simulated && studio.ports.length > 0))
    readonly property bool armed: studio.physical
    readonly property bool quick: studio.quick
    readonly property bool localChoice: (simulated || opening) && !connected
    readonly property bool desktop: choice === "desktop"
    readonly property bool cableCapable: count === 4 && !desktop
    readonly property string recommended: ["komplete", "standard", "stereo", "desktop"].includes(audio.suggested)
        ? audio.suggested : "komplete"
    readonly property string selectedId: pickedId || studio.defaultId
    readonly property var selectedDevice: studio.destination(selectedId)
    readonly property string localReason: studio.listenReason(selectedId)
    readonly property var labels: {
        const preferred = studio.defaultId
        return studio.destinations.map(d => (d.muted ? "Muet · " : "") + (d.id === preferred ? "Défaut Ubuntu · " : "") + d.label)
    }
    readonly property string scanRevision: studio.audioRevision
    onScanRevisionChanged: if (targetBox?.popup.visible) targetBox.popup.close()
    onRecommendedChanged: if (!connected && !profileChosen) choice = recommended
    readonly property string currentProfile: state.profile || "komplete"
    readonly property bool selected: choice === state.profile && connected
    readonly property bool testable: !!state.testable && selected
    readonly property int count: choice === "stereo" ? 2 : 4
    readonly property int fullMask: count === 2 ? 3 : 15
    readonly property string portsKey: JSON.stringify(state.selectedPorts || [])
    readonly property var assigned: JSON.parse(portsKey)
    readonly property string inputKey: JSON.stringify(state.inputs || [])
    readonly property var inputs: JSON.parse(inputKey)
    readonly property string assignmentIssue: issue(assigned)
    readonly property bool complete: !assignmentIssue
    readonly property int emitted: testable ? state.testedMask ?? 0 : 0
    readonly property int heard: testable ? state.heardMask ?? 0 : 0
    readonly property int testing: state.testChannel ?? -1
    readonly property bool testingNow: testing >= 0 || !!state.loopbackActive || (testable && !!audio.busy && !opening)
    readonly property bool busy: testingNow || !!audio.busy
    // Le premier test peut préparer le graphe. Seul l’armement exige un
    // graphe stabilisé et tous les accusés de test et d’écoute.
    readonly property bool ready: testable && !manual && complete && !busy && idle
    readonly property bool idle: !studio.readersActive && !state.recording && !state.decks.some(d => d.loading)
    readonly property int confirmations: [0, 1, 2, 3].filter(i => i < count && (heard & emitted & (1 << i))).length
    readonly property bool verified: complete && heard === fullMask && emitted === fullMask
    readonly property int step: armed ? 3 : !connected || !complete || manual ? 0 : verified && !measuring && !busy ? 2 : 1
    readonly property bool lost: studio.phonesLost
    readonly property string idleHint: studio.readersActive ? "Arrêtez les lecteurs avant de modifier le routage."
        : state.recording ? "Terminez la prise du master avant de changer de sortie." : "Attendez la fin des chargements."
    readonly property string armReason: !idle ? idleHint : !connected ? "Détectez d’abord les sorties."
        : manual ? "Vérifiez les affectations et appliquez les ports."
        : measuring ? "Rebranchez les sorties puis revenez aux canaux."
        : busy ? "Attendez la fin de l’essai ou arrêtez-le."
        : !complete ? assignmentIssue : !verified ? "Testez et confirmez chaque canal à l’oreille."
        : !audio.settled ? "Attendez la stabilisation du routage." : ""
    readonly property string profileName: choice === "komplete" ? "Komplete Audio 6 MK2" : desktop ? "Bureau"
        : choice === "standard" ? "Quatre sorties" : "Master stéréo"
    property string choice: "komplete"
    property bool profileChosen: false
    property string pickedId: ""
    property string localAlert: ""
    property bool manual: false
    property bool measuring: false
    property bool awaiting: false
    property bool listenRequested: false
    onOpeningChanged: if (!opening) listenRequested = false
    property string routeWarning: ""
    component RouteButton: Btn {
        property string requestedRoute: ""
        signal approved()
        onPressed: {
            panel.routeWarning = ""
            requestedRoute = panel.studio.routeToken()
        }
        onClicked: {
            if (requestedRoute === panel.studio.routeToken()) approved()
            else panel.routeWarning = "Geste annulé. Vérifiez le routage puis recommencez."
        }
    }
    property bool leaving: false
    property string requestedPorts: ""
    property var draftPorts: []
    onOpened: {
        profileChosen = false
        choice = connected ? currentProfile : recommended
        pickedId = ""
        localAlert = ""
        routeWarning = ""
        listenRequested = false
        manual = false
        measuring = false
        awaiting = false
        leaving = false
        requestedPorts = ""
        left.currentIndex = -1
        right.currentIndex = -1
        pair.currentIndex = 0
        scroll.contentItem.contentY = 0
    }
    onClosed: {
        // Une fermeture peut précéder le premier instantané « ouverture ».
        if (!armed && (listenRequested || studio.state.audio?.opening) && studio.state.mode !== "jack") studio.stopAll()
        listenRequested = false
        studio.send("cancelTest")
        awaiting = false
        leaving = false
    }
    // L’accusé du contrôleur peut arriver après un second clic sur un profil.
    // La carte et les essais suivent toujours le profil effectivement connecté.
    onCurrentProfileChanged: if (connected) choice = currentProfile
    onConnectedChanged: {
        if (connected) choice = currentProfile
        else {
            manual = false
            measuring = false
            if (!profileChosen) choice = recommended
        }
    }
    onPortsKeyChanged: if (requestedPorts && requestedPorts === portsKey) {
        requestedPorts = ""
        manual = false
    }
    onArmedChanged: if (armed && awaiting) close()
    readonly property bool simulated: studio.simulation
    onSimulatedChanged: if (simulated && leaving) close()
    function phones(i) { return choice === "komplete" ? i < 2 : i >= 2 }
    function destination(i) {
        return (phones(i) ? "Casque" : "Façade") + (i % 2 ? " D" : " G")
    }
    function issue(names) {
        if (connected && studio.ports.length < count)
            return "Sorties JACK insuffisantes. Déconnectez puis vérifiez le profil du périphérique avant une nouvelle détection."
        if (names.length !== count)
            return "Choisissez un port de sortie pour chaque canal."
        for (let i = 0; i < count; ++i)
            if (!names[i] || !studio.ports.includes(names[i])) return "Choisissez un port de sortie pour chaque canal."
        if (!names.every((p, i) => names.indexOf(p) === i))
            return "Chaque canal doit utiliser un port différent."
        const groups = names.map(p => p.indexOf(":") > 0 ? p.split(":")[0] : "")
        if (desktop) {
            if (!groups[0] || !groups[2] || groups[0] !== groups[1] || groups[2] !== groups[3] || groups[0] === groups[2])
                return "Bureau · affectez une paire complète au master et la seconde à un autre périphérique pour le casque."
        } else if (!groups[0] || !groups.every(g => g === groups[0]))
            return "Choisissez les sorties d’un seul périphérique."
        if (names.some(p => /[:_.-](?:fc|flc|frc|lfe[12]?|rl|rr|rc|sl|sr|tc|tfl|tfr|tfc|trl|trr|trc|mono|center|subwoofer)$/i.test(p)))
            return "Canal surround détecté. Activez le profil Pro Audio avec des sorties distinctes."
        return ""
    }
    function mapPorts() {
        const problem = issue(draftPorts)
        if (problem) {
            studio.info(problem)
            return
        }
        requestedPorts = JSON.stringify(draftPorts)
        if (requestedPorts === portsKey) manual = false
        else studio.send("ports", 0, 0, requestedPorts)
    }
    function showPorts() {
        draftPorts = [0, 1, 2, 3].slice(0, count).map(i => assigned[i] || "")
        manual = !manual
        measuring = false
        requestedPorts = ""
        scroll.contentItem.contentY = 0
    }
    function reveal(item) {
        const y = item.mapToItem(body, 0, 0).y
        const pane = scroll.contentItem as Flickable
        if (!pane) return
        const bottom = y + item.height + 4
        if (y < pane.contentY) pane.contentY = Math.max(0, y - 4)
        else if (bottom > pane.contentY + scroll.availableHeight)
            pane.contentY = Math.max(0, bottom - scroll.availableHeight)
    }
    FileDialog {
        id: report
        title: "Enregistrer le diagnostic dans un nouveau fichier"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "json"
        nameFilters: ["Rapport de diagnostic (*.json)"]
        onAccepted: panel.studio.send("report", 0, 0, selectedFile)
    }
    contentItem: ColumnLayout {
        spacing: panel.compact ? 5 : 8
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Glyph { name: "audio"; ink: panel.studio.accent; width: 22; height: 22 }
            Tx { text: "Sorties audio"; strong: true; size: 17 }
            Tx {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: panel.lost ? "Façade active · casque coupé" : panel.opening ? "Ouverture de l’écoute…" : panel.quick ? "Écoute stéréo active"
                    : panel.armed ? "Diffusion armée" : panel.simulated ? "Simulation silencieuse" : "Sorties désarmées"
                color: panel.lost ? panel.studio.danger : panel.armed ? panel.studio.green : panel.studio.amber
                strong: true
            }
            Btn { text: "Rapport"; symbol: "save"; tip: "Créer un rapport local au format JSON"; onClicked: report.open() }
            Btn { objectName: "closeAudio"; symbol: "close"; flat: true; tip: panel.opening ? "Annuler l’écoute et arrêter les lecteurs" : "Fermer et annuler l’essai"; onClicked: panel.close() }
        }
        RowLayout {
            visible: !panel.quick && !panel.localChoice
            Layout.fillWidth: true
            spacing: 4
            Repeater {
                model: ["Profil et sorties", "Écoute des canaux", "Armement"]
                Rectangle {
                    id: stepLabel
                    required property int index
                    required property string modelData
                    readonly property bool done: panel.step > index
                    readonly property bool current: panel.step === index
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    implicitHeight: 28
                    radius: 3
                    color: current ? panel.studio.selected : panel.studio.well
                    Row {
                        anchors.centerIn: parent
                        spacing: 6
                        Glyph { visible: stepLabel.done; width: 16; height: 16; ink: panel.studio.green; name: "check" }
                        Tx {
                            text: (stepLabel.done ? "" : (stepLabel.index + 1) + "  ") + stepLabel.modelData
                                + (stepLabel.index === 1 && panel.testable ? "  " + panel.confirmations + "/" + panel.count : "")
                            color: stepLabel.current ? panel.studio.accent : stepLabel.done ? panel.studio.text : panel.studio.muted
                            strong: stepLabel.current
                            size: 12
                        }
                    }
                }
            }
        }
        ScrollView {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 50
            contentWidth: availableWidth
            contentHeight: body.implicitHeight
            clip: true
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ColumnLayout {
                id: body
                width: Math.max(0, scroll.availableWidth - (scroll.contentHeight > scroll.availableHeight ? 14 : 0))
                spacing: panel.compact ? 5 : 8
                Rectangle {
                    visible: panel.localChoice || panel.quick
                    Layout.fillWidth: true
                    implicitHeight: listening.implicitHeight + (panel.compact ? 14 : 22)
                    color: panel.studio.well
                    border.color: panel.quick ? panel.studio.green : panel.studio.grid
                    radius: 5
                    ColumnLayout {
                        id: listening
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.margins: panel.compact ? 8 : 12
                        spacing: panel.compact ? 5 : 7
                        RowLayout {
                            Glyph { name: "speaker"; ink: panel.studio.accent; width: 18; height: 18 }
                            Tx {
                                text: panel.quick ? panel.studio.activeOutput : "Écoute stéréo"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                strong: true
                                size: 15
                                elide: Text.ElideMiddle
                                HoverHandler { id: activeHover }
                                ToolTip.visible: activeHover.hovered && truncated
                                ToolTip.text: text
                            }
                            Tx {
                                text: panel.quick ? "Master " + Math.round(100 * panel.state.master) + " %" : "Sortie Ubuntu"
                                color: panel.quick ? panel.studio.green : panel.studio.muted
                                size: 12
                            }
                        }
                        RowLayout {
                            visible: panel.localChoice
                            Layout.fillWidth: true
                            spacing: 6
                            ComboBox {
                                id: targetBox
                                objectName: "audioDestination"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Layout.preferredWidth: 240
                                implicitHeight: 32
                                enabled: count > 0 && !panel.audio.scanning && !panel.busy
                                model: panel.labels
                                currentIndex: panel.studio.destinations.findIndex(d => d.id === panel.selectedId)
                                displayText: panel.audio.scanning ? "Recherche des sorties…"
                                    : currentText || (count ? "Choisir une sortie…" : "Aucune sortie détectée")
                                contentItem: Tx {
                                    text: targetBox.displayText
                                    elide: Text.ElideRight
                                    color: panel.selectedDevice?.muted ? panel.studio.amber : targetBox.palette.buttonText
                                }
                                Accessible.name: "Sortie stéréo · " + displayText
                                ToolTip.visible: (hovered || visualFocus) && !!currentText && !popup.visible
                                ToolTip.text: currentText
                                ToolTip.delay: 550
                                onActivated: index => {
                                    panel.pickedId = panel.studio.destinations[index]?.id || ""
                                    panel.localAlert = ""
                                }
                                onActiveFocusChanged: if (activeFocus) panel.reveal(targetBox)
                            }
                            Btn {
                                objectName: "scanAudio"
                                text: panel.audio.scanning ? "Recherche…" : "Actualiser"
                                tip: "Rechercher les sorties Ubuntu disponibles et leur état de sourdine"
                                enabled: !panel.busy && !panel.audio.scanning
                                disabledReason: "Recherche ou ouverture en cours"
                                onClicked: {
                                    panel.localAlert = ""
                                    panel.studio.send("scanAudio")
                                }
                            }
                            Btn {
                                id: chosenOutput
                                objectName: "listenSelected"
                                text: panel.busy ? "Ouverture…" : "Écouter"
                                symbol: "speaker"
                                tip: "Écouter le master à faible niveau sur « " + (panel.selectedDevice?.label || "sortie à sélectionner") + " »"
                                enabled: !panel.localReason
                                disabledReason: panel.localReason
                                filled: enabled
                                property string requestedId: ""
                                property string revision: ""
                                onPressed: {
                                    requestedId = panel.selectedId
                                    revision = panel.studio.routeToken()
                                }
                                onClicked: {
                                    if (requestedId !== panel.selectedId || revision !== panel.studio.routeToken()) {
                                        panel.localAlert = "La sélection a changé. Vérifiez la sortie avant de relancer l’écoute."
                                        return
                                    }
                                    panel.listenRequested = panel.studio.listen(requestedId, revision)
                                    panel.awaiting = panel.listenRequested
                                }
                                onActiveFocusChanged: if (activeFocus) panel.reveal(chosenOutput)
                            }
                        }
                        Tx {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            wrapMode: Text.Wrap
                            maximumLineCount: 2
                            size: 12
                            color: !panel.quick && (panel.localAlert || panel.audio.problem || panel.selectedDevice?.muted)
                                ? panel.studio.amber : panel.studio.muted
                            text: panel.quick ? "Seul le master est envoyé à cette sortie. Pour un casque séparé, utilisez un profil de diffusion."
                                : panel.localAlert || panel.localReason || (panel.studio.previewActive || panel.state.decks.some(d => d.pfl)
                                    ? "Le master sera audible à faible niveau. La préécoute et les PFL s’arrêteront."
                                    : "Le master sera audible à faible niveau, sans casque séparé. Vous pouvez changer de sortie pendant la simulation.")
                            HoverHandler { id: localFeedbackHover }
                            ToolTip.visible: localFeedbackHover.hovered && truncated
                            ToolTip.text: text
                        }
                    }
                }
                RowLayout {
                    visible: panel.localChoice
                    Layout.fillWidth: true
                    Tx { text: "Diffusion et casque"; size: 14; strong: true }
                    Tx {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        horizontalAlignment: Text.AlignRight
                        text: panel.audio.scanning ? "Recherche des périphériques…"
                            : panel.audio.suggested ? "Profil suggéré · " + (panel.recommended === "desktop" ? "Bureau"
                                : panel.recommended === "komplete" ? "Komplete Audio 6 MK2"
                                : panel.recommended === "standard" ? "Quatre sorties" : "Master stéréo seul")
                            : "Choisissez un profil pour vérifier les sorties"
                        dim: true
                        size: 12
                        HoverHandler { id: hintHover }
                        ToolTip.visible: hintHover.hovered && truncated
                        ToolTip.text: text
                    }
                }
                RowLayout {
                    visible: !panel.connected
                    Layout.fillWidth: true
                    spacing: 5
                    Repeater {
                        model: ["komplete", "standard", "stereo", "desktop"]
                        Btn {
                            required property int index
                            required property string modelData
                            objectName: "profile" + index
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            text: ["Komplete Audio 6 MK2", "Quatre sorties", "Master stéréo seul", "Bureau"][index]
                            tip: index === 3 ? "Bureau · sortie master Komplete et casque Logitech sur deux périphériques" : text
                            size: panel.compact ? 12 : 13
                            active: panel.choice === modelData
                            toggle: true
                            enabled: !panel.busy
                            disabledReason: "Attendez la fin de la configuration en cours."
                            onClicked: {
                                panel.profileChosen = true
                                panel.choice = modelData
                            }
                        }
                    }
                }
                RowLayout {
                    visible: !panel.quick
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: 2
                        Rectangle {
                            id: bus
                            required property int index
                            readonly property bool unavailable: panel.count === 2 && index === 1
                            readonly property bool privateBus: panel.phones(index * 2)
                            readonly property color ink: unavailable ? panel.studio.muted : privateBus ? panel.studio.blue : panel.studio.accent
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            implicitHeight: 48
                            radius: 4
                            color: panel.studio.well
                            RowLayout {
                                anchors.fill: parent
                                anchors.margins: 10
                                spacing: 10
                                Glyph { name: bus.privateBus ? "headphones" : "audio"; ink: bus.ink; width: 21; height: 21 }
                                Tx {
                                    visible: !bus.unavailable
                                    text: panel.desktop ? (panel.connected ? (panel.assigned[bus.index * 2] || "À choisir").split(":")[0]
                                        : bus.index ? "Logitech" : "Komplete") : bus.index ? "3–4" : "1–2"
                                    Layout.maximumWidth: 134
                                    elide: Text.ElideMiddle
                                    HoverHandler { id: deviceHover }
                                    ToolTip.visible: deviceHover.hovered && truncated
                                    ToolTip.text: text
                                    size: panel.desktop ? 14 : 19
                                    mono: !panel.desktop
                                    strong: true
                                    color: bus.ink
                                }
                                Rectangle { width: 1; height: 20; visible: !bus.unavailable; color: panel.studio.border }
                                Tx {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: bus.unavailable ? "Préécoute indisponible" : bus.privateBus
                                        ? (panel.choice === "komplete" ? "Casque intégré" : "Casque") + (panel.lost ? " · coupé" : " · PFL")
                                        : "Façade · MASTER"
                                    color: bus.privateBus && panel.lost ? panel.studio.danger : bus.ink
                                    strong: true
                                }
                            }
                        }
                    }
                }
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    wrapMode: Text.Wrap
                    text: panel.armed ? [panel.quick ? "Stéréo" : panel.profileName, panel.audio.backend, panel.state.rate + " Hz", panel.state.quantum + " trames"].filter(Boolean).join("   ·   ")
                        : panel.desktop ? (panel.connected ? "Vérifiez les deux paires gauche et droite. Baissez les volumes avant tout essai."
                            : "Master sur Komplete 1–2 et casque sur Logitech. Vérifiez les deux périphériques et baissez les volumes avant tout essai.")
                        : panel.choice === "komplete" ? "Réglez INPUT/HOST sur HOST. Avant tout essai, baissez le volume du casque et des enceintes en aval de 3–4."
                        : panel.choice === "standard" ? "Reliez le casque à un circuit distinct de la façade. Baissez les deux volumes avant tout essai."
                        : "Baissez les enceintes avant tout essai. La préécoute restera coupée en stéréo."
                    color: panel.armed ? panel.studio.muted : panel.studio.text
                }
                RowLayout {
                    Layout.fillWidth: true
                    Btn {
                        objectName: "detectAudio"
                        text: panel.connected ? "Déconnecter" : "Détecter les sorties"
                        symbol: "audio"
                        hue: panel.connected ? panel.studio.danger : panel.studio.accent
                        alert: panel.connected
                        filled: !panel.connected && enabled
                        enabled: panel.idle && !panel.busy
                        disabledReason: panel.busy ? "Attendez la fin de l’ouverture ou de l’essai." : panel.idleHint
                        onClicked: {
                            if (panel.armed)
                                panel.studio.question("Déconnecter les sorties ?", panel.quick ? "L’écoute stéréo sera coupée. Vous reviendrez en simulation."
                                    : "Le master et le casque vont être coupés.", "Déconnecter",
                                    () => panel.studio.send("disconnect"))
                            else if (panel.connected) panel.studio.send("disconnect")
                            else panel.studio.send("connect", 0, 0, panel.choice)
                        }
                    }
                    Tx {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        dim: true
                        size: 12
                        text: !panel.idle ? panel.idleHint : panel.quick ? "Déconnectez pour choisir une autre sortie ou préparer la diffusion."
                            : panel.armed ? "Déconnectez les sorties pour changer de profil."
                            : panel.connected ? panel.profileName + "   ·   " + panel.state.rate + " Hz" : "Rechercher les ports JACK de ce profil."
                        wrapMode: Text.Wrap
                    }
                    Btn {
                        objectName: "editPorts"
                        visible: panel.studio.ports.length > 0 && !panel.armed
                        text: panel.manual ? "Annuler" : "Modifier les ports"
                        symbol: "mix"
                        enabled: !panel.busy
                        disabledReason: "Attendez la fin de l’essai."
                        active: panel.manual
                        onClicked: panel.showPorts()
                    }
                }
                ColumnLayout {
                    visible: panel.manual && panel.connected && !panel.armed
                    Layout.fillWidth: true
                    spacing: 5
                    Repeater {
                        id: portBoxes
                        model: panel.count
                        ComboBox {
                            id: portBox
                            required property int index
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.preferredWidth: 100
                            implicitHeight: 32
                            Accessible.name: "Canal " + (index + 1) + " · " + panel.destination(index) + " · " + currentText
                            model: panel.studio.ports
                            currentIndex: panel.studio.ports.indexOf(panel.draftPorts[index])
                            displayText: (index + 1) + " · " + panel.destination(index) + "    " + (currentText || "Choisir un port")
                            onActivated: {
                                const ports = panel.draftPorts.slice()
                                ports[index] = currentText
                                panel.draftPorts = ports
                            }
                            onActiveFocusChanged: if (activeFocus) panel.reveal(portBox)
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Tx {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            wrapMode: Text.Wrap
                            color: panel.issue(panel.draftPorts) ? panel.studio.amber : panel.studio.muted
                            text: panel.issue(panel.draftPorts) || "Une réaffectation impose de vérifier à nouveau tous les canaux."
                        }
                        Btn {
                            id: applyPorts
                            text: "Appliquer les ports"
                            enabled: !panel.issue(panel.draftPorts) && panel.idle && !panel.busy
                            disabledReason: panel.issue(panel.draftPorts) || panel.idleHint
                            onClicked: panel.mapPorts()
                            onActiveFocusChanged: if (activeFocus) panel.reveal(applyPorts)
                        }
                    }
                }
                Tx {
                    visible: panel.testable && !panel.manual && !panel.measuring
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: panel.assignmentIssue || "Écoutez chaque canal à faible niveau. Confirmez uniquement le côté et la sortie entendus."
                    color: panel.complete ? panel.studio.text : panel.studio.amber
                    wrapMode: Text.Wrap
                }
                ColumnLayout {
                    visible: panel.connected && !panel.quick && !panel.manual && !panel.measuring
                    Layout.fillWidth: true
                    spacing: 3
                    Repeater {
                        model: panel.count
                        Rectangle {
                            id: channel
                            required property int index
                            readonly property string label: (index + 1) + "   " + panel.destination(index)
                            readonly property string port: panel.assigned[index] || "Port à choisir"
                            readonly property bool emitted: !!(panel.emitted & (1 << index))
                            readonly property bool heard: !!(panel.heard & (1 << index))
                            readonly property bool playing: panel.testing === index
                            Layout.fillWidth: true
                            implicitHeight: 38
                            radius: 3
                            color: playing ? panel.studio.selected : panel.studio.well
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 10
                                anchors.rightMargin: 4
                                spacing: 6
                                Tx {
                                    text: channel.label
                                    color: panel.phones(channel.index) ? panel.studio.blue : panel.studio.accent
                                    Layout.preferredWidth: 100
                                    strong: true
                                }
                                Tx {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: channel.port
                                    dim: true
                                    mono: true
                                    size: 12
                                    elide: Text.ElideMiddle
                                    HoverHandler { id: portHover }
                                    ToolTip.visible: portHover.hovered && truncated
                                    ToolTip.text: text
                                }
                                RouteButton {
                                    objectName: "test" + channel.index
                                    visible: !panel.armed
                                    enabled: panel.ready
                                    symbol: "play"
                                    text: channel.playing ? "En cours…" : channel.emitted ? "Réécouter" : "Tester"
                                    Layout.preferredWidth: 117
                                    tip: "Émettre un signal faible · " + channel.label + " · " + channel.port
                                    disabledReason: panel.armReason
                                    onApproved: panel.studio.send("test", 0, channel.index)
                                    onActiveFocusChanged: if (activeFocus) panel.reveal(channel)
                                }
                                RouteButton {
                                    objectName: "heard" + channel.index
                                    visible: !panel.armed
                                    enabled: panel.ready && channel.emitted && !channel.heard
                                    active: channel.heard
                                    hue: channel.heard ? panel.studio.green : panel.studio.accent
                                    symbol: active ? "check" : "headphones"
                                    text: active ? "Confirmé" : "Entendu ici"
                                    toggle: true
                                    Layout.preferredWidth: 132
                                    tip: "Confirmer le canal entendu · " + channel.label + " · " + channel.port
                                    disabledReason: channel.heard ? "Canal confirmé. Réécoutez-le pour refaire le test." : channel.emitted ? panel.armReason : "Écoutez ce canal avant de le confirmer."
                                    onApproved: panel.studio.send("heard", 0, channel.index)
                                    onActiveFocusChanged: if (activeFocus) panel.reveal(channel)
                                }
                            }
                        }
                    }
                }
                ColumnLayout {
                    visible: panel.measuring && panel.testable && !panel.manual && panel.cableCapable
                    Layout.fillWidth: true
                    spacing: 8
                    Tx {
                        text: "Coupez l’écoute directe. Reliez la paire à deux entrées ligne. Après la mesure, rebranchez les sorties puis vérifiez les quatre canaux à l’oreille."
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        color: panel.studio.amber
                        wrapMode: Text.Wrap
                    }
                    RowLayout {
                        id: cable
                        Layout.fillWidth: true
                        enabled: !panel.busy
                        ComboBox {
                            id: pair
                            model: panel.count === 2 ? ["1–2"] : ["1–2", "3–4"]
                            Accessible.name: "Paire de sorties mesurée"
                            onActiveFocusChanged: if (activeFocus) panel.reveal(cable)
                        }
                        ComboBox {
                            id: left
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.preferredWidth: 160
                            model: panel.inputs
                            currentIndex: -1
                            displayText: currentText || "Entrée G"
                            Accessible.name: "Retour gauche · " + displayText
                            onActiveFocusChanged: if (activeFocus) panel.reveal(cable)
                        }
                        ComboBox {
                            id: right
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.preferredWidth: 160
                            model: panel.inputs
                            currentIndex: -1
                            displayText: currentText || "Entrée D"
                            Accessible.name: "Retour droit · " + displayText
                            onActiveFocusChanged: if (activeFocus) panel.reveal(cable)
                        }
                        RouteButton {
                            objectName: "measureAudio"
                            text: "Mesurer"
                            enabled: panel.ready && !!left.currentText && !!right.currentText && left.currentText !== right.currentText
                                && left.currentText.split(":")[0] === right.currentText.split(":")[0]
                            disabledReason: !panel.ready ? panel.armReason : "Choisissez deux entrées ligne distinctes du même périphérique."
                            onApproved: panel.studio.send("loopback", 0, pair.currentIndex, JSON.stringify([left.currentText, right.currentText]))
                            onActiveFocusChanged: if (activeFocus) panel.reveal(cable)
                        }
                    }
                }
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: panel.studio.border }
        Tx {
            id: feedback
            objectName: "audioFeedback"
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            wrapMode: Text.Wrap
            maximumLineCount: 2
            size: 12
            text: panel.routeWarning || (panel.state.error ? panel.state.notice
                : panel.state.loopbackActive ? "Mesure en cours · laissez les câbles en place."
                : panel.testing >= 0 ? "Signal faible · " + panel.destination(panel.testing)
                : panel.testingNow ? "Stabilisation des sorties avant l’essai…"
                : panel.opening ? "Vérification de la paire stéréo. Ctrl+Maj+Espace annule l’ouverture et arrête les lecteurs."
                : panel.connected && panel.audio.problem ? panel.audio.problem
                : panel.busy ? "Ouverture de la sortie audio…"
                : panel.measuring || panel.state.notice === "Rapport JSON enregistré" ? panel.state.notice
                : panel.lost ? "La façade reste active. Pour rétablir le casque, arrêtez la lecture puis reconnectez les sorties."
                : panel.state.recording ? "L’arrêt des lecteurs laisse la prise en cours. Terminez-la séparément."
                : panel.armed ? panel.state.audioStatus
                : !panel.idle ? "Ctrl+Maj+Espace arrête les lecteurs, y compris depuis ce panneau."
                : !panel.connected ? "La détection est silencieuse. Testez ensuite chaque canal avant d’armer les sorties."
                : panel.verified && !panel.manual && panel.audio.settled ? "Canaux confirmés. Vous pouvez armer les sorties à faible volume."
                : panel.armReason)
            color: panel.state.error || panel.routeWarning ? panel.studio.danger : panel.verified && panel.ready && !panel.measuring ? panel.studio.green : panel.studio.muted
            HoverHandler { id: feedbackHover }
            ToolTip.visible: feedbackHover.hovered && truncated
            ToolTip.text: text
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Btn {
                objectName: "backToSimulation"
                text: panel.state.mode === "disarmed" ? "Revenir en simulation" : "Fermer"
                enabled: !panel.busy && (panel.state.mode !== "disarmed" || panel.idle)
                disabledReason: panel.busy ? "Arrêtez l’essai en cours ou utilisez Échap." : panel.idleHint
                onClicked: {
                    if (panel.state.mode === "disarmed") {
                        panel.leaving = true
                        panel.studio.send("disconnect")
                    } else panel.close()
                }
            }
            Btn {
                text: panel.measuring ? "Retour aux canaux" : "Mesure par câble"
                visible: panel.testable && !panel.manual && panel.cableCapable && !panel.busy && panel.idle
                enabled: panel.measuring || (panel.inputs.length > 1 && panel.ready)
                disabledReason: panel.inputs.length < 2 ? "Deux entrées ligne sont nécessaires." : panel.armReason
                tip: "Mesure facultative de latence et de séparation"
                active: panel.measuring
                onClicked: {
                    panel.measuring = !panel.measuring
                    scroll.contentItem.contentY = 0
                    if (panel.measuring) pair.forceActiveFocus(Qt.TabFocusReason)
                }
            }
            Item { Layout.fillWidth: true }
            Btn {
                objectName: "stopReaders"
                visible: panel.studio.readersActive || panel.opening
                text: panel.opening ? "Annuler et arrêter" : "Arrêter les lecteurs"
                symbol: "stop"
                alert: true
                hue: panel.studio.danger
                tip: "Arrêter A, B et la préécoute · Ctrl+Maj+Espace"
                onClicked: panel.studio.stopAll()
            }
            Btn {
                objectName: "finishAudioRecording"
                visible: !!panel.state.recording
                text: "Terminer REC"
                alert: true
                hue: panel.studio.danger
                tip: "Finaliser séparément l’enregistrement du master"
                onClicked: panel.studio.recording()
            }
            Btn {
                objectName: "cancelAudioTest"
                text: "Arrêter l’essai"
                visible: panel.testingNow
                alert: true
                hue: panel.studio.danger
                symbol: "stop"
                onClicked: panel.studio.send("cancelTest")
            }
            RouteButton {
                objectName: "enableAudio"
                text: "Armer les sorties"
                visible: !panel.armed
                filled: enabled
                enabled: panel.ready && panel.verified && !panel.measuring && !!panel.audio.settled
                disabledReason: panel.armReason
                onApproved: { panel.awaiting = true; panel.studio.send("arm") }
            }
        }
    }
}

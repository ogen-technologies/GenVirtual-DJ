pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls

Rectangle {
    id: view
    required property Studio studio
    color: studio.bg
    readonly property bool compact: width < 1000
    readonly property int capWidth: compact ? 81 : width < 1320 ? 103 : width < 1620 ? 118 : 139
    // Les deux voies partagent la même abscisse du présent. La molette
    // conserve l'instant visé dans la limite de visibilité de la tête.
    property real playhead: 0.5
    readonly property bool offsetHead: Math.abs(playhead - 0.5) > 0.001
    property int dragMask: 0
    function zoom(pointer, direction) {
        const previous = studio.span
        const next = Math.max(1, Math.min(32, previous * (direction > 0 ? 0.5 : 2)))
        if (next === previous) return
        const target = pointer - (pointer - playhead) * previous / next
        studio.span = next
        playhead = Math.max(0.06, Math.min(0.94, target))
    }
    onVisibleChanged: if (!visible) playhead = 0.5
    Column {
        anchors.fill: parent
        spacing: 2
        Repeater {
            model: 2
            delegate: Rectangle {
                id: lane
                required property int index
                readonly property var deck: view.studio.state.decks[index]
                readonly property color ink: view.studio.deckColor(index)
                readonly property bool small: height < 68
                readonly property bool micro: height < 48
                readonly property bool tall: height >= 102
                readonly property bool showPulse: height >= 79 && hasBeat && !!deck.barApproved
                readonly property int cap: view.capWidth
                readonly property bool hasBeat: deck.loaded && Number.isFinite(deck.beat) && deck.beat >= 0
                readonly property int currentBeat: hasBeat ? Math.floor(deck.beat) % 4 : -1
                readonly property int barNumber: hasBeat ? Math.floor(deck.beat / 4) + 1 : 0
                readonly property string letter: view.studio.letter(index)
                readonly property bool reference: deck.loaded && view.studio.state.reference === index
                readonly property real remaining: {
                    if (!deck.loaded || deck.loop > 0 || band.dragging || !(deck.rate > 0 && deck.speed > 0)
                            || !Number.isFinite(deck.len) || !Number.isFinite(deck.pos)) return NaN
                    return Math.max(0, deck.len - deck.pos) / (deck.rate * deck.speed)
                }
                readonly property string beatText: {
                    if (!deck.loaded) return "—"
                    if (band.movingHead) return band.fine ? "Précision" : "Position"
                    if (hasBeat && !deck.barApproved) return "Mesure ?"
                    if (hasBeat) return "M " + String(barNumber).padStart(3, "0") + " · " + (currentBeat + 1)
                    if (Number.isFinite(deck.beat) && deck.beat < 0) return "Avant 1"
                    return "Hors grille"
                }
                width: view.width
                height: (view.height - 2) / 2
                color: view.studio.panel
                Rectangle {
                    width: lane.cap; height: parent.height
                    color: Qt.tint(view.studio.panel, Qt.alpha(lane.ink, 0.055))
                    Rectangle { width: 3; height: parent.height; color: lane.ink }
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    x: view.compact ? 8 : 11
                    width: lane.cap - x - 5
                    spacing: lane.small ? 1 : lane.tall ? 6 : 3
                    Row {
                        spacing: view.compact ? 4 : 7
                        Tx { text: lane.letter; color: lane.ink; strong: true; size: lane.micro ? 12 : 14 }
                        Tx {
                            text: lane.small && lane.hasBeat && lane.deck.barApproved
                                ? "M" + lane.barNumber + "·" + (lane.currentBeat + 1) : "BPM"
                            size: lane.micro ? 10 : 11
                            mono: lane.small && lane.hasBeat && !!lane.deck.barApproved
                            dim: true
                            strong: true
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Glyph {
                            visible: lane.reference
                            anchors.verticalCenter: parent.verticalCenter
                            name: "flag"; ink: lane.ink; width: 13; height: 13
                            Accessible.name: "Référence rythmique"
                        }
                    }
                    Tx {
                        text: lane.deck.loaded && lane.deck.bpm > 0 ? (lane.deck.bpm * lane.deck.speed).toFixed(2) : "—"
                        mono: true
                        strong: true
                        width: parent.width
                        fontSizeMode: Text.HorizontalFit
                        minimumPixelSize: 13
                        size: lane.micro ? 16 : view.compact ? 19 : lane.small ? 22 : lane.tall ? 29 : 26
                        color: lane.ink
                        Accessible.name: "Tempo joué sur " + lane.letter + " · " + text
                    }
                    Tx {
                        visible: !lane.small
                        size: view.compact ? 11 : 12
                        dim: true
                        mono: true
                        text: lane.deck.loaded ? view.studio.signed((lane.deck.speed - 1) * 100, 2) + " %" : "—"
                    }
                    Row {
                        visible: lane.showPulse
                        spacing: 3
                        Accessible.role: Accessible.Indicator
                        Accessible.name: lane.beatText
                        Repeater {
                            model: 4
                            Rectangle {
                                required property int index
                                width: Math.floor((lane.cap - (view.compact ? 16 : 22) - 9) / 4)
                                height: lane.tall ? 5 : 4
                                radius: 1
                                color: !band.movingHead && lane.currentBeat === index ? lane.ink : view.studio.border
                            }
                        }
                    }
                }
                WaveBand {
                    id: band
                    objectName: "mainWave" + lane.letter
                    mainBand: true
                    onDraggingChanged: {
                        const bit = 1 << lane.index
                        view.dragMask = dragging ? view.dragMask | bit : view.dragMask & ~bit
                    }
                    channel: lane.index
                    studio: view.studio
                    playhead: view.playhead
                    onZoomRequested: (pointer, direction) => view.zoom(pointer, direction)
                    onCenterRequested: view.playhead = 0.5
                    x: lane.cap
                    width: parent.width - x * 2
                    height: parent.height
                    Rectangle {
                        visible: !lane.deck.loaded
                        anchors.fill: parent
                        color: Qt.tint(view.studio.well, Qt.alpha(lane.ink, 0.022))
                        Rectangle { anchors.verticalCenter: parent.verticalCenter; width: parent.width; height: 1; color: view.studio.grid }
                        Rectangle {
                            width: instruction.width + 24
                            height: instruction.height + 4
                            anchors.centerIn: parent
                            color: parent.color
                            Row {
                                id: instruction
                                anchors.centerIn: parent
                                spacing: 12
                                Tx {
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: lane.deck.loading ? "Chargement de la platine " + lane.letter
                                        : "Déposer un titre sur " + lane.letter
                                    dim: true
                                    size: 13
                                }
                                Btn {
                                    objectName: "waveOpen" + lane.letter
                                    text: lane.deck.loading ? "Annuler" : "Ouvrir"
                                    tip: lane.deck.loading ? "Annuler le chargement " + lane.letter : "Ouvrir un fichier sur " + lane.letter
                                    height: lane.small ? 28 : 32
                                    hue: lane.ink
                                    foreground: lane.ink
                                    symbol: lane.deck.loading ? "close" : "folder"
                                    onClicked: lane.deck.loading ? view.studio.send("cancel", lane.index) : view.studio.files(lane.index)
                                }
                            }
                        }
                    }
                    Tx {
                        anchors.centerIn: parent
                        visible: lane.deck.loaded && band.samples.length === 0
                        dim: true
                        text: "Aperçu en préparation…"
                    }
                    DropArea {
                        id: destination
                        anchors.fill: parent
                        onDropped: drop => view.studio.dropTrack(lane.index, drop)
                    }
                    Rectangle {
                        visible: destination.containsDrag
                        anchors.fill: parent
                        color: Qt.alpha(border.color, 0.12)
                        border.width: 2
                        border.color: view.studio.blocked(lane.index) ? view.studio.danger : lane.ink
                    }
                    // La trame source reste sur le temps visé même si la
                    // vitesse de référence et le délai de sortie changent.
                    Item {
                        id: launch
                        objectName: "launchMarker" + lane.letter
                        readonly property int follower: 1 - lane.index
                        readonly property var pending: view.studio.departure(follower)
                        readonly property color ink: view.studio.deckColor(follower)
                        readonly property bool present: pending?.reference === lane.index && Number.isFinite(pending?.referenceFrame)
                        readonly property bool nextTurn: present && lane.deck.loop > 0 && pending.referenceFrame < lane.deck.pos
                        visible: present && !band.dragging && !nextTurn && x >= 0 && x < band.width
                        x: present ? Math.round((pending.referenceFrame - band.origin) * band.scaleX) : 0
                        height: band.height
                        width: 2
                        Rectangle { anchors.fill: parent; color: launch.ink }
                        Rectangle {
                            x: launch.x + width < band.width ? 0 : 2 - width
                            y: parent.height - height
                            width: markerName.implicitWidth + 26
                            height: lane.small ? 16 : 20
                            color: launch.ink
                            Glyph {
                                name: "play"; ink: view.studio.ink
                                width: 12; height: 12
                                x: 4; anchors.verticalCenter: parent.verticalCenter
                            }
                            Tx {
                                id: markerName
                                text: view.studio.letter(launch.follower)
                                color: view.studio.ink
                                strong: true
                                size: 12
                                x: 18; anchors.verticalCenter: parent.verticalCenter
                                Accessible.name: "Départ de " + text + " sur " + lane.letter
                            }
                        }
                    }
                    // Une cible au tour suivant peut avoir une trame source
                    // antérieure à la tête. Le départ reste dans le futur.
                    Rectangle {
                        id: edgeMarker
                        objectName: "launchEdge" + lane.letter
                        readonly property bool rightSide: launch.nextTurn || launch.x >= band.width
                        visible: launch.present && !launch.visible && !band.dragging
                        height: lane.small ? 18 : 23
                        width: edgeText.implicitWidth + 32
                        x: rightSide ? band.width - width : 0
                        y: band.height - height
                        color: launch.ink
                        Glyph {
                            x: edgeMarker.rightSide ? edgeMarker.width - 19 : 4
                            width: 15; height: width
                            anchors.verticalCenter: parent.verticalCenter
                            name: launch.nextTurn ? "loop" : edgeMarker.rightSide ? "next" : "prev"
                            ink: view.studio.ink
                        }
                        Tx {
                            id: edgeText
                            x: edgeMarker.rightSide ? 8 : 24
                            anchors.verticalCenter: parent.verticalCenter
                            text: view.studio.letter(launch.follower) + "  " + view.studio.countdown(launch.follower)
                            size: lane.small ? 12 : 14
                            color: view.studio.ink
                            mono: true
                            strong: true
                            Accessible.name: "Départ de " + view.studio.letter(launch.follower)
                                + (launch.nextTurn ? " au prochain tour de boucle" : " hors zoom")
                        }
                    }
                    // Laisser le curseur et les repères de grille visibles,
                    // même dans une bande étroite avec tête décentrée.
                    Rectangle {
                        id: readout
                        objectName: "waveDrag" + lane.letter
                        visible: band.dragging
                        readonly property color ink: band.nudgeOnly ? view.studio.amber : lane.ink
                        height: lane.small ? 20 : 24
                        width: Math.min(band.width * 0.5 - 10, dragText.implicitWidth + 34)
                        x: band.cursorX < band.width * 0.5 ? band.width - width - 5 : 5
                        y: band.height - height - 4
                        radius: 3
                        color: view.studio.well
                        border.color: ink
                        Glyph {
                            x: 5
                            anchors.verticalCenter: parent.verticalCenter
                            width: 15; height: 15
                            name: band.nudgeOnly ? "shield" : "audio"
                            ink: readout.ink
                        }
                        Tx {
                            id: dragText
                            x: 25
                            width: parent.width - x - 5
                            anchors.verticalCenter: parent.verticalCenter
                            text: band.dragLabel
                            mono: true
                            strong: true
                            size: lane.small ? 12 : 14
                            color: readout.ink
                            Accessible.name: text
                        }
                    }
                }
                Column {
                    x: lane.width - lane.cap
                    width: lane.cap
                    spacing: lane.small ? 1 : lane.tall ? 6 : 3
                    anchors.verticalCenter: parent.verticalCenter
                    Tx {
                        text: !lane.deck.loaded ? "—:—" : band.movingHead ? band.preciseTime(band.target)
                            : view.studio.clock(lane.deck.pos / lane.deck.rate, true)
                        color: band.movingHead ? lane.ink : view.studio.text
                        mono: true
                        strong: true
                        size: lane.micro ? 14 : view.compact ? 16 : lane.small ? 19 : lane.tall ? 23 : 21
                        horizontalAlignment: Text.AlignHCenter
                        width: parent.width
                        fontSizeMode: Text.HorizontalFit
                        minimumPixelSize: 13
                        Accessible.name: "Position " + lane.letter + " · " + text
                    }
                    Tx {
                        objectName: "remaining" + lane.letter
                        mono: true
                        size: view.compact || lane.micro ? 12 : 14
                        color: lane.deck.loop > 0 ? view.studio.accent
                            : lane.remaining <= 8 && lane.deck.playing ? view.studio.amber : view.studio.muted
                        text: !lane.deck.loaded ? "—:—" : lane.deck.loop > 0 ? "Boucle"
                            : Number.isFinite(lane.remaining) ? "−" + view.studio.clock(lane.remaining, true) : "Fin inconnue"
                        horizontalAlignment: Text.AlignHCenter
                        width: parent.width
                        fontSizeMode: Text.HorizontalFit
                        minimumPixelSize: 11
                        Accessible.name: "Durée restante estimée sur " + lane.letter + " · " + text
                        HoverHandler { id: timeHover }
                        ToolTip.visible: timeHover.hovered && lane.deck.loaded
                        ToolTip.text: lane.deck.loop > 0 ? "Boucle active · fin indéterminée"
                            : "Durée restante estimée à vitesse constante"
                    }
                    Tx {
                        visible: !lane.small
                        text: lane.beatText
                        size: view.compact ? 11 : 13
                        mono: true
                        color: lane.ink
                        horizontalAlignment: Text.AlignHCenter
                        width: parent.width
                    }
                }
            }
        }
    }
    // La suggestion appartient au temps commun des deux bandes. Aucun
    // mouvement automatique du filtre, de l'EQ ou du crossfader.
    Item {
        id: suggestion
        readonly property real beats: view.studio.state.exchangeIn ?? -1
        readonly property var reference: view.studio.state.decks[view.studio.state.reference]
        readonly property real bpm: reference.bpm * reference.speed
        readonly property real overlap: Math.max(0, Math.min(1, view.studio.state.bassOverlap || 0))
        readonly property real deadline: view.playhead * width + (bpm > 0 ? beats * 60 / bpm * width / view.studio.span : 0)
        visible: !view.dragMask && beats >= 0 && bpm > 0
        anchors.fill: parent
        anchors.leftMargin: view.capWidth
        anchors.rightMargin: view.capWidth
        Rectangle {
            visible: suggestion.deadline <= parent.width
            x: Math.round(suggestion.deadline)
            width: 2
            height: parent.height
            color: view.studio.accent
        }
        Rectangle {
            x: Math.min(parent.width - width, Math.round(suggestion.deadline) + 2)
            y: Math.round((parent.height - height) / 2)
            height: 22
            width: exchangeLabel.implicitWidth + 18
            color: view.studio.accent
            radius: 3
            Tx {
                id: exchangeLabel
                anchors.centerIn: parent
                text: "Graves  " + Math.round(100 * suggestion.overlap) + " %   ·   " +
                    suggestion.beats.toFixed(1) + " t"
                size: 12
                strong: true
                mono: true
                color: view.studio.ink
            }
            HoverHandler { id: explain }
            ToolTip.visible: explain.hovered
            ToolTip.text: "Recouvrement des graves et temps avant la mesure commune. Ajuster les graves à la main."
            Accessible.name: "Échange des graves suggéré dans " + suggestion.beats.toFixed(1) + " temps"
        }
    }
    Btn {
        visible: view.offsetHead && !view.dragMask && !view.studio.launchCount
        objectName: "recenter"
        x: suggestion.visible && suggestion.deadline > suggestion.width * 0.5
            ? view.capWidth + 6 : parent.width - view.capWidth - width - 6
        anchors.verticalCenter: parent.verticalCenter
        text: "Recentrer"
        size: 11
        height: 22
        tip: "Recentrer les deux têtes de lecture · clic milieu sur la bande"
        onClicked: view.playhead = 0.5
    }
}

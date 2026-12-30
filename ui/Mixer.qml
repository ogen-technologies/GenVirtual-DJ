pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Rectangle {
    id: mixer
    required property Studio studio
    readonly property var state: studio.state
    readonly property bool slim: width < 315
    readonly property bool shortView: height < 300
    readonly property int foot: shortView ? 40 : 52
    readonly property int centerWidth: Math.round(width * 0.335)
    readonly property int sideWidth: Math.floor((width - centerWidth) / 2)
    color: studio.raised
    function focusCross() { cross.forceActiveFocus(Qt.ShortcutFocusReason) }

    Repeater {
        model: 2
        delegate: Item {
            id: side
            required property int index
            readonly property var deck: mixer.state.decks[index]
            readonly property color ink: mixer.studio.deckColor(index)
            readonly property string letter: mixer.studio.letter(index)
            width: mixer.sideWidth
            height: mixer.height - mixer.foot
            x: index * (mixer.width - width)
            Rectangle {
                height: 2
                width: parent.width - 3
                x: side.index ? 3 : 0
                color: side.ink
            }
            Column {
                id: tone
                height: parent.height - 4
                width: Math.round(side.width * 0.46)
                x: side.index ? parent.width - width : 0
                y: 2
                Repeater {
                    model: ["Gain", "Aigus", "Méd.", "Graves", "Filtre"]
                    Knob {
                        required property int index
                        required property string modelData
                        readonly property string command: ["gain", "high", "mid", "low", "filter"][index]
                        objectName: command + side.letter
                        studio: mixer.studio
                        identity: side.deck.wave || ""
                        title: (index === 2 ? "Médiums" : modelData) + " · " + side.letter
                        caption: modelData
                        width: tone.width
                        height: tone.height / 5
                        low: index === 4 ? -1 : 0
                        high: index === 4 ? 1 : 2
                        home: index === 4 ? 0 : 1
                        bipolar: true
                        hue: side.ink
                        value: index === 4 ? side.deck.filter : index === 0 ? side.deck.gain : side.deck.eq[3 - index]
                        display: index === 4 ? mixer.studio.signed(100 * value, 0) + "%" : mixer.studio.db(value) + " dB"
                        onEdit: value => mixer.studio.send(command, side.index, value)
                    }
                }
            }
            ColumnLayout {
                height: parent.height - 12
                width: parent.width - tone.width - 3
                x: side.index ? 3 : tone.width
                y: 6
                spacing: 4
                Tx {
                    text: side.letter
                    color: side.ink
                    strong: true
                    size: 15
                    Layout.alignment: Qt.AlignHCenter
                    Rectangle {
                        width: 5; height: 5; radius: 3
                        anchors.left: parent.right
                        anchors.leftMargin: 3
                        anchors.verticalCenter: parent.verticalCenter
                        color: mixer.studio.green
                        visible: mixer.studio.live(side.index)
                    }
                }
                RowLayout {
                    Layout.fillHeight: true
                    Layout.fillWidth: true
                    layoutDirection: side.index === 0 ? Qt.LeftToRight : Qt.RightToLeft
                    spacing: 2
                    Fader {
                        objectName: "fader" + side.letter
                        studio: mixer.studio
                        identity: side.deck.wave || ""
                        title: "Volume " + side.letter
                        hue: side.ink
                        vertical: true
                        main: true
                        value: side.deck.fader
                        home: 1
                        display: mixer.studio.db(value) + " dB"
                        Layout.fillHeight: true
                        Layout.fillWidth: true
                        Layout.minimumWidth: 22
                        onEdit: value => mixer.studio.send("fader", side.index, value)
                    }
                    Meter {
                        title: "Crête " + side.letter
                        levels: side.deck.peak
                        Layout.preferredWidth: mixer.slim ? 10 : mixer.width < 380 ? 13 : 16
                        Layout.fillHeight: true
                        Layout.topMargin: 7
                        Layout.bottomMargin: 7
                    }
                }
                Tx {
                    visible: !mixer.shortView
                    text: mixer.studio.db(side.deck.fader) + (mixer.slim ? "" : " dB")
                    dim: true
                    size: mixer.slim ? 10 : 11
                    mono: true
                    Layout.alignment: Qt.AlignHCenter
                }
                Btn {
                    objectName: "pfl" + side.letter
                    text: "PFL"
                    symbol: mixer.width >= 360 ? "headphones" : ""
                    iconSize: 14
                    size: 12
                    active: side.deck.pfl && mixer.state.independent
                    toggle: true
                    filled: active && mixer.studio.pflActive
                    hue: side.ink
                    tip: "Préécoute " + side.letter + " · " + mixer.studio.shortcut("pfl")
                        + (!mixer.state.independent ? " · Casque indisponible" : !(mixer.state.headphones > 0)
                            ? " · Casque à zéro" : mixer.state.blend >= 1 ? " · Casque sur le master"
                            : mixer.studio.preview.playing ? " · En attente du retour de préparation" : "")
                    enabled: mixer.state.independent
                    disabledReason: "Configurer une paire casque indépendante pour activer le PFL"
                    strong: true
                    Layout.fillWidth: true
                    Layout.preferredHeight: mixer.shortView ? 26 : 32
                    onClicked: mixer.studio.send("pfl", side.index)
                }
            }
        }
    }

    // La graduation commune porte sur les crêtes des deux sorties.
    // Les faders latéraux restent gradués en gain linéaire.
    Rectangle {
        id: bus
        width: mixer.centerWidth - 6
        anchors.horizontalCenter: parent.horizontalCenter
        height: mixer.height - mixer.foot - 12
        y: 6
        radius: 4
        color: mixer.studio.well
        border.color: mixer.studio.grid
        readonly property bool dBLabels: !mixer.shortView && width >= 91
        readonly property real meterTop: dBLabels ? 39 : 23
        readonly property real meterBottom: height - blend.height - dialHeight - 11
        readonly property real meterHeight: Math.max(24, meterBottom - meterTop)
        readonly property real dialHeight: mixer.shortView ? 40 : mixer.height > 375 ? 64 : 53
        readonly property real railWidth: Math.max(10, Math.min(24, Math.floor((width - 35) / 3)))
        readonly property real split: Math.round(width / 2)
        readonly property int labels: meterHeight >= 145 ? 7 : meterHeight >= 92 ? 5 : 4
        Repeater {
            model: bus.labels === 7 ? [0, 6, 12, 18, 24, 36, 48] : bus.labels === 5 ? [0, 12, 24, 36, 48] : [0, 12, 24, 36]
            Tx {
                required property int modelData
                text: modelData ? "−" + modelData : "0"
                size: bus.width >= 105 ? 11 : 10
                mono: true
                color: modelData === 0 ? mixer.studio.text : mixer.studio.muted
                anchors.horizontalCenter: bus.horizontalCenter
                y: Math.round(bus.meterTop + modelData / 48 * bus.meterHeight - height / 2)
                Accessible.ignored: true
            }
        }
        Repeater {
            model: 2
            Item {
                id: output
                required property int index
                readonly property bool phones: index === 1
                readonly property bool available: !phones || !!mixer.state.independent
                readonly property string name: phones ? "Casque" : "Master"
                readonly property var peaks: phones ? mixer.state.phonesPeak : mixer.state.masterPeak
                readonly property real peak: Math.max(peaks[0], peaks[1])
                x: index * bus.split
                width: bus.split
                height: bus.meterBottom + bus.dialHeight + 4
                Tx {
                    y: 4
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: output.phones && mixer.studio.preview.playing ? (mixer.slim ? "PRÉ" : "Prépa")
                        : mixer.slim ? (output.phones ? "PFL" : "MST") : output.name
                    size: 11
                    strong: true
                    color: !output.available ? mixer.studio.muted
                        : output.phones && mixer.studio.preview.playing ? mixer.studio.accent : mixer.studio.text
                    Accessible.name: output.name
                }
                Tx {
                    y: 19
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: bus.dBLabels
                    text: output.available ? mixer.studio.db(output.peak) : "—"
                    size: 12
                    mono: true
                    color: output.peak >= 1 ? mixer.studio.danger : output.peak >= 0.75 ? mixer.studio.amber : mixer.studio.muted
                }
                Meter {
                    title: "Crête " + output.name
                    levels: output.peaks
                    width: bus.railWidth
                    height: bus.meterHeight
                    y: bus.meterTop
                    x: output.phones ? 13 : bus.split - width - 13
                    opacity: output.available ? 1 : 0.46
                }
                Knob {
                    objectName: output.phones ? "headphones" : "master"
                    studio: mixer.studio
                    title: "Niveau " + output.name
                    caption: Math.round(value * 100) + " %"
                    value: output.phones ? mixer.state.headphones : mixer.state.master
                    home: 0.2
                    enabled: output.available
                    disabledReason: "Sélectionner deux sorties casque indépendantes"
                    width: parent.width - 2
                    x: 1
                    height: bus.dialHeight
                    y: bus.meterBottom + 5
                    onEdit: value => mixer.studio.send(output.phones ? "headphones" : "master", 0, value)
                }
            }
        }
        ColumnLayout {
            id: blend
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 3
            width: parent.width - 10
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: 0
            Tx {
                visible: !mixer.shortView
                text: "LIM  " + (mixer.state.reduction > 0 ? "−" + mixer.state.reduction.toFixed(1) : "0") + " dB"
                color: mixer.state.reduction > 0 ? mixer.studio.amber : mixer.studio.muted
                size: mixer.slim ? 10 : 11
                mono: true
                Layout.alignment: Qt.AlignHCenter
            }
            Fader {
                objectName: "blend"
                studio: mixer.studio
                title: "Mélange casque"
                display: Math.round(value * 100) + " % de master"
                value: mixer.state.blend
                home: 0
                enabled: mixer.state.independent
                disabledReason: "Configurer une paire casque indépendante pour régler le mélange"
                Layout.fillWidth: true
                Layout.preferredHeight: 22
                onEdit: value => mixer.studio.send("blend", 0, value)
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 1
                Tx {
                    text: mixer.studio.preview.playing ? (mixer.slim ? "Prép." : "Prépa") : "Cue"
                    color: mixer.state.blend === 0 ? mixer.studio.accent : mixer.studio.muted
                    size: mixer.slim ? 10 : 11
                    visible: mixer.state.independent
                    Layout.fillWidth: true
                }
                Tx {
                    text: mixer.state.independent ? (mixer.slim ? "Mix" : "Master") : "Sans PFL"
                    color: !mixer.state.independent ? mixer.studio.amber : mixer.state.blend === 1 ? mixer.studio.accent : mixer.studio.muted
                    size: mixer.slim ? 10 : 11
                    Layout.alignment: Qt.AlignHCenter
                }
            }
        }
    }
    Rectangle {
        color: mixer.studio.ruler
        width: parent.width
        height: mixer.foot
        anchors.bottom: parent.bottom
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 10
            Tx { text: "A"; size: 16; strong: true; color: mixer.studio.blue }
            Fader {
                id: cross
                objectName: "cross"
                studio: mixer.studio
                cutIn: mixer.state.sharp ? (mixer.state.cutIn ?? 0.02) : 0
                main: true
                center: true
                title: "Crossfader · " + (mixer.state.sharp ? "coupe scratch" : "puissance égale")
                display: Math.round(value * 100) + " % vers B"
                hue: mixer.state.sharp ? mixer.studio.amber : mixer.studio.accent
                value: mixer.state.cross
                Layout.fillWidth: true
                Layout.preferredHeight: mixer.shortView ? 32 : 36
                onEdit: value => mixer.studio.send("cross", 0, value)
            }
            Tx { text: "B"; size: 16; strong: true; color: mixer.studio.amber }
        }
    }
}

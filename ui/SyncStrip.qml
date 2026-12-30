pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: strip
    required property Studio studio
    required property int channel
    readonly property var deck: studio.state.decks[channel]
    readonly property var source: studio.state.decks[1 - channel]
    readonly property string letter: studio.letter(channel)
    readonly property string other: studio.letter(1 - channel)
    readonly property color ink: studio.deckColor(channel)
    readonly property string pending: studio.launchMode(channel)
    readonly property bool both: deck.playing && source.playing
    readonly property real bpm: source.bpm * source.speed
    readonly property real difference: deck.bpm * deck.speed - bpm
    readonly property bool sameTempo: source.loaded && deck.loaded && Math.abs(difference) <= 0.05
    // Signed shortest distance to the other beat, in beats then milliseconds.
    // A positive value means that this deck is ahead of the other one.
    readonly property bool comparable: both && Number.isFinite(deck.beat) && Number.isFinite(source.beat) && bpm > 0
    readonly property real phase: comparable ? studio.phaseOffset(channel) : 0
    readonly property real offset: comparable ? phase * 60000 / bpm : 0
    readonly property bool aligned: comparable && sameTempo && Math.abs(offset) <= 10
    readonly property var shift: aligned ? studio.barShift(channel) : null
    readonly property string hint: pending ? studio.pending(channel)
        : deck.syncIssue || (deck.lock ? "Suivi rythmique de " + other
        : !source.playing ? "SYNC · adopter les " + bpm.toFixed(2) + " BPM de " + other
        : !deck.playing ? "Départ au tempo de " + other + " depuis le point choisi"
        : aligned ? studio.alignment(channel)
        : "SYNC · caler le tempo et les temps sur " + other)
    spacing: 4
    uniformCellSizes: true

    Btn {
        objectName: "sync" + strip.letter
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredWidth: 1
        text: "SYNC"
        size: width < 68 ? 11 : 13
        strong: true
        active: !strip.deck.syncIssue && (strip.both ? strip.aligned : strip.sameTempo)
        hue: active ? strip.studio.green : strip.ink
        foreground: hue
        enabled: !strip.deck.syncIssue
        disabledReason: strip.deck.syncIssue || ""
        tip: "Caler " + strip.letter + " sur " + strip.other + " à " + strip.bpm.toFixed(2) + " BPM"
            + (strip.both ? " · aligner aussi les temps" : " · conserver la position")
            + " · " + strip.studio.shortcut("tempo")
        onClicked: {
            strip.studio.armed = strip.channel
            strip.studio.send("sync", strip.channel)
        }
    }
    Repeater {
        model: ["beat", "bar"]
        Btn {
            required property string modelData
            readonly property bool bar: modelData === "bar"
            property string atPress: ""
            property string wave: ""
            property int stopSequence: 0
            readonly property string shortcut: bar ? "Maj+Entrée" : "Maj+Espace"
            objectName: (bar ? "launchBar" : "launchBeat") + strip.letter
            visible: !strip.deck.playing
            Layout.preferredWidth: 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            active: strip.pending === modelData
            text: active ? "Annuler" : bar ? "Mesure" : "Temps"
            symbol: width >= 66 ? (active ? "close" : "play") : ""
            iconSize: width < 80 ? 11 : 13
            size: width < 72 ? 11 : 12
            hue: strip.studio.amber
            enabled: active || !disabledReason
            disabledReason: (bar ? strip.deck.barIssue : strip.deck.beatIssue) || ""
            tip: (active ? "Annuler le départ de " + strip.letter
                : "Lancer " + strip.letter + " depuis le point choisi "
                    + (bar ? "à la prochaine mesure de " : "au prochain temps de ") + strip.other
                    + " · " + strip.bpm.toFixed(2) + " BPM") + " · " + shortcut
            onPressed: {
                atPress = strip.studio.departure(strip.channel)?.seq ?? ""
                wave = strip.deck.wave
                stopSequence = strip.studio.stopSequence
            }
            onClicked: {
                if (stopSequence !== strip.studio.stopSequence || wave !== strip.deck.wave) return
                if (atPress) strip.studio.cancelDeparture(strip.channel, atPress)
                else if (!strip.pending) strip.studio.launch(strip.channel, modelData)
            }
        }
    }
    Rectangle {
        id: meter
        objectName: "phaseMeter" + strip.letter
        visible: strip.deck.playing
        Layout.preferredWidth: 1
        Layout.fillWidth: true
        Layout.fillHeight: true
        radius: 4
        color: strip.studio.well
        readonly property string value: !strip.source.loaded ? "—"
            : strip.studio.launchMode(1 - strip.channel) ? "Départ " + strip.other
            : !strip.source.playing ? strip.other + " en pause"
            : !strip.comparable ? "Hors grille"
            : !strip.sameTempo ? strip.studio.signed(strip.difference, 1) + " BPM"
            : !strip.aligned ? strip.studio.signed(strip.offset, 0) + " ms"
            : strip.shift === null ? "Temps ✓" : strip.shift === 0 ? "Mes. ✓"
            : strip.studio.signed(strip.shift, 0) + " t"
        readonly property string detail: !strip.comparable ? value
            : strip.letter + " par rapport à " + strip.other + " · "
                + strip.studio.signed(strip.difference, 2) + " BPM · "
                + Math.round(Math.abs(strip.offset)) + " ms " + (strip.offset >= 0 ? "d’avance" : "de retard")
                + (strip.aligned ? "\n" + strip.studio.alignment(strip.channel) : "")
        Accessible.role: Accessible.Indicator
        Accessible.name: detail
        HoverHandler { id: hover }
        ToolTip.visible: hover.hovered
        ToolTip.delay: 450
        ToolTip.text: detail
        Tx {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: strip.comparable ? -3 : 0
            width: parent.width - 4
            horizontalAlignment: Text.AlignHCenter
            fontSizeMode: Text.HorizontalFit
            minimumPixelSize: 10
            text: meter.value
            strong: strip.aligned
            size: 12
            color: strip.aligned && strip.shift ? strip.studio.amber
                : strip.aligned ? strip.studio.green : strip.comparable ? strip.studio.text : strip.studio.muted
        }
        Rectangle {
            visible: strip.comparable
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 5
            width: Math.max(0, parent.width - 18)
            height: 2
            color: strip.studio.border
            Rectangle { anchors.centerIn: parent; height: 6; width: 1; color: strip.studio.muted }
            Rectangle {
                x: Math.round(parent.width * (0.5 + strip.phase) - width / 2)
                y: -1
                height: 4
                width: 5
                radius: 1
                color: strip.aligned ? strip.studio.green : strip.ink
            }
        }
    }
    Btn {
        visible: strip.deck.playing
        Layout.preferredWidth: 1
        Layout.fillWidth: true
        Layout.fillHeight: true
        text: "Suivi"
        size: 12
        hue: strip.ink
        active: !!strip.deck.lock
        toggle: true
        enabled: active || !disabledReason
        disabledReason: strip.deck.syncIssue || (strip.studio.state.reference === strip.channel
            ? "Appuyez sur SYNC pour prendre " + strip.other + " comme référence"
            : !strip.source.playing ? "Lancez d’abord " + strip.other : "")
        tip: (active ? "Libérer " : "Maintenir ") + "le calage rythmique de " + strip.letter + " sur " + strip.other
        onClicked: {
            strip.studio.armed = strip.channel
            strip.studio.send("lock", strip.channel)
        }
    }
}

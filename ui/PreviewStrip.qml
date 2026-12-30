pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

// Le lecteur casque a son propre curseur, même en édition silencieuse.
RowLayout {
    id: view
    required property Studio studio
    readonly property var track: studio.preview
    readonly property bool ready: studio.prepared && !track.loading
    readonly property bool slim: width < 910
    readonly property bool wide: width >= 1170
    readonly property string source: JSON.stringify([track.rowKey, track.revision, track.wave, studio.stopSequence])
    spacing: slim ? 4 : 9
    Glyph {
        name: "headphones"
        visible: view.wide
        ink: view.studio.accent
        width: 18; height: width
    }
    Column {
        Layout.preferredWidth: Math.max(100, Math.min(290, view.width * 0.21))
        Layout.minimumWidth: 75
        Layout.alignment: Qt.AlignVCenter
        Tx {
            width: parent.width
            text: view.track.loading ? "Chargement…" : view.track.title || "Préécoute"
            size: view.slim ? 12 : 14
            strong: true
        }
        Tx {
            width: parent.width
            text: (!view.studio.canListen ? "Sans casque" : view.studio.simulation ? "Simulation"
                : view.track.playing ? "Préécoute" : "En pause")
                + (view.track.dirty ? " · Brouillon" : view.studio.version(view.track) ? " · " + view.studio.version(view.track) : "")
            size: 11
            color: view.studio.canListen ? view.studio.accent : view.studio.amber
        }
        HoverHandler { id: titleHover }
        ToolTip.visible: titleHover.hovered
        ToolTip.text: (view.track.title || "") + " · " + view.studio.version(view.track)
            + (!view.studio.canListen ? "\nPlacement silencieux · configurez une paire casque séparée pour écouter" : "")
    }
    Btn {
        objectName: "stagePreviewPlay"
        symbol: view.track.playing ? "pause" : "play"
        active: !!view.track.playing
        tip: (active ? "Suspendre la préécoute" : view.studio.simulation ? "Simuler sans son" : "Écouter au casque") + " · garder le point"
        enabled: view.ready && (view.studio.canListen || active)
        disabledReason: !view.ready ? "Préparation du lecteur" : "Placement silencieux · configurez une seconde paire de sorties"
        Layout.preferredHeight: 32
        Layout.preferredWidth: 32
        property string token: ""
        property bool playingAtPress: false
        onPressed: { token = view.source; playingAtPress = active }
        onClicked: if (token === view.source && playingAtPress === active) {
            view.studio.pinPreview = true
            view.studio.send("previewPlay")
        }
    }
    Btn {
        objectName: "stagePreviewStop"
        symbol: "stop"
        tip: "Arrêter la préécoute et rendre le casque aux PFL sélectionnés · Ctrl+P"
        Layout.preferredHeight: 32
        Layout.preferredWidth: 32
        property string token: ""
        onPressed: token = view.source
        onClicked: if (token === view.source) view.studio.send("previewStop")
    }
    Tx {
        objectName: "stagePreviewTime"
        text: view.ready ? view.studio.pointTime(view.track) : "—"
        strong: true
        mono: true
        color: view.studio.accent
        size: view.slim ? 13 : 15
        Layout.preferredWidth: view.slim ? 68 : 82
        horizontalAlignment: Text.AlignHCenter
        fontSizeMode: Text.HorizontalFit
        minimumPixelSize: 11
    }
    WaveBand {
        objectName: "stagePreviewWave"
        channel: 2
        studio: view.studio
        enabled: view.ready
        overview: true
        activeFocusOnTab: enabled
        Accessible.name: "Point d’écoute de préparation"
        Accessible.description: "Cliquez pour placer le point. Flèches pour déplacer d’un temps, Maj pour dix millisecondes."
        Layout.fillWidth: true
        Layout.minimumWidth: 76
        Layout.preferredWidth: 320
        Layout.preferredHeight: 32
        onPick: frame => view.studio.send("previewSeek", 0, frame)
    }
    Glyph {
        name: "speaker"
        visible: !view.slim
        width: 15; height: 15
        ink: view.studio.muted
    }
    Fader {
        objectName: "stagePreviewGain"
        studio: view.studio
        identity: view.source
        title: "Volume de la préparation avant mélange casque"
        enabled: view.ready
        value: view.track.gain ?? 0
        home: 0.25
        Layout.preferredWidth: view.slim ? 56 : 88
        Layout.minimumWidth: 40
        Layout.preferredHeight: 32
        onEdit: value => view.studio.send("previewGain", 0, value)
    }
    Tx {
        visible: !view.slim
        text: Math.round(100 * (view.track.gain || 0)) + " %"
        mono: true
        size: 12
        dim: true
        Layout.preferredWidth: 38
    }
    Repeater {
        model: 2
        TransferButton {
            required property int index
            buttonName: "previewTransfer" + letter
            channel: index
            studio: view.studio
            abbreviated: !view.wide
            Layout.preferredHeight: 32
            Layout.preferredWidth: view.wide ? 173 : 82
            Layout.minimumWidth: view.wide ? 145 : 68
        }
    }
}

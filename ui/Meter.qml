pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: gauge
    required property var levels
    required property string title
    implicitWidth: 20
    implicitHeight: 120
    Accessible.role: Accessible.Indicator
    Accessible.name: title
    readonly property real peak: Math.max(levels[0], levels[1])
    Accessible.description: peak > 0 ? (20*Math.log10(peak)).toFixed(1) + " dBFS" : "Silence"
    Repeater {
        model: 2
        Rectangle {
            id: channel
            required property int index
            x: index * (width + 2)
            width: Math.max(1, (gauge.width - 2) / 2)
            height: gauge.height
            color: gauge.palette.dark
            readonly property real ratio: Math.max(0, Math.min(1, (48 + 20 * Math.log10(Math.max(0.0001, gauge.levels[index]))) / 48))
            readonly property int barTop: Math.round(height * (1 - ratio))
            // La barre instantanée reste la dernière mesure du moteur. Le
            // filet garde le pic une demi-seconde, même si le niveau retombe.
            property real held: 0
            onRatioChanged: {
                if (ratio >= held) {
                    held = ratio
                    hold.stop()
                } else if (!hold.running) hold.start()
            }
            onVisibleChanged: if (!visible) { held = 0; hold.stop() }
            Timer { id: hold; interval: 500; onTriggered: channel.held = channel.ratio }
            Rectangle {
                anchors.fill: parent
                gradient: Gradient {
                    GradientStop { position: 0.0; color: "#f17f90" }
                    GradientStop { position: 0.042; color: "#f17f90" }
                    GradientStop { position: 0.046; color: "#f3be68" }
                    GradientStop { position: 0.158; color: "#f3be68" }
                    GradientStop { position: 0.166; color: "#55dba1" }
                    GradientStop { position: 1.0; color: "#39aca3" }
                }
            }
            Rectangle {
                width: parent.width
                height: channel.barTop
                color: "#29384a"
            }
            Rectangle {
                visible: channel.held > channel.ratio && channel.held > 0
                height: 2
                width: parent.width
                y: Math.min(channel.height - height, Math.round((1 - channel.held) * channel.height))
                color: channel.held > 0.957 ? "#f17f90" : channel.held > 0.833 ? "#f3be68" : "#86efd4"
            }
        }
    }
    // Une seule grille statique, sans créer un nœud par segment.
    Canvas {
        anchors.fill: parent
        onPaint: {
            const c = getContext("2d")
            c.reset()
            c.fillStyle = gauge.palette.dark
            const spacing = height < 110 ? 4 : height > 245 ? 6 : 5
            for (let y = height - 1; y > 0; y -= spacing) c.fillRect(0, y, width, 1)
        }
    }
}

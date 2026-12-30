pragma ComponentBehavior: Bound
import QtQuick

Parameter {
    id: bar
    property bool main: false
    property bool center: false
    property real cutIn: 0
    implicitWidth: vertical ? 43 : 100
    implicitHeight: vertical ? 120 : 26
    edge: main ? (vertical ? 12 : 11) : 7
    handleRadius: (vertical ? cap.height : cap.width) / 2
    readonly property real travel: Math.max(0, (vertical ? height : width) - 2 * edge)
    readonly property real point: edge + (vertical ? 1 - fraction : fraction) * travel
    readonly property bool lit: down || hovered || visualFocus
    // Les graduations des voies sont linéaires comme leur gain. Les
    // échelles des crêtes en dBFS appartiennent aux vumètres voisins.
    Repeater {
        model: bar.main ? 11 : bar.center ? 3 : 0
        Rectangle {
            required property int index
            readonly property bool major: bar.main ? index % 5 === 0 : index === 1
            readonly property real factor: bar.main ? index / 10 : index / 2
            width: bar.vertical ? Math.max(1, bar.width - (major ? 4 : 12)) : 1
            height: bar.vertical ? 1 : (bar.main ? bar.height - (major ? 6 : 14) : major ? 14 : 8)
            x: Math.round(bar.vertical ? (bar.width - width) / 2 : bar.edge + factor * bar.travel)
            y: Math.round(bar.vertical ? bar.edge + factor * bar.travel : (bar.height - height) / 2)
            color: major ? bar.palette.placeholderText : bar.palette.mid
        }
    }
    Rectangle {
        id: rail
        radius: 3
        color: bar.palette.base
        border.color: bar.palette.dark
        anchors.centerIn: parent
        width: bar.vertical ? 9 : bar.travel
        height: bar.vertical ? bar.travel : bar.main ? 9 : 6
        Rectangle {
            radius: 2
            color: bar.hue
            opacity: bar.main && !bar.lit ? 0.65 : 0.94
            readonly property real base: bar.center ? 0.5 : 0
            readonly property real amount: Math.abs(bar.fraction - base) * bar.travel
            x: bar.vertical ? 3 : Math.min(bar.fraction, base) * bar.travel
            y: bar.vertical ? (1 - bar.fraction) * bar.travel : (rail.height - height) / 2
            width: bar.vertical ? 3 : amount
            height: bar.vertical ? amount : 3
        }
        Repeater {
            model: bar.main && !bar.vertical && bar.cutIn > 0 ? 2 : 0
            Rectangle {
                required property int index
                width: bar.cutIn * bar.travel
                height: 3
                y: (rail.height - height) / 2
                x: index ? rail.width - width : 0
                color: bar.palette.mid
                Rectangle {
                    width: 2
                    height: 13
                    anchors.verticalCenter: parent.verticalCenter
                    x: parent.index ? 0 : parent.width - width
                    color: bar.hue
                }
            }
        }
    }
    Rectangle {
        visible: bar.center && !bar.main
        width: 1
        height: 12
        color: bar.palette.placeholderText
        anchors.centerIn: parent
    }
    Rectangle {
        id: cap
        width: bar.main ? (bar.vertical ? Math.max(14, Math.min(42, bar.width - 3)) : 20) : 12
        height: bar.main ? (bar.vertical ? 22 : Math.min(30, bar.height)) : Math.min(18, bar.height)
        radius: bar.main ? 3 : 2
        x: Math.round((bar.vertical ? bar.width / 2 : bar.point) - width / 2)
        y: Math.round((bar.vertical ? bar.point : bar.height / 2) - height / 2)
        border.color: bar.palette.dark
        gradient: Gradient {
            orientation: bar.vertical ? Gradient.Vertical : Gradient.Horizontal
            GradientStop { position: 0.0; color: bar.lit || !bar.main ? Qt.lighter(bar.hue, 1.15) : bar.palette.text }
            GradientStop { position: 0.5; color: bar.lit || !bar.main ? bar.hue : "#cad5e1" }
            GradientStop { position: 1.0; color: bar.lit || !bar.main ? Qt.darker(bar.hue, 1.25) : "#90a3b8" }
        }
        Rectangle {
            anchors.centerIn: parent
            width: bar.vertical ? parent.width - 4 : 2
            height: bar.vertical ? 2 : parent.height - 4
            color: bar.palette.base
            radius: 1
        }
        Repeater {
            model: bar.main ? 2 : 0
            Rectangle {
                required property int index
                width: bar.vertical ? cap.width - 10 : 1
                height: bar.vertical ? 1 : cap.height - 10
                x: Math.round((cap.width - width) / 2 + (bar.vertical ? 0 : index ? 5 : -5))
                y: Math.round((cap.height - height) / 2 + (bar.vertical ? (index ? 5 : -5) : 0))
                color: Qt.alpha(bar.palette.base, 0.28)
            }
        }
    }
}

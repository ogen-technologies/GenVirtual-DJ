import QtQuick

Parameter {
    id: knob
    property string caption
    property bool bipolar: false
    relative: true
    implicitWidth: 56
    implicitHeight: 55
    readonly property bool lit: hovered || down || visualFocus
    readonly property int diameter: Math.max(16, Math.floor(Math.min(width - 3, height - 12, 57)))
    readonly property bool compact: diameter < 30
    Item {
        width: knob.diameter
        height: width
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.max(0, Math.round((knob.height - height - 12) / 2))
        Canvas {
            id: ring
            anchors.fill: parent
            property real progress: knob.fraction
            onProgressChanged: if (visible) requestPaint()
            onVisibleChanged: if (visible) requestPaint()
            onPaint: {
                const c = getContext("2d")
                c.reset()
                const a = 0.78 * Math.PI
                const sweep = 1.44 * Math.PI
                const r = width / 2
                const marks = r >= 22
                const radius = r - (marks ? 5 : 2)
                if (radius < 2) return
                if (marks) {
                    c.lineWidth = 1
                    for (let i = 0; i <= 10; ++i) {
                        const t = a + i * sweep / 10
                        const dx = Math.cos(t)
                        const dy = Math.sin(t)
                        c.strokeStyle = i % 5 ? "#64778c" : "#b8c5d5"
                        c.beginPath()
                        c.moveTo(r + (r - 3) * dx, r + (r - 3) * dy)
                        c.lineTo(r + (r - 1) * dx, r + (r - 1) * dy)
                        c.stroke()
                    }
                }
                c.lineWidth = knob.compact ? 1.8 : 2.4
                c.lineCap = "round"
                function arc(start, end, color) {
                    c.beginPath()
                    c.arc(r, r, radius, a + start * sweep, a + end * sweep)
                    c.strokeStyle = color
                    c.stroke()
                }
                arc(0, 1, "#47596f")
                const base = knob.bipolar ? 0.5 : 0
                if (progress !== base) arc(Math.min(base, progress), Math.max(base, progress), knob.hue)
            }
        }
        Rectangle {
            id: face
            anchors.fill: parent
            anchors.margins: knob.compact ? 3 : knob.diameter >= 44 ? 8 : 5
            gradient: Gradient {
                GradientStop { position: 0; color: knob.lit ? "#56708a" : "#3e5065" }
                GradientStop { position: 1; color: "#16202e" }
            }
            border.color: knob.lit ? knob.hue : "#0c121a"
            radius: width / 2
            Item {
                anchors.fill: parent
                rotation: (knob.fraction - 0.5) * 259.2
                Rectangle {
                    width: knob.compact ? 2 : 3
                    height: Math.max(6, parent.height * 0.43)
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: -2
                    color: knob.hue
                    radius: 1
                }
            }
        }
    }
    Tx {
        anchors.bottom: parent.bottom
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        color: knob.lit ? knob.hue : knob.palette.placeholderText
        size: knob.height < 50 || width < 40 ? 10 : 11
        text: knob.lit && knob.width >= 48 ? knob.display : knob.caption
        mono: knob.lit && knob.width >= 48
    }
}

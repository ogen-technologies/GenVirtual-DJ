import QtQuick
import QtQuick.Controls

Control {
    id: jog
    required property Studio studio
    required property int channel
    required property bool scratch
    readonly property var deck: studio.state.decks[channel]
    readonly property color ink: studio.deckColor(channel)
    readonly property real theta: deck.loaded && deck.rate > 0 ? (deck.pos / deck.rate * 200) % 360 : 0
    readonly property real progress: deck.loaded && deck.len > 0 ? Math.max(0, Math.min(1, deck.pos / deck.len)) : 0
    readonly property bool large: width >= 112
    readonly property string source: deck.wave || ""
    readonly property bool protectedMove: !deck.playing || scratch ? studio.blocked(channel) : false
    enabled: deck.loaded
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.role: Accessible.Dial
    Accessible.name: "Jog de la platine " + studio.letter(channel)
    Accessible.description: !deck.loaded ? "Charger un titre" : protectedMove ? "Déplacement protégé"
        : (deck.playing && !scratch ? "Fléchir la vitesse" : "Chercher dans le titre")
            + " · flèches gauche et droite · " + Math.floor(100 * progress) + " %"
    ToolTip.visible: (hovered || visualFocus) && !gesture.pressed
    ToolTip.delay: 650
    ToolTip.text: protectedMove ? "Platine en façade ou en attente · déplacement protégé"
        : (scratch ? "Scratch" : deck.playing ? "Infléchir le tempo" : "Chercher dans le titre")
            + " · glisser ou utiliser les flèches · Maj pour affiner"
    background: Rectangle {
        radius: width / 2
        color: jog.studio.bg
        border.color: jog.visualFocus || gesture.pressed ? jog.studio.accent
            : jog.hovered ? jog.ink : jog.studio.border
        border.width: 2
    }
    // Les sillons et graduations sont fixes. Le trait mobile est asservi
    // à la position source, à raison d'un tour par 1,8 seconde.
    Canvas {
        anchors.fill: parent
        onPaint: {
            const c = getContext("2d")
            c.reset()
            const r = width / 2
            if (r < 16) return
            c.translate(r, r)
            const surface = c.createLinearGradient(-r * 0.7, -r, r * 0.7, r)
            surface.addColorStop(0, "#111924")
            surface.addColorStop(0.35, "#293749")
            surface.addColorStop(0.58, "#111a27")
            surface.addColorStop(1, "#26364b")
            c.fillStyle = surface
            c.beginPath()
            c.arc(0, 0, r - 3, 0, 2 * Math.PI)
            c.fill()
            const steps = r > 55 ? 96 : 60
            for (let i = 0; i < steps; ++i) {
                const major = i % (steps / 12) === 0
                c.fillStyle = major ? "#c4d2e0" : "#6c7f95"
                c.fillRect(-0.7, 5 - r, major ? 1.8 : 1, major ? 5 : 2.5)
                c.rotate(2 * Math.PI / steps)
            }
            c.lineWidth = 1
            for (let radius = r - 13; radius > width * 0.253; radius -= 3) {
                c.beginPath()
                c.arc(0, 0, radius, 0, 2 * Math.PI)
                c.strokeStyle = "#0c131d"
                c.stroke()
            }
        }
    }
    Canvas {
        id: progressRing
        anchors.fill: parent
        visible: jog.deck.loaded
        readonly property int positionStep: Math.floor(jog.progress * 180)
        readonly property string marks: (jog.deck.cues || []).join(",")
        onPositionStepChanged: if (visible) requestPaint()
        onMarksChanged: if (visible) requestPaint()
        onVisibleChanged: if (visible) requestPaint()
        onPaint: {
            const c = getContext("2d")
            c.reset()
            const r = width / 2
            if (r < 16 || !(jog.deck.len > 0)) return
            c.translate(r, r)
            const track = r - 3.8
            const start = -Math.PI / 2
            c.lineCap = "round"
            c.lineWidth = 2.1
            if (positionStep > 0) {
                c.beginPath()
                c.arc(0, 0, track, start, start + positionStep * Math.PI / 90)
                c.strokeStyle = jog.ink
                c.stroke()
            }
            if (!jog.large) return
            for (const point of jog.deck.cues || []) {
                if (point == null) continue
                const a = start + 2 * Math.PI * point / jog.deck.len
                c.fillStyle = jog.ink
                c.beginPath()
                c.arc(Math.cos(a) * (r - 12), Math.sin(a) * (r - 12), 1.7, 0, Math.PI * 2)
                c.fill()
            }
        }
    }
    Item {
        anchors.fill: parent
        rotation: jog.theta
        visible: jog.deck.loaded
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            y: 7
            height: Math.max(5, parent.height * 0.245 - 7)
            width: jog.large ? 4 : 3
            color: jog.ink
            radius: 2
            border.color: jog.studio.ink
            border.width: 0.6
        }
    }
    Rectangle {
        anchors.centerIn: parent
        width: parent.width * 0.52
        height: width
        radius: width / 2
        border.color: Qt.alpha(jog.ink, jog.deck.loaded ? 0.72 : 0.25)
        color: Qt.tint(jog.studio.well, Qt.alpha(jog.ink, jog.hovered ? 0.23 : 0.10))
        Column {
            anchors.centerIn: parent
            spacing: 0
            Tx {
                anchors.horizontalCenter: parent.horizontalCenter
                text: jog.scratch ? "SCR" : jog.studio.letter(jog.channel)
                strong: true
                color: jog.ink
                size: Math.max(11, Math.round(jog.width * (jog.scratch ? 0.13 : 0.18)))
            }
            Tx {
                visible: jog.large && jog.deck.loaded
                anchors.horizontalCenter: parent.horizontalCenter
                text: Math.floor(jog.progress * 100) + " %"
                mono: true
                size: jog.width >= 155 ? 13 : 11
                color: jog.studio.text
            }
        }
    }
    function keyMove(sign, fine = false) {
        if (!enabled) return
        if (fine) sign *= 0.1
        if (deck.playing && !scratch) {
            studio.jogs[channel] = "nudge"
            studio.send("nudge", channel, sign * 0.035)
        } else if (studio.canSeek(channel))
            studio.send("seek", channel, Math.min(deck.len - 1, Math.max(0, deck.pos + deck.rate * sign * 0.02)))
    }
    Accessible.onIncreaseAction: { keyMove(1); studio.releaseJog(channel) }
    Accessible.onDecreaseAction: { keyMove(-1); studio.releaseJog(channel) }
    Keys.onLeftPressed: event => keyMove(-1, event.modifiers & Qt.ShiftModifier)
    Keys.onRightPressed: event => keyMove(1, event.modifiers & Qt.ShiftModifier)
    Keys.onReleased: event => { if (!event.isAutoRepeat && (event.key === Qt.Key_Left || event.key === Qt.Key_Right)) studio.releaseJog(channel) }
    onActiveFocusChanged: if (!activeFocus) studio.releaseJog(channel)
    function cancelGesture() {
        if (!gesture || !gesture.action) return
        studio.releaseJog(channel, true)
        gesture.action = ""
    }
    onSourceChanged: cancelGesture()
    onVisibleChanged: if (!visible) cancelGesture()
    MouseArea {
        id: gesture
        anchors.fill: parent
        cursorShape: jog.protectedMove ? Qt.ForbiddenCursor : pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        preventStealing: true
        property real angle: 0
        property real sourceFrame: 0
        property string action: ""
        onActionChanged: jog.studio.observeGesture(jog, !!action)
        function at(e) {
            const x = e.x - width / 2
            const y = e.y - height / 2
            return Math.hypot(x, y) < width * 0.075 ? NaN : Math.atan2(y, x)
        }
        onPressed: e => {
            jog.forceActiveFocus(Qt.MouseFocusReason)
            jog.studio.armed = jog.channel
            action = jog.scratch ? "scratch" : jog.deck.playing ? "nudge" : "seek"
            if (action !== "nudge" && !jog.studio.canSeek(jog.channel)) { action = ""; return }
            if (action !== "seek") jog.studio.pointerJogs[jog.channel] = action
            angle = at(e)
            sourceFrame = jog.deck.pos
        }
        onPositionChanged: e => {
            if (!pressed || !action) return
            const a = at(e)
            if (!Number.isFinite(a) || !Number.isFinite(angle)) { angle = a; return }
            if (action !== "nudge" && jog.studio.blocked(jog.channel)) { jog.cancelGesture(); return }
            const delta = Math.atan2(Math.sin(a - angle), Math.cos(a - angle))
                * (e.modifiers & Qt.ShiftModifier ? 0.1 : 1)
            angle = a
            if (action === "nudge") jog.studio.send(action, jog.channel, Math.max(-0.12, Math.min(0.12, delta * 0.65)), "pointer")
            else {
                sourceFrame = Math.max(0, Math.min(jog.deck.len - 1, sourceFrame + delta * jog.deck.rate * 1.8 / (2 * Math.PI)))
                jog.studio.send(action, jog.channel, sourceFrame, action === "scratch" ? "pointer" : "")
            }
        }
        onReleased: { jog.studio.releaseJog(jog.channel, true); action = "" }
        onCanceled: { jog.studio.releaseJog(jog.channel, true); action = "" }
    }
    Connections {
        target: jog.studio
        function onResetGestures() { gesture.action = "" }
    }
}

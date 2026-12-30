import QtQuick
import QtQuick.Shapes
import QtQuick.Controls

// Une tuile plus large que la fenêtre se déplace avec la tête réelle.
// Le déplacement ordinaire ne reconstruit ni l'enveloppe ni la grille.
Item {
    id: view
    required property Studio studio
    required property int channel
    readonly property bool preview: channel === 2
    readonly property var deck: preview ? studio.preview : studio.state.decks[channel]
    readonly property bool loaded: preview ? studio.prepared : !!deck.loaded
    readonly property bool protectedMove: !preview && !gridEditor && studio.blocked(channel)
    readonly property real rate: deck.rate || 1
    readonly property var points: studio.anchorMaps[channel]
    readonly property bool extrapolate: !!deck.extrapolate
    readonly property bool variable: points.length > 1
    readonly property bool barMarks: !mainBand || !!deck.barApproved
    readonly property var levels: studio.shapes[channel]
    readonly property var samples: levels[0] || []
    readonly property bool vector: studio.vectorWaves
    readonly property real pixelRatio: Math.max(1, Screen.devicePixelRatio || 1)
    onVectorChanged: redraw()
    onPixelRatioChanged: redraw()
    readonly property color ink: studio.deckColor(channel)
    readonly property real length: Math.max(1, deck.len || 0)
    readonly property real beat: deck.bpm > 0 ? rate * 60 / deck.bpm : 0
    readonly property real head: deck.pos || 0
    readonly property real stretch: Math.max(0.01, Math.abs(deck.speed || 1))
    property bool overview: false
    property bool gridEditor: false
    // Seules les deux grandes bandes de la console tiennent le disque.
    // La préécoute, l'éditeur et les miniatures gardent leur curseur absolu.
    property bool mainBand: false
    readonly property bool dragging: mainBand && pull.action !== ""
    readonly property bool gestureHeld: mainBand ? pull.tracking : seek.pressed && !seek.canceled
    onGestureHeldChanged: if (studio) studio.observeGesture(view, gestureHeld)
    readonly property bool nudgeOnly: dragging && pull.action === "nudge"
    readonly property bool fine: dragging && pull.shifted
    readonly property real bend: nudgeOnly ? pull.correction : 0
    readonly property bool movingHead: dragging && !nudgeOnly
    readonly property string dragLabel: !dragging ? ""
        : (nudgeOnly ? "Façade protégée  " + studio.signed(100 * bend, 1).replace(".", ",") + " %"
            : (pull.snapped ? "Temps  " : pull.action === "scratch" ? "Scratch  " : "Position  ") + preciseTime(target))
            + (fine ? "  ·  ×0,1" : "")
    // Garder la position au lâcher jusqu'au retour du moteur pour éviter
    // de réafficher l'ancienne image entre le geste et la publication Qt.
    property real target: movingHead || (mainBand && pull.settling) ? pull.positionFrame : head
    property real playhead: 0.5
    readonly property real displayHead: dragging ? pull.pivot : playhead
    signal zoomRequested(real pointer, real direction)
    signal centerRequested()
    property real seconds: studio.span
    readonly property real span: overview ? length : movingHead ? pull.sourceSpan
        : Math.max(1, seconds * rate * (gridEditor ? 1 : stretch))
    readonly property real scaleX: width / span
    readonly property real center: overview ? length / 2 : target + (0.5 - displayHead) * span
    readonly property real cursorX: overview ? Math.min(width, width * head / length) : width * displayHead
    readonly property real origin: center - span / 2
    readonly property real first: deck.first || 0
    readonly property real cue: deck.cue ?? -1
    readonly property real loopStart: deck.loopStart ?? deck.loopIn ?? -1
    readonly property real loopEnd: deck.loopEnd ?? -1
    readonly property real loopBeats: deck.loop || 0
    readonly property string padPositions: (deck.cues || []).join(",")
    property real anchor: center
    signal pick(real frame)
    clip: true
    implicitHeight: overview ? 32 : 85
    activeFocusOnTab: loaded && !overview
    Accessible.role: Accessible.Slider
    Accessible.focusable: loaded
    Accessible.name: (overview ? "Vue globale " : "Forme d’onde ") + studio.letter(channel)
    Accessible.description: !loaded ? "Aucun titre" : dragging ? dragLabel
        : mainBand ? studio.clock(head / rate, true) + " · " + pull.help
            + " · flèches pour déplacer hors protection · Page précédente et suivante pour zoomer"
        : studio.clock(target / rate, true)
        + (protectedMove ? " · déplacement protégé" : " · flèches pour déplacer, Maj pour le réglage fin")
        + (overview || preview ? "" : " · page précédente et suivante pour zoomer")
    Accessible.onIncreaseAction: adjust(1, false)
    Accessible.onDecreaseAction: adjust(-1, false)
    function preciseTime(frame) {
        const ms = Math.max(0, Math.round(1000 * frame / rate))
        return String(Math.floor(ms / 60000)).padStart(2, "0") + ":"
            + String(Math.floor(ms / 1000) % 60).padStart(2, "0") + "."
            + String(ms % 1000).padStart(3, "0")
    }
    function nearestBeat(frame) {
        let start = view.first
        let period = view.beat
        if (view.variable) {
            const pts = view.points
            if (!view.extrapolate && (frame < pts[0].frame || frame > pts[pts.length-1].frame))
                return NaN
            const i = Math.max(1, Math.min(pts.length - 1, tile.lowerBound(frame)))
            const a = pts[i-1]
            const b = pts[i]
            start = a.frame
            period = (b.frame - a.frame) / (b.beat - a.beat)
        }
        if (!(period > 0)) return NaN
        const nearest = start + Math.round((frame - start) / period) * period
        if (nearest < 0 || nearest > view.length - 1 || (!view.variable && nearest < start)) return NaN
        return nearest
    }
    function jump(frame) {
        if (!loaded || !enabled || !Number.isFinite(frame)) return
        if (mainBand && pull.tracking) return
        const destination = Math.max(0, Math.min(length - 1, frame))
        if (preview || gridEditor) pick(destination)
        else if (studio.canSeek(channel)) {
            studio.armed = channel
            studio.send("seek", channel, destination)
        }
    }
    function adjust(direction, fine) {
        jump(target + direction * (fine ? rate / 100 : beat || rate))
    }
    Keys.onPressed: event => {
        if (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) return
        if (mainBand && pull.tracking && event.key === Qt.Key_Escape) {
            pull.cancel("Déplacement annulé")
            event.accepted = true
            return
        }
        switch (event.key) {
        case Qt.Key_Right: adjust(1, event.modifiers & Qt.ShiftModifier); break
        case Qt.Key_Left: adjust(-1, event.modifiers & Qt.ShiftModifier); break
        case Qt.Key_PageUp:
        case Qt.Key_PageDown:
            if (overview || preview) return
            zoomRequested(playhead, event.key === Qt.Key_PageUp ? 1 : -1)
            break
        case Qt.Key_Home: jump(0); break
        case Qt.Key_End: jump(length - 1); break
        default: return
        }
        event.accepted = true
    }
    function redraw() {
        if (!visible || width < 1 || height < 1) return
        anchor = center
        tile.requestPaint()
    }
    onSamplesChanged: redraw()
    onCenterChanged: if (Math.abs(center - anchor) > span * 0.165) redraw()
    onSpanChanged: redraw()
    onBeatChanged: if (!variable) redraw()
    onBarMarksChanged: redraw()
    onPointsChanged: if (!overview) redraw()
    onGridEditorChanged: redraw()
    onLoadedChanged: redraw()
    onExtrapolateChanged: redraw()
    onLoopEndChanged: redraw()
    onFirstChanged: redraw()
    onCueChanged: redraw()
    onLoopStartChanged: redraw()
    onLoopBeatsChanged: redraw()
    onPadPositionsChanged: redraw()
    onVisibleChanged: {
        if (visible) redraw()
        else if (mainBand && pull) pull.cancel()
        else if (seek) seek.canceled = true
    }
    onActiveFocusChanged: if (mainBand && !activeFocus && pull) pull.cancel()
    Rectangle { anchors.fill: parent; color: view.studio.well }
    // Le graphe matériel conserve un seul contour de pics pour toute la
    // tuile. En défilement, seule sa translation change entre deux tuiles.
    Shape {
        id: graph
        objectName: "waveShape" + view.channel + (view.overview ? "Overview" : "")
        visible: view.vector && view.loaded && contour.length > 0
        property var contour: []
        x: tile.x
        width: tile.width
        height: tile.height
        preferredRendererType: Shape.CurveRenderer
        // Quand le zoom sépare les échantillons de l'enveloppe, tracer
        // directement leurs sommets et laisser le graphe interpoler. Une
        // course dense contient le maximum exact de chaque colonne.
        function sparse(data, base, perPixel, x0, xn, axis, size) {
            const first = Math.max(0, Math.floor(base + x0 * perPixel))
            const last = Math.min(data.length - 1, Math.ceil(base + xn * perPixel))
            const count = last - first + 1
            if (count < 1) return []
            const points = new Array(2 * count + 3)
            points[0] = Qt.point(x0, axis)
            for (let i = 0; i < count; ++i) {
                const x = Math.max(x0, Math.min(xn, (first + i - base) / perPixel))
                const h = Math.sqrt(Math.min(1, data[first + i])) * size
                points[i + 1] = Qt.point(x, axis - h)
                points[2 * count + 1 - i] = Qt.point(x, axis + h)
            }
            points[count + 1] = Qt.point(xn, axis)
            points[points.length - 1] = points[0]
            return points
        }
        ShapePath {
            strokeWidth: -1
            startX: graph.contour[0]?.x ?? 0
            startY: graph.contour[0]?.y ?? 0
            fillGradient: LinearGradient {
                x1: 0; y1: view.overview || graph.height < 55 ? 0 : 14
                x2: 0; y2: graph.height
                GradientStop { position: 0; color: view.ink }
                GradientStop { position: 0.39; color: view.ink }
                GradientStop { position: 0.5; color: Qt.tint(view.ink, "#9affffff") }
                GradientStop { position: 0.61; color: view.ink }
                GradientStop { position: 1; color: view.ink }
            }
            PathPolyline { path: graph.contour }
        }
    }
    Canvas {
        id: tile
        // Les bords de colonnes ne doivent pas se superposer par alpha
        // à 125 % ou 150 %. Les coordonnées restent en pixels logiques.
        antialiasing: false
        width: Math.round(view.width * (view.overview ? 1 : 1.4))
        height: view.height
        x: Math.round(((view.width - width) / 2 + (view.anchor - view.center) * view.scaleX) * view.pixelRatio) / view.pixelRatio
        // Recherche de la première ancre visible, y compris au-delà des
        // extrémités quand la pente a été explicitement autorisée.
        function lowerBound(frame) {
            const pts = view.points
            let lo = 0
            let hi = pts.length
            while (lo < hi) {
                const mid = Math.floor((lo + hi) / 2)
                if (pts[mid].frame < frame) lo = mid + 1
                else hi = mid
            }
            return lo
        }
        // Les libellés de repère priment sur les numéros de mesure au même endroit.
        function roomForBar(frame, scale) {
            if (view.gridEditor) {
                const pts = view.points
                const i = lowerBound(frame - 14 / scale)
                if (i < pts.length && (pts[i].frame - frame) * scale < 30) return false
            }
            if (view.cue > 0 && Math.abs(view.cue - frame) * scale < 30) return false
            for (const point of view.deck.cues || [])
                if (point != null && Math.abs(point - frame) * scale < 30) return false
            return true
        }
        // Les ancres sont ordonnées par trame et par temps. Un segment
        // suivant dessine la frontière commune une seule fois.
        function ticks(c, first, last, source, tick, step, start, scale, ruler, includeEnd) {
            const spacing = step * scale
            if (spacing <= 3 || !(step > 0) || first > last) return
            const initial = Math.ceil((first - source) / step + tick - 1e-8)
            for (let k = initial; k - initial <= width; ++k) {
                const frame = source + (k - tick) * step
                if (frame > last || (!includeEnd && frame >= last)) break
                const x = Math.round((frame - start) * scale)
                const major = view.barMarks && k % 4 === 0
                c.fillStyle = view.vector ? (major ? "#a239495e" : "#7f273343") : (major ? "#39495e" : "#273343")
                c.fillRect(x, 0, 1, height)
                if (major && ruler && spacing >= 14 && roomForBar(frame, scale)) {
                    c.fillStyle = "#b5c5d6"
                    c.fillText(String(k / 4 + 1), x + 5, 11)
                }
                if (spacing >= 40) {
                    c.fillStyle = "#52637b"
                    c.fillRect(x, height - 5, 1, 5)
                    if (frame + step / 2 < last)
                        c.fillRect(Math.round(x + spacing / 2), height - 3, 1, 3)
                }
            }
        }
        function peak(levels, i, end) {
            let value = 0
            let n = 0
            while (true) {
                const data = levels[n]
                if (end - i < 16 || n + 1 === levels.length) {
                    while (i < end) value = Math.max(value, data[i++])
                    return value
                }
                while (i % 8) value = Math.max(value, data[i++])
                while (end % 8) value = Math.max(value, data[--end])
                i = i >> 3
                end = end >> 3
                ++n
            }
        }
        onPaint: {
            const c = getContext("2d")
            c.reset()
            const data = view.samples
            const scale = view.scaleX
            if (scale <= 0 || !view.loaded || !data.length) {
                if (graph.contour.length) graph.contour = []
                if (scale <= 0 || !view.loaded) return
            }
            const start = view.anchor - width / (2 * scale)
            const limit = start + width / scale
            const ruler = view.overview || height < 55 ? 0 : 14
            const axis = Math.floor((height + ruler) / 2)
            const size = Math.max(1, (height - ruler - 3) / 2)
            if (!view.overview) {
                const lo = Math.max(start, 0)
                const hi = Math.min(limit, view.length)
                c.font = "11px Ubuntu Mono, monospace"
                if (!view.variable) {
                    ticks(c, Math.max(lo, view.first), hi, view.first, 0, view.beat, start, scale, ruler, true)
                } else {
                    const pts = view.points
                    const from = Math.max(1, Math.min(pts.length - 1, lowerBound(lo)))
                    for (let i = from; i < pts.length; ++i) {
                        const a = pts[i-1]
                        const b = pts[i]
                        const first = i === 1 && view.extrapolate ? lo : Math.max(a.frame, lo)
                        if (first > hi) break
                        const isLast = i === pts.length - 1
                        const last = isLast && view.extrapolate ? hi : Math.min(b.frame, hi)
                        ticks(c, first, last, a.frame, a.beat, (b.frame-a.frame)/(b.beat-a.beat), start, scale, ruler, isLast)
                    }
                }
            }
            c.fillStyle = view.vector ? "#4335475c" : "#35475c"
            c.fillRect(0, axis, width, 1)
            if (data.length) {
                const perPixel = data.length / (view.length * scale)
                const x0 = Math.max(0, Math.ceil(-start * scale))
                const xn = Math.min(width, Math.ceil((view.length - start) * scale))
                const base = start * data.length / view.length
                const vector = view.vector
                const count = Math.max(0, xn - x0)
                const sparse = vector && perPixel < 1
                const points = vector && count && !sparse ? new Array(2 * count + 3) : []
                const ratio = view.pixelRatio
                const levels = view.levels
                if (!vector) {
                    const gradient = c.createLinearGradient(0, axis - size, 0, axis + size)
                    gradient.addColorStop(0, view.ink)
                    gradient.addColorStop(0.39, view.ink)
                    gradient.addColorStop(0.5, Qt.tint(view.ink, "#9affffff"))
                    gradient.addColorStop(0.61, view.ink)
                    gradient.addColorStop(1, view.ink)
                    c.fillStyle = gradient
                }
                let run = x0
                let previous = 0
                for (let x = x0; !sparse && x < xn; ++x) {
                    const pos = Math.max(0, base + x * perPixel)
                    const i = Math.floor(pos)
                    let value = data[i] || 0
                    if (perPixel < 1) {
                        value += ((data[i+1] ?? value) - value) * (pos - i)
                    } else {
                        const end = Math.min(data.length, Math.ceil(pos + perPixel))
                        if (end - i >= 16) value = peak(levels, i, end)
                        else for (let j = i + 1; j < end; ++j) value = Math.max(value, data[j])
                    }
                    // Même amplitude de référence à tout niveau de zoom.
                    const amplitude = Math.sqrt(Math.min(1, value)) * size
                    if (vector) {
                        points[x - x0 + 1] = Qt.point(x + 0.5, axis - amplitude)
                        points[2 * count + 1 - (x - x0)] = Qt.point(x + 0.5, axis + amplitude)
                    } else {
                        const h = Math.round(amplitude * ratio) / ratio
                        if (h !== previous) {
                            if (previous > 0) c.fillRect(run, axis - previous, x - run, previous * 2)
                            run = x
                            previous = h
                        }
                    }
                }
                if (!vector && previous > 0) c.fillRect(run, axis - previous, xn - run, previous * 2)
                if (sparse) graph.contour = graph.sparse(data, base, perPixel, x0, xn, axis, size)
                else if (vector && count) {
                    points[0] = Qt.point(x0, axis)
                    points[count + 1] = Qt.point(xn, axis)
                    points[2 * count + 2] = points[0]
                    graph.contour = points
                } else if (graph.contour.length) graph.contour = []
            }
            if (view.loopStart >= 0) {
                const x = Math.round((view.loopStart - start) * scale)
                const n = Math.round((view.loopEnd > view.loopStart ? view.loopEnd - view.loopStart : view.loopBeats * view.beat) * scale)
                c.fillStyle = Qt.alpha(view.studio.accent, 0.18)
                if (n > 0) c.fillRect(x, 0, n, height)
                c.fillStyle = view.studio.accent
                c.fillRect(x, 0, 2, height)
                c.fillRect(x, height - 3, 10, 3)
                if (n > 0) {
                    c.fillRect(x + n - 2, 0, 2, height)
                    c.fillRect(x + n - 10, height - 3, 10, 3)
                }
            }
            const cues = view.deck.cues || []
            // Les ancres sont triées. Une seule comparaison suffit, même
            // sur une grille très dense. Il y a au plus huit repères.
            let previousAnchor = -Infinity
            const flags = []
            function marker(position, label, color, isAnchor = false) {
                if (position == null || position < 0 || position < start || position > limit) return
                const x = Math.round((position - start) * scale)
                c.fillStyle = color
                c.fillRect(x, 0, 1, height)
                if (view.overview) {
                    c.fillRect(x, 0, 4, 6)
                    return
                }
                if (isAnchor) {
                    if (x - previousAnchor < 16) return
                    previousAnchor = x
                } else {
                    if (flags.some(px => Math.abs(px - x) < 16)) return
                    flags.push(x)
                }
                const y = isAnchor ? height - 14 : 0
                c.fillRect(x, y, 14, 14)
                c.font = "bold 11px Ubuntu"
                c.fillStyle = "#071116"
                c.fillText(label, x + 3, y + 11)
            }
            if (view.gridEditor) {
                const pts = view.points
                for (let i = lowerBound(start); i < pts.length && pts[i].frame <= limit; ++i)
                    marker(pts[i].frame, "◆", view.studio.amber, true)
            }
            for (let n = 0; n < cues.length; ++n) marker(cues[n], String(n + 1), view.ink)
            if (view.cue > 0) marker(view.cue, "C", view.studio.accent)
        }
    }
    Rectangle {
        height: parent.height
        width: view.cursorX
        color: "#52101722"
        visible: view.loaded && !view.gridEditor
    }
    Rectangle {
        visible: view.loaded
        x: Math.max(0, Math.min(view.width - width, Math.round(view.cursorX) - 1))
        height: parent.height
        width: 2
        color: view.gridEditor ? view.studio.accent : "#ffffff"
        Rectangle {
            visible: !view.overview
            anchors.horizontalCenter: parent.horizontalCenter
            y: parent.height - 5
            width: 12
            height: 12
            rotation: 45
            color: parent.color
        }
    }
    Rectangle {
        anchors.fill: parent
        color: "transparent"
        border.width: view.activeFocus ? 2 : 0
        border.color: view.nudgeOnly ? view.studio.amber : view.studio.accent
    }
    WaveDrag {
        id: pull
        band: view
    }
    MouseArea {
        id: seek
        anchors.fill: parent
        enabled: view.loaded && !view.mainBand
        cursorShape: view.protectedMove ? Qt.ForbiddenCursor : Qt.CrossCursor
        hoverEnabled: true
        ToolTip.visible: containsMouse && !pressed && view.protectedMove
        ToolTip.delay: 650
        ToolTip.text: "Platine en façade ou en attente · déplacement protégé"
        property real destination: 0
        property bool canceled: false
        property string source: ""
        function moveTo(px) {
            destination = Math.max(0, Math.min(view.length - 1, view.origin + px / view.scaleX))
        }
        onPressed: e => {
            source = view.deck.wave
            canceled = !view.preview && !view.gridEditor && !view.studio.canSeek(view.channel)
            moveTo(e.x)
        }
        onPositionChanged: e => { if (pressed) moveTo(e.x) }
        onReleased: {
            if (canceled) return
            if (source !== view.deck.wave) {
                view.studio.info("Le titre a changé · déplacement annulé")
                return
            }
            view.jump(destination)
        }
        onWheel: e => {
            if (!pressed && !view.overview && !view.gridEditor && !view.preview && e.angleDelta.y)
                view.zoomRequested(Math.max(0, Math.min(1, e.x / Math.max(1, width))), e.angleDelta.y)
        }
    }
    TapHandler {
        enabled: !view.overview && !view.gridEditor && !view.preview && !pull.tracking
        acceptedButtons: Qt.MiddleButton
        onTapped: view.centerRequested()
    }
    Connections {
        target: view.studio
        function onResetGestures() { seek.canceled = true }
    }
    Rectangle {
        readonly property real frame: view.mainBand ? pull.clickFrame : seek.destination
        visible: view.mainBand ? pull.tracking && !view.dragging && !pull.guarded : seek.pressed && !seek.canceled
        x: Math.round((frame - view.origin) * view.scaleX)
        width: 2
        height: parent.height
        color: view.studio.accent
        Rectangle {
            x: Math.max(-parent.x, Math.min(-33, view.width - parent.x - width))
            width: label.implicitWidth + 12
            height: 20
            color: view.studio.accent
            radius: 2
            Tx {
                id: label
                mono: true
                color: view.studio.ink
                text: view.mainBand ? view.preciseTime(pull.clickFrame) : view.studio.clock(seek.destination / view.deck.rate, true)
                anchors.centerIn: parent
            }
        }
    }
}

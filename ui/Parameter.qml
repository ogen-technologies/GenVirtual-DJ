pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Control {
    id: control
    required property real value
    required property string title
    property Studio studio: null
    property string identity: ""
    property string display: Math.round(value * 100) + " %"
    property string disabledReason: ""
    property real low: 0
    property real high: 1
    property real home: 0.5
    property real step: (high - low) / 100
    property real zero: 0
    property bool vertical: false
    property bool relative: false
    property real edge: 5
    property real handleRadius: 0
    property color hue: palette.highlight
    readonly property real fraction: Math.min(1, Math.max(0, (value - low) / (high - low)))
    readonly property bool down: mouse.pressed && !mouse.aborted
    readonly property bool guarded: !!studio?.stageMode && !!studio.state.protected
    readonly property string preciseHint: (guarded ? " · glisser depuis le niveau actuel, clic avant la molette" : "")
        + (studio ? " · F2 ou clic droit pour saisir" : "")
    signal edit(real next)
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    opacity: enabled ? 1 : 0.54
    Accessible.role: Accessible.Slider
    Accessible.name: title
    Accessible.description: !enabled && disabledReason ? disabledReason : display + preciseHint
    Accessible.onIncreaseAction: set(value + step)
    Accessible.onDecreaseAction: set(value - step)
    Accessible.onPressAction: enterValue()
    ToolTip.visible: !editor.active && (down || hovered || visualFocus || (!enabled && disabledHover.hovered))
    ToolTip.delay: down ? 0 : 550
    ToolTip.text: !enabled && disabledReason ? disabledReason : title + "   " + display + (down ? "" : preciseHint)
    HoverHandler { id: disabledHover; enabled: !control.enabled }
    background: Rectangle {
        color: "transparent"
        border.width: control.visualFocus ? 2 : 0
        border.color: control.palette.highlight
        radius: 4
    }
    function set(n) {
        if (!enabled || !Number.isFinite(n)) return
        edit(Math.max(low, Math.min(high, n)))
    }
    function percent(n) {
        return String(Math.round((n - zero) * 10000) / 100).replace(".", ",")
    }
    function enterValue() {
        if (!studio || !enabled || mouse.pressed || editor.active) return
        forceActiveFocus(Qt.OtherFocusReason)
        editor.active = true
    }
    function abort() {
        if (mouse) mouse.aborted = true
        if (editor?.active && editor.dialog) editor.dialog.close()
    }
    // Un changement de source ou de fonction (vitesse / dosage FX)
    // ne doit pas transférer un geste en cours au nouveau paramètre.
    onIdentityChanged: abort()
    onDownChanged: if (studio) studio.observeGesture(control, down)
    onGuardedChanged: if (down) abort()
    onEnabledChanged: if (!enabled) abort()
    onVisibleChanged: if (!visible) abort()
    Connections {
        target: control.studio
        function onResetGestures() { mouse.aborted = true }
    }
    Keys.onPressed: event => {
        if (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) return
        const delta = event.modifiers & Qt.ShiftModifier ? step / 10 : step
        switch (event.key) {
        case Qt.Key_Right:
        case Qt.Key_Up: set(value + delta); break
        case Qt.Key_Left:
        case Qt.Key_Down: set(value - delta); break
        case Qt.Key_Home: set(low); break
        case Qt.Key_End: set(high); break
        case Qt.Key_Return:
        case Qt.Key_Enter:
            if (event.modifiers & Qt.ShiftModifier) return
            if (!event.isAutoRepeat) set(home)
            break
        case Qt.Key_F2:
        case Qt.Key_Menu:
            if (!studio) return
            if (!event.isAutoRepeat) enterValue()
            break
        case Qt.Key_Escape:
            if (!mouse.pressed || mouse.aborted) return
            mouse.aborted = true
            set(mouse.initial)
            break
        default: return
        }
        event.accepted = true
    }
    MouseArea {
        id: mouse
        anchors.fill: parent
        preventStealing: true
        cursorShape: control.relative || control.vertical ? Qt.SizeVerCursor : Qt.SizeHorCursor
        property real initial: 0
        property real origin: 0
        property real dragValue: 0
        property real last: 0
        property bool fine: false
        property bool anchored: false
        property bool aborted: false
        property bool handle: false
        property bool moved: false
        function coordinate(e) { return control.vertical || control.relative ? height - e.y : e.x }
        function adjust(e) {
            if (aborted) return
            const p = coordinate(e)
            if (control.guarded && !moved && Math.abs(p - origin) < 2) return
            moved = true
            const span = control.relative ? 135 : Math.max(1, (control.vertical ? height : width) - 2*control.edge)
            const nextFine = !!(e.modifiers & Qt.ShiftModifier)
            if (nextFine !== fine) {
                anchored = true
                fine = nextFine
                dragValue = last
                origin = p
            }
            const n = anchored
                ? dragValue + (p - origin) / span * (control.high - control.low) * (fine ? 0.1 : 1)
                : control.low + (p - control.edge) / span * (control.high - control.low)
            last = Math.max(control.low, Math.min(control.high, n))
            control.set(last)
        }
        onPressed: e => {
            control.forceActiveFocus(Qt.MouseFocusReason)
            aborted = false
            initial = control.value
            moved = false
            dragValue = initial
            last = initial
            origin = coordinate(e)
            fine = !!(e.modifiers & Qt.ShiftModifier)
            // Saisir le bord du curseur ne doit pas changer le niveau
            // avant le premier mouvement, surtout sur le master.
            const span = Math.max(1, (control.vertical ? height : width) - 2 * control.edge)
            const center = control.edge + span * control.fraction
            handle = control.relative || Math.abs(origin - center) <= control.handleRadius
            anchored = handle || fine || control.guarded
            if (!anchored) adjust(e)
        }
        onPositionChanged: e => { if (pressed) adjust(e) }
        onDoubleClicked: {
            aborted = true
            if (!control.guarded || handle) control.set(control.home)
        }
        onCanceled: aborted = true
        onWheel: e => {
            const n = Math.sign(e.angleDelta.y)
            if (!pressed && n && (!control.guarded || control.activeFocus))
                control.set(control.value + n * control.step * (e.modifiers & Qt.ShiftModifier ? 0.1 : 1))
            e.accepted = true
        }
    }
    TapHandler {
        enabled: !!control.studio
        acceptedButtons: Qt.RightButton
        onTapped: control.enterValue()
    }
    // Un seul éditeur instancié à la demande. Les commandes de précision
    // partent à la validation, jamais au fil de la frappe.
    Loader {
        id: editor
        active: false
        readonly property Sheet dialog: item as Sheet
        onLoaded: if (dialog) dialog.open()
        sourceComponent: Sheet {
            id: sheet
            studio: control.studio
            objectName: "parameterSheet"
            width: Math.min(388, parent.width - 30)
            property real previous: 0
            property string source: ""
            readonly property string raw: amount.text.trim().replace(",", ".").replace("−", "-")
            readonly property real number: Number(raw)
            readonly property real next: number / 100 + control.zero
            readonly property bool valid: /^[-+]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)$/.test(raw)
                && Number.isFinite(number) && next >= control.low - 1e-10 && next <= control.high + 1e-10
            readonly property bool stale: Math.abs(previous - control.value) > 0.000001 || source !== control.identity
            function apply() {
                if (!valid || stale || !control.enabled) return
                control.set(next)
                close()
            }
            onOpened: {
                source = control.identity
                previous = control.value
                amount.text = control.percent(previous)
                amount.forceActiveFocus()
                amount.selectAll()
            }
            onClosed: {
                if (control.visible && control.enabled) control.forceActiveFocus(Qt.TabFocusReason)
                Qt.callLater(() => { editor.active = false })
            }
            contentItem: ColumnLayout {
                spacing: 10
                Tx { text: control.title; Layout.fillWidth: true; size: 16; strong: true }
                Tx {
                    text: "Réglage actuel   " + control.display
                        + (control.display.includes("%") ? "" : "    ·    " + control.percent(control.value) + " %")
                    Layout.fillWidth: true
                    dim: true
                    size: 12
                }
                RowLayout {
                    Field {
                        id: amount
                        objectName: "parameterPercent"
                        Accessible.name: control.title + " en pourcentage"
                        inputMethodHints: Qt.ImhFormattedNumbersOnly
                        Layout.fillWidth: true
                        maximumLength: 16
                        onAccepted: sheet.apply()
                        Keys.onEscapePressed: sheet.close()
                    }
                    Tx { text: "%"; color: control.hue; strong: true }
                    Btn {
                        text: "Par défaut"
                        onClicked: {
                            amount.text = control.percent(control.home)
                            amount.forceActiveFocus()
                            amount.selectAll()
                        }
                    }
                }
                Tx {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: sheet.stale ? "Ce réglage a changé. Fermer puis rouvrir pour le modifier."
                        : "Valeur de " + control.percent(control.low) + " à " + control.percent(control.high) + " % · virgule ou point"
                    color: sheet.valid && !sheet.stale ? sheet.studio.muted : sheet.studio.amber
                    size: 12
                }
                RowLayout {
                    Item { Layout.fillWidth: true }
                    Btn { text: "Annuler"; onClicked: sheet.close() }
                    Btn {
                        text: "Appliquer"
                        objectName: "parameterApply"
                        enabled: sheet.valid && !sheet.stale
                        disabledReason: sheet.stale ? "Le réglage a changé" : "Saisir une valeur dans les limites"
                        filled: true
                        onClicked: sheet.apply()
                    }
                }
            }
        }
    }
}

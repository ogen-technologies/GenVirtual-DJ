import QtQuick
import QtQuick.Controls

AbstractButton {
    id: button
    property string symbol: ""
    property int iconSize: 17
    property string tip: ""
    property string disabledReason: ""
    readonly property string help: !enabled && disabledReason ? disabledReason : tip
    property bool active: false
    property bool keyboardClick: false
    property bool toggle: false
    property bool filled: false
    property bool flat: false
    property bool alert: false
    property color hue: palette.highlight
    property color foreground: filled ? palette.highlightedText
        : alert || active ? hue : flat ? palette.placeholderText : palette.buttonText
    property int size: 13
    property bool strong: filled || active
    // Espace est réservé au transport dans la console. Entrée active le
    // contrôle focalisé, y compris les boutons sans libellé visible.
    readonly property var host: Window.window
    Keys.onReleased: event => {
        if (event.key === Qt.Key_Space && host?.spaceOnButton) event.accepted = host.spaceOnButton(event, false)
    }
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space && host?.spaceOnButton) {
            event.accepted = host.spaceOnButton(event, true)
            return
        }
        if (event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter) return
        // Une combinaison comme Maj+Entrée est réservée à la console.
        if (!(event.modifiers & ~Qt.KeypadModifier) && !event.isAutoRepeat) {
            button.keyboardClick = true
            button.click()
            button.keyboardClick = false
        }
        event.accepted = true
    }
    implicitHeight: 32
    implicitWidth: Math.max(30, contents.implicitWidth + (text ? 20 : 10))
    padding: 0
    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    Accessible.name: tip || text
    Accessible.checkable: toggle
    Accessible.checked: toggle && active
    Accessible.description: !enabled && disabledReason ? disabledReason : toggle ? (active ? "Activé" : "Désactivé") : active ? "Actif" : ""
    HoverHandler { id: unavailable; enabled: !button.enabled && button.help.length > 0 }
    ToolTip.visible: (hovered || visualFocus || unavailable.hovered) && help !== "" && !pressed
    ToolTip.delay: 550
    ToolTip.text: help
    opacity: enabled ? 1 : 0.61
    contentItem: Item {
        id: contents
        implicitWidth: (button.symbol ? button.iconSize : 0) + caption.implicitWidth
                       + (button.symbol && button.text ? 6 : 0)
        implicitHeight: Math.max(button.iconSize, caption.implicitHeight)
        Row {
            anchors.centerIn: parent
            spacing: 6
            Glyph { anchors.verticalCenter: parent.verticalCenter; name: button.symbol; ink: button.foreground; width: button.iconSize; height: width }
            Tx {
                id: caption
                visible: button.text !== ""
                anchors.verticalCenter: parent.verticalCenter
                text: button.text
                color: button.foreground
                size: button.size
                strong: button.strong
                width: Math.min(implicitWidth, Math.max(0, contents.width - 6 - (button.symbol ? button.iconSize + 6 : 0)))
            }
        }
    }
    background: Rectangle {
        radius: 4
        color: button.filled ? (button.down ? Qt.darker(button.hue, 1.2) : button.hovered ? Qt.lighter(button.hue, 1.12) : button.hue)
             : button.down ? button.palette.mid
             : button.active || button.alert ? Qt.tint(button.palette.base, Qt.alpha(button.hue, button.hovered ? 0.26 : 0.14))
             : button.hovered ? button.palette.button : button.flat ? "transparent" : button.palette.button
        border.width: button.visualFocus ? 2 : 1
        border.color: button.visualFocus ? button.palette.highlight : button.filled ? "transparent"
                    : button.hovered ? button.palette.placeholderText : button.active || button.alert ? Qt.alpha(button.hue, 0.52) : "transparent"
    }
}

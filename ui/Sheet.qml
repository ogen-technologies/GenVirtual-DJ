import QtQuick
import QtQuick.Controls

Popup {
    id: sheet
    required property Studio studio
    parent: Overlay.overlay
    anchors.centerIn: parent
    modal: true
    focus: true
    padding: 18
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle {
        color: sheet.studio.panel
        radius: 5
        border.color: sheet.studio.border
    }
    Overlay.modal: Rectangle { color: "#99060b12" }
    // Les sous-types peuvent avoir leurs propres gestionnaires. Cette
    // connexion reste active aussi quand un second panneau recouvre le premier.
    Connections {
        target: sheet
        function onAboutToShow() { sheet.studio.release() }
        function onVisibleChanged() { sheet.studio.setModal(sheet.visible) }
    }
}

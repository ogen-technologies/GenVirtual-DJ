import QtQuick
import QtQuick.Controls

TextField {
    id: field
    implicitHeight: 32
    color: palette.text
    placeholderTextColor: palette.placeholderText
    selectedTextColor: palette.highlightedText
    selectionColor: palette.highlight
    leftPadding: 8
    rightPadding: 8
    font.pixelSize: 13
    selectByMouse: true
    background: Rectangle {
        color: field.palette.base
        border.color: field.activeFocus ? field.palette.highlight : field.palette.mid
        radius: 4
    }
}

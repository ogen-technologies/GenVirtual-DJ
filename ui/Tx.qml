import QtQuick

Text {
    property bool mono: false
    property bool dim: false
    property bool strong: false
    property int size: 13
    color: dim ? palette.placeholderText : palette.text
    font.family: mono ? "Ubuntu Mono" : "Ubuntu"
    font.pixelSize: size
    font.weight: strong ? Font.DemiBold : Font.Normal
    textFormat: Text.PlainText
    elide: Text.ElideRight
    verticalAlignment: Text.AlignVCenter
}

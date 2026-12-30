pragma ComponentBehavior: Bound
import QtQuick

// Delegate resizing to the compositor. It owns snapping, output scale and
// minimum dimensions. The eight distinct targets never overlap a popup.
Item {
    id: frame
    objectName: "windowFrame"
    required property Window host
    readonly property int edge: 5
    readonly property int corner: 10
    visible: host.visibility === Window.Windowed
    Rectangle {
        anchors.fill: parent
        color: "transparent"
        border.color: frame.host.active ? palette.mid : palette.dark
    }
    Repeater {
        model: [Qt.LeftEdge, Qt.TopEdge, Qt.RightEdge, Qt.BottomEdge,
                Qt.LeftEdge | Qt.TopEdge, Qt.RightEdge | Qt.TopEdge,
                Qt.LeftEdge | Qt.BottomEdge, Qt.RightEdge | Qt.BottomEdge]
        MouseArea {
            required property int modelData
            required property int index
            objectName: "resizeGrip" + index
            readonly property bool side: !!(modelData & (Qt.LeftEdge | Qt.RightEdge))
            readonly property bool end: !!(modelData & (Qt.TopEdge | Qt.BottomEdge))
            readonly property bool isRight: !!(modelData & Qt.RightEdge)
            readonly property bool isBottom: !!(modelData & Qt.BottomEdge)
            x: !side ? frame.corner : isRight ? frame.width - width : 0
            y: !end ? frame.corner : isBottom ? frame.height - height : 0
            width: !side ? frame.width - 2 * frame.corner : end ? frame.corner : frame.edge
            height: !end ? frame.height - 2 * frame.corner : side ? frame.corner : frame.edge
            cursorShape: !side ? Qt.SizeVerCursor : !end ? Qt.SizeHorCursor
                : isRight === isBottom ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
            acceptedButtons: Qt.LeftButton
            preventStealing: true
            onPressed: frame.host.startSystemResize(modelData)
        }
    }
}

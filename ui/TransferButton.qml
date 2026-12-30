import QtQuick
import QtQuick.Controls

// La position n'est jamais reconstruite à partir de l'horloge en millisecondes.
// Le contrôleur épingle la trame fractionnaire de la présentation au clic.
Item {
    id: action
    required property Studio studio
    required property int channel
    required property string buttonName
    property bool abbreviated: false
    readonly property var preview: studio.preview
    readonly property var destination: studio.state.decks[channel]
    readonly property string letter: studio.letter(channel)
    readonly property bool reposition: !!preview.reposition?.[channel]
    readonly property string label: reposition ? "Repositionner " + letter : "Charger ce point sur " + letter
    readonly property string issue: preview.loading ? "Chargement de la préécoute en cours"
        : !studio.prepared ? "Choisissez un titre à écouter"
        : preview.transferIssues?.[channel] ?? "Transfert indisponible"
    implicitWidth: button.implicitWidth
    implicitHeight: button.implicitHeight
    function token() {
        return JSON.stringify([studio.stopSequence, channel, preview.rowKey, preview.revision, preview.wave,
            destination.wave, reposition, studio.state.mode, studio.state.profile, studio.state.independent])
    }
    // Un contrôle Qt désactivé sort de la chaîne de tabulation. Son cadre
    // reste consultable au clavier et n'émet jamais d'ordre de transfert.
    objectName: buttonName + "Reason"
    activeFocusOnTab: !!issue
    Accessible.role: Accessible.StaticText
    Accessible.ignored: !issue
    Accessible.focusable: !!issue
    Accessible.name: label
    Accessible.description: issue
    ToolTip.visible: activeFocus && !!issue
    ToolTip.delay: 0
    ToolTip.text: letter + " · " + issue
    Keys.onPressed: event => {
        if (event.modifiers & ~Qt.KeypadModifier) return
        if (event.key === Qt.Key_Enter || event.key === Qt.Key_Return) {
            if (issue) studio.info(letter + " · " + issue)
            else button.forceActiveFocus(Qt.TabFocusReason)
            event.accepted = true
        }
    }
    Btn {
        id: button
        objectName: action.buttonName
        anchors.fill: parent
        property string pressedToken: ""
        text: action.abbreviated ? (action.reposition ? "Recaler " : "Point → ") + action.letter : action.label
        tip: action.label + " · point de préécoute à l’arrêt · conserver les PFL"
        disabledReason: action.issue
        enabled: !action.issue
        hue: action.studio.deckColor(action.channel)
        filled: enabled
        strong: true
        size: action.abbreviated ? 12 : 13
        foreground: enabled ? action.studio.ink : hue
        onPressed: pressedToken = action.token()
        onClicked: {
            if (action.issue) action.studio.info(action.issue)
            else if (pressedToken !== action.token()) action.studio.info("Le titre ou la sortie a changé · vérifiez le point")
            else action.studio.send("previewTransfer", action.channel)
        }
    }
    Rectangle {
        visible: action.activeFocus
        anchors.fill: parent
        radius: 4
        color: "transparent"
        border.width: 2
        border.color: action.studio.accent
    }
}

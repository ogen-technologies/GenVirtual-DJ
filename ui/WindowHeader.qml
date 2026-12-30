pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The title bar and performance toolbar share one row. Only the background
// participates in window gestures. An active button always owns its press.
Rectangle {
    id: bar
    objectName: "windowHeader"
    required property ApplicationWindow host
    required property Studio studio
    required property bool live
    required property bool menuOpen
    signal openMenu()
    signal restoreStage()
    signal toggleSize()

    readonly property var snapshot: studio.state
    readonly property bool full: host.visibility === Window.FullScreen
    readonly property bool maximized: host.visibility === Window.Maximized
    readonly property bool narrow: width < 1000
    readonly property bool modeNames: width >= 1100
    readonly property bool spacious: width >= 1340
    readonly property bool phonesLost: studio.phonesLost
    readonly property int audioWidth: width < 780 ? 99 : narrow ? 124
        : width < 1050 || (width >= 1100 && width < 1140) ? 136
        : width < 1240 ? 160 : !spacious ? 183 : width < 1510 ? 200 : 245
    readonly property string titleText: (snapshot.frozen ? "Figé · " : "") + (snapshot.setName || "")
    readonly property int control: narrow ? 32 : 36
    // Qt exposes styleHints as QObject in its QML type metadata.
    readonly property var hints: Qt.styleHints
    color: studio.bg
    implicitHeight: host.height < 575 ? 42 : host.height < 760 ? 46 : 52

    MouseArea {
        id: titleArea
        objectName: "titleDrag"
        anchors.fill: parent
        enabled: !bar.full
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        property point origin
        property bool handedOff: false
        onPressed: mouse => {
            if (mouse.button === Qt.RightButton) {
                handedOff = true
                bar.openMenu()
                return
            }
            origin = Qt.point(mouse.x, mouse.y)
            handedOff = false
        }
        onPositionChanged: mouse => {
            if (!pressed || handedOff) return
            if (Math.hypot(mouse.x - origin.x, mouse.y - origin.y) < bar.hints.startDragDistance) return
            handedOff = true
            bar.studio.release()
            bar.host.startSystemMove()
        }
        onDoubleClicked: mouse => { if (mouse.button === Qt.LeftButton) bar.toggleSize() }
    }

    RowLayout {
        id: row
        anchors.fill: parent
        anchors.leftMargin: bar.narrow ? 9 : 14
        anchors.rightMargin: bar.full ? 10 : 5
        spacing: bar.narrow ? 3 : bar.spacious ? 7 : 5

        Item {
            id: brand
            objectName: "brand"
            readonly property bool showName: bar.width >= 880
            implicitWidth: !showName ? 24 : bar.modeNames ? 155 : 135
            implicitHeight: signature.height + (caption.visible ? caption.implicitHeight : 0)
            Layout.rightMargin: bar.narrow ? 3 : bar.modeNames ? 12 : 7
            Accessible.role: Accessible.StaticText
            Accessible.name: bar.host.title
            Image {
                id: signature
                objectName: "brandArtwork"
                width: parent.width
                height: brand.showName ? Math.round(width * 106 / 575) : width
                source: brand.showName ? "qrc:/qt/qml/GenVirtual/resources/genvirtual-dj.svg"
                                       : "qrc:/qt/qml/GenVirtual/resources/genvirtual-dj-symbol.svg"
                // Les courbes et les petits espaces du lettrage restent nets à échelle fractionnaire.
                sourceSize.width: width * 2
                fillMode: Image.PreserveAspectFit
                Accessible.ignored: true
            }
            Tx {
                id: caption
                visible: brand.showName && !!bar.titleText && bar.height >= 46
                anchors.top: signature.bottom
                anchors.right: parent.right
                // Le nom commence à 129 unités du bord dans le SVG de 575 unités.
                width: parent.width - Math.round(parent.width * 129 / 575)
                text: bar.titleText
                color: bar.snapshot.frozen ? bar.studio.amber : bar.studio.muted
                size: 11
                Accessible.ignored: true
            }
            HoverHandler { id: brandHover }
            ToolTip.visible: brandHover.hovered && !!bar.titleText
            ToolTip.delay: 550
            ToolTip.text: bar.titleText
        }

        Rectangle {
            implicitHeight: 34
            implicitWidth: modes.width + 4
            radius: 5
            color: bar.studio.ruler
            border.color: bar.studio.grid
            Row {
                id: modes
                anchors.centerIn: parent
                spacing: 1
                Repeater {
                    model: ["Console", "Préparation", "Scène"]
                    Btn {
                        required property string modelData
                        required property int index
                        objectName: "mode" + index
                        text: bar.modeNames ? modelData : ""
                        tip: index === 2 ? active ? "Quitter la scène" : "Scène · F11 pour le plein écran" : modelData
                        symbol: bar.modeNames && bar.width < 1190 ? "" : ["mix", "grid", "stage"][index]
                        active: bar.studio.mode === index
                        toggle: true
                        flat: true
                        width: bar.modeNames ? implicitWidth : bar.narrow ? 33 : 41
                        height: 30
                        onClicked: if (index === 2 && active) bar.restoreStage(); else bar.studio.changeMode(index)
                    }
                }
            }
        }

        // Stable reserved widths keep Stop and the window controls in place
        // when a route, the PFL selection or a recording timer changes.
        Item {
            id: routes
            objectName: "routeStrip"
            Layout.fillWidth: true
            Layout.minimumWidth: 105
            Layout.preferredHeight: 34
            readonly property bool stack: width < 224
            Row {
                anchors.centerIn: parent
                spacing: routes.stack ? 4 : 8
                Repeater {
                    model: 2
                    Item {
                        id: bus
                        required property int index
                        readonly property string name: index ? "CASQUE" : "MASTER"
                        readonly property string value: bar.studio.route(index === 1)
                        readonly property bool muted: index ? !bar.snapshot.independent || !bar.snapshot.headphones
                                                           : !bar.snapshot.master
                        width: routes.stack ? 50 : 104
                        height: 32
                        Tx {
                            text: bus.name
                            x: routes.stack ? Math.round((bus.width - width) / 2) : 0
                            y: routes.stack ? 1 : Math.round((bus.height - height) / 2)
                            dim: true
                            size: routes.stack ? 10 : 11
                            strong: true
                        }
                        Tx {
                            objectName: bus.index ? "phoneRoute" : "masterRoute"
                            x: routes.stack ? 0 : 56
                            width: routes.stack ? bus.width : bus.width - 56
                            horizontalAlignment: routes.stack ? Text.AlignHCenter : Text.AlignLeft
                            fontSizeMode: Text.HorizontalFit
                            minimumPixelSize: 10
                            y: routes.stack ? 14 : Math.round((bus.height - height) / 2)
                            text: bus.value
                            color: bus.muted ? bar.studio.amber : text === "A" ? bar.studio.blue
                                : text === "B" ? bar.studio.amber : text === "—" ? bar.studio.muted : bar.studio.accent
                            size: 13
                            strong: true
                            Accessible.name: bus.name + " · " + (bus.index ? bar.studio.monitor : text)
                            HoverHandler { id: routeHover }
                            ToolTip.visible: routeHover.hovered
                            ToolTip.text: bus.index ? bar.studio.monitor : bar.snapshot.audioStatus
                        }
                    }
                }
            }
        }
        Btn {
            objectName: "quantize"
            symbol: "grid"
            text: bar.spacious ? "Quantifier" : ""
            tip: "Caler lecture, repères, sauts et boucles sur le temps de référence · les départs Temps et Mesure restent indépendants"
            Layout.preferredWidth: text ? implicitWidth : bar.control
            active: bar.snapshot.quantize
            toggle: true
            flat: true
            onClicked: bar.studio.send("quantize")
        }
        // Les deux cibles gardent ensemble la même largeur. L'écoute
        // explicite et l'ouverture de l'assistant sont des gestes distincts.
        Row {
            id: sound
            Layout.preferredWidth: bar.audioWidth
            Layout.preferredHeight: 34
            spacing: 2
            readonly property var target: bar.studio.defaultOutput
            readonly property bool direct: bar.studio.simulation && !!target && !target.muted
            readonly property bool pending: !!bar.studio.audio.busy
            readonly property bool scanning: !!bar.studio.audio.scanning
            readonly property int moreWidth: bar.narrow ? 29 : 34
            Btn {
                id: listen
                objectName: "listenDefault"
                visible: sound.direct
                implicitWidth: 100
                width: bar.audioWidth - sound.moreWidth - sound.spacing
                height: 34
                property string requestedId: ""
                property string revision: ""
                disabledReason: bar.studio.listenReason(bar.studio.defaultId)
                enabled: visible && !disabledReason
                text: sound.pending ? "Ouverture…" : sound.scanning ? "Recherche…" : "Écouter"
                tip: "Écouter le master à faible niveau sur la sortie Ubuntu « "
                    + (sound.target?.label || "") + " » · sans préécoute séparée"
                active: true
                Accessible.description: enabled ? "Simulation silencieuse · activer l’écoute stéréo" : disabledReason
                hue: bar.studio.accent
                contentItem: RowLayout {
                    spacing: 4
                    Glyph {
                        visible: listen.width >= 118
                        Layout.leftMargin: 7
                        name: "speaker"
                        ink: listen.hue
                        width: 18; height: 18
                    }
                    Column {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.leftMargin: listen.width >= 118 ? 0 : 3
                        Layout.rightMargin: 4
                        Tx {
                            width: parent.width
                            text: listen.text
                            size: bar.narrow ? 11 : 13
                            strong: true
                            color: listen.hue
                            horizontalAlignment: Text.AlignHCenter
                        }
                        Tx {
                            width: parent.width
                            text: sound.target?.label || ""
                            size: bar.narrow ? 10 : 11
                            elide: Text.ElideMiddle
                            horizontalAlignment: Text.AlignHCenter
                        }
                    }
                }
                onPressed: {
                    requestedId = bar.studio.defaultId
                    revision = bar.studio.routeToken()
                }
                onClicked: {
                    if (requestedId !== bar.studio.defaultId) bar.studio.info("La sortie Ubuntu a changé · cliquez à nouveau")
                    else bar.studio.listen(requestedId, revision)
                }
            }
            Btn {
                id: outputs
                objectName: "outputs"
                implicitWidth: 100
                width: sound.direct ? sound.moreWidth : bar.audioWidth
                height: 34
                text: sound.direct ? "" : bar.phonesLost ? "Façade active"
                    : bar.studio.quick ? (bar.narrow ? "Écoute" : "Écoute stéréo")
                    : bar.studio.physical ? (bar.snapshot.profile === "stereo" ? "Stéréo" : "Façade active")
                    : sound.pending ? "Connexion…" : sound.scanning ? "Recherche…"
                    : bar.studio.simulation ? "Sorties" : "Désarmé"
                readonly property string detail: sound.direct ? "" : bar.phonesLost ? "Casque coupé"
                    : bar.studio.quick ? bar.studio.activeOutput
                    : bar.studio.physical ? (bar.snapshot.profile === "desktop" ? "Bureau" :
                        bar.snapshot.profile === "stereo" ? "Mix seul" : bar.snapshot.profile === "komplete" ? "Komplete" : "4 sorties")
                    : !bar.studio.simulation ? "Configurer" : sound.target?.muted ? "Ubuntu muet"
                    : bar.studio.destinations.length ? "Choisir" : (bar.narrow ? "Muet" : "Simulation muette")
                tip: "Choisir la sortie et configurer le routage · " + bar.snapshot.audioStatus
                    + (bar.studio.simulation && !sound.direct ? " · " + bar.studio.listenReason(bar.studio.defaultId) : "")
                hue: sound.direct ? bar.studio.accent : bar.phonesLost ? bar.studio.danger
                    : bar.studio.physical ? bar.studio.green : bar.studio.amber
                foreground: hue
                active: sound.direct || bar.studio.physical
                contentItem: RowLayout {
                    spacing: 3
                    Glyph {
                        visible: !sound.direct && bar.audioWidth >= 124
                        Layout.leftMargin: 7
                        name: bar.phonesLost ? "warning" : bar.studio.physical ? "speaker" : "mute"
                        ink: outputs.hue
                        width: 18; height: 18
                    }
                    Column {
                        visible: !sound.direct
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.leftMargin: bar.audioWidth >= 124 ? 0 : 3
                        Tx {
                            width: parent.width
                            text: outputs.text
                            color: bar.phonesLost ? bar.studio.text : outputs.hue
                            size: bar.narrow ? 11 : 13
                            horizontalAlignment: Text.AlignHCenter
                            strong: true
                        }
                        Tx {
                            width: parent.width
                            text: outputs.detail
                            color: bar.phonesLost ? outputs.hue : bar.studio.text
                            size: bar.narrow ? 10 : 11
                            horizontalAlignment: Text.AlignHCenter
                            elide: Text.ElideMiddle
                        }
                    }
                    Glyph {
                        Layout.alignment: Qt.AlignCenter
                        Layout.rightMargin: sound.direct ? 0 : 4
                        name: "down"
                        ink: outputs.hue
                        width: sound.direct ? 17 : 13
                        height: width
                    }
                }
                onClicked: bar.studio.setup()
            }
        }
        Btn {
            objectName: "protect"
            symbol: "shield"
            text: bar.width >= 1510 ? "Protection" : ""
            Layout.preferredWidth: text ? implicitWidth : bar.control
            tip: active ? "Façade protégée · glisser l’onde corrige la vitesse. En Scène, glissez les faders ou cliquez avant la molette."
                : "Réactiver la protection contre les déplacements et chargements en façade"
            active: bar.snapshot.protected
            toggle: true
            onClicked: {
                if (active && bar.live)
                    bar.studio.question("Désactiver la protection ?", "Les platines en façade pourront être déplacées.", "Désactiver", () => bar.studio.send("protect"))
                else bar.studio.send("protect")
            }
        }
        Btn {
            objectName: "record"
            readonly property string duration: bar.studio.clock(bar.snapshot.captureSeconds || 0)
            text: active ? (bar.narrow ? "FIN" : duration) : "REC"
            symbol: active ? "stop" : "rec"
            iconSize: 15
            Layout.preferredWidth: bar.narrow ? 56 : 81
            tip: active ? "Terminer l’enregistrement · " + duration : "Enregistrer le master"
            hue: bar.studio.danger
            active: bar.snapshot.recording
            toggle: true
            foreground: bar.studio.danger
            strong: true
            onClicked: bar.studio.recording()
        }
        Btn {
            objectName: "stop"
            text: "Couper"
            symbol: "stop"
            iconSize: 15
            tip: "Arrêter les platines, la préécoute et les essais · Ctrl+Maj+Espace"
            hue: bar.studio.danger
            alert: true
            onClicked: bar.studio.stopAll()
        }
        Btn {
            id: more
            objectName: "options"
            symbol: bar.snapshot.frozen ? "lock" : "menu"
            active: bar.menuOpen || !!bar.snapshot.frozen
            Layout.preferredWidth: bar.control
            tip: "Menu · F10" + (bar.titleText ? " · " + bar.titleText : "")
            onClicked: bar.openMenu()
        }
        Rectangle {
            Layout.preferredWidth: 1
            Layout.preferredHeight: 22
            Layout.leftMargin: bar.narrow ? 1 : 5
            Layout.rightMargin: bar.narrow ? 1 : 4
            color: bar.studio.border
        }
        Row {
            visible: !bar.full
            component WindowButton: Btn {
                width: bar.narrow ? 32 : 38
                height: 32
                iconSize: 17
                flat: true
                foreground: hovered || visualFocus ? bar.studio.text : bar.studio.muted
            }
            WindowButton {
                objectName: "windowMinimize"
                symbol: "minimize"
                tip: "Réduire"
                onClicked: bar.host.showMinimized()
            }
            WindowButton {
                objectName: "windowMaximize"
                symbol: bar.maximized ? "restore" : "maximize"
                tip: bar.maximized ? "Restaurer la fenêtre" : "Agrandir"
                onClicked: bar.toggleSize()
            }
            WindowButton {
                objectName: "windowClose"
                symbol: "close"
                tip: "Fermer GenVirtual DJ · Alt+F4"
                alert: hovered || visualFocus
                hue: bar.studio.danger
                foreground: alert ? hue : bar.studio.muted
                onClicked: bar.host.close()
            }
        }
        Btn {
            objectName: "exitFullScreen"
            visible: bar.full
            symbol: "shrink"
            text: bar.narrow ? "F11" : "Quitter"
            tip: "Quitter le plein écran · F11 ou Échap"
            flat: true
            onClicked: bar.restoreStage()
        }
    }
    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: bar.studio.grid
    }
}

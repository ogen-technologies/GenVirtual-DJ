pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Accès identique aux commandes de platine même lorsque le jog ou la
// deuxième rangée de transport ne tiennent plus dans la console.
Sheet {
    id: tools
    objectName: "deckTools"
    property int channel: 0
    readonly property var deck: studio.state.decks[channel]
    readonly property string letter: studio.letter(channel)
    readonly property string other: studio.letter(1 - channel)
    readonly property color ink: studio.deckColor(channel)
    readonly property bool ready: deck.loaded && !deck.loading
    readonly property bool variable: !!deck.anchors?.length
    readonly property bool canCorrect: ready && !variable && studio.canEditDeck
    readonly property string reason: !deck.loaded ? "Charger un titre sur " + letter
        : deck.loading ? "Chargement en cours" : variable ? "Modifier les ancres dans Préparation"
        : !studio.canEditDeck ? "Set figé · créer un brouillon en Scène" : ""
    readonly property string wave: deck.wave
    readonly property string pending: studio.pending(channel, true)
    width: Math.min(625, parent.width - 30)
    height: Math.min(parent.height - 24, body.implicitHeight + 2 * padding)
    onWaveChanged: if (visible) close()
    function show(i) {
        channel = i
        studio.armed = i
        bpm.text = deck.bpm > 0 ? String(Math.round(deck.bpm * 1000) / 1000).replace(".", ",") : ""
        open()
    }
    function edit(command, frameOrBpm) {
        const previous = wave
        const send = () => {
            if (previous !== wave || !canCorrect) {
                studio.info("La platine a changé · correction annulée")
                return
            }
            studio.send(command, channel, frameOrBpm)
        }
        if (deck.playing || deck.lock || deck.loop)
            studio.question("Modifier la grille de " + letter + " ?",
                "Le verrou rythmique sera relâché et les boucles pourront changer.", "Modifier", send)
        else send()
    }
    contentItem: ScrollView {
        id: scroll
        contentWidth: availableWidth
        clip: true
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ColumnLayout {
            id: body
            width: scroll.availableWidth
            spacing: tools.parent?.height < 500 ? 8 : 10
            RowLayout {
                Tx { text: tools.letter; color: tools.ink; strong: true; size: 20 }
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: tools.deck.loaded ? tools.deck.title : "Platine vide"
                    HoverHandler { id: titleHover }
                    ToolTip.visible: titleHover.hovered && truncated
                    ToolTip.text: text
                    strong: true
                    size: 16
                }
                Btn {
                    text: tools.deck.loading ? "Annuler" : "Ouvrir"
                    symbol: tools.deck.loading ? "close" : "folder"
                    tip: tools.deck.loading ? "Annuler le chargement sur " + tools.letter : "Ouvrir un fichier sur " + tools.letter
                    enabled: tools.deck.loading || !tools.studio.blocked(tools.channel)
                    disabledReason: "Remplacement protégé en façade ou pendant une commande en attente"
                    onClicked: {
                        tools.close()
                        if (tools.deck.loading) tools.studio.send("cancel", tools.channel)
                        else tools.studio.files(tools.channel)
                    }
                }
                Btn { objectName: "closeTools"; symbol: "close"; flat: true; tip: "Fermer"; onClicked: tools.close() }
            }
            // Sur petit écran, retrouver un repère même sans miniature
            // dans la console. L'onde reprend les pics déjà chargés.
            Loader {
                active: tools.visible && tools.ready
                visible: active
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                sourceComponent: WaveBand {
                    studio: tools.studio
                    channel: tools.channel
                    overview: true
                    activeFocusOnTab: true
                }
            }
            RowLayout {
                enabled: tools.ready
                spacing: 18
                Jog {
                    studio: tools.studio
                    channel: tools.channel
                    scratch: tools.studio.scratch[tools.channel]
                    Layout.preferredHeight: 116
                    Layout.preferredWidth: 116
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 7
                    RowLayout {
                        Layout.fillWidth: true
                        uniformCellSizes: true
                        Repeater {
                            model: ["−4 t", "+4 t", "Slip", "Scratch"]
                            Btn {
                                required property int index
                                required property string modelData
                                Layout.fillWidth: true
                                text: modelData
                                tip: ["Reculer de quatre temps", "Avancer de quatre temps", "Reprendre la position virtuelle à la sortie du geste", "Utiliser le jog en mode scratch"][index]
                                disabledReason: tools.reason
                                toggle: index >= 2
                                active: index === 2 ? tools.deck.slip : index === 3 && tools.studio.scratch[tools.channel]
                                hue: tools.ink
                                onClicked: {
                                    if (index < 2) tools.studio.send("jump", tools.channel, index ? 4 : -4)
                                    else if (index === 2) tools.studio.send("slip", tools.channel)
                                    else tools.studio.toggleScratch(tools.channel)
                                }
                            }
                        }
                    }
                    RowLayout {
                        Btn {
                            objectName: "keyLock"
                            text: "Verrou tonal"
                            symbol: "lock"
                            tip: "Maintenir la tonalité quand la vitesse change"
                            hue: tools.ink
                            toggle: true
                            active: !!tools.deck.keyLock
                            enabled: active || !!tools.deck.keyReady
                            disabledReason: !tools.ready ? tools.reason : tools.deck.keyStatus || "Maintien de tonalité indisponible"
                            onClicked: tools.studio.send("keyLock", tools.channel)
                        }
                        Tx {
                            text: tools.deck.keyStatus || "Indisponible"
                            color: tools.deck.keyActive ? tools.studio.green : tools.deck.keyLock ? tools.studio.amber : tools.studio.text
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                        }
                    }
                    Tx {
                        Layout.fillWidth: true
                        text: tools.ready ? tools.studio.clock(tools.deck.pos / tools.deck.rate, true)
                            + " / " + tools.studio.clock(tools.deck.len / tools.deck.rate, true)
                            + "    ·    " + (tools.deck.key || "Tonalité inconnue")
                            + "    ·    Confiance " + Math.round((tools.deck.confidence || 0) * 100) + " %"
                            : tools.reason
                        dim: true
                        size: 12
                    }
                }
            }
            Rectangle { Layout.fillWidth: true; height: 1; color: tools.studio.border }
            RowLayout {
                Layout.fillWidth: true
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: "Caler " + tools.letter + " sur " + tools.other
                    strong: true
                }
                Repeater {
                    model: ["tempo", "phase", "lock"]
                    Btn {
                        required property string modelData
                        required property int index
                        objectName: "manual" + modelData
                        text: ["Tempo seul", "Phase seule", "Suivi"][index]
                        tip: ["Adopter uniquement le tempo de ", "Aligner les temps une fois sur ",
                            (active ? "Libérer le suivi de " : "Maintenir le tempo et les temps de ")][index] + tools.other
                        hue: tools.ink
                        toggle: modelData === "lock"
                        active: toggle && tools.deck.lock
                        enabled: active || !disabledReason
                        disabledReason: tools.deck.syncIssue || (tools.studio.state.reference === tools.channel
                            ? "Choisissez le drapeau de " + tools.other + " comme référence" : "")
                        onClicked: tools.studio.send(modelData, tools.channel)
                    }
                }
            }
            Tx {
                text: !tools.ready ? tools.reason : tools.variable ? "Grille variable · modifier les ancres dans la fiche de préparation."
                    : !tools.studio.canEditDeck ? "Set figé · passer en Scène pour modifier un brouillon."
                    : tools.studio.draftMode ? "En direct · la grille et les repères restent en brouillon."
                    : "Grille fixe · les corrections sont enregistrées dans la bibliothèque."
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: tools.studio.draftMode ? tools.studio.amber : tools.studio.muted
            }
            RowLayout {
                enabled: tools.canCorrect
                Tx { text: "Tempo"; strong: true }
                Field {
                    id: bpm
                    objectName: "deckBpm"
                    Accessible.name: "Tempo en BPM, entre 20 et 400"
                    Layout.preferredWidth: 86
                    maximumLength: 7
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    readonly property real tempo: Number(text.trim().replace(",", "."))
                    readonly property bool valid: /^\d{2,3}([.,]\d{1,3})?$/.test(text.trim()) && tempo >= 20 && tempo <= 400
                    onAccepted: if (submit.enabled) tools.edit("bpm", tempo)
                }
                Btn {
                    id: submit
                    text: "Appliquer"
                    tip: "Corriger le tempo de " + tools.letter
                    enabled: bpm.valid && Math.abs(bpm.tempo - tools.deck.bpm) >= 0.0005
                    disabledReason: tools.reason || (!bpm.valid ? "Saisir 20 à 400 BPM, trois décimales au plus" : "Le tempo est inchangé")
                    onClicked: tools.edit("bpm", bpm.tempo)
                }
                Item { Layout.fillWidth: true }
                Btn {
                    text: "Premier temps ici"
                    tip: "Fixer le premier temps à la position actuelle"
                    disabledReason: tools.reason
                    symbol: "flag"
                    onClicked: tools.edit("first", tools.deck.pos)
                }
            }
            Tx {
                visible: tools.canCorrect && !bpm.valid
                Layout.fillWidth: true
                text: "Saisir 20 à 400 BPM · jusqu’à trois décimales, avec virgule ou point"
                color: tools.studio.amber
                size: 12
            }
            Tx {
                Layout.fillWidth: true
                visible: !!tools.pending
                text: tools.pending
                color: tools.studio.amber
                wrapMode: Text.Wrap
                maximumLineCount: 6
            }
            Tx {
                Layout.fillWidth: true
                text: tools.studio.state.error ? tools.studio.state.notice : "Jog · Maj affine le geste. Flèches gauche et droite pour ajuster."
                visible: tools.studio.state.error || tools.ready
                wrapMode: Text.Wrap
                maximumLineCount: 2
                color: tools.studio.state.error ? tools.studio.danger : tools.studio.muted
                size: 12
            }
        }
    }
}

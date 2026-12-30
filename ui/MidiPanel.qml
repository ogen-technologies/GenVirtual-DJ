pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

Sheet {
    id: panel
    objectName: "midiPanel"
    width: Math.min(792, parent.width - 24)
    height: Math.min(560, parent.height - 20)
    padding: 14
    readonly property var setup: studio.state.midiSetup || ({})
    readonly property string sourceKey: JSON.stringify(setup.source || null)
    readonly property var source: JSON.parse(sourceKey)
    readonly property string portsKey: JSON.stringify(setup.ports || [])
    readonly property var ports: JSON.parse(portsKey)
    readonly property string configuredPort: setup.port || ""
    readonly property string commandsKey: JSON.stringify(setup.profile?.controls || [])
    readonly property var bindings: JSON.parse(commandsKey)
    readonly property var labels: ({
        play: "Lecture", cue: "CUE", pfl: "Casque", loop: "Boucle", slip: "Slip", hot: "Repère",
        jump: "Saut", tempo: "Tempo", phase: "Phase", lock: "Verrou rythmique", keyLock: "Verrou tonal",
        fx: "Effet", nudge: "Impulsion", reference: "Référence", previewPlay: "Écoute privée", previewStop: "Arrêt privé",
        stop: "Arrêt général", fader: "Fader", gain: "Gain", low: "Graves", mid: "Médiums", high: "Aigus",
        filter: "Filtre", speed: "Vitesse", wet: "Dose d’effet", cross: "Crossfader", blend: "Cue / Master",
        headphones: "Volume casque", master: "Master", previewGain: "Volume privé", scratch: "Scratch"
    })
    readonly property var codes: type.currentIndex === 0
        ? ["play","cue","pfl","loop","slip","hot","jump","tempo","phase","lock","keyLock","fx","nudge","reference","previewPlay","previewStop","stop"]
        : type.currentIndex === 1 ? ["fader","gain","low","mid","high","filter","speed","wet","cross","blend","headphones","master","previewGain"]
        : ["scratch","nudge"]
    readonly property string code: codes[choice.currentIndex] || ""
    readonly property bool option: ["hot","jump","fx","loop","nudge","scratch"].includes(code)
    readonly property bool global: isGlobal(code)
    readonly property bool light: type.currentIndex === 0 && ["play","cue","pfl","loop","slip","hot","lock","keyLock","fx","previewPlay"].includes(code)
    readonly property bool learning: !!setup.learning
    readonly property bool connected: !!setup.connected
    readonly property bool idle: !studio.state.recording && !studio.previewActive
        && !studio.state.decks.some(d => d.playing || d.loading || d.held || !!d.pending || !!d.pendingActions?.length)
    readonly property string idleHint: "Arrêtez les platines, la préécoute et la prise. Attendez la fin des effets."
    readonly property string address: port.editText.trim()
    readonly property bool validPort: address.length <= 16 && /^hw:[0-9]+,[0-9]+(,[0-9]+)?$/.test(address)
        && address.slice(3).split(",").every(n => Number(n) <= 255)
    readonly property string parameterHint: ({
        hot: "Numéro du repère · entier de 1 à 8",
        fx: "Numéro d’effet · 0 à 4",
        jump: "Saut en temps · de −4 096 à +4 096, sauf 0",
        loop: "Durée en temps · de 0,015625 à 256",
        nudge: type.currentIndex === 2 ? "Impulsion par cran · de 0,0001 à 0,5" : "Impulsion · de −0,5 à +0,5, sauf 0",
        scratch: "Trames par cran · de 1 à 4 096"
    })[code] || ""
    readonly property real parameterValue: Number(parameter.text.trim().replace(",", "."))
    readonly property bool validValue: !option || valueAllowed(parameterValue)
    readonly property string assignReason: !connected ? "Connectez un contrôleur MIDI."
        : !source ? "Actionnez une commande sur le contrôleur."
        : !code ? "Choisissez une action."
        : !validValue ? parameterHint : ""
    onOpened: {
        studio.send("midiSetup", 0, 1)
        entries.positionViewAtBeginning()
    }
    onClosed: studio.send("midiSetup")
    onConfiguredPortChanged: if (configuredPort && port && !port.activeFocus) port.editText = configuredPort
    onCodeChanged: {
        if (parameter) parameter.text = ({ hot:"1", jump:"4", fx:"1", loop:"4", nudge:"0,005", scratch:"96" })[code] || ""
        if (led) led.checked = false
    }
    onSourceChanged: if (source?.note && type) type.currentIndex = 0
    function isGlobal(command) {
        return ["cross","blend","headphones","master","previewGain","previewPlay","previewStop","stop"].includes(command)
    }
    function targetName(b) {
        return b.command.startsWith("preview") ? "Prépa" : isGlobal(b.command) ? "Global" : studio.letter(b.deck)
    }
    function commandName(b) {
        const name = labels[b.command] || b.command
        if (b.value == null) return name
        const n = b.value + (b.command === "hot" ? 1 : 0)
        return name + "   " + String(n).replace(".", ",")
    }
    function valueAllowed(value) {
        if (!parameter.text.trim() || !Number.isFinite(value)) return false
        if (code === "hot") return Number.isInteger(value) && value >= 1 && value <= 8
        if (code === "fx") return Number.isInteger(value) && value >= 0 && value <= 4
        if (code === "loop") return value >= 1 / 64 && value <= 256
        if (code === "jump") return value !== 0 && Math.abs(value) <= 4096
        if (code === "nudge") return type.currentIndex === 2 ? value >= 0.0001 && value <= 0.5
            : value !== 0 && Math.abs(value) <= 0.5
        return code === "scratch" && value >= 1 && value <= 4096
    }
    function assign() {
        const s = source
        if (!learning || assignReason || !s) return
        const value = parameterValue
        const conflicts = bindings.filter(b => b.number === s.number && b.channel === s.channel && (b.type === "note") === s.note
            || type.currentIndex === 1 && b.type === "cc" && b.command === code && b.deck === (global ? 0 : side.currentIndex))
        const conflict = conflicts.length > 0
        const target = JSON.stringify({ status:s.status, number:s.number, command:code, deck:global ? 0 : side.currentIndex,
            kind:["button","cc","jog"][type.currentIndex], led:light && led.checked,
            value:option ? (code === "hot" ? value - 1 : value) : null, replace:conflict })
        const submit = () => studio.send("midiAssign", 0, 0, target)
        if (conflict || code === "stop") {
            const replaced = conflicts.map(b => targetName(b) + " · " + commandName(b)).join(" » et « ")
            studio.question("Confirmer cette affectation ?",
                (conflict ? "Cette commande remplace « " + replaced + " »." : "")
                + (code === "stop" ? " Réservez une touche protégée à l’arrêt général." : ""), "Affecter", submit)
        } else submit()
    }
    function remove(index, binding, keyboard = false) {
        const version = setup.revision
        const submit = () => studio.send("midiRemove", 0, index, version)
        if (binding.command === "stop")
            studio.question("Retirer l’arrêt général MIDI ?", "Ctrl+Maj+Espace restera disponible au clavier.", "Retirer", submit)
        else if (keyboard)
            studio.question("Retirer cette affectation ?", targetName(binding) + "   ·   " + commandName(binding)
                + "   ·   Canal " + binding.channel + (binding.type === "note" ? "   ·   Note " : "   ·   CC ") + binding.number, "Retirer", submit)
        else submit()
    }
    FileDialog {
        id: load
        title: "Importer un profil MIDI"
        nameFilters: ["Profil MIDI (*.json)"]
        onAccepted: panel.studio.send("midiImport", 0, 0, selectedFile)
    }
    FileDialog {
        id: save
        title: "Exporter le profil MIDI"
        fileMode: FileDialog.SaveFile
        defaultSuffix: "json"
        nameFilters: ["Profil MIDI (*.json)"]
        onAccepted: panel.studio.send("midiExport", 0, 0, selectedFile)
    }
    contentItem: ColumnLayout {
        spacing: 6
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Glyph { name: "mix"; ink: panel.studio.accent; width: 20; height: 20 }
            Tx { text: "Contrôleur MIDI"; strong: true; size: 17 }
            Tx {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: panel.studio.state.midi || "Aucun port actif"
                color: panel.connected ? panel.studio.green : panel.setup.attached ? panel.studio.amber : panel.studio.muted
                HoverHandler { id: statusHover }
                ToolTip.visible: statusHover.hovered && truncated
                ToolTip.text: text
            }
            Btn { objectName: "closeMidi"; symbol: "close"; flat: true; tip: "Fermer le panneau MIDI et quitter l’apprentissage"; onClicked: panel.close() }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Tx { text: "Port ALSA"; strong: true; size: 12 }
            ComboBox {
                id: port
                objectName: "midiPort"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.preferredWidth: 150
                implicitHeight: 32
                model: panel.ports
                editable: true
                Accessible.name: "Port ALSA RawMIDI"
                onModelChanged: if (panel.setup.port) editText = panel.setup.port
                displayText: editText
                Tx {
                    z: 2
                    anchors.left: parent.left
                    anchors.leftMargin: 8
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.max(0, parent.width - 40)
                    visible: !port.editText && !port.activeFocus
                    dim: true
                    text: "Ex. hw:1,0"
                }
            }
            Btn { objectName: "midiDetect"; text: "Détecter"; tip: "Actualiser les ports MIDI disponibles"; onClicked: panel.studio.send("midiSetup", 0, 1) }
            Btn {
                objectName: "midiConnect"
                text: panel.connected ? "Reconnecter" : "Connecter"
                enabled: panel.validPort && panel.idle && !panel.learning
                filled: enabled && (!panel.connected || !!panel.setup.changed)
                disabledReason: panel.learning ? "Terminez l’apprentissage." : !panel.idle ? panel.idleHint : "Sélectionnez un port ou saisissez par exemple hw:1,0."
                onClicked: panel.studio.send("midiConnect", 0, 0, panel.address)
            }
            Btn {
                objectName: "midiDisconnect"
                visible: !!panel.setup.attached
                text: "Déconnecter"
                tip: "Déconnecter le contrôleur et relâcher les gestes MIDI"
                onClicked: panel.studio.send("midiDisconnect")
            }
        }
        Tx {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            maximumLineCount: 2
            wrapMode: Text.Wrap
            size: 12
            text: !panel.idle ? panel.idleHint
                : panel.address && !panel.validPort ? "Adresse invalide. Saisissez un port ALSA, par exemple hw:1,0."
                : panel.setup.changed ? "Profil modifié · reconnectez le port pour activer les affectations. Mémorisez-les pour le prochain démarrage."
                : panel.connected ? "Les curseurs prennent la main quand ils rejoignent la valeur affichée."
                : panel.ports.length ? "Choisissez le port de votre contrôleur puis cliquez sur Connecter."
                : "Aucun port détecté. Branchez le contrôleur puis relancez la détection ou saisissez son adresse."
            color: panel.setup.changed || (panel.address && !panel.validPort) ? panel.studio.amber : panel.studio.muted
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: panel.studio.border }
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Btn {
                objectName: "midiLearn"
                text: panel.learning ? "Annuler l’écoute" : "Apprendre"
                toggle: true
                active: panel.learning
                enabled: panel.learning || (panel.connected && panel.idle)
                disabledReason: panel.connected ? panel.idleHint : "Connectez un contrôleur pour apprendre une commande."
                tip: "Écouter un bouton, un curseur ou un jog du contrôleur"
                onClicked: panel.studio.send("midiLearn", 0, panel.learning ? 0 : 1)
            }
            Tx {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                color: panel.source ? panel.studio.accent : panel.studio.muted
                size: 12
                text: panel.source ? "Canal " + panel.source.channel + (panel.source.note ? "  ·  Note " : "  ·  CC ") + panel.source.number + "  ·  Choisissez la commande."
                    : panel.learning ? "Actionnez maintenant une commande du contrôleur."
                    : panel.connected ? "Associer une commande physique à une action, à l’arrêt." : "Le profil reste consultable et modifiable hors connexion."
            }
            Btn {
                objectName: "midiAssign"
                text: "Affecter"
                visible: panel.learning
                enabled: !panel.assignReason
                filled: enabled
                disabledReason: panel.assignReason
                onClicked: panel.assign()
            }
        }
        RowLayout {
            visible: panel.learning
            Layout.fillWidth: true
            spacing: 6
            ComboBox {
                id: type
                model: ["Bouton", "Curseur", "Jog"]
                Layout.preferredWidth: 114
                implicitHeight: 32
                enabled: !panel.source?.note
                Accessible.name: "Type de geste MIDI"
                Accessible.description: enabled ? "Bouton, curseur ou jog" : "Une note MIDI commande un bouton."
                onCurrentIndexChanged: if (choice) choice.currentIndex = 0
            }
            ComboBox {
                id: side
                model: ["A", "B"]
                visible: !panel.global
                Layout.preferredWidth: 68
                implicitHeight: 32
                Accessible.name: "Platine cible"
            }
            Tx { visible: panel.global; Layout.preferredWidth: 68; color: panel.studio.accent; text: "Global"; strong: true }
            ComboBox {
                id: choice
                model: panel.codes.map(c => panel.labels[c])
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                implicitHeight: 32
                Accessible.name: "Action à affecter"
            }
            Field {
                id: parameter
                visible: panel.option
                Layout.preferredWidth: 88
                Accessible.name: panel.parameterHint
                color: panel.validValue ? panel.studio.text : panel.studio.danger
                maximumLength: 14
                onAccepted: if (!panel.assignReason) panel.assign()
            }
            CheckBox {
                id: led
                visible: panel.light
                text: "LED"
                Accessible.name: "Activer le retour lumineux de cette commande"
            }
        }
        Tx {
            visible: panel.learning && panel.option
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            color: panel.validValue ? panel.studio.muted : panel.studio.amber
            text: panel.parameterHint
            size: 12
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Tx { text: "Affectations   " + panel.bindings.length; strong: true; size: 13 }
            Tx {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: entries.activeFocus ? "↑  ↓   Parcourir" + (entries.count > 1 ? "      Suppr   Retirer" : "") : ""
                dim: true
                size: 12
            }
            Tx {
                text: panel.setup.changed ? "Activation en attente" : panel.connected ? "Profil actif" : "Profil local"
                color: panel.setup.changed ? panel.studio.amber : panel.studio.muted
                size: 12
            }
        }
        ListView {
            id: entries
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 34
            clip: true
            model: panel.bindings
            activeFocusOnTab: count > 0
            Accessible.name: "Affectations MIDI"
            Accessible.description: "Utilisez les flèches pour parcourir les commandes. Suppr retire la commande après confirmation."
            keyNavigationEnabled: true
            Keys.onDeletePressed: event => {
                if (!event.isAutoRepeat && count > 1 && currentIndex >= 0)
                    panel.remove(currentIndex, panel.bindings[currentIndex], true)
            }
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            delegate: Rectangle {
                id: line
                required property int index
                required property var modelData
                readonly property string sourceName: (modelData.type === "note" ? "Note " : modelData.type === "jog" ? "Jog CC " : "CC ") + modelData.number
                readonly property string name: panel.commandName(modelData)
                readonly property string target: panel.targetName(modelData)
                width: Math.max(0, entries.width - 14)
                height: 36
                color: entries.activeFocus && index === entries.currentIndex ? panel.studio.selected
                    : index % 2 ? panel.studio.panel : panel.studio.well
                border.width: entries.activeFocus && index === entries.currentIndex ? 1 : 0
                border.color: panel.studio.accent
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 9
                    spacing: 8
                    Tx { text: "Canal " + line.modelData.channel; mono: true; Layout.preferredWidth: 74; dim: true; size: 12 }
                    Tx { text: line.sourceName; mono: true; Layout.preferredWidth: 88 }
                    Tx { text: line.target; color: panel.isGlobal(line.modelData.command) ? panel.studio.accent : panel.studio.deckColor(line.modelData.deck); strong: true; Layout.preferredWidth: 54 }
                    Tx { text: line.name; Layout.fillWidth: true; Layout.minimumWidth: 0 }
                    Tx { text: line.modelData.led ? "LED" : ""; color: panel.studio.green; size: 11; Layout.preferredWidth: 30 }
                    Btn {
                        id: removeButton
                        activeFocusOnTab: false
                        text: "Retirer"
                        flat: true
                        enabled: panel.bindings.length > 1
                        disabledReason: "Conservez au moins une commande dans le profil."
                        tip: "Retirer " + line.sourceName + " du canal " + line.modelData.channel + " · " + line.target + " · " + line.name
                        onActiveFocusChanged: if (activeFocus) {
                            entries.currentIndex = line.index
                            entries.positionViewAtIndex(line.index, ListView.Contain)
                        }
                        onClicked: panel.remove(line.index, line.modelData)
                    }
                }
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: panel.studio.border }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Btn {
                text: "Importer…"
                symbol: "folder"
                tip: "Importer un profil MIDI au format JSON"
                onClicked: {
                    if (panel.setup.changed)
                        panel.studio.question("Importer un profil ?", "Les affectations en attente seront remplacées.", "Choisir un profil", () => load.open())
                    else load.open()
                }
            }
            Btn { text: "Exporter…"; tip: "Créer un fichier JSON sans remplacer un profil existant"; onClicked: save.open() }
            Btn {
                text: "Profil initial"
                symbol: "undo"
                onClicked: panel.studio.question("Reprendre le profil initial ?", "Les modifications en attente seront remplacées.", "Reprendre", () => panel.studio.send("midiReset"))
            }
            Item { Layout.fillWidth: true }
            Btn {
                objectName: "midiSave"
                text: "Mémoriser"
                symbol: "save"
                tip: "Conserver ce profil pour le prochain démarrage"
                filled: enabled && !!panel.setup.changed
                enabled: !panel.studio.state.readOnly
                disabledReason: "Bibliothèque en lecture seule. Vous pouvez exporter un fichier JSON."
                onClicked: panel.studio.send("midiSave")
            }
        }
        Tx {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            size: 12
            text: panel.setup.warning || (panel.studio.state.error || panel.studio.state.notice?.startsWith("Profil MIDI") ? panel.studio.state.notice : "")
                || (panel.studio.state.readOnly ? "Lecture seule · export du profil disponible." : "Le profil mémorisé sera repris au prochain démarrage.")
            color: panel.setup.warning || panel.studio.state.error ? panel.studio.amber : panel.studio.muted
            HoverHandler { id: warningHover }
            ToolTip.visible: warningHover.hovered && truncated
            ToolTip.text: text
        }
    }
}

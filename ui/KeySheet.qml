pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import QtCore

Sheet {
    id: sheet
    width: Math.min(740, parent.width - 24)
    height: Math.min(438, parent.height - 20)
    padding: 14
    property int page: 0
    readonly property var labels: ["Lecture / pause", "Repère CUE (maintenir)", "Casque PFL", "SYNC · tempo et phase en lecture",
        "Boucle", "Diviser la boucle", "Doubler la boucle", "Début de boucle IN", "Fin de boucle OUT"]
    readonly property string layoutName: azerty ? "AZERTY" : "QWERTY"
    readonly property bool customized: mapping.some((key, index) => key !== defaults[index])
    readonly property var actions: ["play", "cue", "pfl", "tempo", "loop", "less", "more", "loopIn", "loopOut"]
    objectName: "keySheet"
    readonly property bool azerty: settings.azerty
    readonly property var defaults: [Qt.Key_Space, Qt.Key_C, Qt.Key_P, Qt.Key_Y, Qt.Key_L,
        azerty ? Qt.Key_J : Qt.Key_BracketLeft, azerty ? Qt.Key_K : Qt.Key_BracketRight, Qt.Key_I, Qt.Key_O]
    // Un profil par disposition. Conserver les choix hérités encore libres.
    // Les crochets AltGr de la disposition française deviennent J et K.
    readonly property var mapping: {
        const saved = (azerty ? settings.french : settings.english) ?? settings.bindings
        if (!Array.isArray(saved)) return defaults
        const result = actions.map((_, i) => {
            const key = Number(saved[i])
            if (!valid(key, i)) return 0
            return key
        })
        for (let i = 0; i < result.length; ++i) {
            if (result[i] && result.indexOf(result[i]) === i) continue
            let code = defaults[i]
            if (result.includes(code)) {
                code = Qt.Key_A
                while (result.includes(code) || !valid(code, i)) ++code
            }
            result[i] = code
        }
        return result
    }
    Component.onCompleted: {
        const profile = studio.state.keyboard
        if (!profile) return
        settings.azerty = profile.azerty
        settings.french = profile.french
        settings.english = profile.english
    }
    function persist() {
        studio.send("keyboardSave", 0, 0, JSON.stringify({
            azerty: settings.azerty, french: settings.french, english: settings.english
        }))
    }
    property int editing: -1
    property string problem: ""
    onOpened: {
        page = 0
        notes.contentItem.contentY = 0
    }
    onClosed: cancelEdit()
    onPageChanged: {
        cancelEdit()
        notes.contentItem.contentY = 0
    }
    function cancelEdit() {
        editing = -1
        problem = ""
    }
    function beginEdit(index) {
        editing = index
        problem = ""
    }
    function restore() {
        const name = layoutName
        studio.question("Réinitialiser le profil " + name + " ?",
            "Les neuf affectations de ce profil reprendront leurs valeurs initiales. L’autre disposition sera conservée.",
            "Réinitialiser", () => { if (layoutName === name) save(defaults.slice()) })
    }
    function reveal(item) {
        const top = item.mapToItem(body, 0, 0).y
        const pane = notes.contentItem as Flickable
        if (!pane) return
        if (top < pane.contentY) pane.contentY = Math.max(0, top - 4)
        else if (top + item.height > pane.contentY + notes.availableHeight)
            pane.contentY = Math.max(0, top + item.height - notes.availableHeight)
    }
    Settings {
        id: settings
        category: "Keyboard"
        property var bindings: null
        property bool azerty: Qt.locale().name.startsWith("fr")
        property var french: null
        property var english: null
    }
    function command(key) { return actions[mapping.indexOf(key)] || "" }
    function number(key, shiftedPad = false) {
        if (key >= Qt.Key_1 && key <= Qt.Key_8) return key - Qt.Key_0
        // Qt peut livrer le symbole produit par Maj au lieu du chiffre.
        if (!azerty) return shiftedPad ? [33, 64, 35, 36, 37, 94, 38, 42].indexOf(key) + 1 : 0
        if (key === 233) return 2
        if (key === 232) return 7
        return [38, 201, 34, 39, 40, 45, 200, 95].indexOf(key) + 1
    }
    function label(code) { return code === Qt.Key_Space ? "Espace" : String.fromCharCode(code) }
    function valid(key, index) {
        return Number.isInteger(key) && key >= 32 && key <= 126 && (key !== Qt.Key_Space || index === 0)
            && !number(key) && key !== Qt.Key_F && key !== Qt.Key_Q
            && (!azerty || (key !== Qt.Key_BracketLeft && key !== Qt.Key_BracketRight))
    }
    function save(bindings) {
        if (azerty) settings.french = bindings
        else settings.english = bindings
        persist()
        problem = ""
        editing = -1
    }
    function assign(key, modifiers) {
        if (modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier | Qt.GroupSwitchModifier)) {
            problem = "Choisir une touche sans Ctrl, Alt, AltGr ni Super."
            return
        }
        if (!valid(key, editing)) {
            problem = "Choisir une lettre ou un signe libre. F, Q et les touches des repères sont réservés."
            return
        }
        const used = mapping.indexOf(key)
        if (used >= 0 && used !== editing) {
            problem = label(key) + " est déjà affecté à « " + labels[used] + " ». Choisissez une autre touche."
            return
        }
        const next = mapping.slice()
        next[editing] = key
        save(next)
    }
    contentItem: ColumnLayout {
        spacing: 8
        Keys.onPressed: event => {
            if (sheet.page === 0 || event.modifiers) return
            const pane = notes.contentItem as Flickable
            if (!pane) return
            const end = Math.max(0, pane.contentHeight - pane.height)
            const increment = Math.max(33, pane.height - 33)
            let y = pane.contentY
            if (event.key === Qt.Key_PageUp) y -= increment
            else if (event.key === Qt.Key_PageDown) y += increment
            else if (event.key === Qt.Key_Up) y -= 33
            else if (event.key === Qt.Key_Down) y += 33
            else if (event.key === Qt.Key_Home) y = 0
            else if (event.key === Qt.Key_End) y = end
            else return
            pane.contentY = Math.max(0, Math.min(end, y))
            event.accepted = true
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Tx { text: sheet.page === 2 ? "À propos de GenVirtual DJ" : "Clavier et gestes"; strong: true; size: 17; Layout.fillWidth: true }
            Tx { text: "Disposition"; dim: true; size: 12; Layout.rightMargin: 4 }
            Repeater {
                model: ["AZERTY", "QWERTY"]
                Btn {
                    required property int index
                    required property string modelData
                    objectName: index === 0 ? "azerty" : "qwerty"
                    text: modelData
                    tip: "Activer les raccourcis du clavier " + text
                    toggle: true
                    active: sheet.azerty === (index === 0)
                    onClicked: {
                        sheet.cancelEdit()
                        settings.azerty = index === 0
                        sheet.persist()
                    }
                }
            }
            Btn { objectName: "closeKeys"; symbol: "close"; flat: true; tip: "Fermer les raccourcis"; onClicked: sheet.close() }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Btn {
                text: "Touches personnalisables"
                active: sheet.page === 0
                toggle: true
                onClicked: sheet.page = 0
            }
            Btn {
                objectName: "keyGuide"
                text: "Raccourcis fixes"
                active: sheet.page === 1
                toggle: true
                onClicked: sheet.page = 1
            }
            Btn {
                objectName: "licenseTab"
                text: "Licence"
                tip: "Afficher la version et la licence de GenVirtual DJ"
                active: sheet.page === 2
                toggle: true
                onClicked: {
                    sheet.page = 2
                    forceActiveFocus(Qt.TabFocusReason)
                }
            }
            Item { Layout.fillWidth: true }
            Tx { visible: sheet.page !== 0; text: "↑  ↓   Parcourir"; size: 12; dim: true }
            Btn {
                visible: sheet.page === 0
                text: "Réinitialiser"
                symbol: "undo"
                enabled: sheet.customized
                tip: "Rétablir les touches du profil " + sheet.layoutName
                disabledReason: "Les touches du profil " + sheet.layoutName + " sont déjà à leurs valeurs initiales."
                onClicked: sheet.restore()
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: sheet.studio.border }
        Tx {
            visible: sheet.page === 0
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.minimumHeight: 30
            text: sheet.problem || (sheet.editing >= 0
                ? "« " + sheet.labels[sheet.editing] + " »   ·   Appuyez sur une nouvelle touche. Échap annule la saisie."
                : "Choisissez une commande avec Tab puis Entrée ou cliquez sur sa touche. Le profil " + sheet.layoutName + " conserve vos choix.")
            wrapMode: Text.Wrap
            color: sheet.problem ? sheet.studio.amber : sheet.editing >= 0 ? sheet.studio.accent : sheet.studio.muted
        }
        ScrollView {
            id: notes
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 50
            clip: true
            contentWidth: availableWidth
            contentHeight: body.implicitHeight
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ColumnLayout {
                id: body
                width: Math.max(0, notes.availableWidth - 14)
                spacing: 6
                Tx {
                    objectName: "licenseNotice"
                    visible: sheet.page === 2
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredWidth: 1
                    wrapMode: Text.Wrap
                    elide: Text.ElideNone
                    color: sheet.studio.text
                    text: sheet.visible && sheet.page === 2 ? sheet.studio.bridge.license() : ""
                }
                GridLayout {
                    visible: sheet.page === 0
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: 12
                    rowSpacing: 5
                    Repeater {
                        model: sheet.labels
                        Rectangle {
                            id: binding
                            required property string modelData
                            required property int index
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            implicitHeight: 38
                            radius: 4
                            color: keyButton.active ? sheet.studio.selected : sheet.studio.well
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 10
                                anchors.rightMargin: 4
                                Tx {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: binding.modelData
                                    strong: keyButton.active
                                }
                                Btn {
                                    id: keyButton
                                    objectName: "bind" + sheet.actions[binding.index]
                                    text: active ? "Saisir…" : sheet.label(sheet.mapping[binding.index])
                                    tip: binding.modelData + " · " + (active ? "Appuyez sur une touche" : "Modifier la touche " + text)
                                    active: sheet.editing === binding.index
                                    toggle: true
                                    strong: true
                                    foreground: active ? sheet.studio.text : sheet.studio.accent
                                    Layout.preferredWidth: 90
                                    onClicked: {
                                        forceActiveFocus(Qt.TabFocusReason)
                                        sheet.beginEdit(binding.index)
                                    }
                                    onActiveFocusChanged: {
                                        if (activeFocus) sheet.reveal(binding)
                                        else if (active) sheet.cancelEdit()
                                    }
                                    Keys.onPressed: event => {
                                        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                            if (!active && !event.isAutoRepeat) sheet.beginEdit(binding.index)
                                            event.accepted = true
                                            return
                                        }
                                        if (!active || event.isAutoRepeat) return
                                        if (event.key === Qt.Key_Escape || event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) {
                                            sheet.cancelEdit()
                                            event.accepted = event.key === Qt.Key_Escape
                                            return
                                        }
                                        if (event.key === Qt.Key_Space && (event.modifiers & Qt.ControlModifier) && (event.modifiers & Qt.ShiftModifier)) {
                                            sheet.studio.stopAll()
                                            event.accepted = true
                                            return
                                        }
                                        if ([Qt.Key_Shift, Qt.Key_Control, Qt.Key_Alt, Qt.Key_Meta].includes(event.key)) return
                                        sheet.assign(event.key, event.modifiers)
                                        event.accepted = true
                                    }
                                }
                            }
                        }
                    }
                }
                ColumnLayout {
                    visible: sheet.page === 1
                    Layout.fillWidth: true
                    spacing: 3
                    Repeater {
                        model: [
                            [sheet.azerty ? "Alt+&  /  Alt+é" : "Alt+1  /  Alt+2", "Armer la platine A ou B"],
                            ["Glisser l’onde du haut", "Gauche pour avancer, droite pour reculer. Maj affine et Ctrl vise un temps. En façade protégée, le geste infléchit la vitesse."],
                            ["Maj+Espace  /  Maj+Entrée", "Partir sur le temps ou la mesure. Échap annule le départ affiché, même si le clavier pilote l’autre platine."],
                            [sheet.azerty ? "&  é  \"  ’  (  -  è  _" : "1  2  3  4  5  6  7  8", "Poser ou rappeler un repère, ou rappeler une boucle selon la banque"],
                            ["Ctrl+Maj+1 à 8", "Demander l’effacement d’un repère"],
                            ["Ctrl+F · Entrée", "Rechercher en gardant la scène. ↓ pour les résultats, Entrée charge. Échap revient à la liste puis au mix."],
                            ["Ctrl+P", "Préécouter la sélection ou arrêter la préparation"],
                            ["F  /  Q dans la liste", "Marquer comme favori ou ajouter à la file"],
                            ["Alt+↑  /  Alt+↓", "Déplacer dans une liste ordonnée sans filtre"],
                            ["Ctrl+Z  /  Ctrl+Maj+Z", "Annuler ou rétablir sur la fiche active ou la platine armée"],
                            ["Ctrl+O  /  Ctrl+S", "Ouvrir un titre ou enregistrer la fiche active ou le set"],
                            ["Maj + glisser · double-clic", "Ajuster finement ou réinitialiser un réglage"],
                            ["F2 ou clic droit", "Saisir le pourcentage d’un réglage, virgule ou point, puis Entrée"],
                            ["F6 · ← →", "Régler le crossfader. En Scène protégée, glisser pour ajuster ou cliquer avant d’utiliser la molette."],
                            ["Page ↑  /  Page ↓", "Zoomer ou dézoomer la forme d’onde principale sélectionnée"],
                            ["F1  /  F10", "Afficher cette aide ou ouvrir le menu"],
                            ["F11  /  Échap", "Ouvrir le plein écran ou revenir au mode précédent"],
                            ["Double-clic sur le logo", "Agrandir ou restaurer la fenêtre"],
                            ["Alt+F4", "Demander la fermeture de l’application"]
                        ]
                        Rectangle {
                            id: row
                            required property int index
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: Math.max(30, explanation.implicitHeight + 10)
                            color: index % 2 ? sheet.studio.panel : sheet.studio.well
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 9
                                anchors.rightMargin: 8
                                spacing: 8
                                Tx { text: row.modelData[0]; color: sheet.studio.accent; Layout.preferredWidth: 185; strong: true; size: 12 }
                                Tx { id: explanation; text: row.modelData[1]; Layout.fillWidth: true; Layout.minimumWidth: 0; size: 12; wrapMode: Text.Wrap }
                            }
                        }
                    }
                }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 38
            color: sheet.studio.well
            radius: 4
            RowLayout {
                anchors.fill: parent
                anchors.margins: 8
                spacing: 8
                Glyph { name: "stop"; ink: sheet.studio.danger; width: 16; height: 16 }
                Tx { text: "Ctrl+Maj+Espace"; strong: true; color: sheet.studio.danger }
                Tx {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: "Arrêt général · platines A et B, préécoute et essais, même pendant la saisie."
                    wrapMode: Text.Wrap
                    size: 12
                }
            }
        }
    }
}

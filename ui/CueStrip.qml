pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Espace fixe partagé par la recherche, le retour casque et le départ.
// Les touches de rappel du départ restent en place à droite pendant la saisie.
Rectangle {
    id: rail
    required property Studio studio
    required property Library catalogue
    required property bool editing
    readonly property Item searchResult: search.resultItem
    readonly property var decks: studio.state.decks
    readonly property bool incident: studio.phonesLost || studio.state.mode === "disarmed" && !studio.audio.opening
    readonly property bool pending: studio.launchCount > 0
    readonly property int target: studio.launchTarget
    readonly property bool preview: !incident && !pending && (studio.previewActive || studio.prepared && studio.pinPreview)
    readonly property bool pair: decks[0].loaded && decks[1].loaded
    readonly property bool both: pair && decks[0].playing && decks[1].playing
    readonly property int waiting: pair && decks[0].playing !== decks[1].playing ? (decks[0].playing ? 1 : 0) : -1
    readonly property bool slim: width < 910
    readonly property bool wide: width >= 1170
    readonly property color ink: incident ? studio.danger : target >= 0 ? studio.deckColor(target)
        : !preview && !studio.stageSearching && waiting >= 0 ? studio.deckColor(waiting) : studio.accent
    readonly property string notice: incident ? studio.phonesLost ? "Casque coupé, façade maintenue" : "Sorties désarmées"
        : pending ? target >= 0 ? "Départ de " + studio.letter(target) + " en attente" : "Deux départs en attente"
        : preview ? studio.preview.loading ? "Chargement en préécoute" : studio.preview.title || "" : ""
    function findTitle() { search.findTitle() }
    function listen() { search.listen() }
    onNoticeChanged: if (visible && notice && Window.window?.active)
        Accessible.announce(notice, incident ? Accessible.Assertive : Accessible.Polite)
    color: Qt.tint(studio.panel, Qt.alpha(ink, incident ? 0.095 : 0.044))
    Accessible.role: Accessible.Grouping
    Accessible.name: "Prochaine action"
    Rectangle { width: 3; height: parent.height; color: rail.ink }
    component Caption: Tx {
        size: rail.slim ? 12 : 14
        color: rail.ink
        strong: true
    }
    component Detail: Tx {
        size: rail.slim ? 12 : 13
        dim: true
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        HoverHandler { id: hover }
        ToolTip.visible: hover.hovered && truncated
        ToolTip.text: text
    }
    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: rail.slim ? 8 : 13
        anchors.rightMargin: rail.slim ? 4 : 9
        spacing: rail.slim ? 5 : 12
        // Isoler la taille intrinsèque des contrôles adaptatifs de la largeur
        // réservée aux annulations. La géométrie se propage dans un seul sens.
        Item {
            visible: rail.studio.stageSearching
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.fillHeight: true
            StageSearch {
                id: search
                anchors.fill: parent
                studio: rail.studio
                catalogue: rail.catalogue
            }
        }
        RowLayout {
            visible: !rail.studio.stageSearching && rail.incident
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: 9
            Glyph { name: "warning"; ink: rail.ink; width: 18; height: width }
            Caption { text: rail.studio.phonesLost ? "Casque coupé" : "Sorties désarmées" }
            Detail {
                text: rail.studio.phonesLost ? "Façade maintenue · vérifiez le retour avant de reconnecter"
                    : rail.studio.state.notice || rail.studio.state.audioStatus
            }
            Btn {
                objectName: "checkRoutes"
                text: rail.slim ? "Sorties" : "Vérifier les sorties"
                tip: "Examiner les sorties avant de reconnecter"
                active: true
                hue: rail.ink
                Layout.preferredHeight: 32
                onClicked: rail.studio.setup()
            }
        }
        RowLayout {
            id: departure
            objectName: "launchIntent"
            visible: !rail.studio.stageSearching && !rail.incident && rail.pending
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: rail.slim ? 9 : 18
            readonly property int index: rail.target >= 0 ? rail.target : 0
            readonly property var pending: rail.studio.departure(index)
            readonly property string beats: pending ? rail.studio.launchBeats(index) : ""
            readonly property var ref: pending ? rail.decks[pending.reference] : null
            readonly property string targetBar: {
                if (pending?.launch !== "bar" || !ref?.barApproved) return ""
                const beat = rail.studio.beatAt(ref, pending.referenceFrame)
                return Number.isFinite(beat) && beat >= 0 ? "M " + (Math.round(beat / 4) + 1) : ""
            }
            Caption { text: rail.target < 0 ? "Deux départs" : "Départ de " + rail.studio.letter(departure.index) }
            Tx {
                objectName: "launchCountdown"
                visible: rail.target >= 0
                text: rail.studio.countdown(departure.index) || "En attente"
                mono: true
                strong: true
                size: rail.slim ? 17 : 22
                Layout.preferredWidth: rail.slim ? 80 : 109
                minimumPixelSize: 12
                fontSizeMode: Text.HorizontalFit
            }
            Tx {
                objectName: "launchBeats"
                visible: !!departure.beats && rail.target >= 0
                text: departure.beats
                color: rail.ink
                mono: true
                strong: true
                size: rail.slim ? 12 : 15
            }
            Detail {
                text: rail.target < 0 ? "Choisissez la platine à annuler" : !departure.pending ? "" :
                    [(departure.pending.launch === "bar" ? "Mesure" : "Temps") + " sur " + rail.studio.letter(departure.pending.reference),
                        departure.targetBar, departure.ref ? Number((departure.ref.bpm * departure.ref.speed).toFixed(2)) + " BPM" : ""]
                        .filter(Boolean).join("   ·   ")
            }
            Tx {
                visible: !rail.slim && rail.target >= 0
                text: "Entrée à " + rail.studio.pointTime(rail.decks[departure.index])
                mono: true
                size: 13
            }
        }
        Repeater {
            model: 2
            Btn {
                required property int index
                readonly property string letter: rail.studio.letter(index)
                readonly property bool escapeKey: rail.studio.launchCount === 1 && !rail.studio.stageSearching
                    && !rail.studio.modalCount && !rail.editing && !rail.studio.gestureActive()
                property string requested: ""
                objectName: "cancelLaunch" + letter
                visible: !!rail.studio.launchMode(index)
                text: "Annuler " + letter + (escapeKey && !rail.slim ? " · Échap" : "")
                tip: "Annuler le départ de " + letter + (escapeKey ? " · Échap" : "")
                hue: rail.studio.deckColor(index)
                filled: true
                size: rail.slim ? 12 : 13
                Layout.preferredHeight: 32
                Layout.preferredWidth: rail.slim ? 86 : 148
                onPressed: requested = rail.studio.departure(index)?.seq ?? ""
                onClicked: rail.studio.cancelDeparture(index, requested)
            }
        }
        Item {
            visible: !rail.studio.stageSearching && rail.preview
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.fillHeight: true
            PreviewStrip {
                anchors.fill: parent
                studio: rail.studio
            }
        }
        RowLayout {
            id: advice
            visible: !rail.studio.stageSearching && !rail.incident && !rail.preview && !rail.pending
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: rail.slim ? 9 : 15
            readonly property int target: rail.waiting >= 0 ? rail.waiting : rail.studio.armed
            readonly property var follower: rail.decks[target]
            readonly property var source: rail.decks[1 - target]
            readonly property bool canLaunch: rail.waiting >= 0 && !follower.beatIssue
            readonly property bool canBar: canLaunch && !follower.barIssue
            readonly property bool choose: !!rail.catalogue.selection && !rail.studio.stageMode
            readonly property bool loaded: rail.decks[0].loaded || rail.decks[1].loaded
            readonly property string title: rail.both ? "A + B" : rail.waiting >= 0 ? rail.studio.letter(target) + " en pause"
                : choose ? "Sélection" : !loaded ? "Premier mix" : "Prêt au départ"
            readonly property string detail: {
                if (rail.both) return rail.studio.alignment(1)
                if (rail.waiting >= 0) {
                    if (!canLaunch) return follower.beatIssue || "Vérifiez les deux grilles"
                    return rail.studio.planTempo(target) + (rail.slim ? "" : " au départ sur " + rail.studio.letter(1 - target))
                }
                if (choose) {
                    const t = rail.catalogue.selection
                    return [t.title, rail.studio.version(t), t.bpm > 0 ? t.bpm + " BPM" : "", t.key].filter(Boolean).join("   ·   ")
                }
                if (!loaded) return rail.slim ? "Choisissez deux titres ou les exercices"
                    : "Déposez un titre sur chaque platine ou chargez les deux exercices fournis."
                if (!rail.pair) return "Cherchez un titre pour " + (rail.decks[0].loaded ? "B" : "A") + " sans interrompre le mix"
                return "Clavier sur " + rail.studio.letter(target) + "   ·   " + rail.studio.shortcut("play") + " pour lancer la lecture"
            }
            Caption { text: advice.title }
            Tx {
                visible: rail.waiting >= 0 && (!rail.slim || advice.canLaunch)
                text: (rail.slim ? "" : "Entrée  ") + rail.studio.pointTime(advice.follower)
                mono: true
                size: rail.slim ? 13 : 15
                strong: true
            }
            Detail {
                objectName: "transitionInfo"
                text: advice.detail
                color: rail.both ? rail.studio.text : rail.studio.muted
                size: rail.slim ? 12 : 14
            }
            Tx {
                visible: rail.both && rail.wide
                dim: true
                text: rail.studio.letter(rail.studio.state.reference) + " en référence"
            }
            Btn {
                objectName: "reviewFirstBeat"
                visible: advice.canLaunch && !advice.canBar || rail.both && (!rail.decks[0].barApproved || !rail.decks[1].barApproved)
                readonly property int channel: rail.both ? rail.decks[0].barApproved ? 1 : 0 : 1 - advice.target
                text: "Grille " + rail.studio.letter(channel)
                tip: "Vérifier la grille et choisir « Premier temps ici » sur " + rail.studio.letter(channel)
                Layout.preferredHeight: 32
                onClicked: rail.studio.tools(channel)
            }
            Btn {
                objectName: "planDeparture"
                visible: advice.canLaunch
                readonly property bool armed: advice.target === rail.studio.armed
                readonly property string shortcut: advice.canBar ? "Maj+Entrée" : "Maj+Espace"
                property string requested: ""
                function token() {
                    return JSON.stringify([rail.studio.stopSequence, advice.target, advice.canBar,
                        advice.follower.wave, advice.source.wave, advice.follower.pos])
                }
                text: (advice.canBar ? "Mesure " : "Temps ") + rail.studio.letter(advice.target)
                    + (armed && !rail.slim ? " · " + shortcut : "")
                tip: "Lancer " + rail.studio.letter(advice.target) + " au tempo de " + rail.studio.letter(1 - advice.target)
                    + (armed ? " · " + shortcut : "")
                filled: true
                hue: rail.ink
                Layout.preferredHeight: 32
                onPressed: requested = token()
                onClicked: {
                    if (advice.canLaunch && requested === token())
                        rail.studio.launch(advice.target, advice.canBar ? "bar" : "beat")
                    else rail.studio.info("Le point ou la cible a changé · vérifiez le départ")
                }
            }
            Btn {
                objectName: "stripExercises"
                visible: !advice.loaded && !advice.choose
                enabled: !rail.studio.demoReason
                disabledReason: rail.studio.demoReason
                text: "Exercices"
                tip: "Charger les deux rythmes d’exercice à l’arrêt"
                Layout.preferredHeight: 32
                onClicked: rail.studio.exercises()
            }
            Btn {
                objectName: "stripSearch"
                visible: !advice.canLaunch && (!rail.both || rail.wide)
                symbol: "search"
                text: rail.slim ? "Ctrl+F" : "Rechercher · Ctrl+F"
                Layout.preferredHeight: 32
                tip: "Rechercher dans la bibliothèque · Ctrl+F"
                onClicked: rail.studio.search()
            }
        }
    }
}

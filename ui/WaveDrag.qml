import QtQuick
import QtQuick.Controls

// Une prise des grandes bandes capture la piste et son échelle. Seule
// la validation finale produit une recherche en pause.
MouseArea {
    id: pull
    // L’hôte fournit l’échelle et les coordonnées de la bande. Le type
    // concret instancie ce composant, le nommer ici créerait un cycle QML.
    required property var band
    readonly property bool settling: settle.running && source === band.deck.wave
    Timer { id: settle; interval: 100 }
    Connections {
        target: pull.band
        enabled: pull.settling
        function onHeadChanged() {
            if (Math.abs(pull.band.head - pull.positionFrame) < 1 || pull.band.deck.playing)
                settle.stop()
        }
    }
    anchors.fill: parent
    enabled: band.mainBand && band.loaded
    hoverEnabled: enabled
    preventStealing: true
    readonly property bool pending: enabled && band.studio.state.protected && band.studio.busy(band.channel)
    readonly property string unavailable: !enabled ? ""
        : band.studio.state.mode === "disarmed" ? "Sorties désarmées · ouvrez Sorties ou revenez en simulation"
        : band.studio.audio.opening ? "Attendez la fin de l’ouverture audio"
        : band.deck.loading ? "Chargement en cours"
        : band.deck.held ? "Relâchez le CUE avant de déplacer le titre"
        : pending ? "Commande en attente · déplacement protégé"
        : band.protectedMove && !band.deck.playing ? "Platine encore en façade · déplacement protégé" : ""
    readonly property string help: unavailable || (band.protectedMove
        ? "Façade protégée · glissez pour corriger la vitesse. Pour déplacer librement, mettez en pause ou désactivez le bouclier."
        : "Glissez vers la gauche pour avancer, à droite pour reculer. Cliquez pour rejoindre un point. Ctrl pour viser un temps.")
        + "\nMaj pour affiner · Échap pour annuler"
    cursorShape: unavailable ? Qt.ForbiddenCursor : tracking ? Qt.ClosedHandCursor : Qt.OpenHandCursor
    ToolTip.visible: containsMouse && !pressed && !band.studio.modalCount
    ToolTip.delay: 750
    ToolTip.text: help

    property bool tracking: false
    property string action: ""
    property string source: ""
    property bool wasPlaying: false
    property bool protectedAtPress: false
    property bool guarded: false
    property bool shifted: false
    property bool snapped: false
    property real pivot: 0.5
    property real sourceSpan: 1
    property real sourceWidth: 1
    property real pressX: 0
    property real lastX: 0
    property real pressFrame: 0
    property real clickFrame: 0
    property real positionFrame: 0
    property real accumulated: 0
    property real correction: 0
    property bool dirty: false
    property int idleTicks: 0

    function bound(frame) {
        return Math.max(0, Math.min(band.length - 1, frame))
    }
    // Réutiliser la graduation de la bande. Le mouvement
    // brut reste continu quand Ctrl est enfoncé ou relâché en cours de geste.
    function position(raw, snap) {
        const frame = bound(raw)
        snapped = false
        if (!snap) return frame
        const nearest = band.nearestBeat(frame)
        if (!Number.isFinite(nearest)) return frame
        snapped = true
        return nearest
    }
    function cancel(message = "") {
        if (!tracking) return
        tracking = false
        pulse.stop()
        const held = band.studio.pointerJogs[band.channel]
        if (held && held === action) band.studio.releaseJog(band.channel, true)
        action = ""
        dirty = false
        if (message) band.studio.info(message)
    }
    // L'intention est figée à la prise. Une piste qui passe en façade
    // ne transforme jamais une recherche en calage ou l'inverse.
    function valid() {
        if (!tracking) return false
        const desk = band.studio
        const d = desk.state.decks[band.channel]
        if (!enabled || !visible || !band.activeFocus) cancel()
        else if (!d.loaded || d.loading || d.wave !== source)
            cancel("Le titre a changé · déplacement annulé")
        else if (desk.state.protected !== protectedAtPress || desk.blocked(band.channel) !== guarded
                 || (protectedAtPress && desk.busy(band.channel)))
            cancel("Protection ou routage modifié · déplacement annulé")
        else if (d.playing !== wasPlaying || d.held || desk.state.mode === "disarmed" || desk.audio.opening)
            cancel("Transport modifié · déplacement annulé")
        return tracking
    }
    // Envoyer immédiatement le premier mouvement, puis au plus une
    // commande par battement de l'animation Qt. En scratch, maintenir
    // la prise immobile avant l'expiration de sécurité du moteur (100 ms).
    function transmit() {
        if (!valid()) return
        if (!dirty && (action !== "scratch" || ++idleTicks < 3)) return
        idleTicks = 0
        dirty = false
        const desk = band.studio
        if (action === "nudge" && correction === 0) {
            if (desk.pointerJogs[band.channel] === action) desk.releaseJog(band.channel, true)
            return
        }
        desk.pointerJogs[band.channel] = action
        desk.send(action, band.channel, action === "nudge" ? correction : positionFrame, "pointer")
    }
    Timer {
        id: pulse
        interval: 16
        repeat: true
        onTriggered: pull.transmit()
    }
    function updatePosition(e) {
        if (!valid()) return
        shifted = !!(e.modifiers & Qt.ShiftModifier)
        // Le changement de sensibilité ne s'applique qu'au nouveau
        // segment. Le seuil distingue un clic sans perdre les premiers px.
        const dx = (lastX - e.x) * (shifted ? 0.1 : 1)
        accumulated += dx
        lastX = e.x
        const start = !action
        const snap = !!(e.modifiers & Qt.ControlModifier)
        if (start && Math.abs(e.x - pressX) < 4) {
            clickFrame = position(pressFrame + (e.x / sourceWidth - pivot) * sourceSpan, snap)
            return
        }
        if (guarded) {
            // Un cinquième de la largeur donne ±12 %. Le tempo nominal
            // et la position continuent de venir du moteur. Conserver
            // l'origine même au-delà de la butée pour un retour à zéro.
            const next = Math.max(-0.12, Math.min(0.12, accumulated * 0.6 / sourceWidth))
            if (!start && next === correction) return
            correction = next
        } else {
            const next = position(pressFrame + accumulated * sourceSpan / sourceWidth, snap)
            if (!start && next === positionFrame) return
            positionFrame = next
        }
        if (start) action = guarded ? "nudge" : wasPlaying ? "scratch" : "seek"
        if (action === "seek") return
        dirty = true
        if (start) {
            transmit()
            if (tracking) pulse.start()
        }
    }
    onPressed: e => {
        band.forceActiveFocus(Qt.MouseFocusReason)
        const desk = band.studio
        desk.armed = band.channel
        if (unavailable) { desk.info(unavailable); return }
        if (desk.pointerJogs[band.channel]) { desk.info("Relâchez le jog avant de saisir l’onde"); return }
        source = band.deck.wave
        wasPlaying = band.deck.playing
        protectedAtPress = desk.state.protected
        guarded = band.protectedMove
        pivot = band.playhead
        sourceSpan = band.span
        sourceWidth = Math.max(1, width)
        pressFrame = band.target
        settle.stop()
        positionFrame = pressFrame
        pressX = lastX = e.x
        accumulated = correction = 0
        tracking = true
        updatePosition(e)
    }
    onPositionChanged: e => { if (tracking) updatePosition(e) }
    onReleased: e => {
        if (!tracking) return
        updatePosition(e)
        if (!tracking) return
        const frame = action ? positionFrame : clickFrame
        const click = !action
        cancel()
        if (guarded) {
            if (click) band.studio.info("Façade protégée · glissez pour caler la vitesse sans saut")
            return
        }
        if (click && (e.x < 0 || e.x >= width || e.y < 0 || e.y >= height)) return
        positionFrame = frame
        if (Math.abs(band.head - frame) >= 1) settle.restart()
        band.jump(frame)
    }
    onCanceled: cancel()
    onEnabledChanged: if (!enabled) { cancel(); settle.stop() }
    onWheel: e => {
        if (!pressed && e.angleDelta.y)
            band.zoomRequested(Math.max(0, Math.min(1, e.x / Math.max(1, width))), e.angleDelta.y)
    }
    Connections {
        target: pull.band.studio
        enabled: pull.tracking
        function onStateChanged() { pull.valid() }
        function onResetGestures() { pull.cancel() }
    }
}

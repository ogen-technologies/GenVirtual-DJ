import QtQuick

// Seuls le focus, le zoom et les gestes non terminés appartiennent à la vue.
// Un contrôle sélectionné ne remplace jamais l'état confirmé par le moteur.
QtObject {
    id: studio
    required property var bridge
    required property var keyMap
    readonly property color bg: "#0e141d"
    readonly property color well: "#101722"
    readonly property color panel: "#171f2b"
    readonly property color raised: "#1e2938"
    readonly property color button: "#273446"
    readonly property color border: "#39495e"
    readonly property color grid: "#273343"
    readonly property color ruler: "#141d29"
    readonly property color text: "#ecf2f8"
    readonly property color muted: "#a7b6c8"
    readonly property color accent: "#5fe1d5"
    readonly property color selected: "#224e56"
    readonly property color green: "#55dba1"
    readonly property color amber: "#f3be68"
    readonly property color danger: "#f17f90"
    readonly property color ink: "#071116"
    readonly property color blue: "#64c8f2"
    property var state: JSON.parse(bridge.snapshot())
    property var tracks: []
    property var pageRevision
    // Le contrôleur peut encore publier l’ancienne page pendant le trajet de
    // la commande. Bloquer les gestes dès la frappe ou le changement de vue.
    property var requestedPage: null
    property bool queryTimedOut: false
    readonly property bool pageBusy: !!requestedPage || !!state.queryPending
    readonly property bool pageError: !!state.queryError || queryTimedOut
    property Timer queryTimeout: Timer {
        interval: 8000
        onTriggered: if (studio.requestedPage) studio.queryTimedOut = true
    }
    function waitForPage(name, value, detail) {
        const previous = queryTimedOut ? null : requestedPage
        requestedPage = {
            seq: state.querySeq,
            search: name === "search" ? detail : previous?.search ?? state.queryText,
            view: name === "library" ? detail : previous?.view ?? state.library,
            offset: name === "page" ? value : 0
        }
        queryTimedOut = false
        queryTimeout.restart()
    }
    function receivePage(s) {
        const request = requestedPage
        if (!request || request.seq === s.querySeq || s.queryPending) return
        if (!s.queryError && (request.search !== s.queryText || request.view !== s.library
            || request.offset !== s.pageOffset && !(s.pageOffset === 0 && request.offset >= s.total))) return
        requestedPage = null
        queryTimedOut = false
        queryTimeout.stop()
    }
    property var ports: []
    // Les destinations ne changent pas à la cadence des crêtes. Conserver
    // leur identité pendant la navigation au clavier et les clics maintenus.
    readonly property var audio: state.audio || ({})
    readonly property string audioRevision: audio.revision || ""
    readonly property string destinationsJson: JSON.stringify(audio.destinations || [])
    readonly property var destinations: JSON.parse(destinationsJson)
    readonly property string defaultId: audio.defaultId || ""
    readonly property var defaultOutput: destination(defaultId)
    readonly property bool simulation: state.mode === "simulation"
    readonly property bool physical: state.mode === "jack"
    readonly property bool quick: physical && !!audio.quick
    readonly property bool phonesLost: physical && state.profile !== "stereo" && !state.independent
    readonly property string activeOutput: audio.activeLabel || state.audioStatus || "Sortie stéréo"
    readonly property bool readersActive: previewActive || state.decks.some((d, i) => d.playing || d.held || busy(i))
    readonly property string demoReason: state.frozen ? "Créez une copie du set figé pour pratiquer."
        : audio.busy ? "Attendez la fin de la configuration audio."
        : (physical && !quick) || state.testable ? "Déconnectez les sorties de mixage avant de charger les exercices."
        : state.recording ? "Terminez la prise du master."
        : readersActive ? "Arrêtez les lecteurs et la préécoute."
        : preview.dirty || preview.saving ? "Terminez la préparation en cours."
        : state.decks.some(d => d.loading) ? "Attendez la fin des chargements." : ""
    function destination(id) {
        return id ? destinations.find(d => d.id === id) || null : null
    }
    function listenReason(id) {
        if (audio.opening) return "Ouverture de la sortie stéréo…"
        if (!simulation) return "Revenez d’abord en simulation."
        if (state.recording) return "Terminez la prise avant de changer de sortie."
        if (audio.busy) return "Ouverture audio en cours…"
        if (audio.scanning) return "Recherche des sorties Ubuntu…"
        if (preview.loading || preview.saving || state.decks.some(d => d.loading)) return "Attendez la fin des chargements et des modifications."
        if (state.decks.some((d, i) => d.held || busy(i))) return "Relâchez le geste et attendez la fin des commandes quantifiées."
        const output = destination(id)
        if (!destinations.length) return audio.problem || "Aucune sortie Ubuntu. Vérifiez le son puis actualisez."
        if (!output) return id ? "Sortie indisponible. Choisissez une autre sortie." : audio.problem || "Choisissez une sortie stéréo."
        return output.muted ? "Réactivez le volume de cette sortie dans Ubuntu puis actualisez." : ""
    }
    // Le contrôleur valide la vue reçue lors de l’envoi. Conserver aussi
    // l’identité des sorties au début du geste, y compris à la souris.
    property int stopSequence: 0
    function routeToken() {
        return JSON.stringify([stopSequence, audioRevision, state.mode, state.profile, state.selectedPorts])
    }
    function listen(id, token) {
        if (token !== routeToken() || !destination(id)) {
            info("La sortie a changé · choisissez-la à nouveau")
            return false
        }
        const reason = listenReason(id)
        if (reason) { info(reason); return false }
        send("listen", 0, 0, id)
        return true
    }
    // Une confirmation de remplacement reste liée aux deux titres et au
    // routage présentés. Un mouvement MIDI peut changer le volume entre-temps.
    function exerciseContext() {
        return JSON.stringify([routeToken(), audio.activeLabel, state.master, state.headphones, state.independent,
            state.decks.map(d => d.wave)])
    }
    function confirmExercises() {
        if (demoReason) { info(demoReason); return }
        const seen = exerciseContext()
        const master = Math.round(100 * state.master) + " %"
        const context = quick ? "Écoute stéréo active sur « " + activeOutput + " » · master à " + master + "."
            : simulation ? "Pour entendre le mix, choisissez Écouter dans le bandeau, puis Lecture sur A."
            : "Retour en simulation silencieuse. Les sorties resteront coupées."
        question("Charger les exercices ?",
            "Les deux rythmes fournis (120 et 128 BPM) remplaceront les titres de A et B. La lecture restera à l’arrêt.\n\n" + context,
            "Charger les exercices", () => {
                if (seen !== exerciseContext() || demoReason) {
                    info(demoReason || "Les titres, le routage ou les niveaux ont changé · confirmez à nouveau")
                    return
                }
                send("demo")
            })
    }
    function offMaster(i) {
        const d = state.decks[i]
        if (!d.playing || live(i)) return ""
        if (state.master === 0) return "Master à zéro"
        if (d.fader === 0) return "Fader " + letter(i) + " à zéro"
        if (d.gain === 0) return "Gain " + letter(i) + " à zéro"
        const edge = state.sharp ? state.cutIn || 0 : 0
        if (i ? state.cross <= edge : state.cross >= 1 - edge)
            return "Crossfader côté " + letter(1 - i)
        return ""
    }
    readonly property string listeningHint: {
        if (phonesLost) return "Façade active · casque coupé. Vérifiez les sorties avant de reconnecter."
        if (audio.opening) return "Ouverture de la sortie stéréo · Ctrl+Maj+Espace pour annuler et arrêter"
        const playing = state.decks.some(d => d.playing)
        if (!playing) return !previewActive && quick && state.decks.some(d => d.loaded)
            ? "Sortie stéréo prête · lancez une platine" : ""
        if (simulation) {
            if (state.recording) return "Prise du master en cours"
            if (defaultOutput?.muted) return "Sortie Ubuntu muette · réactivez le volume puis actualisez les sorties"
            return defaultOutput ? "Écouter sur " + defaultOutput.label : "Ouvrez Sorties pour choisir une écoute"
        }
        if (!physical) return ""
        const reason = !live(0) && !live(1) ? offMaster(armed) || offMaster(1 - armed) : ""
        return reason ? "Master silencieux · " + reason : audio.hint || ""
    }
    property bool vectorWaves: false
    property var shapes: [[], [], []]
    // Niveaux de pics partagés par les miniatures et les deux bandes.
    // 8 valeurs brutes par case, puis un facteur 8 à chaque niveau.
    // Une plage partielle conserve ses bornes exactes dans le niveau fin.
    function envelope(samples) {
        const levels = [samples]
        while (samples.length >= 512) {
            const count = Math.ceil(samples.length / 8)
            const coarse = new Float32Array(count)
            for (let i = 0; i < samples.length; ++i) {
                const bin = i >> 3
                if (samples[i] > coarse[bin]) coarse[bin] = samples[i]
            }
            levels.push(coarse)
            samples = coarse
        }
        return levels
    }
    property var shapeKeys: [undefined, undefined, undefined]
    // Les bandes, miniatures et éditeur partagent la même liste immuable.
    // Les ancres d'un brouillon peuvent changer sans révision sauvegardée.
    property var anchorMaps: [[], [], []]
    function syncAnchors(channel, next) {
        const previous = anchorMaps[channel]
        if (next.length === previous.length) {
            let i = 0
            while (i < next.length && previous[i].frame === next[i].frame && previous[i].beat === next[i].beat) ++i
            if (i === next.length) return
        }
        const maps = anchorMaps.slice()
        maps[channel] = next
        anchorMaps = maps
    }
    readonly property var preview: state.preview || ({})
    readonly property bool prepared: !!preview.id && (preview.loaded ?? true)
    readonly property bool previewActive: !!preview.playing || !!preview.loading
    readonly property bool canListen: !!state.independent || state.mode === "simulation"
    // Garder le point écouté à portée de main pendant une pause volontaire.
    // Un arrêt, au contraire, rend la ligne à la prochaine intention.
    property bool pinPreview: false
    property bool stageSearching: false
    signal closeSearch()
    property bool browsing: true
    property var scratch: [false, false]
    function toggleScratch(i) {
        const values = scratch.slice()
        values[i] = !values[i]
        scratch = values
    }
    property var memoryPads: [false, false]
    function setBank(i, ranges) {
        const next = memoryPads.slice()
        next[i] = ranges
        memoryPads = next
    }
    // Garder les modèles stables pendant les rafraîchissements du transport.
    readonly property string listsJson: JSON.stringify(state.playlists || [])
    readonly property string setsJson: JSON.stringify(state.sets || [])
    readonly property var playlists: JSON.parse(listsJson)
    readonly property var sets: JSON.parse(setsJson)
    readonly property var playlist: playlists.find(p => state.library === "list:" + p.id) || null
    property int armed: 0
    property int mode: 0
    readonly property bool stageMode: mode === 2
    onStageModeChanged: send("stage", 0, stageMode ? 1 : 0)
    readonly property bool draftMode: stageMode || state.mode === "jack"
    readonly property bool canEditDeck: mode === 2 || !state.frozen
    property real span: 8
    property var lengths: [4, 4]
    property int cueDeck: -1
    property int pointerCueDeck: -1
    property var jogs: ["", ""]
    property var pointerJogs: ["", ""]
    property string hint: ""
    property Timer hintTimer: Timer { interval: 4500; onTriggered: studio.hint = "" }
    property Timer receiptTimer: Timer { interval: 3500 }
    readonly property string receipt: receiptTimer.running ? state.notice || "" : ""
    signal files(int deck)
    signal relocate(int deck, string trackId, string title)
    signal folder()
    signal recording()
    signal setup()
    signal exercises()
    // Compter les feuilles imbriquées (par exemple une confirmation sur le
    // panneau des sets) sans énumérer toutes leurs instances dans Main.
    property int modalCount: 0
    function setModal(opened) {
        modalCount = Math.max(0, modalCount + (opened ? 1 : -1))
    }
    signal help()
    signal safety()
    signal safetyAt(int page)
    signal midi()
    signal tools(int channel)
    signal search()
    signal collections(bool setsPage)
    signal confirmation(string title, string detail, string verb, var action, string dismiss)
    signal resetGestures()
    signal changeMode(int index)

    function refresh() {
        const s = JSON.parse(bridge.snapshot())
        for (let i = 0; i < 3; ++i) {
            const d = i < 2 ? s.decks[i] : s.preview
            syncAnchors(i, d?.anchors || [])
            const loadedKey = (d?.loaded ?? !!d?.id) ? d.wave : null
            if (shapeKeys[i] !== loadedKey) {
                const list = shapes.slice()
                list[i] = loadedKey != null ? envelope(JSON.parse(bridge.wave(i))) : []
                if (i < 2 && memoryPads[i]) setBank(i, false)
                shapeKeys[i] = loadedKey
                shapes = list
            }
            if (i < 2 && d.loop > 0 && d.loopIn == null && d.loop !== lengths[i]) setLength(i, d.loop)
        }
        // Garder les délégués, le focus clavier et les listes de ports
        // entre deux révisions utiles, quelle que soit la cadence audio.
        // page() lit précisément la présentation ouverte par snapshot().
        if (pageRevision === undefined || pageRevision !== s.libraryRev) {
            tracks = JSON.parse(bridge.page())
            pageRevision = s.libraryRev
        }
        if (ports.length !== s.ports.length || ports.some((p, i) => s.ports[i] !== p))
            ports = s.ports
        if (state.notice !== s.notice) receiptTimer.restart()
        state = s
        receivePage(s)
    }
    function send(name, deck = 0, value = 0, detail = "") {
        if (state.readOnly && (name === "save" || name === "restore")) {
            info("Lecture seule · sauvegarde et restauration du set indisponibles")
            return
        }
        if (name === "save" && state.frozen) {
            collections(true)
            info("Set figé · choisir un autre nom pour créer une copie")
            return
        }
        if (!Number.isFinite(value)) return
        if (name === "search" || name === "page" || name === "library")
            waitForPage(name, value, detail)
        if (name === "previewStop" || name === "stop") pinPreview = false
        if (name === "previewPlay" && !stageSearching && stageMode) pinPreview = true
        bridge.command(name, deck, value, String(detail))
    }
    function validRow(sequence, id, rowKey = "") {
        if (!pageBusy && !pageError && sequence === state.querySeq
                && tracks.some(t => t.id === id && (!rowKey || t.rowKey === rowKey))) return true
        info("La sélection a changé · choisir à nouveau le titre")
        return false
    }
    function version(track) {
        if (!track) return ""
        if (track.versionLabel) return track.versionLabel
        if (track.revision == null) return ""
        return (track.origin === "concert" ? "Concert v" : track.origin === "common" ? "Commune v" : "v") + track.revision
    }
    function previewMatches(track) {
        return !!track && track.id === preview.id && (!track.rowKey || track.rowKey === preview.rowKey)
    }
    function prepare(id, play, openEditor, row = null) {
        if (!id) { info("Sélectionner un titre dans la bibliothèque"); return }
        if (play && !canListen) { info("Préécoute indisponible · configurer une paire casque indépendante"); return }
        const old = preview.wave
        const oldKey = preview.rowKey
        const revision = preview.revision
        const sequence = state.querySeq
        const same = row ? previewMatches(row) : preview.id === id
        const load = () => {
            if (row && !validRow(sequence, id, row.rowKey)) return
            if (old !== preview.wave || revision !== preview.revision || oldKey !== preview.rowKey) {
                info("La fiche a changé · sélectionner à nouveau le titre")
                return
            }
            if (preview.dirty && !same) send("previewDiscard")
            if (openEditor) {
                changeMode(1)
                browsing = false
            } else {
                pinPreview = true
                if (stageSearching) closeSearch()
            }
            if (!prepared || !same || preview.loading)
                send("previewLoad", 0, play ? 1 : 0, row?.rowKey || id)
            else if (play && !preview.playing) send("previewPlay")
        }
        if (!same && preview.dirty)
            question("Remplacer le brouillon ?", "Les modifications non enregistrées de « " + preview.title + " » seront perdues.", "Remplacer", load)
        else load()
    }
    function question(title, detail, verb, action, dismiss = "Annuler") {
        confirmation(title, detail, verb, action, dismiss)
    }
    function info(message) {
        hint = message
        hintTimer.restart()
    }
    function shortcut(action) { return keyMap.label(keyMap.mapping[keyMap.actions.indexOf(action)]) }
    function deckColor(i) { return i === 0 ? blue : i === 1 ? amber : accent }
    function letter(i) { return i === 0 ? "A" : i === 1 ? "B" : "Préparation" }
    function clock(seconds, decimal = false) {
        const t = Math.max(0, Math.floor(seconds * 10))
        return String(Math.floor(t / 600)).padStart(2, "0") + ":"
            + String(Math.floor(t / 10) % 60).padStart(2, "0") + (decimal ? "." + t % 10 : "")
    }
    function signed(value, precision = 1) {
        return (value > 0 ? "+" : value < 0 ? "−" : "") + Math.abs(value).toFixed(precision)
    }
    function pointTime(d) {
        if (!(d?.rate > 0) || !Number.isFinite(d.pos)) return "—"
        const ms = Math.max(0, Math.round(1000 * d.pos / d.rate))
        return clock(ms / 1000) + "," + String(ms % 1000).padStart(3, "0")
    }
    function db(gain) { return gain > 0.0001 ? signed(20 * Math.log10(gain)) : "−∞" }
    function live(i) {
        const d = state.decks[i]
        return d.live ?? (d.playing && d.gain > 0 && d.fader > 0 && state.cross !== 1-i)
    }
    readonly property bool pflActive: !!state.independent && state.headphones > 0 && state.blend < 1 && !preview.playing
    readonly property string pflChannels: [0, 1].filter(i => state.decks[i].pfl).map(i => letter(i)).join("+")
    // Décrire les sélections et leurs niveaux. Le routage ne garantit pas
    // qu'un casque est branché ni que le signal du morceau est non nul.
    readonly property string monitor: {
        if (phonesLost) return "Casque coupé · façade maintenue"
        if (state.mode === "disarmed") return "Sorties désarmées"
        if (!state.independent) return simulation ? "Simulation silencieuse" : "Stéréo · mix seul"
        if (!(state.headphones > 0)) return "Volume casque à zéro"
        const selected = pflChannels ? "PFL " + pflChannels : ""
        if (state.blend >= 1) return "Casque sur le mix seul" +
            (preview.playing ? " · prépa inaudible" : selected ? " · " + selected + " suspendu" : "")
        const mix = state.blend > 0 ? Math.round(state.blend * 100) + " % mix" : ""
        const source = preview.playing ? (preview.gain > 0 ? "Prépa" : "Prépa à zéro") : selected
        let detail = source && mix ? source + " + " + mix : source || mix || "Aucun PFL"
        if (preview.playing && selected) detail += " · " + selected + " suspendu"
        if (!preview.playing && selected) {
            const paused = [0, 1].filter(i => state.decks[i].pfl && !state.decks[i].playing)
                .map(i => letter(i)).join("+")
            if (paused) detail += " · " + paused + " en pause"
        }
        return (simulation ? "Simulation muette · " : "") + detail
    }
    function route(phones) {
        if (phones) {
            if (!state.independent) return "Coupé"
            if (!(state.headphones > 0)) return "Zéro"
            if (state.blend >= 1) return "Mix"
            const source = preview.playing ? (preview.gain > 0 ? "Prépa" : "") : pflChannels
            if (state.blend > 0) return source ? source + "+" : "Mix"
            return source || (preview.playing ? "Zéro" : "—")
        }
        if (!(state.master > 0)) return "Zéro"
        const channels = []
        for (let i = 0; i < 2; ++i) if (live(i)) channels.push(letter(i))
        return channels.join("+") || "—"
    }
    function pending(i, detail = false) {
        const d = state.decks[i]
        if (!d.pendingActions?.length) return d.pending || ""
        const actions = d.pendingActions.slice().sort((a, b) => (a.frame ?? Infinity) - (b.frame ?? Infinity))
        const deadline = item => item.frame == null ? "en attente"
            : (Math.max(0, item.frame - state.frame) / state.rate).toFixed(2).replace(".", ",") + " s"
        if (detail) return actions.map(a => a.name + " · " + deadline(a)
            + (a.frame == null ? "" : " · trame " + a.frame)).join("\n")
        return actions[0].name + (actions.length > 1 ? " +" + (actions.length - 1) : "") + " · " + deadline(actions[0])
    }
    function busy(i) { return !!state.decks[i].pending || !!state.decks[i].pendingActions?.length }
    function departure(i) {
        return state.decks[i].pendingActions?.find(a => a.launch) ?? null
    }
    function launchMode(i) {
        return departure(i)?.launch || ""
    }
    readonly property bool pendingA: !!launchMode(0)
    readonly property bool pendingB: !!launchMode(1)
    readonly property int launchCount: Number(pendingA) + Number(pendingB)
    readonly property int launchTarget: launchCount === 1 ? pendingA ? 0 : 1 : -1
    function cancelDeparture(i, seq) {
        const current = departure(i)
        if (!current || current.seq !== seq) {
            info(letter(i) + (state.decks[i].playing ? " joue déjà" : " · le départ a changé"))
            return
        }
        hint = ""
        send("cancelLaunch", i)
    }
    function cancelVisibleDeparture() {
        if (launchCount > 1) info("Deux départs en attente · choisissez Annuler A ou Annuler B")
        else if (launchTarget >= 0) cancelDeparture(launchTarget, departure(launchTarget).seq)
    }
    property Item temporaryGesture: null
    function observeGesture(owner, held) {
        if (held) temporaryGesture = owner
        else if (temporaryGesture === owner) temporaryGesture = null
    }
    function gestureActive() {
        return temporaryGesture !== null || cueDeck >= 0 || pointerCueDeck >= 0 || jogs.some(j => !!j) || pointerJogs.some(j => !!j)
    }
    // La trame d'échéance est exprimée sur l'horloge moteur. La distance
    // musicale, elle, se lit sur la grille source, y compris au tour suivant.
    function beatAt(d, frame) {
        if (!Number.isFinite(frame)) return NaN
        const pts = d.anchors || []
        if (pts.length < 2)
            return d.rate > 0 && d.bpm > 0 ? (frame - d.first) * d.bpm / (60 * d.rate) : NaN
        if (!d.extrapolate && (frame < pts[0].frame || frame > pts[pts.length-1].frame)) return NaN
        let lo = 0, hi = pts.length - 1
        while (hi > lo + 1) {
            const middle = (lo + hi) >> 1
            if (pts[middle].frame <= frame) lo = middle
            else hi = middle
        }
        const a = pts[lo], b = pts[hi]
        return a.beat + (frame - a.frame) * (b.beat - a.beat) / (b.frame - a.frame)
    }
    function launchBeats(i) {
        const p = departure(i)
        const d = p ? state.decks[p.reference] : null
        if (!Number.isFinite(d?.beat)) return ""
        let beats = beatAt(d, p.referenceFrame) - d.beat
        if (beats < 0 && d.loop > 0) beats += beatAt(d, d.loopEnd) - beatAt(d, d.loopStart)
        if (!Number.isFinite(beats) || beats < -0.001) return ""
        return Math.max(0, beats).toFixed(1).replace(".", ",") + " temps"
    }
    function planTempo(i) {
        const d = state.decks[i], ref = state.decks[1 - i]
        const target = ref.bpm * ref.speed
        if (!(d.bpm > 0 && target > 0)) return ""
        return Number(d.bpm.toFixed(2)) + " → " + Number(target.toFixed(2)) + " BPM   ·   "
            + signed((target / d.bpm - 1) * 100, 2).replace(".", ",") + " %"
    }
    // Une phase nulle modulo un temps ne prouve pas une mesure commune.
    function barShift(i) {
        const d = state.decks[i], ref = state.decks[1 - i]
        if (!d.barApproved || !ref.barApproved || !Number.isFinite(d.beat) || !Number.isFinite(ref.beat)) return null
        const beats = Math.round(d.beat - ref.beat)
        return beats - 4 * Math.round(beats / 4)
    }
    function phaseOffset(i) {
        const d = state.decks[i], ref = state.decks[1 - i]
        if (!d.playing || !ref.playing || !Number.isFinite(d.beat) || !Number.isFinite(ref.beat)) return NaN
        const difference = d.beat - ref.beat
        return difference - Math.round(difference)
    }
    function alignment(i) {
        const d = state.decks[i], ref = state.decks[1 - i]
        const bpm = ref.bpm * ref.speed
        const phase = phaseOffset(i)
        if (!Number.isFinite(phase) || !(bpm > 0)) return "Grilles non comparables"
        const diff = d.bpm * d.speed - bpm
        const delta = signed(diff, 2).replace(".", ",") + " BPM"
        const prefix = letter(i) + " sur " + letter(1 - i) + "   ·   "
        if (Math.abs(diff) > 0.05) return prefix + delta
        const ms = phase * 60000 / bpm
        const error = signed(Math.round(ms), 0) + " ms"
        if (Math.abs(ms) > 10) return prefix + "Même tempo   ·   " + error
        const bars = barShift(i)
        return "Temps alignés   ·   " + (bars === null ? "Mesure à confirmer"
            : bars ? "Mesure " + letter(i) + " " + signed(bars, 0) + " temps" : "Mesures ensemble") + "   ·   " + error
    }
    function countdown(i) {
        const frame = departure(i)?.frame
        if (frame == null) return ""
        return (Math.max(0, frame - state.frame) / state.rate).toFixed(2).replace(".", ",") + " s"
    }
    function launch(i, mode) {
        armed = i
        hint = ""
        if (launchMode(i) === mode) send("cancelLaunch", i)
        else send(mode === "bar" ? "launchBar" : "launchBeat", i)
    }
    function play(i) {
        armed = i
        hint = ""
        send(launchMode(i) ? "cancelLaunch" : "play", i)
    }
    function blocked(i) { return state.protected && (live(i) || busy(i)) }
    function canSeek(i) {
        if (!blocked(i)) return true
        info("Platine " + letter(i) + " en façade ou en attente · déplacement protégé")
        return false
    }
    function setLength(i, n) {
        const pair = lengths.slice()
        pair[i] = Math.max(0.25, Math.min(32, n))
        lengths = pair
    }
    function resizeLoop(i, scale) {
        const d = state.decks[i]
        if (d.loopIn != null) {
            if (d.loop > 0) send("loop", i, d.loop * scale)
            return
        }
        setLength(i, (d.loop || lengths[i]) * scale)
        if (d.loop) send("loop", i, lengths[i])
    }
    function toggleLoop(i) {
        const d = state.decks[i]
        send("loop", i, d.loop || d.loopIn != null ? 0 : lengths[i])
    }
    function manualLoop(i, start) {
        const d = state.decks[i]
        if (!d.loaded) return
        armed = i
        if (start) {
            if (d.loopIn != null) send("loop", i, 0)
            else send("loopIn", i)
        } else if (d.loopIn != null && d.loop) send("loop", i, 0)
        else send("loopOut", i)
    }
    function pad(i, n, clear = false) {
        const d = state.decks[i]
        if (!d.loaded) return
        if (memoryPads[i]) {
            if (clear) { info("Effacer les boucles dans la fiche de préparation"); return }
            if (!d.loops?.[n]) { info("Emplacement de boucle libre"); return }
            if (canSeek(i)) send("recallRange", i, n)
            return
        }
        if (clear) {
            if (!canEditDeck) { info("Set figé · passer en Scène pour modifier un brouillon"); return }
            if (d.cues[n] !== null) {
                question("Effacer le repère " + letter(i) + (n + 1) + " ?",
                    "Le point à " + clock(d.cues[n] / d.rate, true) + " de « " + d.title + " » sera supprimé. Le fichier audio reste intact.",
                    "Effacer", () => {
                        if (state.decks[i].wave === d.wave && state.decks[i].cues[n] === d.cues[n])
                            send("clearHot", i, n)
                        else info("Le repère a changé · opération annulée")
                    })
            }
            return
        }
        if (d.cues[n] == null && !canEditDeck) { info("Set figé · passer en Scène pour créer un brouillon"); return }
        send(d.cues[n] === null ? "setHot" : "hot", i, n)
    }
    function requestLoad(i, id, url = false, rowKey = "") {
        if (blocked(i)) {
            info("Chargement refusé · " + letter(i) + " en façade ou en attente")
            return
        }
        const original = state.decks[i].wave
        const sequence = state.querySeq
        const action = (confirmed = false) => {
            if (!url && !validRow(sequence, id, rowKey)) return
            if (original !== state.decks[i].wave) {
                info("La platine a changé · sélectionner à nouveau le titre")
                return
            }
            armed = i
            send(url ? "open" : "load", i, confirmed ? 1 : 0, rowKey || id)
            if (stageSearching) closeSearch()
        }
        if (live(i)) {
            question("Remplacer la platine " + letter(i) + " ?",
                "« " + state.decks[i].title + " » est en façade. Le remplacement interrompra sa diffusion.",
                "Remplacer", () => action(true))
        } else action()
    }
    function dropTrack(i, drop) {
        if (drop.hasUrls) requestLoad(i, drop.urls[0], true)
        else if (drop.source?.trackId) requestLoad(i, drop.source.trackId, false, drop.source.rowKey || "")
    }
    function holdCue(i, pointer = false) {
        if ((pointer ? pointerCueDeck : cueDeck) >= 0 || !state.decks[i].loaded) return
        if (pointer) pointerCueDeck = i
        else cueDeck = i
        send("cue", i, 1, pointer ? "pointer" : "")
    }
    function releaseCue(pointer = false) {
        const channel = pointer ? pointerCueDeck : cueDeck
        if (channel < 0) return
        send("cue", channel, 0, pointer ? "pointer" : "")
        if (pointer) pointerCueDeck = -1
        else cueDeck = -1
    }
    function releaseJog(i, pointer = false) {
        const held = pointer ? pointerJogs : jogs
        if (held[i]) send(held[i], i, held[i] === "scratch" ? -1 : 0, pointer ? "pointer" : "")
        held[i] = ""
    }
    function release() {
        releaseCue()
        releaseCue(true)
        for (let i = 0; i < 2; ++i) {
            releaseJog(i)
            releaseJog(i, true)
        }
        resetGestures()
        temporaryGesture = null
    }
    function stopAll() {
        ++stopSequence
        release()
        send("stop")
    }
}

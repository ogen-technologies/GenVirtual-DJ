pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls

Rectangle {
    id: pane
    required property Studio studio
    required property int channel
    readonly property var deck: studio.state.decks[channel]
    readonly property color ink: studio.deckColor(channel)
    readonly property string letter: studio.letter(channel)
    readonly property bool armed: studio.armed === channel
    readonly property bool reference: studio.state.reference === channel
    readonly property bool ready: deck.loaded
    readonly property bool live: studio.live(channel)
    readonly property string absent: deck.loading ? "Chargement de la platine " + letter : "Charger un titre sur " + letter
    readonly property bool showKey: width >= 417 && ready
    readonly property bool showWave: ready && height >= 262
    readonly property bool full: width >= 520 && height >= 395
    readonly property bool caption: height >= 338
    readonly property int transportHeight: compact ? 32 : full ? 46 : 40
    readonly property int padHeight: compact ? 29 : full ? 48 : caption ? 40 : 35
    readonly property int waveHeight: compact ? 18 : Math.min(42, Math.round(height * 0.084))
    readonly property string blockedReason: "Platine " + letter + " en façade ou en attente · déplacement protégé"
    readonly property bool launching: studio.launchMode(channel) !== ""
    readonly property string offMaster: studio.offMaster(channel)
    readonly property bool disarmed: studio.state.mode === "disarmed"
    readonly property string transportReason: !ready ? absent : disarmed ? "Sorties désarmées · ouvrez Sorties pour les configurer ou revenir en simulation" : ""
    readonly property bool manual: deck.loopIn != null
    readonly property bool awaitingOut: manual && !deck.loop
    readonly property bool compact: width < 366 || height < 320
    readonly property bool narrow: width < 320
    readonly property int margin: compact ? 6 : 12
    property bool scratch: studio.scratch[channel]
    readonly property string pending: studio.pending(channel)
    property bool effects: false
    readonly property bool memory: studio.memoryPads[channel]
    readonly property bool hasRanges: deck.loops?.some(r => !!r) ?? false
    color: studio.panel
    clip: true
    function send(name, value = 0) {
        studio.armed = channel
        studio.send(name, channel, value)
    }
    function loopText() {
        const n = deck.loop || studio.lengths[channel]
        return n === 0.25 ? "¼" : n === 0.5 ? "½" : String(Number(n.toFixed(2)))
    }
    Rectangle {
        width: parent.width
        height: 2
        color: pane.ink
    }
    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 2
        anchors.bottomMargin: pane.margin
        spacing: pane.compact ? 4 : 7
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: pane.compact ? 39 : 49
            color: pane.studio.raised
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: pane.margin
                anchors.rightMargin: pane.margin
                spacing: pane.compact ? 4 : 8
                Btn {
                    objectName: "arm" + pane.letter
                    text: pane.letter
                    tip: "Armer la platine " + pane.letter + " · Alt+" + (pane.channel + 1)
                    hue: pane.ink
                    foreground: pane.armed ? pane.studio.ink : pane.ink
                    filled: pane.armed
                    active: pane.armed
                    toggle: true
                    strong: true
                    size: 18
                    Layout.preferredWidth: pane.compact ? 32 : 39
                    Layout.preferredHeight: pane.compact ? 30 : 35
                    onClicked: pane.studio.armed = pane.channel
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 1
                    Tx {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: pane.ready ? pane.deck.title : "Platine " + pane.letter
                        strong: true
                        size: pane.compact ? 13 : pane.full ? 18 : 16
                        HoverHandler { id: titleHover }
                        ToolTip.visible: titleHover.hovered && truncated
                        ToolTip.text: text
                    }
                    Tx {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        size: pane.compact ? 11 : 12
                        objectName: "deckStatus" + pane.letter
                        color: pane.pending || pane.deck.loading || pane.deck.underruns || !!pane.offMaster || (pane.deck.keyLock && !pane.deck.keyActive)
                            ? pane.studio.amber : pane.studio.muted
                        HoverHandler { id: statusHover }
                        ToolTip.visible: statusHover.hovered && (truncated || pane.pending !== "" || (pane.width < 400 && !!pane.deck.artist))
                        ToolTip.text: pane.pending ? pane.studio.pending(pane.channel, true)
                            : pane.width < 400 && pane.deck.artist ? text + " · " + pane.deck.artist : text
                        text: {
                            const d = pane.deck
                            if (pane.pending) return pane.pending
                            if (d.loading) return pane.ready ? "Préparation du prochain titre…" : "Chargement…"
                            if (!pane.ready) return pane.armed ? "Armée · aucun titre" : "Aucun titre"
                            return [pane.live && !pane.caption ? "MASTER" : "", d.underruns ? "Manques " + d.underruns : "", pane.offMaster,
                                d.keyLock && (!pane.showKey || !d.keyActive) ? d.keyStatus || "Tonalité" : "",
                                !pane.showKey ? d.key || "" : "", d.bpm > 0 ? d.bpm.toFixed(1) + " BPM" : "",
                                pane.width >= 400 ? d.artist || "" : ""].filter(v => !!v).join("  ·  ")
                        }
                    }
                }
                Btn {
                    objectName: "tonality" + pane.letter
                    visible: pane.showKey
                    text: pane.deck.key || "Tonalité"
                    size: 12
                    symbol: "lock"
                    iconSize: 14
                    toggle: true
                    hue: pane.deck.keyActive ? pane.studio.green : pane.studio.amber
                    active: !!pane.deck.keyLock
                    enabled: active || !!pane.deck.keyReady
                    disabledReason: pane.deck.keyStatus || "Maintien de tonalité indisponible"
                    tip: (active ? "Libérer" : "Maintenir") + " la tonalité de " + pane.letter
                        + (pane.deck.key ? " · " + pane.deck.key : "") + (pane.deck.keyStatus ? " · " + pane.deck.keyStatus : "")
                    Layout.maximumWidth: pane.width >= 515 ? 110 : 84
                    onClicked: pane.send("keyLock")
                }
                Btn {
                    text: pane.width >= 515 ? "Réf." : ""
                    tip: "Prendre " + pane.letter + " comme référence rythmique"
                    symbol: "flag"
                    active: pane.ready && pane.reference
                    toggle: true
                    hue: pane.ink
                    flat: true
                    enabled: pane.ready
                    disabledReason: pane.absent
                    onClicked: pane.send("reference")
                }
                Btn {
                    visible: pane.width >= 342
                    symbol: pane.deck.loading ? "close" : "folder"
                    flat: true
                    tip: pane.deck.loading ? "Annuler le chargement " + pane.letter : "Ouvrir un fichier sur " + pane.letter
                    enabled: pane.deck.loading || !pane.studio.blocked(pane.channel)
                    disabledReason: pane.blockedReason
                    onClicked: pane.deck.loading ? pane.send("cancel") : pane.studio.files(pane.channel)
                }
                Btn {
                    objectName: "tools" + pane.letter
                    symbol: active ? "lock" : "menu"
                    active: !pane.showKey && !!pane.deck.keyLock
                    hue: pane.deck.keyActive ? pane.studio.green : pane.studio.amber
                    flat: !active
                    tip: "Platine " + pane.letter + " · Titre, synchro, tonalité, grille et jog"
                        + (active ? " · " + pane.deck.keyStatus : "")
                    onClicked: pane.studio.tools(pane.channel)
                }
            }
        }
        WaveBand {
            Layout.fillWidth: true
            Layout.leftMargin: pane.margin
            Layout.rightMargin: pane.margin
            Layout.preferredHeight: pane.waveHeight
            visible: pane.showWave
            studio: pane.studio
            channel: pane.channel
            overview: true
        }
        RowLayout {
            id: middle
            Layout.preferredHeight: Math.max(75, pane.height - (
                pane.margin + 2 + (pane.compact ? 39 : 49) + pane.transportHeight + pane.padHeight
                + (pane.showWave ? pane.waveHeight : 0) + (pane.caption ? 14 : 0)
                + (pane.compact ? 4 : 7) * (3 + (pane.showWave ? 1 : 0) + (pane.caption ? 1 : 0))
            ))
            Layout.minimumHeight: 65
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: pane.margin
            Layout.rightMargin: pane.margin
            spacing: pane.compact ? 6 : 14
            Jog {
                visible: !pane.narrow
                studio: pane.studio
                channel: pane.channel
                scratch: pane.scratch
                Layout.preferredWidth: Math.floor(Math.min(210, pane.width * 0.33, Math.max(70, middle.height - 2)))
                Layout.preferredHeight: Layout.preferredWidth
            }
            ColumnLayout {
                visible: !pane.ready
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: middle.height > 142 ? 10 : 5
                Tx {
                    Layout.fillWidth: true
                    text: pane.deck.loading ? "Chargement…" : "Choisir un titre"
                    strong: true
                    size: pane.full ? 20 : pane.compact ? 14 : 16
                }
                Tx {
                    visible: middle.height > 112
                    Layout.fillWidth: true
                    text: pane.deck.loading ? "Attendre la confirmation du moteur."
                        : "Glisser un fichier ici ou rechercher un titre dans la bibliothèque."
                    dim: true
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    size: pane.compact ? 11 : 13
                }
                RowLayout {
                    spacing: 10
                    Btn {
                        objectName: "browse" + pane.letter
                        text: pane.deck.loading ? "Annuler" : "Bibliothèque"
                        tip: pane.deck.loading ? "Annuler le chargement sur " + pane.letter : "Armer " + pane.letter + " et rechercher un titre · Ctrl+F"
                        symbol: pane.deck.loading ? "close" : "search"
                        hue: pane.ink
                        foreground: pane.ink
                        onClicked: {
                            if (pane.deck.loading) pane.send("cancel")
                            else {
                                pane.studio.armed = pane.channel
                                pane.studio.search()
                            }
                        }
                    }
                    Tx { visible: pane.width > 370 && !pane.deck.loading; text: "Ctrl+F"; dim: true; size: 12 }
                }
            }
            ColumnLayout {
                visible: pane.ready
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: middle.height > 142 ? 6 : 3
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 5
                    Btn {
                        objectName: "loopIn" + pane.letter
                        text: "IN"
                        tip: (pane.manual ? "Annuler la boucle manuelle " : "Fixer le début de boucle ") + pane.letter + " · " + pane.studio.shortcut("loopIn")
                        active: pane.manual
                        enabled: pane.ready
                        hue: pane.ink
                        size: 11
                        Layout.preferredHeight: pane.full ? 30 : 24
                        Layout.preferredWidth: pane.full ? 52 : 33
                        onClicked: pane.studio.manualLoop(pane.channel, true)
                    }
                    Btn {
                        objectName: "loopOut" + pane.letter
                        text: "OUT"
                        tip: (active ? "Quitter la boucle sur " : "Fermer la boucle et revenir au début sur ") + pane.letter + " · " + pane.studio.shortcut("loopOut")
                        active: pane.manual && !pane.awaitingOut
                        enabled: pane.awaitingOut || active
                        hue: pane.ink
                        size: 11
                        disabledReason: "Fixer d’abord le début de la boucle avec IN"
                        Layout.preferredHeight: pane.full ? 30 : 24
                        Layout.preferredWidth: pane.full ? 52 : 40
                        onClicked: pane.studio.manualLoop(pane.channel, false)
                    }
                    Tx {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        horizontalAlignment: Text.AlignRight
                        text: pane.width < 425 ? "" : pane.effects ? "Effets" : "Vitesse"
                        dim: true
                        size: 12
                    }
                    Tx {
                        text: pane.effects ? Math.round(pane.deck.wet * 100) + " %"
                            : pane.studio.signed(100 * (pane.deck.speed - 1), 2) + " %"
                        color: pane.ink
                        mono: true
                        size: pane.compact ? 13 : 15
                    }
                    Btn {
                        text: pane.full && pane.deck.fx > 0 ? ["FX", "Écho", "Delay", "Réverb", "Flanger"][pane.deck.fx] : "FX"
                        toggle: true
                        active: pane.effects || pane.deck.fx > 0
                        hue: pane.deck.fx > 0 ? pane.studio.accent : pane.ink
                        tip: pane.effects ? "Revenir aux commandes de tempo" : "Régler les effets de " + pane.letter
                        size: 11
                        Layout.preferredHeight: pane.full ? 30 : 24
                        Layout.preferredWidth: pane.full ? 76 : 36
                        onClicked: pane.effects = !pane.effects
                    }
                }
                Fader {
                    Layout.fillWidth: true
                    Layout.preferredHeight: pane.full ? 28 : middle.height > 125 ? 24 : 18
                    enabled: pane.ready
                    objectName: "speed" + pane.letter
                    studio: pane.studio
                    identity: (pane.deck.wave || "") + (pane.effects ? "-fx" : "-speed")
                    zero: pane.effects ? 0 : 1
                    title: (pane.effects ? "Dosage des effets " : "Vitesse ") + pane.letter
                    display: pane.effects ? Math.round(value * 100) + " %" : pane.studio.signed(100 * (value - 1), 2) + " %"
                    center: !pane.effects
                    low: pane.effects ? 0 : 0.75
                    high: pane.effects ? 1 : 1.25
                    home: pane.effects ? 0 : 1
                    step: pane.effects ? 0.01 : 0.001
                    value: pane.effects ? pane.deck.wet : pane.deck.speed
                    hue: pane.ink
                    onEdit: value => pane.send(pane.effects ? "wet" : "speed", value)
                }
                SyncStrip {
                    id: syncStrip
                    studio: pane.studio
                    channel: pane.channel
                    visible: !pane.effects
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredHeight: middle.height < 116 ? 26 : pane.full ? 36 : 32
                }
                RowLayout {
                    visible: !pane.effects && middle.height >= 111
                    Layout.fillWidth: true
                    spacing: 4
                    Repeater {
                        model: ["−4", "+4", "Slip", "Scratch"]
                        Btn {
                            required property string modelData
                            required property int index
                            text: modelData
                            tip: ["Reculer de 4 temps", "Avancer de 4 temps", "Reprendre la position virtuelle à la sortie du geste", "Utiliser le jog en mode scratch"][index]
                            enabled: pane.ready
                            visible: index !== 3 || !pane.narrow
                            size: pane.compact ? 11 : 12
                            active: index === 2 ? pane.deck.slip : index === 3 && pane.scratch
                            toggle: index >= 2
                            Layout.fillWidth: true
                            Layout.preferredWidth: index === 3 ? 65 : 42
                            Layout.preferredHeight: middle.height < 130 ? 26 : pane.full ? 36 : 31
                            onClicked: {
                                if (index < 2) pane.send("jump", index ? 4 : -4)
                                else if (index === 2) pane.send("slip")
                                else pane.studio.toggleScratch(pane.channel)
                            }
                        }
                    }
                }
                Tx {
                    visible: pane.full && middle.height >= 181 && !pane.effects
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: syncStrip.hint
                    color: pane.launching ? pane.studio.amber : syncStrip.aligned ? pane.studio.green : pane.studio.muted
                    size: 12
                    horizontalAlignment: Text.AlignHCenter
                }
                GridLayout {
                    visible: pane.effects
                    columns: middle.height < 112 ? 4 : 2
                    columnSpacing: 4
                    rowSpacing: 4
                    Layout.fillWidth: true
                    Repeater {
                        model: ["Écho", "Delay", "Réverb", "Flanger"]
                        Btn {
                            required property string modelData
                            required property int index
                            text: modelData
                            tip: (active ? "Désactiver " : "Activer ") + modelData
                            active: pane.deck.fx === index + 1
                            size: 11
                            enabled: pane.ready
                            Layout.fillWidth: true
                            Layout.preferredHeight: 28
                            onClicked: pane.send("fx", active ? 0 : index + 1)
                        }
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: pane.margin
            Layout.rightMargin: pane.margin
            spacing: pane.compact ? 3 : 6
            enabled: !pane.transportReason
            readonly property int h: pane.transportHeight
            Btn {
                objectName: "cue" + pane.letter
                text: "CUE"
                tip: "Repère " + pane.letter + " · maintenir pour écouter · " + pane.studio.shortcut("cue")
                disabledReason: pane.transportReason
                strong: true
                active: pane.deck.held
                hue: pane.ink
                size: pane.compact ? 11 : 13
                Layout.preferredWidth: pane.compact ? 44 : Math.max(58, Math.round(pane.width * 0.145))
                Layout.preferredHeight: parent.h
                onPressed: { pane.studio.armed = pane.channel; pane.studio.holdCue(pane.channel, !keyboardClick) }
                onReleased: pane.studio.releaseCue(!keyboardClick)
                onCanceled: pane.studio.releaseCue(!keyboardClick)
            }
            Btn {
                objectName: "play" + pane.letter
                property string cancelAtPress: ""
                property string waveAtPress: ""
                property int stopAtPress: 0
                text: pane.launching ? pane.studio.countdown(pane.channel) || "…" : pane.narrow ? "" : pane.deck.playing ? "Pause" : "Lecture"
                symbol: pane.launching ? (width > 82 ? "close" : "") : pane.deck.playing ? "pause" : "play"
                tip: (pane.launching ? "Annuler le départ de " : pane.deck.playing ? "Suspendre " : "Lancer ") + pane.letter + " · " + pane.studio.shortcut("play")
                disabledReason: pane.transportReason
                hue: pane.launching ? pane.studio.amber : pane.deck.playing ? pane.studio.accent : pane.ink
                filled: pane.ready
                size: pane.launching && pane.narrow ? 11 : pane.full ? 15 : 13
                Layout.fillWidth: true
                Layout.preferredHeight: parent.h
                Layout.minimumWidth: 34
                // Une annulation maintenue au-delà du départ ne doit pas
                // se transformer en pause de la platine qui vient de partir.
                onPressed: {
                    cancelAtPress = pane.studio.departure(pane.channel)?.seq ?? ""
                    waveAtPress = pane.deck.wave
                    stopAtPress = pane.studio.stopSequence
                }
                onClicked: {
                    if (stopAtPress !== pane.studio.stopSequence || waveAtPress !== pane.deck.wave) return
                    if (cancelAtPress) pane.studio.cancelDeparture(pane.channel, cancelAtPress)
                    else if (!pane.launching) pane.studio.play(pane.channel)
                }
            }
            Btn {
                text: "÷2"
                tip: "Diviser la boucle de " + pane.letter
                disabledReason: pane.transportReason || (pane.awaitingOut ? "Fermer la boucle avec OUT" : "Durée minimale atteinte")
                enabled: pane.manual ? pane.deck.loop >= 1 / 32 : pane.studio.lengths[pane.channel] > 0.25
                Layout.preferredWidth: pane.compact ? 32 : Math.max(36, Math.round(pane.width * 0.094))
                Layout.preferredHeight: parent.h
                onClicked: pane.studio.resizeLoop(pane.channel, 0.5)
            }
            Btn {
                objectName: "loop" + pane.letter
                symbol: pane.awaitingOut ? "close" : pane.manual && pane.width < 400 ? "" : "loop"
                text: pane.awaitingOut ? "IN" : pane.loopText() + (pane.width >= 400 ? " temps" : "")
                size: pane.manual ? 12 : 13
                tip: (pane.awaitingOut ? "Annuler l’entrée de boucle " : "Boucle de " + pane.loopText() + " temps sur ") + pane.letter + " · " + pane.studio.shortcut("loop")
                active: pane.deck.loop > 0 || pane.awaitingOut
                toggle: true
                hue: pane.ink
                disabledReason: pane.transportReason
                Layout.preferredWidth: pane.width >= 400 ? Math.max(100, Math.round(pane.width * 0.244)) : 59
                Layout.preferredHeight: parent.h
                onClicked: { pane.studio.armed = pane.channel; pane.studio.toggleLoop(pane.channel) }
            }
            Btn {
                text: "×2"
                tip: "Doubler la boucle de " + pane.letter
                disabledReason: pane.transportReason || (pane.awaitingOut ? "Fermer la boucle avec OUT" : "Durée maximale atteinte")
                enabled: pane.manual ? !pane.awaitingOut && pane.deck.loop <= 128 : pane.studio.lengths[pane.channel] < 32
                Layout.preferredWidth: pane.compact ? 32 : Math.max(36, Math.round(pane.width * 0.094))
                Layout.preferredHeight: parent.h
                onClicked: pane.studio.resizeLoop(pane.channel, 2)
            }
        }
        RowLayout {
            visible: pane.caption
            Layout.leftMargin: pane.margin
            Layout.rightMargin: pane.margin
            Layout.fillWidth: true
            Tx { text: pane.memory ? "BOUCLES" : "HOT CUES"; dim: true; size: 11; font.letterSpacing: 0.7; strong: true }
            Item { Layout.fillWidth: true }
            Tx {
                text: pane.launching ? "Départ programmé" : pane.live ? "MASTER" : pane.deck.playing ? "En lecture" : pane.ready ? "Prête" : "Vide"
                color: pane.launching ? pane.studio.amber : pane.live ? pane.studio.green : pane.studio.muted
                size: 11
                strong: pane.live
            }
            Tx { visible: pane.deck.pfl && pane.studio.state.independent; text: pane.studio.pflActive ? "PFL" : "PFL en attente"; color: pane.ink; size: 11; strong: true }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: pane.margin
            Layout.rightMargin: pane.margin
            spacing: pane.compact ? 3 : 5
            uniformCellSizes: true
            Btn {
                objectName: "memory" + pane.letter
                symbol: pane.memory ? "flag" : "loop"
                active: pane.memory
                toggle: true
                visible: pane.hasRanges || pane.memory
                tip: pane.memory ? "Revenir aux repères sur " + pane.letter : "Rappeler les boucles enregistrées sur " + pane.letter
                iconSize: pane.compact ? 14 : 17
                Layout.fillWidth: true
                Layout.minimumWidth: 19
                Layout.preferredHeight: pane.padHeight
                onClicked: {
                    pane.studio.armed = pane.channel
                    pane.studio.setBank(pane.channel, !pane.memory)
                }
            }
            Repeater {
                model: 8
                Btn {
                    id: pad
                    required property int index
                    objectName: "pad" + pane.letter + (index + 1)
                    text: showTime ? "" : String(index + 1)
                    readonly property var range: pane.deck.loops?.[index] || null
                    readonly property bool showTime: width >= 37 && height >= 38 && active
                    readonly property real timestamp: pane.memory ? range?.start ?? 0 : pane.deck.cues[index] ?? 0
                    enabled: pane.ready && (pane.memory ? !!range && !pane.studio.blocked(pane.channel)
                        : active || pane.studio.canEditDeck)
                    disabledReason: !pane.ready ? pane.absent : !pane.memory ? "Set figé · passer en Scène pour créer un brouillon"
                        : !range ? "Emplacement libre · enregistrer une boucle dans Préparation" : pane.blockedReason
                    active: pane.ready && (pane.memory ? !!range : pane.deck.cues[index] != null)
                    tip: pane.memory ? "Boucle " + (index + 1) + " · " + (range?.name || "Libre")
                        : (active ? "Rappeler " : "Créer ") + "le repère " + pane.letter + (index + 1)
                        + (active ? " à " + pane.studio.clock(pane.deck.cues[index] / pane.deck.rate, true) + (pane.studio.canEditDeck ? " · clic droit pour effacer" : "") : "")
                    hue: pane.ink
                    size: pane.compact ? 12 : 14
                    Layout.fillWidth: true
                    Layout.preferredHeight: pane.padHeight
                    Layout.minimumWidth: 19
                    Layout.preferredWidth: 32
                    onClicked: {
                        pane.studio.armed = pane.channel
                        pane.studio.pad(pane.channel, index)
                    }
                    Column {
                        visible: pad.showTime
                        anchors.centerIn: parent
                        spacing: 0
                        Tx {
                            text: String(pad.index + 1)
                            strong: true
                            size: pane.full ? 15 : 13
                            color: pane.ink
                            anchors.horizontalCenter: parent.horizontalCenter
                            Accessible.ignored: true
                        }
                        Tx {
                            text: pad.showTime ? pane.studio.clock(pad.timestamp / pane.deck.rate, pad.width >= 49) : ""
                            width: Math.max(0, pad.width - 6)
                            horizontalAlignment: Text.AlignHCenter
                            fontSizeMode: Text.HorizontalFit
                            minimumPixelSize: 10
                            size: pane.full ? 12 : 11
                            color: pane.studio.text
                            mono: true
                            anchors.horizontalCenter: parent.horizontalCenter
                            Accessible.ignored: true
                        }
                    }
                    Rectangle {
                        width: parent.width - 6
                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.bottom
                        height: 2
                        color: pane.ink
                        opacity: parent.active ? 1 : 0.14
                    }
                    TapHandler {
                        acceptedButtons: Qt.RightButton
                        enabled: pad.active && !pane.memory && pane.studio.canEditDeck
                        onTapped: pane.studio.pad(pane.channel, parent.index, true)
                    }
                }
            }
        }
    }
    DropArea {
        id: dropZone
        anchors.fill: parent
        onDropped: drop => pane.studio.dropTrack(pane.channel, drop)
    }
    Rectangle {
        anchors.fill: parent
        visible: dropZone.containsDrag
        color: Qt.alpha(border.color, 0.12)
        border.width: 2
        border.color: pane.studio.blocked(pane.channel) ? pane.studio.danger : pane.ink
    }
}

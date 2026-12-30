import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: bar
    required property Studio studio
    readonly property var snapshot: studio.state
    readonly property bool captureError: !!snapshot.captureError
    readonly property bool lowSpace: snapshot.recording && snapshot.captureAvailable != null && snapshot.captureAvailable < 10737418240
    readonly property int drafts: snapshot.draftCount ?? 0
    readonly property bool slim: width < 870
    readonly property bool compact: width < 1020
    readonly property bool tiny: Window.height < 575
    readonly property int notices: Number(!!snapshot.readOnly) + Number(studio.previewActive)
        + Number(drafts > 0) + Number(captureError) + Number(!!snapshot.importId)
    readonly property bool crowded: slim && notices > 0 || compact && notices > 1 || width < 1260 && notices > 2
    spacing: slim ? 5 : 8
    Rectangle { width: 7; height: 7; radius: 4; color: bar.snapshot.error ? bar.studio.danger : bar.snapshot.mode === "jack" ? bar.studio.green : bar.studio.amber }
    Btn {
        objectName: "previewStop"
        visible: bar.studio.previewActive
        symbol: "stop"
        iconSize: 13
        active: true
        size: 12
        Layout.preferredHeight: 26
        text: bar.compact ? "" : bar.studio.preview.loading ? "Chargement…" : "Arrêter prépa"
        tip: "Arrêter la préécoute de « " + (bar.studio.preview.title || "") + " » et rendre le casque au PFL · Ctrl+P"
        onClicked: bar.studio.send("previewStop")
    }
    Tx {
        visible: !!bar.snapshot.readOnly
        objectName: "readOnly"
        Layout.maximumWidth: bar.crowded ? 92 : 290
        text: bar.crowded ? "Lecture seule" : bar.slim ? "Lecture seule · temporaire" : "Lecture seule · bibliothèque temporaire"
        strong: true
        color: bar.studio.amber
        size: bar.compact ? 11 : 12
    }
    Btn {
        objectName: "drafts"
        visible: bar.drafts > 0
        symbol: "save"
        active: true
        hue: bar.studio.amber
        text: bar.compact ? String(bar.drafts) : bar.drafts + (bar.drafts > 1 ? " brouillons" : " brouillon")
        tip: "Examiner les " + bar.drafts + " modifications de scène non enregistrées"
        size: 12
        iconSize: 13
        Layout.preferredHeight: 26
        onClicked: bar.studio.safetyAt(0)
    }
    Btn {
        objectName: "captureAlert"
        visible: bar.captureError
        alert: true
        hue: bar.studio.danger
        text: "Erreur REC"
        tip: bar.snapshot.captureError || "État de l’enregistrement"
        size: 12
        Layout.preferredHeight: 26
        onClicked: bar.studio.safetyAt(2)
    }
    Btn {
        objectName: "cancelImport"
        visible: !!bar.snapshot.importId
        symbol: "close"
        text: bar.crowded ? "Import" : "Import en cours"
        size: 12
        iconSize: 13
        Layout.preferredHeight: 26
        tip: "Arrêter l’import et conserver les titres déjà indexés"
        property string ticket: ""
        onPressed: ticket = bar.snapshot.importId ?? ""
        onClicked: {
            const id = ticket
            if (id && id === bar.snapshot.importId)
                bar.studio.question("Arrêter l’import ?", "Les titres déjà indexés resteront dans la bibliothèque.",
                    "Arrêter l’import", () => bar.studio.send("cancelImport", 0, 0, id))
        }
    }
    Tx {
        objectName: "monitorStatus"
        readonly property string route: bar.studio.monitor
        text: route
        strong: true
        color: bar.studio.phonesLost ? bar.studio.danger : bar.studio.simulation || !bar.snapshot.independent
            ? bar.studio.amber : bar.studio.accent
        size: bar.compact ? 11 : 12
        Layout.preferredWidth: Math.min(implicitWidth, bar.slim ? 232 : bar.compact ? 260 : 340)
        Layout.minimumWidth: 0
        Accessible.name: route
        HoverHandler { id: monitorHover }
        ToolTip.visible: monitorHover.hovered && truncated
        ToolTip.text: route
    }
    Tx {
        id: message
        objectName: "status"
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        text: bar.studio.phonesLost ? "Vérifiez les sorties avant de reconnecter"
            : bar.snapshot.error ? bar.snapshot.notice || bar.snapshot.audioStatus : bar.snapshot.captureError ||
            (bar.lowSpace ? "Moins de 10 Gio libres · vérifiez le disque de capture" : bar.studio.hint
                || bar.studio.receipt || bar.studio.listeningHint || bar.snapshot.notice || bar.snapshot.audioStatus)
        color: bar.snapshot.error || bar.studio.phonesLost || bar.captureError ? bar.studio.danger
            : bar.lowSpace || text === bar.studio.listeningHint ? bar.studio.amber : bar.studio.text
        size: 12
        HoverHandler { id: statusHover }
        ToolTip.visible: statusHover.hovered && truncated
        ToolTip.text: text
    }
    Tx {
        visible: !!bar.snapshot.midi && !bar.crowded
        Layout.maximumWidth: bar.compact ? 100 : 210
        text: bar.snapshot.midi || ""
        size: 11
        dim: true
        HoverHandler { id: midiHover }
        ToolTip.visible: midiHover.hovered
        ToolTip.text: text
    }
    Btn { visible: bar.tiny || bar.studio.mode === 2; symbol: "search"; flat: true; height: 24; Layout.preferredHeight: 26; tip: "Rechercher · Ctrl+F"; onClicked: bar.studio.search() }
    Tx {
        objectName: "keyboardTarget"
        text: "Clavier " + bar.studio.letter(bar.studio.armed)
        color: bar.studio.deckColor(bar.studio.armed)
        size: 12
        strong: true
    }
    Btn { visible: !bar.crowded; symbol: "minus"; tip: "Dézoomer les bandes"; flat: true; iconSize: 13; Layout.preferredWidth: 27; Layout.preferredHeight: 26; enabled: bar.studio.span < 32; onClicked: bar.studio.span *= 2 }
    Tx { visible: !bar.crowded; text: bar.studio.span + " s"; Layout.preferredWidth: 25; horizontalAlignment: Text.AlignHCenter; size: 12; dim: true }
    Btn { visible: !bar.crowded; symbol: "plus"; tip: "Zoomer les bandes"; flat: true; iconSize: 13; Layout.preferredWidth: 27; Layout.preferredHeight: 26; enabled: bar.studio.span > 1; onClicked: bar.studio.span /= 2 }
    Tx {
        visible: !bar.slim && !bar.crowded
        text: bar.snapshot.rate / 1000 + " kHz  ·  " + bar.snapshot.quantum + " tr"
        dim: true
        size: 12
    }
    Tx {
        visible: !bar.crowded && (!bar.slim || bar.snapshot.load >= 75)
        Layout.preferredWidth: 68
        horizontalAlignment: Text.AlignRight
        text: "DSP " + Math.round(bar.snapshot.load) + " %"
        mono: true
        size: 12
        color: bar.snapshot.load >= 75 ? bar.studio.amber : bar.studio.muted
    }
    Tx {
        visible: !bar.slim || !bar.crowded || bar.snapshot.xruns > 0
        text: bar.snapshot.xruns + " xrun" + (bar.snapshot.xruns > 1 ? "s" : "")
        color: bar.snapshot.xruns ? bar.studio.danger : bar.studio.muted
        size: 12
    }
    Btn { symbol: "help"; text: bar.width >= 1280 && !bar.crowded ? "F1" : ""; size: 12; tip: "Raccourcis et gestes · F1"; flat: true; Layout.preferredHeight: 26; onClicked: bar.studio.help() }
}

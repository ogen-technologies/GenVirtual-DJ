#ifndef GVDJ_LAYOUT_PROBE_H
#define GVDJ_LAYOUT_PROBE_H
// Only instantiated on the GUI thread in the isolated ui-test build.
#include "ui_probe.h"
#include <QtQml/QQmlContext>
#include <QtQml/QQmlEngine>

// The real simulated session runs through the first mix. The routing tests
// below replace only Studio's QML bridge with a local object. Its private
// snapshot and command sink have no access to the controller or any device.
struct LayoutAudioFixture {
    QJSValue studio;
    QJSValue bridge;
    bool installed() const {
        return studio.isQObject() && bridge.isObject() && studio.property("bridge").strictlyEquals(bridge);
    }
    bool install(QQuickWindow *window, const QJSValue &initial) {
        auto *target = window->findChild<QObject *>(QStringLiteral("studio"));
        auto *context = target ? QQmlEngine::contextForObject(target) : nullptr;
        if (!context || !context->engine()) return false;
        auto *engine = context->engine();
        const auto make = engine->evaluate(QString::fromUtf8(R"JS(
            (function (original) {
                const s = JSON.parse(JSON.stringify(original))
                s.setName = "Scénario Qt"
                s.notice = "Périphériques fictifs · aucun son émis"
                s.error = false
                s.audio = {
                    destinations: [
                        { id:"test-1", label:"Casque USB de démonstration · sortie stéréo principale", muted:false },
                        { id:"test-2", label:"Sortie locale de test", muted:false }
                    ],
                    defaultId:"test-1", quick:false, activeLabel:"", opening:false,
                    problem:"", busy:false, scanning:false, settled:false, backend:"",
                    suggested:"desktop", hint:"", revision:"1"
                }
                return {
                    state:s, last:"", target:"", value:0,
                    snapshot:function() { return JSON.stringify(s) },
                    page:function() { return "[]" },
                    wave:function() { return "[]" },
                    command:function(name, deck, value, text) {
                        this.last = name
                        this.value = value
                        this.target = text
                    },
                    desktop:function() {
                        s.mode = "disarmed"
                        s.profile = "desktop"
                        s.testable = true
                        s.audio.problem = ""
                        s.audio.revision = "3"
                        s.audio.backend = "PipeWire-JACK"
                        s.ports = s.selectedPorts = [
                            "Komplete de test:playback_1", "Komplete de test:playback_2",
                            "Logitech de test:playback_FL", "Logitech de test:playback_FR"
                        ]
                    },
                    failedSession:function() {
                        s.mode = "disarmed"
                        s.ports = s.selectedPorts = []
                        s.testable = s.independent = false
                        s.testedMask = s.heardMask = 0
                        s.preview.playing = false
                        for (const deck of s.decks) deck.playing = false
                        s.audio.revision = "4"
                        s.audio.backend = ""
                        s.audio.settled = false
                        s.error = true
                        s.notice = s.audio.problem = "Pilote interrompu · reprise manuelle"
                    },
                    simulation:function() {
                        s.error = s.testable = false
                        s.mode = "simulation"
                        s.notice = "Simulation silencieuse"
                        s.ports = s.selectedPorts = []
                        s.audio.revision = "5"
                        s.audio.problem = ""
                        s.audio.defaultId = "test-3"
                        s.audio.destinations = [{id:"test-3",label:"Paire stéréo fictive",muted:false}]
                    },
                    opening:function() {
                        s.mode = "disarmed"
                        s.testable = true
                        s.profile = "stereo"
                        s.audio.opening = s.audio.busy = true
                        s.audio.revision = "6"
                        s.ports = s.selectedPorts = ["Virtuel:playback_FL", "Virtuel:playback_FR"]
                    },
                    trial:function() {
                        s.independent = true
                        s.safety = s.safety || {}
                        s.safety.trial = { profile:"desktop", indexed:0, started:false, running:false, seconds:3600 }
                        s.preview.playing = true
                        for (const deck of s.decks) {
                            deck.playing = true
                            deck.fx = 1
                            deck.wet = 0.3
                            deck.keyActive = true
                            deck.eq = [1, 1, 1]
                        }
                        s.decks[0].eq[0] = 0.9
                    }
                }
            })
        )JS"));
        if (!make.isCallable()) return false;
        studio = engine->newQObject(target);
        bridge = make.call({initial});
        if (bridge.isError() || !bridge.property("command").isCallable()) return false;
        studio.setProperty("bridge", bridge);
        return installed();
    }
    QJSValue frame() const { return bridge.property("state"); }
    QJSValue audio() const { return frame().property("audio"); }
    bool sent(const char *command, const char *target = "") const {
        return installed() && bridge.property("last").toString() == QString::fromLatin1(command)
            && bridge.property("target").toString() == QString::fromLatin1(target);
    }
};

inline bool checkHeader(QQuickWindow *window) {
    if (!window->flags().testFlag(Qt::FramelessWindowHint)) return false;
    auto *root = window->contentItem();
    auto *art = probeItem(root, QStringLiteral("brandArtwork"));
    const QString file = window->width() < 880 ? QStringLiteral("/genvirtual-dj-symbol.svg")
                                               : QStringLiteral("/genvirtual-dj.svg");
    if (!art || !art->isVisible() || art->property("status").toInt() != 1 // Image.Ready
        || !art->property("source").toUrl().path().endsWith(file)
        || art->property("paintedWidth").toReal() < 22) {
        qCritical("Logo absent ou inadapté à %d px", window->width());
        return false;
    }
    qreal edge = 0;
    const bool full = window->visibility() == QWindow::FullScreen;
    for (const auto *name : {"brand", "mode0", "mode1", "mode2", "routeStrip", "quantize",
                             "listenDefault", "outputs", "protect", "record", "stop", "options", "windowMinimize",
                             "windowMaximize", "windowClose", "exitFullScreen"}) {
        auto *item = probeItem(root, QString::fromLatin1(name));
        const auto id = QString::fromLatin1(name);
        if (id == "listenDefault" && item && !item->isVisible()) continue;
        const bool shown = id == "exitFullScreen" ? full : !id.startsWith("window") || !full;
        if (!item || item->isVisible() != shown) {
            qCritical("Visibilité incorrecte de %s", name);
            return false;
        }
        if (!shown) continue;
        const auto r = item->mapRectToScene(item->boundingRect());
        if (r.left() + 1 < edge || r.right() > window->width() || r.top() < 0 ||
            r.bottom() > 54 || r.width() < 22 || r.height() < 22) {
            qCritical("Cible %s, écran %d, bord précédent %.1f, cadre %.1f %.1f %.1f %.1f",
                      name,window->width(),edge,r.left(),r.top(),r.width(),r.height());
            return false;
        }
        edge = r.right();
    }
    for (int i = 0; i < 8; ++i) {
        auto *grip = probeItem(root,QStringLiteral("resizeGrip") + QString::number(i));
        if (!grip || grip->isVisible() != (window->visibility() == QWindow::Windowed)) return false;
    }
    return true;
}

inline void runLayoutProbe(QQuickWindow *window) {
    auto *timer = new QTimer(window);
    auto step = [window,timer,n=0,fixture=LayoutAudioFixture{}]() mutable {
        // Fail closed before sending any simulated audio interaction.
        if (n > 34 && !fixture.installed()) {
            timer->stop();
            qCritical("Le scénario audio Qt n’est plus isolé");
            QCoreApplication::exit(79);
            return;
        }
        auto item = [window](const char *id) { return probeItem(window->contentItem(),QString::fromLatin1(id)); };
        auto enabled = [&item](const char *id, bool expected) {
            auto *target = item(id);
            return target && target->isVisible() && target->isEnabled() == expected;
        };
        auto click = [window](const char *id) { return probeClick(window,QString::fromLatin1(id)); };
        auto proof = [window](const char *name) { return probeProof(window,QString::fromLatin1(name)); };
        auto key = [window](int k,Qt::KeyboardModifiers mods=Qt::NoModifier) {
            QKeyEvent press(QEvent::KeyPress,k,mods);
            QKeyEvent release(QEvent::KeyRelease,k,mods);
            QCoreApplication::sendEvent(window,&press);
            QCoreApplication::sendEvent(window,&release);
        };
        auto state = window->property("state").value<QJSValue>();
        const auto a = state.property("decks").property(0);
        const bool modal = window->property("popup").toBool();
        bool ok = true;
        switch (n) {
        case 0:
            ok = !QGuiApplication::windowIcon().pixmap(32,32).isNull()
                && !a.property("loaded").toBool() && checkHeader(window)
                && item("importEmpty") && item("importEmpty")->isVisible()
                && proof("vide");
            key(Qt::Key_F10);
            break;
        case 1:
            ok = modal && item("sets") && item("sets")->isVisible() && proof("menu");
            key(Qt::Key_End);
            ok = ok && item("helpMenu") && item("helpMenu")->hasActiveFocus();
            key(Qt::Key_Down);
            ok = ok && item("sets")->hasActiveFocus();
            key(Qt::Key_Escape);
            break;
        case 2:
            ok = !modal && click("exerciseEmpty");
            break;
        case 3:
            ok = modal && item("dismissConfirmation") && item("dismissConfirmation")->hasActiveFocus();
            key(Qt::Key_Return);
            break;
        case 4:
            ok = !modal && !a.property("loaded").toBool() && click("exerciseEmpty");
            break;
        case 5:
            ok = modal && click("acceptConfirmation");
            break;
        case 6:
            ok = !modal && a.property("loaded").toBool() && state.property("decks").property(1).property("loaded").toBool();
            window->resize(720,450);
            break;
        case 7:
            ok = checkHeader(window) && proof("petit") && click("options");
            break;
        case 8:
            ok = modal && proof("menu-compact");
            key(Qt::Key_Escape);
            window->resize(880,575);
            break;
        case 9:
            ok = !modal && checkHeader(window);
            window->resize(1080,675);
            break;
        case 10:
            ok = checkHeader(window);
            window->resize(1100,700);
            break;
        case 11:
            ok = checkHeader(window) && proof("portable");
            window->resize(1340,768);
            break;
        case 12:
            ok = checkHeader(window);
            window->resize(1510,900);
            break;
        case 13:
            ok = checkHeader(window) && click("windowMaximize");
            break;
        case 14:
            ok = window->visibility() == QWindow::Maximized && checkHeader(window);
            key(Qt::Key_F11);
            break;
        case 15:
            ok = window->visibility() == QWindow::FullScreen && checkHeader(window)
                && click("exitFullScreen");
            break;
        case 16:
            ok = window->visibility() == QWindow::Maximized && checkHeader(window) && click("windowMaximize");
            break;
        case 17:
            ok = window->visibility() == QWindow::Windowed && checkHeader(window);
            window->resize(1366,768);
            break;
        case 18: {
            auto *slider = item("faderA");
            if (slider) slider->forceActiveFocus(Qt::TabFocusReason);
            ok = slider && slider->hasActiveFocus();
            key(Qt::Key_F2);
            break;
        }
        case 19: {
            auto *percent = item("parameterPercent");
            auto *apply = item("parameterApply");
            ok = modal && percent && percent->hasActiveFocus() && apply && percent->setProperty("text", "102")
                && !apply->isEnabled() && percent->setProperty("text", "43,5") && apply->isEnabled();
            key(Qt::Key_Escape);
            break;
        }
        case 20:
            ok = !modal && a.property("fader").toNumber() == 1.;
            key(Qt::Key_F2);
            break;
        case 21: {
            auto *percent = item("parameterPercent");
            ok = modal && percent && percent->setProperty("text", "43,5") && proof("saisie");
            key(Qt::Key_Return);
            break;
        }
        case 22:
            ok = !modal && qAbs(a.property("fader").toNumber()-0.435) < 0.001;
            key(Qt::Key_1, Qt::AltModifier);
            key(Qt::Key_Space);
            break;
        case 23:
            ok = a.property("playing").toBool() && click("windowClose");
            break;
        case 24:
            ok = window->isVisible() && modal && a.property("playing").toBool() && proof("fermeture");
            key(Qt::Key_Escape);
            break;
        case 25:
            ok = !modal && a.property("playing").toBool() && click("stop");
            break;
        case 26:
            ok = !a.property("playing").toBool() && click("windowMinimize");
            break;
        case 27:
            ok = window->visibility() == QWindow::Minimized;
            window->showNormal();
            break;
        case 28: {
            auto *speed = item("speedB");
            if (speed) speed->forceActiveFocus(Qt::TabFocusReason);
            ok = checkHeader(window) && speed && speed->hasActiveFocus();
            key(Qt::Key_F2);
            break;
        }
        case 29: {
            auto *percent = item("parameterPercent");
            ok = modal && percent && percent->setProperty("text", QStringLiteral("−6,25"));
            key(Qt::Key_Return);
            break;
        }
        case 30: {
            auto *wave = item("mainWaveA");
            if (wave) wave->forceActiveFocus(Qt::TabFocusReason);
            ok = !modal && wave && wave->hasActiveFocus() &&
                qAbs(state.property("decks").property(1).property("speed").toNumber()-0.9375) < 0.0001;
            key(Qt::Key_PageUp);
            ok = ok && wave->property("seconds").toDouble() == 4.;
            key(Qt::Key_PageDown);
            ok = ok && wave->property("seconds").toDouble() == 8.;
            window->resize(1000,600);
            break;
        }
        case 31:
            ok = checkHeader(window);
            window->resize(1190,720);
            break;
        case 32: {
            auto *brand = item("brand");
            ok = checkHeader(window) && brand && click("brand");
            if (!ok) break;
            const auto pos = brand->mapToScene(brand->boundingRect().center());
            const auto global = window->mapToGlobal(pos.toPoint());
            // The platform sends the second press before MouseButtonDblClick.
            QMouseEvent second(QEvent::MouseButtonPress,pos,global,Qt::LeftButton,Qt::LeftButton,Qt::NoModifier);
            QCoreApplication::sendEvent(window,&second);
            QMouseEvent twice(QEvent::MouseButtonDblClick,pos,global,Qt::LeftButton,Qt::LeftButton,Qt::NoModifier);
            QCoreApplication::sendEvent(window,&twice);
            QMouseEvent release(QEvent::MouseButtonRelease,pos,global,Qt::LeftButton,Qt::NoButton,Qt::NoModifier);
            QCoreApplication::sendEvent(window,&release);
            break;
        }
        case 33:
            ok = window->visibility() == QWindow::Maximized && checkHeader(window) && click("windowMaximize");
            break;
        case 34:
            ok = window->visibility() == QWindow::Windowed && checkHeader(window) && !modal && !a.property("playing").toBool()
                && fixture.install(window, state);
            window->resize(720,450);
            break;
        case 35:
            ok = checkHeader(window) && state.property("audio").property("defaultId").toString() == "test-1"
                && proof("ecoute-fictive-compact") && click("listenDefault") && fixture.sent("listen", "test-1");
            fixture.audio().property("destinations").property(0).setProperty("muted", true);
            fixture.frame().property("decks").property(0).setProperty("playing", true);
            break;
        case 36:
            ok = checkHeader(window) && item("listenDefault") && !item("listenDefault")->isVisible()
                && click("outputs");
            break;
        case 37: {
            auto *selector = item("audioDestination");
            ok = modal && item("listenSelected") && !item("listenSelected")->isEnabled()
                && item("profile3") && item("profile3")->property("active").toBool()
                && proof("sortie-muette-fictive") && click("scanAudio") && fixture.sent("scanAudio")
                && selector && selector->isEnabled() && selector->property("displayText").toString().startsWith("Muet");
            if (ok) {
                selector->forceActiveFocus(Qt::TabFocusReason);
                key(Qt::Key_Down);
            }
            break;
        }
        case 38:
            ok = modal && click("stopReaders") && fixture.sent("stop")
                && click("listenSelected") && fixture.sent("listen", "test-2");
            fixture.frame().property("decks").property(0).setProperty("playing", false);
            fixture.frame().setProperty("mode", QStringLiteral("jack"));
            fixture.frame().setProperty("profile", QStringLiteral("stereo"));
            fixture.frame().setProperty("independent", false);
            fixture.frame().setProperty("master", 0.25);
            fixture.audio().setProperty("quick", true);
            fixture.audio().setProperty("activeLabel", QStringLiteral("Sortie locale de test"));
            fixture.audio().setProperty("backend", QStringLiteral("PipeWire-JACK"));
            break;
        case 39:
            ok = !modal && checkHeader(window) && item("outputs")->property("detail").toString() == "Sortie locale de test"
                && enabled("pflA", false);
            key(Qt::Key_F10);
            break;
        case 40:
            ok = modal && click("exercisesMenu");
            break;
        case 41: {
            auto *dialog = window->findChild<QObject *>(QStringLiteral("confirmation"));
            const auto text = dialog ? dialog->property("detail").toString() : QString();
            ok = modal && text.contains("Sortie locale de test") && text.contains("25 %") && proof("exercices-sortie-fictive");
            fixture.audio().setProperty("revision", QStringLiteral("2"));
            fixture.bridge.setProperty("last", QString());
            break;
        }
        case 42:
            ok = click("acceptConfirmation") && !fixture.sent("demo");
            fixture.frame().setProperty("mode", QStringLiteral("simulation"));
            fixture.audio().setProperty("quick", false);
            fixture.audio().setProperty("defaultId", QString());
            fixture.audio().property("destinations").setProperty("length", 0);
            fixture.audio().setProperty("problem", QStringLiteral("Aucune sortie de test"));
            window->resize(1366,768);
            break;
        case 43:
            ok = !modal && checkHeader(window) && !item("listenDefault")->isVisible() && click("outputs");
            break;
        case 44:
            ok = modal && enabled("listenSelected", false) && click("detectAudio") && fixture.sent("connect", "desktop");
            fixture.bridge.property("desktop").call();
            break;
        case 45:
            ok = modal && item("enableAudio") && !item("enableAudio")->isEnabled()
                && item("measureAudio") && !item("measureAudio")->isVisible()
                && proof("bureau-fictif") && click("test0") && fixture.sent("test");
            fixture.audio().setProperty("busy", true);
            break;
        case 46:
            ok = enabled("test0", false) && click("cancelAudioTest") && fixture.sent("cancelTest");
            fixture.audio().setProperty("busy", false);
            fixture.audio().setProperty("settled", true);
            fixture.frame().setProperty("testedMask", 15);
            fixture.frame().setProperty("heardMask", 7);
            break;
        case 47:
            ok = enabled("enableAudio", false) && click("heard3") && fixture.sent("heard")
                && fixture.bridge.property("value").toInt() == 3;
            fixture.frame().setProperty("heardMask", 15);
            break;
        case 48:
            ok = enabled("enableAudio", true) && click("enableAudio") && fixture.sent("arm");
            fixture.frame().setProperty("mode", QStringLiteral("jack"));
            fixture.frame().setProperty("testable", false);
            fixture.frame().setProperty("independent", false);
            break;
        case 49:
            ok = !modal && checkHeader(window) && item("outputs")->property("text").toString() == QStringLiteral("Façade active")
                && item("outputs")->property("detail").toString() == QStringLiteral("Casque coupé")
                && proof("perte-casque-fictive");
            key(Qt::Key_F10);
            break;
        case 50:
            ok = modal && item("exercisesMenu") && !item("exercisesMenu")->isEnabled() && click("safetyMenu");
            fixture.bridge.property("trial").call();
            break;
        case 51:
            ok = modal && click("safetyTab2") && enabled("beginTrial", false)
                && item("beginTrial")->property("disabledReason").toString().contains(QStringLiteral("égaliseur B"));
            fixture.frame().property("decks").property(1).property("eq").setProperty(2, 1.01);
            break;
        case 52: {
            ok = enabled("beginTrial", true);
            auto trial = fixture.frame().property("safety").property("trial");
            trial.setProperty("started", true);
            trial.setProperty("running", true);
            trial.setProperty("indexed", 42);
            break;
        }
        case 53:
            ok = enabled("beginTrial", false) && item("trialStatus")
                && item("trialStatus")->property("text").toString().contains("42");
            key(Qt::Key_Escape);
            fixture.bridge.property("failedSession").call();
            window->resize(720,450);
            break;
        case 54:
            ok = !modal && checkHeader(window) && click("outputs");
            break;
        case 55:
            ok = modal && enabled("enableAudio", false) && item("audioFeedback")
                && item("audioFeedback")->property("text").toString().contains("reprise manuelle")
                && proof("panne-session-fictive") && click("detectAudio") && fixture.sent("connect", "desktop");
            fixture.frame().setProperty("notice", QStringLiteral("Aucun serveur JACK disponible"));
            fixture.audio().setProperty("problem", QStringLiteral("Aucun serveur JACK disponible"));
            break;
        case 56:
            ok = modal && enabled("enableAudio", false) && item("audioFeedback")
                && item("audioFeedback")->property("text").toString().contains("JACK")
                && click("backToSimulation") && fixture.sent("disconnect");
            fixture.bridge.property("simulation").call();
            break;
        case 57:
            ok = !modal && checkHeader(window) && enabled("listenDefault", true) && click("outputs");
            break;
        case 58:
            ok = modal && click("listenSelected") && fixture.sent("listen", "test-3");
            fixture.bridge.property("opening").call();
            break;
        case 59:
            ok = modal && enabled("listenSelected", false) && enabled("stopReaders", true)
                && enabled("enableAudio", false) && proof("ouverture-fictive");
            key(Qt::Key_Space, Qt::ShiftModifier | Qt::ControlModifier);
            ok = ok && fixture.sent("stop");
            fixture.audio().setProperty("busy", false);
            fixture.audio().setProperty("opening", false);
            break;
        case 60:
            ok = modal && enabled("enableAudio", false) && fixture.sent("stop")
                && click("backToSimulation") && fixture.sent("disconnect");
            fixture.bridge.property("simulation").call();
            break;
        default:
            ok = !modal && checkHeader(window) && fixture.installed() && enabled("listenDefault", true);
            if (ok) {
                qInfo("Écoute, routage, alerte casque et banc vérifiés sans périphérique");
                qInfo("Fenêtre et premier mix vérifiés");
                timer->stop();
                QCoreApplication::exit(0);
                return;
            }
        }
        if (!ok) {
            qCritical("Échec du premier mix à l’étape %d · dialogue %d · fenêtre %d · focus %s · %s",n,
                      modal,window->visibility(),window->activeFocusItem() ? qPrintable(window->activeFocusItem()->objectName()) : "—",
                      qPrintable(state.property("notice").toString()));
            timer->stop();
            QCoreApplication::exit(80+n);
        }
        ++n;
    };
    QObject::connect(timer,&QTimer::timeout,window,step);
    timer->start(220);
}
#endif

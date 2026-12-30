#ifndef GVDJ_UI_PROBE_H
#define GVDJ_UI_PROBE_H
// Only built with the ui-test feature. A real Qt event loop and real QML
// bindings drive a private, simulated session with no external devices.
#include <QtCore/QThread>
#include <QtCore/QPointer>
#include <atomic>
#include <chrono>
#include <QtCore/QDir>
#include <QtCore/QFile>
#include <memory>
#include <QtGui/QKeyEvent>
#include <QtGui/QImage>
#include <QtQml/QJSValue>
#include <QtQuick/QQuickWindow>
#include <QtQuick/QQuickItem>

inline QQuickItem *probeItem(QQuickItem *item, const QString &name) {
    if (item->objectName() == name) return item;
    for (auto *child : item->childItems()) {
        if (auto *found = probeItem(child, name)) return found;
    }
    return nullptr;
}

// Match PFL feedback to the frame that synchronized the actual button.
// No QML, JS or QQuickItem is read from the rendering thread. The window
// owns the timer and connections. Frame stamps survive queued callbacks.
inline void measureFeedback(QQuickWindow *window) {
    using Clock = std::chrono::steady_clock;
    struct Probe {
        // GUI thread
        Clock::time_point start;
        int count = 0;
        bool wait = false;
        bool expected = false;
        // Transfer from GUI to rendering during synchronization.
        std::atomic<int> ready{0};
        // Rendering thread, or GUI for the software renderer.
        int ticket = 0;
        Clock::time_point sync;
    };
    auto p = std::make_shared<Probe>();
    auto *timer = new QTimer(window);
    QPointer<QQuickItem> button(probeItem(window->contentItem(),QStringLiteral("pflB")));
    if (!button || !button->isVisible() || !button->isEnabled()) {
        QCoreApplication::exit(60);
        return;
    }
    QObject::connect(timer, &QTimer::timeout, window, [window, p, button] {
        if (p->wait || !button) return;
        p->expected = !button->property("active").toBool();
        p->wait = true;
        QKeyEvent press(QEvent::KeyPress, Qt::Key_P, Qt::NoModifier);
        QKeyEvent release(QEvent::KeyRelease, Qt::Key_P, Qt::NoModifier);
        p->start = Clock::now();
        QCoreApplication::sendEvent(window, &press);
        QCoreApplication::sendEvent(window, &release);
    });
    QObject::connect(window, &QQuickWindow::afterAnimating, window, [p, button] {
        const bool changed = p->wait && button && button->isVisible()
            && button->property("active").toBool() == p->expected;
        p->ready.store(changed ? p->count + 1 : 0, std::memory_order_release);
    }, Qt::DirectConnection);
    QObject::connect(window, &QQuickWindow::beforeSynchronizing, window, [p] {
        p->sync = Clock::now();
        p->ticket = p->ready.load(std::memory_order_acquire);
    }, Qt::DirectConnection);
    QObject::connect(window, &QQuickWindow::frameSwapped, window, [window, p, timer] {
        if (!p->ticket) return;
        const auto swapped = Clock::now();
        const int ticket = p->ticket;
        const auto rendering = std::chrono::duration_cast<std::chrono::microseconds>(swapped - p->sync);
        p->ticket = 0;
        QMetaObject::invokeMethod(window, [p, timer, swapped, rendering, ticket] {
            if (!p->wait || ticket != p->count + 1) return;
            const auto elapsed = std::chrono::duration_cast<std::chrono::microseconds>(swapped - p->start);
            qInfo("PFL_US %lld", static_cast<long long>(elapsed.count()));
            qInfo("SYNC_SWAP_US %lld", static_cast<long long>(rendering.count()));
            p->wait = false;
            if (++p->count == 30) {
                timer->stop();
                QCoreApplication::exit(0);
            }
        }, Qt::QueuedConnection);
    }, Qt::DirectConnection);
    QTimer::singleShot(10000, window, [] { QCoreApplication::exit(61); });
    timer->setTimerType(Qt::PreciseTimer);
    timer->start(103);
}

inline bool probeClick(QQuickWindow *window, const QString &name) {
    auto *item = probeItem(window->contentItem(), name);
    if (!item || !item->isVisible() || !item->isEnabled()) {
        qCritical("Commande %s · présente %d, visible %d, active %d",
            qPrintable(name),!!item,item && item->isVisible(),item && item->isEnabled());
        return false;
    }
    auto pos = item->mapToScene(item->boundingRect().center());
    auto global = window->mapToGlobal(pos.toPoint());
    QMouseEvent down(QEvent::MouseButtonPress, pos, global, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
    QCoreApplication::sendEvent(window, &down);
    // Qt records the grab during dispatch. Constructing the release earlier
    // would leave it without the button that received the press.
    QMouseEvent up(QEvent::MouseButtonRelease, pos, global, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
    QCoreApplication::sendEvent(window, &up);
    return true;
}

// Proofs are opt-in. Tests run without a sound card, so the diagnostic
// capture must show the unarmed simulation and never connect to JACK.
inline bool probeProof(QQuickWindow *window, const QString &name) {
    const auto path = qEnvironmentVariable("GVDJ_UI_PROOFS");
    if (path.isEmpty()) return true;
    const QDir folder(path);
    if (!folder.isAbsolute() || !folder.exists()) return false;
    const auto image = window->grabWindow();
    QFile file(folder.filePath(name + QStringLiteral(".png")));
    return !image.isNull() && file.open(QIODevice::WriteOnly | QIODevice::NewOnly)
        && image.save(&file, "PNG") && file.flush();
}

inline void runProbe(QQuickWindow *window) {
    auto *timer = new QTimer(window);
    auto step = [window,timer,n=0,before=0.,renderer=window->property("waveRenderer").toString()]() mutable {
        auto state=window->property("state").value<QJSValue>();
        auto a=state.property("decks").property(0);
        auto b=state.property("decks").property(1);
        const auto preview=state.property("preview");
        auto key=[window](int k,Qt::KeyboardModifiers mods=Qt::NoModifier,const QString &text={}){
            QKeyEvent press(QEvent::KeyPress,k,mods,text);
            QKeyEvent release(QEvent::KeyRelease,k,mods,text);
            QCoreApplication::sendEvent(window,&press);
            QCoreApplication::sendEvent(window,&release);
        };
        bool ok=true;
        switch (n) {
            case 0:
                ok=a.property("loaded").toBool() && b.property("loaded").toBool()
                    && state.property("mode").toString()=="simulation";
                key(Qt::Key_Space);
                break;
            case 1:
                ok=a.property("playing").toBool();
                key(Qt::Key_2, Qt::AltModifier);
                key(Qt::Key_P);
                key(Qt::Key_Y);
                break;
            case 2:
                ok=b.property("pfl").toBool() && b.property("speed").toNumber()==0.9375;
                key(Qt::Key_Space);
                break;
            case 3:
                ok=b.property("playing").toBool() && a.property("live").toBool()
                    && !b.property("live").toBool() && probeProof(window,QStringLiteral("mix"));
                key(Qt::Key_L);
                break;
            case 4:
                ok=b.property("loop").toNumber()==4;
                before=a.property("pos").toNumber();
                QThread::msleep(2000);
                timer->start(350);
                break;
            case 5:
                qInfo("Après gel, delta de A %.0f trames, B en lecture %d",a.property("pos").toNumber()-before, b.property("playing").toBool());
                ok=a.property("pos").toNumber()-before>84000 && b.property("playing").toBool();
                key(Qt::Key_L);
                break;
            case 6:
                ok=b.property("loop").toNumber()==0;
                key(Qt::Key_I);
                break;
            case 7:
                ok=b.property("loopIn").isNumber();
                key(Qt::Key_O);
                break;
            case 8:
                ok=b.property("loop").toNumber()>0;
                key(Qt::Key_F,Qt::ControlModifier);
                break;
            case 9:
                ok=window->property("editing").toBool();
                key(Qt::Key_Space);
                key(Qt::Key_P);
                break;
            case 10:
                ok=b.property("playing").toBool() && b.property("pfl").toBool();
                key(Qt::Key_Escape);
                break;
            case 11:
                ok=probeClick(window, QStringLiteral("cross"));
                break;
            case 12:
                ok=state.property("cross").toNumber()>0.48 && state.property("cross").toNumber()<0.52
                    && b.property("live").toBool() && probeClick(window, QStringLiteral("faderA"));
                break;
            case 13:
                ok=a.property("fader").toNumber()>0.48 && a.property("fader").toNumber()<0.52;
                key(Qt::Key_Space,Qt::ShiftModifier | Qt::ControlModifier);
                break;
            case 14:
                ok=!a.property("playing").toBool() && !b.property("playing").toBool();
                key(Qt::Key_1, Qt::AltModifier);
                // Return to a known cue before the second half of the 16 s exercise.
                key(Qt::Key_2);
                key(Qt::Key_F, Qt::ControlModifier);
                break;
            case 15:
                ok=a.property("playing").toBool() && window->property("editing").toBool();
                key(Qt::Key_Space,Qt::ShiftModifier | Qt::ControlModifier);
                break;
            case 16:
                // In the search field Ctrl+Shift+Space must still stop A.
                ok=!a.property("playing").toBool() && window->property("editing").toBool();
                key(Qt::Key_Escape);
                key(Qt::Key_Space);
                key(Qt::Key_P, Qt::ControlModifier);
                break;
            case 17:
                ok=a.property("playing").toBool() && preview.property("playing").toBool()
                    && !b.property("playing").toBool() && b.property("pfl").toBool()
                    && probeClick(window, QStringLiteral("mode1"));
                before=a.property("pos").toNumber();
                break;
            case 18:
                ok=window->property("editingTrack").toBool() && probeClick(window, QStringLiteral("previewGain"))
                    && probeClick(window, QStringLiteral("previewTags"));
                key(Qt::Key_A, Qt::ControlModifier);
                key(Qt::Key_T, Qt::NoModifier, QStringLiteral("t"));
                break;
            case 19:
                // The QML snapshot has been refreshed several times since T.
                ok=window->property("editing").toBool() && preview.property("gain").toNumber()>0.48
                    && preview.property("gain").toNumber()<0.52;
                key(Qt::Key_A, Qt::NoModifier, QStringLiteral("a"));
                key(Qt::Key_G, Qt::NoModifier, QStringLiteral("g"));
                key(Qt::Key_Return);
                break;
            case 20:
                ok=preview.property("dirty").toBool() && preview.property("tags").toString()=="tag"
                    && a.property("pos").toNumber()>before && preview.property("playing").toBool();
                key(Qt::Key_Z,Qt::ControlModifier);
                break;
            case 21:
                ok=!preview.property("dirty").toBool() && preview.property("canRedo").toBool();
                key(Qt::Key_Z,Qt::ControlModifier | Qt::ShiftModifier);
                ok=ok && probeClick(window,QStringLiteral("editorTab4"))
                    && probeClick(window,QStringLiteral("previewOverview"));
                break;
            case 22:
                ok=preview.property("tags").toString()=="tag"
                    && preview.property("cues").property(2).isNumber()
                    && preview.property("pos").toNumber()>=384000
                    && probeProof(window,QStringLiteral("preparation"));
                key(Qt::Key_Z,Qt::ControlModifier);
                key(Qt::Key_P,Qt::ControlModifier);
                window->resize(720,450);
                break;
            case 23:
                ok=!preview.property("playing").toBool() && !preview.property("dirty").toBool()
                    && b.property("pfl").toBool() && a.property("playing").toBool()
                    && probeClick(window, QStringLiteral("editorTab2"));
                break;
            case 24:
                ok=probeProof(window,QStringLiteral("ancres-compact"))
                    && probeClick(window, QStringLiteral("anchorBeat"))
                    && probeClick(window, QStringLiteral("editorTab3"));
                break;
            case 25:
                ok=probeClick(window, QStringLiteral("loopName"))
                    && probeClick(window, QStringLiteral("previewPlay"));
                break;
            case 26:
                ok=preview.property("playing").toBool() && probeClick(window, QStringLiteral("outputs"));
                break;
            case 27: {
                auto *arm=probeItem(window->contentItem(),QStringLiteral("enableAudio"));
                ok=window->property("popup").toBool() && arm && !arm->isEnabled()
                    && probeProof(window,QStringLiteral("diagnostic-compact"));
                key(Qt::Key_Space,Qt::ShiftModifier | Qt::ControlModifier);
                window->resize(1366,768);
                break;
            }
            case 28:
                ok=!preview.property("playing").toBool() && !a.property("playing").toBool()
                    && !b.property("playing").toBool() && state.property("mode").toString()=="simulation"
                    && probeProof(window,QStringLiteral("diagnostic"))
                    && probeClick(window,QStringLiteral("closeAudio"));
                break;
            case 29:
                ok=!window->property("popup").toBool() && probeClick(window,QStringLiteral("mode0"));
                break;
            case 30:
                ok=probeClick(window,QStringLiteral("lists"));
                break;
            case 31:
                ok=window->property("popup").toBool() && probeClick(window,QStringLiteral("listName"));
                key(Qt::Key_D,Qt::NoModifier,QStringLiteral("d"));
                key(Qt::Key_J,Qt::NoModifier,QStringLiteral("j"));
                key(Qt::Key_Return);
                break;
            case 32:
                ok=state.property("playlists").property("length").toInt()>0
                    && probeProof(window,QStringLiteral("listes"))
                    && probeClick(window,QStringLiteral("collectionPage1"));
                window->resize(720,450);
                break;
            case 33:
                ok=probeProof(window,QStringLiteral("sets-compact")) && probeClick(window,QStringLiteral("setName"));
                key(Qt::Key_Escape);
                window->resize(1366,768);
                break;
            case 34:
                // Two validations in the same event turn cannot consume the old list.
                timer->start(190);
                ok=!window->property("popup").toBool();
                key(Qt::Key_F, Qt::ControlModifier);
                break;
            case 35: {
                ok=window->property("editing").toBool();
                key(Qt::Key_A, Qt::ControlModifier);
                key(Qt::Key_X, Qt::NoModifier, QStringLiteral("x"));
                key(Qt::Key_Return);
                key(Qt::Key_Return);
                key(Qt::Key_P, Qt::ControlModifier);
                auto *prepare=probeItem(window->contentItem(),QStringLiteral("prepare"));
                ok=ok && prepare && !prepare->isEnabled();
                break;
            }
            case 36:
                ok=state.property("queryText").toString()=="x"
                    && !state.property("queryPending").toBool() && state.property("total").toInt()==0
                    && !preview.property("playing").toBool() && !preview.property("loading").toBool()
                    && a.property("id").toString()=="demo-a" && b.property("id").toString()=="demo-b";
                key(Qt::Key_F, Qt::ControlModifier);
                break;
            case 37:
                key(Qt::Key_A, Qt::ControlModifier);
                key(Qt::Key_Backspace);
                key(Qt::Key_Return);
                break;
            case 38:
                ok=state.property("queryText").toString().isEmpty()
                    && !state.property("queryPending").toBool() && state.property("total").toInt()>=2;
                key(Qt::Key_F1);
                break;
            case 39:
                ok=window->property("popup").toBool() && probeProof(window,QStringLiteral("raccourcis"))
                    && probeClick(window, QStringLiteral("qwerty"))
                    && probeClick(window,QStringLiteral("bindplay"));
                key(Qt::Key_W, Qt::NoModifier, QStringLiteral("w"));
                key(Qt::Key_Escape);
                break;
            case 40:
                ok=!window->property("popup").toBool();
                key(Qt::Key_1, Qt::AltModifier);
                key(Qt::Key_2, Qt::AltModifier | Qt::ControlModifier);
                key(Qt::Key_Minus);
                key(Qt::Key_W, Qt::NoModifier, QStringLiteral("w"));
                break;
            case 41: {
                auto *stop=probeItem(window->contentItem(),QStringLiteral("stop"));
                ok=stop && a.property("playing").toBool() && !b.property("playing").toBool()
                    && a.property("cues").property(5).isNull();
                if (stop) stop->forceActiveFocus(Qt::TabFocusReason);
                key(Qt::Key_Space);
                break;
            }
            case 42:
                ok=a.property("playing").toBool();
                key(Qt::Key_F1);
                break;
            case 43:
                // Restore the profile before the next benchmark invocation.
                ok=probeClick(window,QStringLiteral("bindplay"));
                key(Qt::Key_Space);
                ok=ok && probeClick(window,QStringLiteral("azerty"));
                key(Qt::Key_Space,Qt::ShiftModifier | Qt::ControlModifier);
                key(Qt::Key_Escape);
                window->resize(720,450);
                break;
            case 44:
                ok=!a.property("playing").toBool() && !window->property("popup").toBool()
                    && probeClick(window,QStringLiteral("mode2"));
                break;
            case 45:
                ok=probeClick(window,QStringLiteral("toolsA"));
                break;
            case 46: {
                auto *lock=probeItem(window->contentItem(),QStringLiteral("keyLock"));
                ok=lock && lock->isVisible() && probeProof(window,QStringLiteral("platine-compact"))
                    && probeClick(window,QStringLiteral("closeTools"));
                break;
            }
            case 47:
                ok=probeClick(window,QStringLiteral("mode0")) && probeClick(window,QStringLiteral("options"));
                break;
            case 48: {
                auto *midi=probeItem(window->contentItem(),QStringLiteral("midiMenu"));
                auto *safety=probeItem(window->contentItem(),QStringLiteral("safetyMenu"));
                ok=midi && midi->isVisible() && safety && safety->isVisible()
                    && probeClick(window,QStringLiteral("curve"));
                break;
            }
            case 49:
                ok=state.property("sharp").toBool() && probeClick(window,QStringLiteral("options"));
                break;
            case 50:
                ok=probeClick(window,QStringLiteral("cutMenu"));
                break;
            case 51:
                ok=probeClick(window,QStringLiteral("cutIn")) && probeClick(window,QStringLiteral("applyCut"));
                break;
            case 52:
                ok=state.property("cutIn").toNumber()>0.12 && state.property("cutIn").toNumber()<0.13
                    && probeClick(window,QStringLiteral("options"));
                break;
            case 53:
                ok=probeClick(window,QStringLiteral("curve"));
                window->setProperty("waveRenderer",QStringLiteral("shape"));
                break;
            case 54: {
                auto *shape=probeItem(window->contentItem(),QStringLiteral("waveShape0"));
                ok=shape && shape->isVisible() && probeProof(window,QStringLiteral("ondes-shape"))
                    && probeClick(window,QStringLiteral("options"));
                window->setProperty("waveRenderer",QStringLiteral("canvas"));
                break;
            }
            case 55: {
                auto *shape=probeItem(window->contentItem(),QStringLiteral("waveShape0"));
                ok=shape && !shape->isVisible() && probeClick(window,QStringLiteral("midiMenu"));
                window->setProperty("waveRenderer",renderer);
                break;
            }
            case 56: {
                auto *midi=window->findChild<QObject *>(QStringLiteral("midiPanel"));
                ok=midi && midi->property("visible").toBool() && probeProof(window,QStringLiteral("midi-compact"));
                key(Qt::Key_Escape);
                break;
            }
            case 57:
                ok=!window->property("popup").toBool() && probeClick(window,QStringLiteral("options"));
                break;
            case 58:
                ok=probeClick(window,QStringLiteral("safetyMenu"));
                break;
            case 59: {
                auto *safety=window->findChild<QObject *>(QStringLiteral("safetyPanel"));
                ok=safety && safety->property("visible").toBool() && probeProof(window,QStringLiteral("suivi-compact"));
                key(Qt::Key_Escape);
                break;
            }
            case 60:
                key(Qt::Key_F1);
                break;
            case 61:
                ok=probeClick(window,QStringLiteral("licenseTab"));
                break;
            case 62: {
                auto *notice=probeItem(window->contentItem(),QStringLiteral("licenseNotice"));
                const auto text=notice ? notice->property("text").toString() : QString();
                ok=notice && notice->isVisible() && text.contains("GPL-3.0-or-later")
                    && text.contains("END OF TERMS AND CONDITIONS")
                    && probeProof(window,QStringLiteral("licence-compact"));
                key(Qt::Key_End);
                break;
            }
            case 63: {
                auto *notice=probeItem(window->contentItem(),QStringLiteral("licenseNotice"));
                ok=notice && notice->mapToScene(QPointF(0,0)).y() < -window->height()
                    && probeProof(window,QStringLiteral("licence-fin"));
                key(Qt::Key_Escape);
                window->resize(1366,768);
                break;
            }
            default:
                ok=!a.property("playing").toBool() && !b.property("playing").toBool()
                    && !state.property("sharp").toBool() && !window->property("popup").toBool();
                if (ok) {
                    timer->stop();
                    qInfo("Parcours clavier, gel Qt, PFL et arrêt vérifiés");
                    qInfo("Fiche indépendante, listes et arrêt modal vérifiés");
                    qInfo("Recherche différée, deux profils clavier et coupe compacte vérifiés");
                    qInfo("Ondes Shape et Canvas, panneaux MIDI et suivi vérifiés");
                    key(Qt::Key_1, Qt::AltModifier);
                    key(Qt::Key_Space);
                    key(Qt::Key_2, Qt::AltModifier);
                    key(Qt::Key_Space);
                    measureFeedback(window);
                }
        }
        if (!ok) {
            qCritical("Échec du parcours Qt à l’étape %d · A %d B %d fiche %d modifiée %d · %s",
                n,a.property("playing").toBool(),b.property("playing").toBool(),
                preview.property("playing").toBool(),preview.property("dirty").toBool(),
                qPrintable(state.property("notice").toString()));
            timer->stop();
            QCoreApplication::exit(10+n);
        }
        ++n;
    };
    QObject::connect(timer,&QTimer::timeout,window,step);
    timer->start(300);
}
#endif

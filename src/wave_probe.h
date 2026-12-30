#ifndef GVDJ_WAVE_PROBE_H
#define GVDJ_WAVE_PROBE_H

#include "ui_probe.h"
#include <QtCore/QElapsedTimer>
#include <QtCore/QTimer>
#include <QtGui/QMouseEvent>
#include <algorithm>
#include <cmath>

// Test-only, on the GUI thread. Drive the actual event handlers and inspect
// the published transport snapshot. No writes to QML or the controller.
class WaveProbe final : public QObject {
    QQuickWindow *window;
    QTimer timer;
    QElapsedTimer elapsed;
    int step = 0;
    const char *waiting = "chargement des exercices";
    QPointF pointer;
    Qt::KeyboardModifiers modifiers;
    double expected = 0, restA = 0, restB = 0, frame = 0, scheduled = 0;
    static constexpr double ratio = 120. / 128.;

    QQuickItem *band(int deck) const {
        return probeItem(window->contentItem(), deck ? QStringLiteral("mainWaveB") : QStringLiteral("mainWaveA"));
    }

    void fail(const char *why) {
        timer.stop();
        const auto s = window->property("state").value<QJSValue>();
        qCritical("Ondes · étape %d (%s) · %s · trame %.0f · cible %.3f · départ %.0f · %s",
                  step, waiting, why, s.property("frame").toNumber(), expected, scheduled,
                  qPrintable(s.property("notice").toString()));
        for (int i = 0; i < 2; ++i) {
            const auto d = s.property("decks").property(i);
            auto *wave = band(i);
            qCritical("%c · pos %.3f · vitesse %.7f · lecture %d · façade %d · attente %s · aperçu %.3f · geste %s",
                      'A' + i, d.property("pos").toNumber(), d.property("speed").toNumber(),
                      d.property("playing").toBool(), d.property("live").toBool(),
                      qPrintable(d.property("pending").toString()), wave ? wave->property("target").toDouble() : -1.,
                      wave ? qPrintable(wave->property("dragLabel").toString()) : "bande absente");
        }
        QCoreApplication::exit(150 + step);
    }

    void next(const char *what) {
        waiting = what;
        elapsed.restart();
        ++step;
    }

    void key(int code, Qt::KeyboardModifiers mods = Qt::NoModifier) {
        QKeyEvent press(QEvent::KeyPress, code, mods);
        QCoreApplication::sendEvent(window, &press);
        QKeyEvent release(QEvent::KeyRelease, code, mods);
        QCoreApplication::sendEvent(window, &release);
    }

    void mouse(QEvent::Type type) {
        QMouseEvent event(type, pointer, window->mapToGlobal(pointer.toPoint()),
                          type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton,
                          type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton, modifiers);
        QCoreApplication::sendEvent(window, &event);
    }

    void release() { mouse(QEvent::MouseButtonRelease); }

    // Measure the scale BEFORE pressing. Starting away from the head makes
    // an accidental absolute seek distinguishable from a relative drag.
    bool drag(int deck, int pixels, bool fine = false, bool nudge = false) {
        auto *wave = band(deck);
        const double scale = wave->property("scaleX").toDouble();
        const double start = wave->property("head").toDouble();
        expected = std::clamp(start - pixels / scale / (fine ? 10. : 1.),
                              0., wave->property("length").toDouble() - 1.);
        pointer = wave->mapToScene(QPointF(qRound(wave->width() * .61), qRound(wave->height() / 2)));
        modifiers = fine ? Qt::ShiftModifier : Qt::NoModifier;
        mouse(QEvent::MouseButtonPress);
        pointer.rx() += pixels;
        mouse(QEvent::MouseMove);
        const double bend = wave->property("bend").toDouble();
        return wave->property("dragging").toBool() && !wave->property("dragLabel").toString().isEmpty()
            && wave->property("fine").toBool() == fine && wave->property("nudgeOnly").toBool() == nudge
            && (nudge ? bend > 0 && bend <= .120001
                      : std::abs(wave->property("target").toDouble() - expected) < .01);
    }

    void tick() {
        const auto s = window->property("state").value<QJSValue>();
        const auto a = s.property("decks").property(0);
        const auto b = s.property("decks").property(1);
        const auto queue = b.property("pendingActions");
        const double now = s.property("frame").toNumber();
        const double x = a.property("pos").toNumber(), y = b.property("pos").toNumber();
        const double va = a.property("speed").toNumber(), vb = b.property("speed").toNumber();
        const bool playA = a.property("playing").toBool(), playB = b.property("playing").toBool();
        const bool quantize = s.property("quantize").toBool();
        const auto near = [](double x, double y) { return std::abs(x - y) < .01; };
        const auto click = [this](const char *name) { return probeClick(window, QString::fromLatin1(name)); };
        if (elapsed.elapsed() > 5000) return fail("délai dépassé");
        if (!a.property("loaded").toBool() || !b.property("loaded").toBool()) return;
        if (s.property("mode").toString() != "simulation" || !s.property("protected").toBool())
            return fail("session de simulation protégée requise");
        for (int i = 0; i < 2; ++i) {
            auto *wave = band(i);
            if (!wave || !wave->isVisible() || !wave->isEnabled() || wave->width() < 800
                || !(wave->property("scaleX").toDouble() > 0)) return;
        }
        switch (step) {
        case 0:
            // The proof session seeks to the middle after both loads are adopted.
            if (x != a.property("len").toNumber() / 2 || y != b.property("len").toNumber() / 2) return;
            if (playA || playB || quantize || va != 1 || vb != 1
                || a.property("bpm").toNumber() != 120 || b.property("bpm").toNumber() != 128)
                return fail("état initial inattendu");
            restA = x;
            if (!drag(0, -146)) return fail("gauche A sans avance immédiate");
            next("aperçu immobile en pause");
            break;
        case 1:
            if (elapsed.elapsed() < 100) return;
            if (!near(x, restA) || playA || !near(band(0)->property("target").toDouble(), expected))
                return fail("lecture déplacée avant le relâchement");
            if (!probeProof(window, QStringLiteral("glissement"))) return fail("capture impossible");
            release();
            next("déplacement A vers l’avant");
            break;
        case 2:
            if (!near(x, expected)) return;
            if (!drag(0, 57)) return fail("droite A sans recul immédiat");
            release();
            next("déplacement A vers l’arrière");
            break;
        case 3:
            if (!near(x, expected)) return;
            if (!drag(0, -83, true)) return fail("Maj ne divise pas le déplacement par dix");
            release();
            next("position fine");
            break;
        case 4: {
            if (!near(x, expected)) return;
            restA = x;
            if (!drag(0, -80)) return fail("prise avant annulation");
            modifiers = Qt::ControlModifier;
            pointer.rx() -= 6;
            mouse(QEvent::MouseMove);
            const auto destination = restA + 86 / band(0)->property("scaleX").toDouble();
            if (!near(band(0)->property("target").toDouble(), std::round(destination / 24000.) * 24000.))
                return fail("calage Ctrl sur le temps le plus proche");
            key(Qt::Key_Escape);
            if (band(0)->property("dragging").toBool()) return fail("Échap ignoré");
            release();
            next("annulation par Échap");
            break;
        }
        case 5:
            if (elapsed.elapsed() < 130) return;
            if (!near(x, restA)) return fail("déplacement après annulation");
            key(Qt::Key_Home);
            next("début du titre");
            break;
        case 6:
            if (x != 0) return;
            if (!drag(0, 276) || expected != 0) return fail("borne basse");
            release();
            key(Qt::Key_End);
            next("fin du titre au clavier");
            break;
        case 7:
            if (!near(x, a.property("len").toNumber() - 1)) return;
            if (!drag(0, -60) || expected != x) return fail("borne haute");
            release();
            key(Qt::Key_Home);
            next("retour au début");
            break;
        case 8: {
            if (x != 0) return;
            auto *wave = band(0);
            const int at = qRound(wave->property("cursorX").toDouble()) + 91;
            expected = wave->property("origin").toDouble() + at / wave->property("scaleX").toDouble();
            modifiers = Qt::NoModifier;
            pointer = wave->mapToScene(QPointF(at, qRound(wave->height() / 2)));
            mouse(QEvent::MouseButtonPress);
            release();
            next("saut absolu au clic");
            break;
        }
        case 9:
            if (!near(x, expected)) return;
            restA = x;
            // An off-grid position distinguishes an exact launch from a
            // quantized jump of the source head (one beat of B = 22500).
            if (!drag(1, -qRound(30000 * band(1)->property("scaleX").toDouble())))
                return fail("glissement de B");
            release();
            next("position hors temps sur B");
            break;
        case 10:
            if (!near(y, expected)) return;
            restB = y;
            if (!near(x, restA) || playA || playB || !click("syncA")) return fail("Sync A en pause");
            qInfo("Glissements, clic, bornes et annulation vérifiés");
            next("tempo de A sur B");
            break;
        case 11:
            if (std::abs(va - 1. / ratio) > 1e-6) return;
            if (!near(x, restA) || !near(y, restB) || playA || playB || !click("speedA"))
                return fail("Sync A a déplacé une tête");
            key(Qt::Key_Return);
            next("vitesse nominale A");
            break;
        case 12:
            if (va != 1) return;
            if (!click("syncB")) return fail("Sync B en pause");
            next("tempo de B sur A");
            break;
        case 13:
            if (vb != ratio) return;
            if (!near(x, restA) || !near(y, restB) || playA || playB || !click("speedB"))
                return fail("Sync B a déplacé une tête");
            key(Qt::Key_Return);
            next("vitesse nominale B");
            break;
        case 14:
            if (vb != 1) return;
            if (!click("playA")) return fail("lecture A");
            next("façade A");
            break;
        case 15:
            if (!playA || !a.property("live").toBool()) return;
            restA = x;
            frame = now;
            if (!drag(0, -150, false, true)) return fail("calage temporaire protégé");
            next("avance temporaire sans saut");
            break;
        case 16:
            if (now - frame < 6400) return;
            if (!(x - restA > now - frame + 1 && x - restA <= (now - frame) * 1.121) || va != 1)
                return fail("vitesse temporaire absente ou saut en façade");
            release();
            frame = now;
            next("fin de la rampe de calage");
            break;
        case 17:
            if (now - frame < 7200) return;
            if (band(0)->property("dragging").toBool() || band(0)->property("bend").toDouble() != 0)
                return fail("calage toujours actif");
            frame = now;
            restA = x;
            next("retour à la vitesse nominale");
            break;
        case 18:
            if (now - frame < 4800) return;
            if (!near(x - restA, now - frame) || va != 1 || !click("quantize"))
                return fail("dérive après relâchement");
            qInfo("Tempo en pause et calage protégé vérifiés");
            next("demande à la mesure");
            break;
        case 19:
            if (!quantize || std::fmod(x, 96000.) > 48000.) return;
            if (!click("launchBarB")) return fail("départ à la mesure inaccessible");
            next("mesure en attente");
            break;
        case 20:
        case 23:
        case 29:
        case 31: {
            const bool bar = step == 20 || step == 29;
            const double period = bar ? 96000. : 24000.;
            if (playB || !near(y, restB)) return fail("départ prématuré de B");
            if (queue.property("length").toInt() != 1) return;
            // Let the countdown and its buttons complete a layout pass.
            if (step == 20 && elapsed.elapsed() < 130) return;
            const auto action = queue.property(0);
            scheduled = action.property("frame").toNumber();
            const double remaining = period - std::fmod(x, period);
            if (action.property("launch").toString() != (bar ? "bar" : "beat")
                || !(scheduled > now && std::abs((scheduled - now) - remaining) <= 1.01))
                return fail("mauvaise frontière rythmique");
            auto *toggle = probeItem(window->contentItem(), bar ? QStringLiteral("launchBarB")
                                                               : QStringLiteral("launchBeatB"));
            if (!toggle || !toggle->isVisible() || !toggle->isEnabled()
                || !toggle->property("active").toBool() || toggle->property("text").toString() != "Annuler")
                return fail("annulation du départ non signalée");
            if (step == 20) {
                auto *marker = probeItem(window->contentItem(), QStringLiteral("launchMarkerA"));
                const double hit = action.property("referenceFrame").toNumber();
                const double markerX = (hit - band(0)->property("origin").toDouble())
                    * band(0)->property("scaleX").toDouble();
                if (!near(hit, x + remaining) || !marker || !marker->isVisible()
                    || std::abs(marker->x() - markerX) > .51)
                    return fail("marqueur de départ décalé");
                if (!probeProof(window, QStringLiteral("depart-mesure"))) return fail("capture du départ impossible");
                if (!click("launchBarB")) return fail("annulation inaccessible");
            }
            if (step == 29) key(Qt::Key_Escape);
            next(bar ? "mesure annulée" : "départ effectif au temps");
            break;
        }
        case 21:
            if (playB || !near(y, restB)) return fail("mesure annulée exécutée");
            if (now < scheduled + 256 || queue.property("length").toInt() != 0) return;
            if (!click("quantize")) return fail("désactivation de la quantification");
            next("départ indépendant de la quantification");
            break;
        case 22:
            // Leave enough time for the UI to publish the pending receipt.
            if (quantize || std::fmod(x, 24000.) > 6400.) return;
            if (!click("launchBeatB")) return fail("départ au temps inaccessible");
            next("temps en attente");
            break;
        case 24:
        case 32:
            if (now <= scheduled || !playB) return;
            expected = restB + (now - scheduled) * ratio;
            if (vb != ratio || !near(y, expected) || queue.property("length").toInt() != 0)
                return fail("le départ a modifié la trame source ou le tempo");
            if (step == 32) {
                key(Qt::Key_Space, Qt::ControlModifier | Qt::ShiftModifier);
                next("arrêt au clavier");
                break;
            }
            if (!click("syncB")) return fail("Sync B en lecture");
            next("alignement de phase de B hors façade");
            break;
        case 25:
            if (std::abs(std::remainder(x / 24000. - y / 22500., 1.)) > .0001) return;
            if (!playA || !playB || vb != ratio || b.property("live").toBool()
                || !drag(1, -96)) return fail("déplacement en lecture sur B");
            next("aperçu de B en lecture");
            break;
        case 26:
            if (elapsed.elapsed() < 80) return;
            if (!near(band(1)->property("target").toDouble(), expected))
                return fail("la cible en lecture a dérivé");
            release();
            frame = now;
            next("reprise depuis le déplacement");
            break;
        case 27:
            if (now - frame < 4800) return;
            if (!playB || y <= expected || y > expected + (now - frame) * ratio + 1)
                return fail("reprise de B au mauvais endroit");
            qInfo("Mesure annulée, départ au temps et phase vérifiés");
            if (!click("playB")) return fail("pause de B");
            next("préparation du départ au clavier");
            break;
        case 28:
            if (playB || std::fmod(x, 96000.) > 60000.) return;
            restB = y;
            key(Qt::Key_Return, Qt::ShiftModifier);
            next("Maj+Entrée");
            break;
        case 30:
            if (playB || !near(y, restB)) return fail("Échap ignoré avant le départ");
            if (queue.property("length").toInt() != 0 || std::fmod(x, 24000.) > 6400.) return;
            key(Qt::Key_Space, Qt::ShiftModifier);
            next("Maj+Espace");
            break;
        default:
            if (playA || playB) return;
            timer.stop();
            qInfo("Départs et annulation au clavier vérifiés");
            QCoreApplication::exit(0);
        }
    }

public:
    explicit WaveProbe(QQuickWindow *w) : QObject(w), window(w) {
        QObject::connect(&timer, &QTimer::timeout, this, [this] { tick(); });
        elapsed.start();
        timer.setTimerType(Qt::PreciseTimer);
        timer.start(18);
    }
};

inline void runWaveProbe(QQuickWindow *window) { new WaveProbe(window); }
#endif

#ifndef GVDJ_STAGE_PROBE_H
#define GVDJ_STAGE_PROBE_H
#include "ui_probe.h"
#include <QtCore/QElapsedTimer>
#include <QtQuick/QSGRendererInterface>
#include <array>
#include <cmath>

// A private simulation with real window events. No direct writes to the
// controller or audio clock. The window owns the test lifetime.
class StageProbe final : public QObject {
    QQuickWindow *window;
    QTimer timer;
    QElapsedTimer elapsed;
    int step = 0;
    const bool compact;
    const bool workload = qEnvironmentVariableIsSet("GVDJ_UI_50K");
    const bool stress = qEnvironmentVariable("GVDJ_UI_50K") == QStringLiteral("stress");
    double point = 0, target = 0;
    const std::array<const char *, 7> fixed = {
        "playA", "playB", "pflA", "pflB", "faderA", "faderB", "cross"
    };
    std::array<QRectF, 7> before;

    QQuickItem *item(const char *id) const {
        return probeItem(window->contentItem(), QString::fromLatin1(id));
    }
    bool stable() {
        for (size_t i = 0; i < fixed.size(); ++i) {
            auto *it = item(fixed[i]);
            if (!it || !it->isVisible()) return false;
            const auto r = it->mapRectToScene(it->boundingRect());
            if (r.isEmpty() || r.left() < 0 || r.top() < 0
                || r.right() > window->width() || r.bottom() > window->height()) return false;
            if (step == 1) before[i] = r;
            else if (before[i] != r) {
                qCritical("Déplacement de %s", fixed[i]);
                return false;
            }
        }
        return true;
    }
    void key(int code, Qt::KeyboardModifiers mods = Qt::NoModifier, const QString &text = {}) {
        QKeyEvent press(QEvent::KeyPress, code, mods, text);
        QCoreApplication::sendEvent(window, &press);
        QKeyEvent release(QEvent::KeyRelease, code, mods, text);
        QCoreApplication::sendEvent(window, &release);
    }
    void fail(const char *reason) {
        timer.stop();
        auto s = window->property("state").value<QJSValue>();
        auto *focus = window->activeFocusItem();
        qCritical("Scène %dx%d · étape %d · %s · focus %s · %s",
            window->width(), window->height(), step, reason,
            focus ? qPrintable(focus->objectName()) : "-", qPrintable(s.property("notice").toString()));
        QCoreApplication::exit(180 + step);
    }
    bool proof(const char *label) const {
        return probeProof(window, QString::fromLatin1(label)
            + (compact ? QStringLiteral("-compact") : QString()));
    }
    // Outside timed samples, exercise both sides of the page boundary.
    // Inject a lost selection as if another query had replaced the page.
    int pagination = 0;
    QString previousKey;
    void pageBoundary() {
        auto *row = item("stageResult");
        auto *library = item("catalogue");
        auto *load = item("stageLoadB");
        if (!row || !library || !load) return fail("pagination inaccessible");
        const auto rank = row->property("rank").toString();
        switch (pagination) {
        case 0:
            key(Qt::Key_Down);
            key(Qt::Key_End);
            break;
        case 1:
            if (rank != QStringLiteral("50/50002")) return;
            previousKey = library->property("selected").toString();
            key(Qt::Key_Down);
            if (load->isEnabled()) return fail("chargement possible entre deux pages");
            break;
        case 2:
            if (rank != QStringLiteral("51/50002")) return;
            if (previousKey.isEmpty() || !library->setProperty("selected", previousKey)
                || !row->property("rank").toString().isEmpty() || load->isEnabled())
                return fail("sélection périmée réaffectée");
            key(Qt::Key_Down);
            key(Qt::Key_Up);
            break;
        case 3:
            if (rank != QStringLiteral("50/50002")) return;
            if (library->property("selected").toString() != previousKey) return fail("retour de page");
            key(Qt::Key_F, Qt::ControlModifier);
            break;
        }
        ++pagination;
    }
    // Software scene graph only. Inspect the bound controls on the GUI
    // thread before synchronization, then acknowledge that frame at swap.
    // A result and a PFL outline may reach the display in different frames.
    int runs = 0;
    int withImport = 0, withBothKeys = 0, overlap = 0, direct = 0, gestures = 0;
    bool dragging = false;
    // Test build only. Use Studio's normal command path. Qt still owns the
    // selection, handling of pointer events, and every displayed snapshot.
    bool setupWorkload() {
        const QDir folder(qEnvironmentVariable("GVDJ_UI_LOAD_DIR"));
        auto *target = window->findChild<QObject *>(QStringLiteral("studio"));
        auto *ctx = target ? QQmlEngine::contextForObject(target) : nullptr;
        if (!ctx || !ctx->engine() || !folder.isAbsolute()
            || !folder.exists(QStringLiteral("import/01.wav"))
            || folder.exists(QStringLiteral("essai.wav"))) return false;
        auto studio = ctx->engine()->newQObject(target);
        auto send = studio.property("send");
        auto set = [&](const char *name, int d, double v, const QString &detail = {}) {
            return !send.callWithInstance(studio, {QString::fromLatin1(name), d, v, detail}).isError();
        };
        for (int d = 0; d < 2; ++d) {
            if (!set("loop", d, 4.) || !set("speed", d, d ? 1.125 : .9375)
                || !set("keyLock", d, 0.) || !set("low", d, .85)
                || !set("fx", d, d ? 3 : 1) || !set("wet", d, .35)) return false;
        }
        return set("record", 0, 0., folder.filePath(QStringLiteral("essai.wav")))
            && set("import", 0, 0., folder.filePath(QStringLiteral("import")));
    }
    // A real drag after the PFL click. No second button press while
    // the pointer is grabbed. Release before issuing the next query.
    void dragWave() {
        auto *wave = item("mainWaveA");
        if (!wave || !wave->isVisible()) return fail("onde A absente");
        auto pos = wave->mapToScene(wave->boundingRect().center());
        QMouseEvent down(QEvent::MouseButtonPress, pos, window->mapToGlobal(pos.toPoint()),
                         Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
        QCoreApplication::sendEvent(window, &down);
        pos.rx() -= 52;
        QMouseEvent move(QEvent::MouseMove, pos, window->mapToGlobal(pos.toPoint()),
                         Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
        QCoreApplication::sendEvent(window, &move);
        if (!wave->property("nudgeOnly").toBool()) return fail("glissement protégé absent");
        dragging = true;
        ++gestures;
        QTimer::singleShot(75, this, [this, pos] {
            QMouseEvent up(QEvent::MouseButtonRelease, pos, window->mapToGlobal(pos.toPoint()),
                           Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
            QCoreApplication::sendEvent(window, &up);
            dragging = false;
        });
    }
    QString query;
    QElapsedTimer pageStart, pflStart;
    bool expected = false, pageReady = false, pflReady = false;
    qint64 pageUs = 0, pflUs = 0;
    void startRequest() {
        if (dragging) return QTimer::singleShot(10, this, [this] { startRequest(); });
        if (stress) {
            const auto s = window->property("state").value<QJSValue>();
            const auto decks = s.property("decks");
            const bool indexing = s.property("importId").isString();
            if (indexing) ++withImport;
            if (decks.property(0).property("keyActive").toBool()
                && decks.property(1).property("keyActive").toBool()) {
                ++withBothKeys;
                if (indexing) ++overlap;
            }
        }
        key(Qt::Key_F, Qt::ControlModifier);
        auto *input = item("stageSearch");
        if (!input || !input->hasActiveFocus()) return fail("recherche sous charge");
        auto *delay = window->findChild<QObject *>(QStringLiteral("libraryDebounce"));
        if (!delay) return fail("aucune temporisation");
        if (!runs) qInfo("SEARCH_DELAY_MS %d", delay->property("interval").toInt());
        query = QStringLiteral("artiste %1").arg(runs + 1, 3, 10, QLatin1Char('0'));
        const auto press = [this] {
            auto *button = item("pflB");
            if (!button) return fail("bouton PFL");
            expected = !button->property("active").toBool();
            pflStart.start();
            if (!probeClick(window, QStringLiteral("pflB"))) fail("action PFL");
        };
        pageUs = pflUs = 0;
        pageReady = pflReady = false;
        pageStart.start();
        key(Qt::Key_A, Qt::NoModifier, query);
        if (runs % 2 == 0) {
            pageStart.restart();
            key(Qt::Key_Down);
            press();
            if (stress && runs % 6 == 0) dragWave();
        } else {
            // Same pointer gesture at +115 ms for both delay settings.
            QTimer::singleShot(115, Qt::PreciseTimer, this, press);
        }
    }
    void measureSearch() {
        if (window->rendererInterface()->graphicsApi() != QSGRendererInterface::Software)
            return fail("le banc de recherche exige le rendu logiciel");
        timer.stop();
        if (stress && !setupWorkload()) return fail("préparation de la charge combinée");
        const auto profile = qEnvironmentVariable("GVDJ_UI_50K");
        if (profile == QStringLiteral("reference") || profile == QStringLiteral("list")) {
            auto *library = item("catalogue");
            if (!library || !library->setProperty("stageDelay", 115)) return fail("temporisation de référence");
            if (profile == QStringLiteral("reference") && !library->setProperty("detailedResults", true))
                return fail("liste de référence");
        }
        QTimer::singleShot(12000, this, [this] { fail("mesures incomplètes"); });
        auto *row = item("stageResult");
        auto *button = item("pflB");
        auto *list = item("tracks");
        if (!row || !button || !list) return fail("résultat ou bouton absent");
        const int expectedRows = profile == QStringLiteral("reference") ? 50 : 0;
        connect(window, &QQuickWindow::afterAnimating, this, [this, row, button, list, expectedRows] {
            if (!pageStart.isValid()) return;
            const auto s = window->property("state").value<QJSValue>();
            const auto decks = s.property("decks");
            if (!s.property("preview").property("playing").toBool()
                || !decks.property(0).property("playing").toBool()
                || !decks.property(1).property("playing").toBool()) return fail("lecteur arrêté");
            if (stress) {
                if (!s.property("recording").toBool() || !s.property("captureError").toString().isEmpty()
                    || s.property("preview").property("underruns").toInt()) return fail("prise ou préécoute interrompue");
                for (int i = 0; i < 2; ++i) {
                    auto d = decks.property(i);
                    if (!d.property("keyLock").toBool() || d.property("fx").toInt() == 0
                        || d.property("wet").toNumber() <= 0. || d.property("eq").property(0).toNumber() >= 1.
                        || d.property("underruns").toInt()) return fail("traitement de platine interrompu");
                }
                if (dragging && !decks.property(0).property("keyActive").toBool()) ++direct;
            }
            pageReady = row->isVisible() && row->property("rank").toString() == QStringLiteral("1/100")
                && !s.property("queryPending").toBool() && s.property("queryText").toString() == query
                && row->property("details").toString().contains(query, Qt::CaseInsensitive);
            if (pageReady && list->property("count").toInt() != expectedRows)
                return fail("modèle de liste inattendu");
            pflReady = pflStart.isValid() && button->property("active").toBool() == expected;
        });
        connect(window, &QQuickWindow::frameSwapped, this, [this] {
            if (!pageStart.isValid()) return;
            if (pageReady && !pageUs) pageUs = pageStart.nsecsElapsed() / 1000;
            if (pflReady && !pflUs) pflUs = pflStart.nsecsElapsed() / 1000;
            if (!pageUs || !pflUs) return;
            qInfo("SEARCH_US %s %lld %lld", runs % 2 ? "auto" : "submit",
                static_cast<long long>(pageUs), static_cast<long long>(pflUs));
            pageStart.invalidate();
            pflStart.invalidate();
            if (++runs == 30) {
                if (stress) {
                    const auto s = window->property("state").value<QJSValue>();
                    const auto decks = s.property("decks");
                    qInfo("STRESS import=%d keys=%d overlap=%d gestures=%d direct=%d",
                          withImport, withBothKeys, overlap, gestures, direct);
                    if (!overlap || gestures != 5 || !direct || s.property("importId").isString()
                        || !decks.property(0).property("keyActive").toBool()
                        || !decks.property(1).property("keyActive").toBool()) return fail("charge combinée incomplète");
                }
                return QCoreApplication::exit(0);
            }
            QTimer::singleShot(20, this, [this] { startRequest(); });
        });
        QTimer::singleShot(stress ? 175 : 80, this, [this] { startRequest(); });
    }
    void tick() {
        const auto s = window->property("state").value<QJSValue>();
        const auto a = s.property("decks").property(0);
        const auto b = s.property("decks").property(1);
        const auto p = s.property("preview");
        auto *studio = window->findChild<QObject *>(QStringLiteral("studio"));
        if (!studio || elapsed.elapsed() > 5200) return fail("délai dépassé");
        if (elapsed.elapsed() < 65) return;
        if (step >= 1 && step <= 16 && (window->visibility() != QWindow::FullScreen
            || !studio->property("stageMode").toBool() || !stable()))
            return fail("plein écran, commandes ou géométrie");
        if (step >= 6 && step <= 14 && !a.property("playing").toBool())
            return fail("lecture A interrompue");
        if (b.property("playing").toBool()) return fail("départ imprévu de B");
        if (step >= 6 && !b.property("pfl").toBool()) return fail("sélection casque perdue");
        switch (step) {
        case 0:
            if (!a.property("loaded").toBool() || !b.property("loaded").toBool()
                || s.property("total").toInt() != (workload ? 50002 : 2)
                || a.property("pos").toNumber() <= 0.) return;
            key(Qt::Key_F11);
            break;
        case 1: {
            auto *fader = item("faderA");
            const auto at = fader->mapToScene(fader->boundingRect().center());
            for (int i = 0; i < 100; ++i) {
                QWheelEvent wheel(at, window->mapToGlobal(at.toPoint()), {}, QPoint(0,-120),
                    Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
                QCoreApplication::sendEvent(window, &wheel);
                if (!probeClick(window, QStringLiteral("cross"))) return fail("crossfader");
            }
            key(Qt::Key_2, Qt::AltModifier);
            key(Qt::Key_F6);
            key(Qt::Key_F, Qt::ControlModifier);
            break;
        }
        case 2:
            if (workload && pagination < 4) return pageBoundary();
            if (!window->property("editing").toBool() || !item("stageSearch") || !item("stageSearch")->hasActiveFocus())
                return fail("champ de scène inaccessible");
            key(Qt::Key_C, Qt::NoModifier, QStringLiteral("cue 128"));
            key(Qt::Key_Escape);
            break;
        case 3:
            if (!item("stageResult") || !item("stageResult")->hasActiveFocus()) return fail("liste non focalisée");
            key(Qt::Key_Escape);
            break;
        case 4:
            if (s.property("queryText").toString() != QStringLiteral("cue 128")
                || s.property("queryPending").toBool()) return;
            if (!item("cross")->hasActiveFocus() || studio->property("armed").toInt() != 1
                || a.property("fader").toNumber() != 1 || s.property("cross").toNumber() != 0
                || b.property("held").toBool()) return fail("focus, armement ou fader perturbé");
            key(Qt::Key_P);
            if (!probeClick(window, QStringLiteral("playA"))) return fail("lecture A");
            key(Qt::Key_2, Qt::AltModifier);
            key(Qt::Key_F, Qt::ControlModifier);
            break;
        case 5:
            key(Qt::Key_A, Qt::ControlModifier);
            key(Qt::Key_L, Qt::NoModifier, QStringLiteral("ligne"));
            key(Qt::Key_Down);
            break;
        case 6:
            if (s.property("queryText").toString() != QStringLiteral("ligne")
                || s.property("total").toInt() != 1 || s.property("queryPending").toBool()) return;
            if (!item("stageResult") || !item("stageResult")->hasActiveFocus() || !proof("scene-recherche"))
                return fail("aucune sélection en scène");
            key(Qt::Key_P, Qt::ControlModifier);
            break;
        case 7: {
            if (!p.property("playing").toBool() || p.property("pos").toNumber() < 4800) return;
            if (workload) {
                if (!probeClick(window, QStringLiteral("playB"))) return fail("lecture B");
                return measureSearch();
            }
            auto *button = item("previewTransferB");
            if (!button || !button->isVisible() || !button->isEnabled()) return;
            if (!proof("scene-casque")) return fail("capture de la préécoute");
            point = p.property("pos").toNumber();
            if (!probeClick(window, QStringLiteral("previewTransferB"))) return fail("transfert impossible");
            break;
        }
        case 8:
            if (b.property("loading").toBool() || b.property("id").toString() != p.property("id").toString()) return;
            if (std::abs(b.property("pos").toNumber() - point) > .01
                || std::abs(b.property("cue").toNumber() - point) > .01 || !p.property("playing").toBool())
                return fail("position recapturée ou préécoute interrompue");
            key(Qt::Key_P, Qt::ControlModifier);
            key(Qt::Key_2, Qt::AltModifier);
            break;
        case 9:
            if (p.property("playing").toBool() || std::fmod(a.property("pos").toNumber(), 96000.) > 48000.) return;
            key(Qt::Key_Return, Qt::ShiftModifier);
            break;
        case 10: {
            const auto actions = b.property("pendingActions");
            if (actions.property("length").toInt() != 1) return;
            target = actions.property(0).property("frame").toNumber();
            key(Qt::Key_1, Qt::AltModifier);
            break;
        }
        case 11: {
            if (studio->property("armed").toInt() != 0 || !proof("scene-depart"))
                return fail("réarmement de A");
            auto *wave = item("mainWaveA");
            if (!wave || !wave->isVisible()) return fail("onde de référence masquée");
            const auto at = wave->mapToScene(wave->boundingRect().center());
            for (int i = 0; i < 3; ++i) {
                QWheelEvent wheel(at, window->mapToGlobal(at.toPoint()), {}, QPoint(0,120),
                    Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
                QCoreApplication::sendEvent(window, &wheel);
            }
            key(Qt::Key_F, Qt::ControlModifier);
            break;
        }
        case 12:
            if (!window->property("editing").toBool() || !item("cancelLaunchB")
                || !item("cancelLaunchB")->isVisible() || !item("launchEdgeA")
                || !item("launchEdgeA")->isVisible() || !proof("scene-zoom"))
                return fail("départ hors champ pendant la recherche");
            key(Qt::Key_Escape);
            key(Qt::Key_Escape);
            break;
        case 13:
            if (studio->property("stageSearching").toBool()
                || b.property("pendingActions").property("length").toInt() != 1)
                return fail("fermeture de la recherche");
            key(Qt::Key_Escape);
            break;
        case 14:
            if (s.property("frame").toNumber() < target + 256) return;
            if (b.property("pendingActions").property("length").toInt() != 0
                || studio->property("armed").toInt() != 0) return fail("mauvaise annulation");
            key(Qt::Key_Space, Qt::ControlModifier | Qt::ShiftModifier);
            break;
        case 15:
            if (a.property("playing").toBool()) return;
            key(Qt::Key_7);
            break;
        case 16:
            if (s.property("draftCount").toInt() != 1) return;
            key(Qt::Key_F11);
            break;
        case 17:
            if (studio->property("stageMode").toBool()) return fail("sortie de scène");
            key(Qt::Key_F10);
            break;
        case 18:
            if (!probeClick(window, QStringLiteral("safetyMenu"))) return fail("suivi");
            break;
        case 19:
            if (!item("compareDraft") || !item("compareDraft")->isVisible()
                || !item("compareDraft")->isEnabled()) return;
            if (!probeClick(window, QStringLiteral("compareDraft"))) return fail("comparaison");
            break;
        case 20:
            if (!item("reviewdraft0") || !item("reviewdraft0")->isVisible()) return;
            if (!item("reviewdraft0")->property("active").toBool()
                || !proof("scene-brouillon") || !probeClick(window, QStringLiteral("reviewcommon0")))
                return fail("affichage des trois versions");
            break;
        default:
            if (!item("reviewcommon0") || !item("reviewcommon0")->property("active").toBool()
                || !item("adoptDraft") || item("adoptDraft")->isEnabled())
                return fail("sélection explicite de la version commune");
            timer.stop();
            qInfo("Scène, casque et annulation vérifiés à %d × %d", window->width(), window->height());
            QCoreApplication::exit(0);
            return;
        }
        ++step;
        elapsed.restart();
    }
public:
    explicit StageProbe(QQuickWindow *w) : QObject(w), window(w), compact(w->width() < 900) {
        QObject::connect(&timer, &QTimer::timeout, this, [this] { tick(); });
        elapsed.start();
        timer.start(20);
    }
};
inline void runStageProbe(QQuickWindow *window) { new StageProbe(window); }
#endif

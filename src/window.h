#ifndef GVDJ_WINDOW_H
#define GVDJ_WINDOW_H
#include <QtCore/QFile>
#include <QtCore/QTimer>
#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>
#include <QtGui/QImage>
#include <QtGui/QScreen>
#include <QtQml/QQmlApplicationEngine>
#include <QtQuick/QQuickWindow>

#ifdef GVDJ_UI_TEST
#include "ui_probe.h"
#include "layout_probe.h"
#include "wave_probe.h"
#include "stage_probe.h"
#endif

// Called once on the main thread. All windows are destroyed with the QML
// engine before the application. No C++ exception crosses this boundary.
inline int launch(const QString &proof, int width, int height) noexcept {
    try {
        int argc = 1;
        char executable[] = "genvirtual-dj";
        char *argv[] = { executable, nullptr };
        const auto id = QStringLiteral("io.github.ogen_technologies.genvirtualdj");
        // Platform plugins may read the application name during startup.
        // Keep it aligned with StartupWMClass and the Wayland desktop ID.
        QCoreApplication::setApplicationName(id);
        QGuiApplication app(argc, argv);
        app.setApplicationDisplayName(QStringLiteral("GenVirtual DJ"));
        app.setOrganizationName(QStringLiteral("OGEN"));
        app.setDesktopFileName(id);
        app.setWindowIcon(QIcon(QStringLiteral(":/qt/qml/GenVirtual/resources/") + id + ".svg"));
        QQmlApplicationEngine engine;
        // The default follows Qt's actual graphics backend. Overrides are
        // useful for parity checks and machines with a problematic driver.
        const auto renderer = qEnvironmentVariable("GVDJ_WAVE_RENDERER");
        if (renderer == QStringLiteral("shape") || renderer == QStringLiteral("canvas"))
            engine.setInitialProperties({{QStringLiteral("waveRenderer"), renderer}});
        engine.load(QUrl(QStringLiteral("qrc:/qt/qml/GenVirtual/ui/Main.qml")));
        if (engine.rootObjects().isEmpty()) return 2;
#ifdef GVDJ_UI_TEST
        if (width < 0) {
            auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
            if (!window || app.applicationName() != id || app.desktopFileName() != id
                || window->icon().pixmap(48, 48).isNull()) return 3;
            if (width == -4) window->resize(window->screen()->availableGeometry().size());
            else window->resize(1366,768);
            if (width == -4) runStageProbe(window);
            else if (width == -3) runWaveProbe(window);
            else if (width == -2) runLayoutProbe(window);
            else runProbe(window);
            return app.exec();
        }
#endif
        if (!proof.isEmpty()) {
            auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
            if (!window) return 3;
            window->resize(width,height);
            QTimer::singleShot(1200,window,[window,proof] {
                auto img=window->grabWindow();
                QFile output(proof);
                bool ok = !img.isNull() && output.open(QIODevice::WriteOnly | QIODevice::NewOnly)
                          && img.save(&output, "PNG");
                QCoreApplication::exit(ok ? 0 : 4);
            });
        }
        return app.exec();
    } catch (...) { return 5; }
}
#endif

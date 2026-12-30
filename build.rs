fn main() {
    #[cfg(feature = "desktop")]
    {
        use cxx_qt_build::{CxxQtBuilder, QmlModule};
        println!("cargo:rerun-if-env-changed=CXX_QT_AUTORCC_OPTIONS");
        println!("cargo:rerun-if-changed=ui");
        println!("cargo:rerun-if-changed=src/window.h");
        let mut files = std::fs::read_dir("ui")
            .expect("Dossier QML")
            .map(|p| p.expect("Composant").path())
            .filter(|p| p.extension().is_some_and(|s| s == "qml"))
            .collect::<Vec<_>>();
        files.sort();
        for asset in [
            "resources/io.github.ogen_technologies.genvirtualdj.svg",
            "resources/genvirtual-dj.svg",
            "resources/genvirtual-dj-symbol.svg",
        ] {
            println!("cargo:rerun-if-changed={asset}");
            files.push(asset.into());
        }
        let builder = CxxQtBuilder::new_qml_module(QmlModule::new("GenVirtual"))
            .file("src/desktop.rs")
            .qt_module("Quick")
            .qrc_resources(files);
        #[cfg(feature = "ui-test")]
        // SAFETY: add only a macro for a test-only GUI probe. No change
        // to the Qt compiler, include search or generated ABI.
        let builder = unsafe {
            builder.cc_builder(|cc| {
                cc.define("GVDJ_UI_TEST", None);
            })
        };
        println!("cargo:rerun-if-changed=src/ui_probe.h");
        println!("cargo:rerun-if-changed=src/layout_probe.h");
        println!("cargo:rerun-if-changed=src/wave_probe.h");
        println!("cargo:rerun-if-changed=src/stage_probe.h");
        builder.build();
        // CXX-Qt 0.10 emits libraries from a HashSet. Give the Linux linker
        // a stable final order for the four Qt libraries used by the app.
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
            for module in ["Quick", "Qml", "Gui", "Core"] {
                println!("cargo::rustc-link-lib=Qt6{module}");
            }
        }
    }
}

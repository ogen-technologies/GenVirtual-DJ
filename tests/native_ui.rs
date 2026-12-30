#![cfg(feature = "ui-test")]
fn probe(scenario: &str) -> String {
    run_at(scenario, 2560, 1440)
}

fn run_at(scenario: &str, width: u32, height: u32) -> String {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    // With Qt's offscreen default (800×800), maximizing at 125 % would
    // force a 640-pixel window below the supported 720 logical pixels.
    let screen = dir.path().join("monitor.json");
    let monitor = serde_json::json!({"screens":[{"name":"test","width":width,"height":height,
        "logicalDpi":96,"logicalBaseDpi":96,"dpr":1.0}]});
    std::fs::write(&screen, monitor.to_string()).unwrap();
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_genvirtual-dj"))
        .env("XDG_CONFIG_HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path())
        .env("XDG_CACHE_HOME", dir.path())
        .env("XDG_RUNTIME_DIR", dir.path())
        .env(
            "QT_QPA_PLATFORM",
            format!("offscreen:configfile={}", screen.display()),
        )
        .env("QT_QUICK_BACKEND", "software")
        .env("QML_DISABLE_DISK_CACHE", "1")
        .env("QT_MESSAGE_PATTERN", "[%{type}] %{message}")
        .arg(scenario)
        .output()
        .unwrap();
    let diagnostic = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "{diagnostic}");
    for failure in ["qrc:/", "[warning]", "[critical]", "[fatal]"] {
        assert!(!diagnostic.contains(failure), "{diagnostic}");
    }
    diagnostic.into_owned()
}

#[test]
fn live_search_headphone_transfer_and_unarmed_cancellation() {
    let scale = std::env::var("QT_SCALE_FACTOR")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.);
    for (width, height) in [(1366, 768), (720, 450)] {
        let log = run_at(
            "--ui-stage",
            (width as f64 * scale).ceil() as u32,
            (height as f64 * scale).ceil() as u32,
        );
        assert!(
            log.contains("Scène, casque et annulation vérifiés"),
            "{log}"
        );
    }
}

#[test]
fn frameless_window_and_first_mix() {
    let diagnostic = probe("--ui-layout");
    assert!(
        diagnostic.contains("Fenêtre et premier mix vérifiés"),
        "{diagnostic}"
    );
}

#[test]
fn waveform_drag_sync_and_scheduled_launch() {
    let diagnostic = probe("--ui-wave");
    for checkpoint in [
        "Glissements, clic, bornes et annulation vérifiés",
        "Tempo en pause et calage protégé vérifiés",
        "Mesure annulée, départ au temps et phase vérifiés",
        "Départs et annulation au clavier vérifiés",
    ] {
        assert!(diagnostic.contains(checkpoint), "{diagnostic}");
    }
}

#[test]
fn keyboard_in_the_real_qt_window() {
    let diagnostic = probe("--ui-test");
    assert!(
        diagnostic.contains("Ondes Shape et Canvas, panneaux MIDI et suivi vérifiés"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("Fiche indépendante, listes et arrêt modal vérifiés"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("Recherche différée, deux profils clavier et coupe compacte vérifiés"),
        "{diagnostic}"
    );
    let samples = |label: &str| {
        diagnostic
            .lines()
            .filter_map(|line| line.split_once(label))
            .map(|(_, value)| value.trim().parse::<u64>().unwrap())
            .collect::<Vec<_>>()
    };
    let feedback = samples("PFL_US ");
    let rendering = samples("SYNC_SWAP_US ");
    assert_eq!(feedback.len(), 30, "{diagnostic}");
    assert_eq!(rendering.len(), 30, "{diagnostic}");
    for (total, render) in feedback.iter().zip(&rendering) {
        assert!(total >= render, "{diagnostic}");
    }
}

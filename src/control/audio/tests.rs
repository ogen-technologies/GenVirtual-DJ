use super::*;
use std::process::Command;

fn wait(c: &mut Control, what: &str, until: impl Fn(&Control) -> bool) {
    let start = Instant::now();
    loop {
        c.poll();
        if until(c) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "Attente {what} · {} · {}",
            c.notice,
            c.audio_view()
        );
        thread::sleep(Duration::from_millis(2));
    }
}

fn graph() -> Value {
    let mut objects = vec![
        json!({"type":"PipeWire:Interface:Metadata","props":{"metadata.name":"default"},"metadata":[
        {"key":"default.configured.audio.sink","subject":0,"value":{"name":"absent"}},
        {"key":"default.audio.sink","subject":0,"value":{"name":"komplete"}}]}),
    ];
    for (i, (name, label)) in [
        ("komplete", "GVDJ Test Komplete"),
        ("logitech_pro_x", "GVDJ Test Logitech PRO X"),
    ]
    .iter()
    .enumerate()
    {
        objects.push(json!({"type":"PipeWire:Interface:Node","id":30+i,"info":{"props":{
            "node.name":name,"node.description":label,"media.class":"Audio/Sink","object.serial":20+i},
            "params":{"Props":[{"mute":false,"channelVolumes":[0.5,0.5]}]}}}));
        for (j, key) in ["FL", "FR"].iter().enumerate() {
            objects.push(json!({"type":"PipeWire:Interface:Port","info":{"props":{
                "port.direction":"in","audio.channel":key,"node.id":30+i,"object.serial":10+2*i+j}}}));
        }
    }
    Value::Array(objects)
}

#[test]
fn opening_a_route_allows_the_current_gestures_to_end() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut c = Control::new(root.path().into(), true, false)?;
    wait(&mut c, "exercices", |c| c.exercise_load.is_none());
    c.command("cue", 0, 1., "")?;
    c.audio.pending = Some((
        Instant::now(),
        Pending::Listen {
            label: "Test".into(),
            playing: [false; 2],
            rejected: false,
        },
    ));
    assert!(c.command("cue", 1, 1., "").is_err());
    for (name, value) in [("cue", 0.), ("nudge", 0.), ("scratch", -1.)] {
        c.command(name, 0, value, "")?;
    }
    c.audio.pending = None;
    wait(&mut c, "relâchement", |c| c.session.remote.idle());
    assert!(!c.session.snapshot.held[0] && !c.session.snapshot.state.decks[0].playing);
    Ok(())
}

#[test]
fn routed_demo_without_devices() -> Result<()> {
    // The test double lives only in a dedicated subprocess. No global
    // environment mutation and no dependency on a desktop or audio hardware.
    if env::var_os("GVDJ_MOCK_LIBRARY").is_some() {
        ensure!(env::var_os("GVDJ_MOCK_GRAPH").is_some());
        return exercise(true);
    }
    let dir = tempfile::tempdir()?;
    let lib = dir.path().join("mock.so");
    let file = dir.path().join("graph.json");
    std::fs::write(&file, serde_json::to_vec(&graph())?)?;
    ensure!(
        Command::new("cc")
            .args([
                "-std=c11",
                "-shared",
                "-fPIC",
                "-pthread",
                "tests/fixtures/jack_mock.c",
                "-o"
            ])
            .arg(&lib)
            .status()?
            .success()
    );
    ensure!(
        Command::new(env::current_exe()?)
            .args([
                "control::audio::tests::routed_demo_without_devices",
                "--exact",
                "--nocapture"
            ])
            .env_remove("GVDJ_JACK")
            .env("GVDJ_MOCK_LIBRARY", lib)
            .env("GVDJ_MOCK_GRAPH", file)
            .status()?
            .success(),
        "Échec de la session sur pilote isolé"
    );
    Ok(())
}

#[test]
#[ignore = "Requires the private null sinks created by tools/pipewire-smoke.py"]
fn isolated_pipewire() -> Result<()> {
    if env::var("GVDJ_PRIVATE_PIPEWIRE").as_deref() != Ok("1") {
        eprintln!("PipeWire privé non exécuté · utiliser tools/pipewire-smoke.py");
        return Ok(());
    }
    let runtime = env::var("PIPEWIRE_RUNTIME_DIR")?;
    ensure!(
        runtime.starts_with("/tmp/gvdj-pw-")
            && env::var("XDG_RUNTIME_DIR")? == runtime
            && env::var("PIPEWIRE_REMOTE")?.starts_with("gvdj-test-")
            && env::var_os("GVDJ_MOCK_GRAPH").is_none()
            && env::var_os("GVDJ_MOCK_LIBRARY").is_none()
    );
    exercise(false)?;
    println!("GVDJ_PIPEWIRE_VERIFIED=1");
    Ok(())
}
fn exercise(mock: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut c = Control::new(dir.path().into(), true, false)?;
    wait(&mut c, "exercices", |c| {
        c.exercise_load.is_none() && c.session.remote.idle()
    });
    assert_eq!(c.slots[0].id(), demo::IDS[0]);
    assert!(c.session.jack().is_none());
    c.command("scanAudio", 0, 0., "")?;
    wait(&mut c, "sorties", |c| c.audio_view()["scanning"] == false);
    let menu = c.audio_view();
    assert_eq!(menu["suggested"], "desktop", "{menu}");
    let dest = menu["destinations"]
        .as_array()
        .context("Sorties absentes")?;
    assert_eq!(dest.len(), 2);
    assert_eq!(dest[0]["label"], "GVDJ Test Komplete");
    assert_eq!(dest[1]["label"], "GVDJ Test Logitech PRO X");
    let id = menu["defaultId"].as_str().context("Défaut absent")?;
    assert_eq!(id, dest[0]["id"]);
    assert!(c.command("listen", 0, 0., "périmé").is_err());
    c.command("listen", 0, 0., id)?;
    c.emergency_stop();
    wait(&mut c, "annulation", |c| {
        c.audio_view()["scanning"] == false && c.session.remote.idle()
    });
    assert!(c.session.jack().is_none());
    if mock {
        let path = env::var("GVDJ_MOCK_GRAPH")?;
        let mut changed = graph();
        changed[2]["info"]["props"]["object.serial"] = 98.into();
        std::fs::write(&path, serde_json::to_vec(&changed)?)?;
        c.command("listen", 0, 0., id)?;
        wait(&mut c, "ancien périphérique", |c| !c.audio.opening());
        assert!(c.session.jack().is_none());
        assert!(c.error);
        std::fs::write(&path, serde_json::to_vec(&graph())?)?;
        c.scan_audio(None)?;
        wait(&mut c, "redétection", |c| {
            c.audio_view()["scanning"] == false
        });
    }
    // A user can also choose the headset first, before pressing Play.
    let other = dest[1]["id"].as_str().context("Deuxième sortie absente")?;
    c.command("listen", 0, 0., other)?;
    wait(&mut c, "ouverture en attente", |c| {
        c.session.jack().is_some() && c.audio.opening()
    });
    c.emergency_stop();
    wait(&mut c, "arrêt avant armement", |c| {
        c.session.jack().is_some_and(Client::settled) && c.session.remote.idle()
    });
    assert!(!c.session.ready() && c.disarmed);
    c.command("disconnect", 0, 0., "")?;
    wait(&mut c, "retour", |c| c.require_idle().is_ok());
    c.command("listen", 0, 0., other)?;
    wait(&mut c, "choix explicite", |c| c.audio.quick());
    assert!(c.selection.iter().all(|p| p.contains("PRO X")));
    assert!(!c.session.snapshot.state.decks.iter().any(|d| d.playing));
    assert_eq!(
        c.session_metrics()["jack"]["output"]["peak"],
        json!([0.0, 0.0])
    );
    c.command("disconnect", 0, 0., "")?;
    wait(&mut c, "nouveau mix", |c| c.require_idle().is_ok());
    c.command("loop", 0, 4., "")?;
    c.command("play", 0, 0., "")?;
    wait(&mut c, "lecture simulée", |c| {
        c.session.snapshot.state.decks[0].pos >= 5000.
    });
    let before = c.session.snapshot.state.decks[0];
    assert!(before.loop_range.is_some());
    c.command("listen", 0, 0., id)?;
    wait(&mut c, "mix réel", |c| {
        c.audio.quick()
            && c.session.snapshot.state.decks[0].playing
            && c.session.snapshot.state.decks[0].pos > before.pos + 128.
    });
    let s = c.session.snapshot.state;
    assert!(!s.independent && !s.decks[1].playing);
    assert_eq!(s.decks[0].loop_range, before.loop_range);
    assert_eq!(s.decks[0].loop_in, before.loop_in);
    assert!(s.master <= 0.25);
    wait(&mut c, "signal stéréo", |c| {
        c.session_metrics()["jack"]["output"]["peak"][0]
            .as_f64()
            .unwrap_or_default()
            > 0.0001
    });
    let report = c.session_metrics();
    assert_eq!(report["jack"]["heardMask"], 0);
    assert_eq!(report["jack"]["emittedMask"], 0);
    assert_eq!(report["jack"]["listening"], true);
    c.emergency_stop();
    wait(&mut c, "arrêt avant bureau", |c| c.require_idle().is_ok());
    c.command("disconnect", 0, 0., "")?;
    wait(&mut c, "arrêt", |c| c.require_idle().is_ok());
    c.command("connect", 0, 0., "desktop")?;
    assert_eq!(c.selection.len(), 4, "{:?}", c.selection);
    assert!(c.selection[0].contains("Komplete") && c.selection[2].contains("PRO X"));
    assert!(c.command("arm", 0, 0., "").is_err());
    for i in 0..4 {
        c.command("test", 0, i as f64, "")?;
        wait(&mut c, "test canal", |c| {
            c.session.jack().is_some_and(|j| j.tests() & (1 << i) != 0)
        });
        c.command("heard", 0, i as f64, "")?;
    }
    c.command("arm", 0, 0., "")?;
    assert!(c.command("demo", 0, 0., "").is_err());
    c.command("play", 0, 0., "")?;
    c.command("play", 1, 0., "")?;
    c.command("pfl", 1, 0., "")?;
    wait(&mut c, "A et PFL B", |c| {
        let s = &c.session.snapshot;
        s.live[0]
            && !s.live[1]
            && s.state.decks[1].pfl
            && s.phones[0] > 0.001
            && s.master[0] > 0.001
    });
    if mock {
        // SAFETY: sole owner on the test control thread. The active mock
        // client and its library outlive both synchronous notifications.
        let lib = unsafe { libloading::Library::new(env::var_os("GVDJ_MOCK_LIBRARY").unwrap())? };
        // SAFETY: exact C test ABI from tests/fixtures/jack_mock.c. The
        // symbol borrows lib and is dropped before unloading it.
        let disconnect = unsafe { lib.get::<extern "C" fn(u32)>(b"test_disconnect\0")? };
        disconnect(2);
        wait(&mut c, "perte du casque", |c| {
            c.was_lost && !c.session.snapshot.state.independent
        });
        assert!(c.session.snapshot.live[0] && c.session.ready());
        disconnect(0);
        wait(&mut c, "perte de façade", |c| {
            c.disarmed && c.session.jack().is_none()
        });
        assert!(c.command("play", 0, 0., "").is_err());
    }
    c.emergency_stop();
    Ok(())
}

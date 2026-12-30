use super::*;

#[test]
fn absent_deck_survives_two_saves_crash_and_relocation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let original = wav(tmp.path())?;
    let moved = tmp.path().join("Autre volume.wav");
    let profile = tmp.path().join("data");
    let mut c = Control::new(profile.clone(), false, false)?;
    c.command("open", 1, 0., original.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 1));
    let id = c.slots[1].id().to_owned();
    c.command("setHot", 1, 4., "")?;
    tick(&mut c, |c| {
        c.slots[1].media.as_ref().unwrap().preparation.cues[4] == Some(0.) && c.writes.is_empty()
    });
    c.command("save", 0, 0., "")?;
    tick(&mut c, |c| c.set.is_some() && !c.sets.is_empty());
    let set = c.set.as_ref().unwrap().clone();
    assert!(set.queue.is_empty());
    drop(c);
    fs::rename(original, &moved)?;

    let mut c = Control::new(profile.clone(), false, false)?;
    tick(&mut c, |c| c.session.remote.idle());
    c.command("openSet", 0, 0., &set.id)?;
    tick(&mut c, |c| {
        c.set.is_some() && !c.slots[1].loading && c.error
    });
    assert!(c.slots[1].media.is_none());
    assert_eq!(c.deck_refs(), [None, Some(id.clone())]);
    assert!(c.command("freeze", 0, 0., "Incomplet").is_err());
    for version in 2..=3 {
        c.command("save", 0, 0., "")?;
        tick(&mut c, |c| {
            c.sets
                .iter()
                .any(|s| s.id == set.id && s.revision == version)
        });
        assert_eq!(c.set.as_ref().unwrap().decks, set.decks);
    }
    let folder = profile.join("v2/sets").join(&set.id);
    for name in ["set.json", "previous.json"] {
        let saved: Set = serde_json::from_slice(&fs::read(folder.join(name))?)?;
        assert_eq!(saved.decks, set.decks);
    }
    c.checkpoint_now(false)?;
    c.safety.collect_journal()?;
    drop(c);

    let mut c = Control::new(profile, false, false)?;
    tick(&mut c, |c| c.disarmed && !c.slots[1].loading && c.error);
    assert_eq!(c.deck_refs(), set.decks);
    c.command("library", 0, 0., "all")?;
    tick(&mut c, |c| {
        !c.query_pending && c.tracks.iter().any(|t| t.id == id && t.missing)
    });
    c.command(
        "relocate",
        1,
        0.,
        &json!({"id":id, "path":moved}).to_string(),
    )?;
    tick(&mut c, |c| ready(c, 1));
    assert!(c.slots[1].unresolved.is_none());
    assert_eq!(c.slots[1].id(), id);
    assert_eq!(
        c.slots[1].media.as_ref().unwrap().preparation.cues[4],
        Some(0.)
    );
    c.command("freeze", 0, 0., "Retrouvé")?;
    tick(&mut c, Control::frozen);
    assert_eq!(
        c.set.as_ref().unwrap().pins[&id],
        c.slots[1].media.as_ref().unwrap().preparation.version
    );
    Ok(())
}

#[test]
fn failed_journal_prevents_stale_export_and_retry_includes_the_draft() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let original = wav(tmp.path())?;
    let profile = tmp.path().join("profil");
    let mut c = Control::new(profile.clone(), false, false)?;
    c.command("open", 0, 0., original.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("previewLoad", 0, 0., &id)?;
    tick(&mut c, preview_ready);
    c.checkpoint_now(false)?;
    c.safety.collect_journal()?;
    let current = profile.join("v2/session.json");
    let prior = fs::read(&current)?;
    let previous = profile.join("v2/session.previous");
    // Force publication of the previous revision to fail without special
    // privileges, destructive volume tests or relying on Unix mode bits.
    fs::create_dir(&previous)?;
    c.command("previewTags", 0, 0., "fin de soirée")?;
    let archive = tmp.path().join("copie.gvdj");
    assert!(
        c.command("exportData", 0, 0., archive.to_str().unwrap())
            .is_err()
    );
    assert!(!archive.exists());
    assert_eq!(fs::read(&current)?, prior);
    c.command("safetySetup", 0, 1., "")?;
    assert_eq!(c.safety_view()["journal"], false);
    fs::remove_dir(previous)?;
    c.command("exportData", 0, 0., archive.to_str().unwrap())?;
    tick(&mut c, |c| c.safety_view()["busy"] == false);
    assert_eq!(c.safety_view()["journal"], true);
    let restored = tmp.path().join("restauration");
    crate::backup::restore(&archive, &restored)?;
    let saved: Value = serde_json::from_slice(&fs::read(restored.join("v2/session.json"))?)?;
    assert_eq!(saved["editor"]["edit"]["tags"], json!(["fin de soirée"]));
    assert_eq!(saved["editor"]["id"], id);
    Ok(())
}

#[test]
fn analysis_status_is_available_before_opening_safety_and_expires_on_save() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let original = wav(tmp.path())?;
    let mut c = Control::new(tmp.path().join("data"), false, false)?;
    c.command("open", 0, 0., original.to_str().unwrap())?;
    tick(&mut c, |c| ready(c, 0));
    let id = c.slots[0].id().to_owned();
    c.command("previewLoad", 0, 0., &id)?;
    tick(&mut c, preview_ready);
    assert!(c.safety_view().is_null());
    assert_eq!(c.preview_view()["analyzed"], false);
    c.command("previewAnalyse", 0, 0., "")?;
    assert_eq!(c.preview_view()["analyzing"], true);
    tick(&mut c, |c| c.current_analysis().is_some());
    assert!(c.safety_view().is_null());
    assert_eq!(c.preview_view()["analyzing"], false);
    assert_eq!(c.preview_view()["analyzed"], true);
    let version = c.editor.draft.version;
    c.command("previewTags", 0, 0., "nouvelle fiche")?;
    c.command("previewSave", 0, 0., "")?;
    tick(&mut c, |c| c.editor.draft.version != version);
    assert_eq!(c.preview_view()["analyzed"], false);
    assert!(c.command("acceptAnalysis", 0, -1., "").is_err());
    Ok(())
}

use super::*;
use anyhow::bail;
fn empty_set() -> Set {
    Set {
        schema: 2,
        id: String::new(),
        name: "Session été".into(),
        frozen: false,
        pins: BTreeMap::new(),
        revision: 0,
        decks: [None, None],
        queue: vec![],
        history: vec![],
        reference: 0,
        quantize: false,
    }
}

fn query(mode: &str) -> Query {
    Query {
        seq: 1,
        mode: mode.into(),
        text: String::new(),
        offset: 0,
        queue: vec![],
        history: vec![],
        pins: BTreeMap::new(),
        demo: false,
        favorites: [true, false],
        exercises: None,
    }
}

#[test]
fn older_sets_open_and_each_history_retains_repeats() -> Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("set.json");
    fs::write(&path, br#"{"schema":1,"revision":7,"decks":[null,null],"queue":[],"reference":0,"quantize":true}"#)?;
    let (db, dir) = sets::persistent(d.path())?;
    let (mut set, _) = sets::restore(&dir, None)?;
    assert!(set.history.is_empty());
    set.history = vec!["demo-a".into(), "demo-a".into(), "demo-b".into()];
    assert_eq!(sets::save(&dir, set, &db)?.revision, 8);
    let mut q = query("history");
    q.history = sets::restore(&dir, None)?.0.history;
    let mut db = Library::open(Path::new(":memory:"))?;
    let (items, count) = page(&mut db, &q)?;
    assert_eq!(count, 3);
    assert_eq!(
        items.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["demo-b", "demo-a", "demo-a"]
    );
    assert!(!items[0].favorite && items[1].favorite);
    q.text = "azur".into();
    q.offset = 1;
    let (items, count) = page(&mut db, &q)?;
    assert_eq!((items.len(), count), (1, 2));
    assert_eq!(page(&mut db, &query("history"))?.1, 0);
    Ok(())
}

#[test]
fn failed_save_preserves_future_schema_and_complete_revision() -> Result<()> {
    let d = tempfile::tempdir()?;
    let (db, dir) = sets::persistent(d.path())?;
    let first = sets::save(&dir, empty_set(), &db)?;
    let second = sets::save(&dir, first.clone(), &db)?;
    sets::confirm(&dir, &second.id, second.revision)?;
    let folder = dir.join("sets").join(&first.id);
    let current = folder.join("set.json");
    let backup = folder.join("previous.json");
    let old = fs::read(&backup)?;
    assert!(sets::save(&dir, first.clone(), &db).is_err());
    let mut future = serde_json::to_value(&second)?;
    future["schema"] = 99.into();
    let data = serde_json::to_vec(&future)?;
    fs::write(&current, &data)?;
    assert!(sets::save(&dir, second.clone(), &db).is_err());
    assert!(sets::restore(&dir, None).is_err());
    assert_eq!(fs::read(&current)?, data);
    assert_eq!(fs::read(&backup)?, old);
    assert_eq!(fs::read_dir(folder)?.count(), 2);
    Ok(())
}

#[test]
fn unavailable_library_uses_a_disposable_session() -> Result<()> {
    let d = tempfile::tempdir()?;
    let folder = d.path().join("catalog");
    fs::create_dir(&folder)?;
    let path = folder.join("library.sqlite");
    let foreign = b"not an SQLite file";
    fs::write(&path, foreign)?;
    let catalog = Catalog::new(folder.clone())?;
    assert!(catalog.read_only);
    assert!(catalog.submit(Request::Save(empty_set())).is_err());
    assert!(catalog.submit(Request::Restore).is_err());
    let wav = d.path().join("local.wav");
    let mut writer = hound::WavWriter::create(
        &wav,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for sample in [0_i16, 0, 123, 456] {
        writer.write_sample(sample)?;
    }
    writer.finalize()?;
    let ticket = Ticket {
        deck: 0,
        generation: Generation(1),
        epoch: Epoch(1),
        work: catalog.invalidate(0),
    };
    catalog.submit(Request::Load(
        ticket,
        Input::File(wav.clone(), Default::default()),
    ))?;
    let timeout = std::time::Duration::from_secs(5);
    let Reply::Load(_, media) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Réponse de chargement manquante")
    };
    assert_eq!(media?.source.len, 2);
    catalog.import(wav)?;
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Refresh
    ));
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Indexed(_, 1, _)
    ));
    catalog.submit(Request::Browse(query("all")))?;
    let Reply::Page(_, tracks) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Page manquante")
    };
    assert_eq!(tracks?.1, 1);
    drop(catalog);
    let fresh = Catalog::new(folder.clone())?;
    fresh.submit(Request::Browse(query("all")))?;
    let Reply::Page(_, tracks) = fresh.replies.recv_timeout(timeout)? else {
        bail!("Page manquante")
    };
    assert_eq!(tracks?.1, 0);
    drop(fresh);
    assert_eq!(fs::read(&path)?, foreign);
    assert_eq!(fs::read_dir(folder)?.count(), 1);
    assert!(Catalog::new(path)?.read_only);
    Ok(())
}

#[test]
fn cancelled_load_skips_media_and_query_ranges_include_the_demo() -> Result<()> {
    let d = tempfile::tempdir()?;
    let catalog = Catalog::new(d.path().to_owned())?;
    let t = Ticket {
        deck: 1,
        epoch: Epoch(1),
        generation: Generation(1),
        work: catalog.invalidate(1),
    };
    catalog.invalidate(1);
    catalog.submit(Request::Load(
        t,
        Input::File(d.path().join("must not be opened.wav"), Default::default()),
    ))?;
    let timeout = std::time::Duration::from_secs(2);
    let Reply::Load(_, Err(err)) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Annulation attendue")
    };
    assert!(err.to_string().contains("annulé"));
    let mut q = query("all");
    q.demo = true;
    q.text = "énergie:0,80-1 bpm:126-128".into();
    catalog.submit(Request::Browse(q))?;
    let Reply::Page(_, result) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Page attendue")
    };
    let (items, total) = result?;
    assert_eq!(total, 1);
    assert_eq!(items[0].id, demo::IDS[1]);
    Ok(())
}

#[test]
fn fallback_preserves_complete_revision() -> Result<()> {
    let d = tempfile::tempdir()?;
    let (db, dir) = sets::persistent(d.path())?;
    let first = sets::save(&dir, empty_set(), &db)?;
    sets::confirm(&dir, &first.id, first.revision)?;
    let mut s = first.clone();
    s.queue.push("item".into());
    assert_eq!(sets::save(&dir, s, &db)?.revision, 2);
    fs::write(dir.join("sets").join(&first.id).join("set.json"), b"{")?;
    let (recovered, backup) = sets::restore(&dir, None)?;
    assert!(backup && recovered.queue.is_empty());
    assert_eq!(sets::save(&dir, recovered, &db)?.revision, 3);
    Ok(())
}

fn diagnostic(path: &Path, marker: i16) -> Result<()> {
    let mut wav = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for pair in [[marker, 0], [0, 0], [0, marker], [0, 0]] {
        for value in pair {
            wav.write_sample(value)?;
        }
    }
    wav.finalize()?;
    Ok(())
}

#[test]
fn frozen_queue_repeats_keep_their_immutable_version_on_both_decks_and_preview() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("Répétition.wav");
    diagnostic(&path, 321)?;
    let dir = tmp.path().join("library");
    let (mut db, profile) = sets::persistent(&dir)?;
    let media = gv_media::prepare(&path)?;
    db.index(&media)?;
    let id = media.track.id.clone();
    let mut p = db.preparation(&id, None)?;
    p.tags.push("concert".into());
    p.cues[1] = Some(1.75);
    let initial = db.revise(&id, p)?;
    let mut set = empty_set();
    set.decks = [Some(id.clone()), Some(id.clone())];
    set.queue = vec![id.clone(), id.clone()];
    set.frozen = true;
    let saved = sets::save(&profile, set, &db)?;
    sets::confirm(&profile, &saved.id, saved.revision)?;
    assert_eq!(saved.pins.len(), 1);
    let mut p = initial.clone();
    p.cues[1] = None;
    p.tags.clear();
    let current = db.revise(&id, p)?;
    let mut q = query("queue");
    q.pins = saved.pins;
    q.text = "tag:concert".into();
    q.queue = saved.queue;
    assert_eq!(page(&mut db, &q)?.1, 2);
    drop(db);
    let catalog = Catalog::new(dir)?;
    let timeout = Duration::from_secs(3);
    catalog.submit(Request::Restore)?;
    let Reply::Restore(reopened, false) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Restauration attendue")
    };
    for deck in 0..3 {
        let t = Ticket {
            deck,
            epoch: Epoch(1),
            generation: Generation(1),
            work: catalog.invalidate(deck),
        };
        let source = if deck < 2 {
            Input::Pinned(id.clone(), reopened.pins[&id])
        } else {
            Input::Id(id.clone())
        };
        catalog.submit(Request::Load(t, source))?;
    }
    let mut seen = [false; 3];
    for _ in 0..3 {
        let Reply::Load(t, item) = catalog.replies.recv_timeout(timeout)? else {
            bail!("Chargement attendu")
        };
        let item = item?;
        let expected = if t.deck < 2 { &initial } else { &current };
        assert_eq!(&item.preparation, expected);
        assert_eq!(item.source.cues, expected.cues);
        seen[t.deck] = true;
    }
    assert_eq!(seen, [true; 3]);
    catalog.submit(Request::Prepare(id.clone(), Box::new(initial)))?;
    let Reply::Prepared(key, Err(_)) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Révision périmée acceptée")
    };
    assert_eq!(key, id);
    Ok(())
}

#[test]
fn m3u_preview_is_read_only_until_confirmation_and_preserves_order() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("Un fichier ; été.wav");
    let other = tmp.path().join("Autre.wav");
    diagnostic(&path, 100)?;
    diagnostic(&other, 101)?;
    let list = tmp.path().join("Ordre.m3u8");
    fs::write(
        &list,
        "\u{feff}#EXTM3U\r\n#EXTINF:0,A\r\nUn fichier ; été.wav\r\nAutre.wav\r\nabsent.wav\r\nUn fichier ; été.wav\r\n",
    )?;
    let dir = tmp.path().join("profile");
    let catalog = Catalog::new(dir)?;
    let timeout = Duration::from_secs(5);
    let first = tmp.path().join("autre liste.m3u8");
    fs::write(&first, "Autre.wav")?;
    catalog.submit(Request::PreviewM3u(71, first))?;
    let Reply::PreviewM3u(previous) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Premier aperçu attendu")
    };
    assert_eq!((previous.token, previous.total), (71, 1));
    catalog.submit(Request::PreviewM3u(72, list))?;
    let Reply::PreviewM3u(view) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Prévisualisation attendue")
    };
    assert_eq!((view.total, view.duplicates, view.missing), (4, 1, 1));
    catalog.submit(Request::Browse(query("all")))?;
    let Reply::Page(_, tracks) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Page attendue")
    };
    assert_eq!(tracks?.1, 0);
    assert_eq!(view.token, 72);
    catalog.submit(Request::ImportM3u(previous.token, previous.name))?;
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Error(_)
    ));
    catalog.submit(Request::ImportM3u(view.token, view.name))?;
    let id = loop {
        match catalog.replies.recv_timeout(timeout)? {
            Reply::Refresh => continue,
            Reply::Lists(_, lists) => break lists[0].id,
            Reply::Error(m) => bail!(m),
            _ => bail!("Liste attendue"),
        }
    };
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Indexed(..)
    ));
    catalog.submit(Request::ImportM3u(view.token, "Encore".into()))?;
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Error(_)
    ));
    let out = tmp.path().join("copie.m3u8");
    catalog.submit(Request::ExportM3u(id, out.clone()))?;
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Info(_)
    ));
    let original = fs::read(&out)?;
    let (_, paths) = m3u::preview(&out)?;
    assert_eq!(paths, [path.clone(), other, path]);
    catalog.submit(Request::ExportM3u(id, out.clone()))?;
    assert!(matches!(
        catalog.replies.recv_timeout(timeout)?,
        Reply::Error(_)
    ));
    assert_eq!(fs::read(out)?, original);
    Ok(())
}

#[test]
fn foreign_manifests_and_non_local_playlist_entries_fail_closed() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("set.json");
    let foreign=br#"{"schema":99,"revision":7,"decks":[null,null],"queue":[],"reference":0,"quantize":true}"#;
    fs::write(&path, foreign)?;
    assert!(sets::persistent(tmp.path()).is_err());
    assert_eq!(fs::read(&path)?, foreign);
    assert!(!tmp.path().join("v2").exists());
    for line in [
        "https://example.invalid/a.mp3",
        "file://host/a.flac",
        "//host/a.wav",
        "file:///tmp/%00.wav",
    ] {
        let file = tmp.path().join("échange.m3u8");
        fs::write(&file, line)?;
        assert!(m3u::preview(&file).is_err());
    }
    Ok(())
}

#[test]
fn a_fifth_reader_waits_for_a_retired_pcm_and_can_be_cancelled() -> Result<()> {
    let budget = budget::Budget::default();
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("charge.wav");
    diagnostic(&path, 400)?;
    let mut live = vec![];
    for _ in 0..4 {
        live.push(budget.run(|| false, || gv_media::prepare(&path))?);
    }
    let calls = std::cell::Cell::new(0);
    let cancel = || {
        calls.set(calls.get() + 1);
        calls.get() > 2
    };
    assert!(
        budget
            .run(cancel, || panic!("cinquième lecteur admis"))
            .is_err()
    );
    let retained = live[0].source.clone();
    live.remove(0);
    calls.set(0);
    assert!(
        budget
            .run(cancel, || panic!("lecteur transmis avant restitution"))
            .is_err()
    );
    drop(retained);
    calls.set(0);
    let _next = budget.run(cancel, || gv_media::prepare(&path))?;
    Ok(())
}

#[test]
fn current_only_moves_after_adoption_and_unreadable_siblings_stay_isolated() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (db, root) = sets::persistent(dir.path())?;
    let a = sets::save(&root, empty_set(), &db)?;
    assert!(!root.join("current").exists());
    sets::confirm(&root, &a.id, a.revision)?;
    let b = sets::save(&root, empty_set(), &db)?;
    assert_eq!(sets::restore(&root, Some(&b.id))?.0.id, b.id);
    // Opening B was declined while the decks were in use.
    assert_eq!(sets::restore(&root, None)?.0.id, a.id);
    let b2 = sets::save(&root, b.clone(), &db)?;
    assert!(sets::confirm(&root, &b.id, b.revision).is_err());
    assert_eq!(sets::restore(&root, None)?.0.id, a.id);
    sets::confirm(&root, &b2.id, b2.revision)?;
    assert_eq!(sets::restore(&root, None)?.0.id, b2.id);
    let file = root.join("sets").join(&a.id).join("set.json");
    fs::write(&file, br#"{"schema":999}"#)?;
    let visible = sets::list(&root)?;
    assert_eq!(visible.len(), 2);
    assert!(visible.iter().any(|s| s.id == a.id && s.revision == 0));
    assert!(sets::restore(&root, Some(&a.id)).is_err());
    assert!(sets::save(&root, a, &db).is_err());
    sets::save(&root, empty_set(), &db)?;
    assert_eq!(sets::list(&root)?.len(), 3);
    assert_eq!(fs::read(&file)?, br#"{"schema":999}"#);
    Ok(())
}

#[test]
fn compact_restore_loads_before_wave_and_compare_never_overwrites_edits() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("repère.wav");
    diagnostic(&path, 8192)?;
    let original = dir.path().join("original.sqlite");
    let mut db = Library::open(&original)?;
    let media = gv_media::prepare(&path)?;
    db.index(&media)?;
    let id = media.track.id.clone();
    let mut p = db.preparation(&id, None)?;
    p.bpm = 117.;
    p.tags = vec!["préservé".to_string()];
    p.cues[4] = Some(2.);
    let p = db.revise(&id, p)?;
    let profile = dir.path().join("destination");
    let root = profile.join("v2");
    fs::create_dir_all(root.join("sets"))?;
    let copy = root.join("library.sqlite");
    fs::File::create_new(&copy)?;
    Library::export_database(&original, &copy)?;
    let catalog = Catalog::new(profile)?;
    let timeout = Duration::from_secs(3);
    let ticket = Ticket {
        deck: 2,
        generation: Generation(7),
        epoch: Epoch(8),
        work: catalog.invalidate(2),
    };
    catalog.submit(Request::Load(ticket, Input::Pinned(id.clone(), p.version)))?;
    let Reply::Load(_, item) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Chargement attendu")
    };
    let item = item?;
    assert_eq!(item.preparation, p);
    assert!(item.wave.is_empty());
    assert_eq!(item.source.pcm.get(0), Some([0.25, 0.]));
    let Reply::Wave(t, key, peaks) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Aperçu différé attendu")
    };
    assert_eq!(t.work, ticket.work);
    assert_eq!(key, id);
    assert_eq!(peaks, media.wave);
    catalog.submit(Request::Analyze(id.clone(), p.version))?;
    let Reply::Analysis(key, version, result) = catalog.replies.recv_timeout(timeout)? else {
        bail!("Comparaison attendue")
    };
    assert_eq!(key, id);
    assert_eq!(version, p.version);
    assert_eq!(result?.confidence, 0.);
    let reader = Library::open_reader(&copy)?;
    assert_eq!(reader.preparation(&id, None)?, p);
    assert!(!reader.load_plan(&id, None)?.needs_wave());
    Ok(())
}

#[test]
fn relocation_rejects_another_title_then_recovers_frozen_and_shared_revisions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let profile = dir.path().join("profile");
    let (mut db, root) = sets::persistent(&profile)?;
    let source = dir.path().join("original.wav");
    diagnostic(&source, 810)?;
    let media = gv_media::prepare(&source)?;
    db.index(&media)?;
    let id = media.track.id.clone();
    db.favorite(&id)?;
    let mut edit = db.preparation(&id, None)?;
    edit.bpm = 111.;
    edit.cues[3] = Some(2.);
    let concert = db.revise(&id, edit)?;
    let mut change = concert.clone();
    change.bpm = 127.;
    change.tags = vec!["studio".into()];
    let shared = db.revise(&id, change)?;
    let list = db.create_list("Bis", None, &[id.clone(), id.clone()])?;
    drop(db);
    let new_root = dir.path().join("support externe");
    fs::create_dir(&new_root)?;
    let relocated = new_root.join("sous un autre nom.wav");
    fs::rename(&source, &relocated)?;
    let other = new_root.join("autre.wav");
    diagnostic(&other, 811)?;
    assert_eq!(other.metadata()?.len(), relocated.metadata()?.len());
    let file = root.join("library.sqlite");
    let reader = Library::open_reader(&file)?;
    let catalog = Catalog::new(profile)?;
    let timeout = Duration::from_secs(3);
    let relocate = |n, path: PathBuf| -> Result<_> {
        let ticket = Ticket {
            deck: 0,
            generation: Generation(n),
            epoch: Epoch(1),
            work: catalog.invalidate(0),
        };
        catalog.submit(Request::Load(
            ticket,
            Input::Relocate(id.clone(), path, Some(concert.version)),
        ))?;
        let Reply::Load(_, result) = catalog.replies.recv_timeout(timeout)? else {
            bail!("Réponse de relocalisation attendue")
        };
        Ok(result)
    };
    assert!(reader.get(&id)?.missing);
    let err = relocate(1, other)?
        .err()
        .context("Contenu étranger accepté")?;
    assert!(err.to_string().contains("ne correspond pas"));
    assert!(reader.get(&id)?.missing);
    assert_eq!(reader.browse_cancellable("all", "", 0, 50, &|| false)?.1, 1);
    let loaded = relocate(2, relocated.clone())??;
    assert_eq!(loaded.preparation, concert);
    assert!(loaded.track.favorite);
    assert_eq!(loaded.track.path, relocated);
    assert_eq!(reader.preparation(&id, None)?, shared);
    assert_eq!(
        reader
            .browse_cancellable("all", "available:yes", 0, 50, &|| false)?
            .1,
        1
    );
    // Bulk relocation uses the same content identity. It reuses analysis,
    // preserves duplicate occurrences and never treats the filename as an ID.
    let moved = dir.path().join("troisième racine");
    fs::create_dir_all(moved.join("niveau"))?;
    let final_path = moved.join("niveau/original.wav");
    fs::rename(relocated, &final_path)?;
    assert!(reader.get(&id)?.missing);
    catalog.import(moved)?;
    loop {
        match catalog.replies.recv_timeout(timeout)? {
            Reply::Refresh => continue,
            Reply::Indexed(..) => break,
            Reply::Error(m) => bail!(m),
            _ => bail!("Import de la nouvelle racine attendu"),
        }
    }
    let entries = reader.materialize_cancellable(list, 2, &|| false)?;
    assert_eq!(entries.len(), 2);
    assert!(
        entries.iter().all(|t| t.path == final_path
            && t.id == id
            && !t.missing
            && t.version == shared.version)
    );
    assert_eq!(reader.preparation(&id, Some(concert.version))?, concert);
    assert_eq!(reader.preparation(&id, None)?, shared);
    Ok(())
}

#[test]
fn a_stale_import_button_or_result_cannot_stop_a_new_scan() -> Result<()> {
    let imports = super::Imports::default();
    let a = imports.begin()?;
    assert!(imports.begin().is_err());
    assert_eq!(imports.current(), a);
    assert!(imports.finish(a));
    let b = imports.begin()?;
    assert_ne!(a, b);
    assert!(!imports.finish(a));
    assert_eq!(imports.current(), b);
    assert!(imports.finish(b));
    assert!(!imports.finish(b));
    assert!(!imports.finish(0));
    assert_eq!(imports.current(), 0);
    Ok(())
}

#[test]
fn concert_projection_precedes_filter_pagination_and_duplicate_expansion() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Répétition.wav");
    diagnostic(&file, 81)?;
    let mut db = Library::open(&dir.path().join("library.sqlite"))?;
    let media = gv_media::prepare(&file)?;
    db.index(&media)?;
    let id = media.track.id;
    db.favorite(&id)?;
    let mut edit = db.preparation(&id, None)?;
    edit.bpm = 110.;
    edit.key = "Mi".into();
    edit.tags = vec!["Été".into()];
    let frozen = db.revise(&id, edit)?;
    let mut change = frozen.clone();
    change.bpm = 127.;
    change.key = "Do".into();
    change.tags.clear();
    let common = db.revise(&id, change)?;
    let dynamic = db.create_list("Été", Some("tag:été"), &[])?;
    let repeated = db.create_list("Rappels", None, &vec![id.clone(); 51])?;
    for mode in [
        "all".into(),
        "favorite".into(),
        "history".into(),
        "queue".into(),
        format!("list:{dynamic}"),
    ] {
        let mut q = query(&mode);
        q.history.push(id.clone());
        q.queue.push(id.clone());
        q.pins.insert(id.clone(), frozen.version);
        for text in ["bpm:110 tag:été key:mi", "disponible:oui Mi 110"] {
            q.text = text.into();
            let (rows, total) = page(&mut db, &q)?;
            assert_eq!(total, 1, "{mode} {text}");
            assert_eq!(rows[0].version, frozen.version);
            assert_eq!(rows[0].bpm, 110.);
            assert_eq!(rows[0].tags, ["Été"]);
        }
        q.text = "bpm:127".into();
        assert_eq!(page(&mut db, &q)?.1, 0);
    }
    let mut q = query(&format!("list:{repeated}"));
    q.text = "tag:été".into();
    q.pins.insert(id.clone(), frozen.version);
    let (a, total) = page(&mut db, &q)?;
    q.offset = 50;
    let (b, total_b) = page(&mut db, &q)?;
    assert_eq!((a.len(), b.len(), total, total_b), (50, 1, 51, 51));
    assert_ne!(a[49].entry, b[0].entry);
    assert_eq!(b[0].version, frozen.version);
    q.pins.clear();
    q.text.clear();
    assert_eq!(page(&mut db, &q)?.0[0].version, common.version);
    q.pins.insert(id, common.version + 100);
    q.text = "absent:oui".into();
    let (rows, count) = page(&mut db, &q)?;
    assert_eq!(count, 51);
    assert!(rows[0].missing && rows[0].key.is_empty());
    assert_eq!(rows[0].version, common.version + 100);
    Ok(())
}

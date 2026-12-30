use super::*;
use std::time::Instant;

#[test]
fn search_fifty_thousand_tracks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut library = Library::reference_catalogue(&dir.path().join("catalog.sqlite"))?;
    let scenarios = [
        ("", 50000),
        ("artiste 071", 100),
        ("titre 49852", 1),
        ("bpm:120-124", 5000),
        ("aucun", 0),
    ];
    let mut micros = Vec::new();
    for pass in 0..6 {
        let mut raw = Vec::new();
        for n in 0..scenarios.len() {
            let i = if pass % 2 == 0 {
                n
            } else {
                scenarios.len() - 1 - n
            };
            let (query, expected) = scenarios[i];
            let start = Instant::now();
            let (tracks, total) = library.search(query, 0, 50)?;
            let elapsed = start.elapsed().as_micros();
            raw.push(elapsed);
            if pass != 0 {
                micros.push(elapsed);
            }
            assert_eq!(total, expected);
            assert_eq!(tracks.len(), expected.min(50));
        }
        println!("search-50k pass={pass} us={raw:?}");
    }
    micros.sort_unstable();
    println!(
        "search-50k warm n={} p50={} p95={} p99={} max={} us",
        micros.len(),
        micros[12],
        micros[23],
        micros[24],
        micros[24]
    );
    for (query, offset, expected) in [("", 49950, 50000), ("tag:soirée", 4950, 5000)] {
        let mut samples = Vec::new();
        for _ in 0..5 {
            let start = Instant::now();
            let (page, count) = library.search(query, offset, 50)?;
            samples.push(start.elapsed().as_micros());
            assert_eq!(count, expected);
            assert_eq!(page.len(), 50);
            for item in page {
                let p = library.preparation(&item.id, Some(item.version))?;
                assert_eq!(p.tags, item.tags);
            }
        }
        println!("search-50k deep {query:?} offset={offset} us={samples:?}");
    }
    let reader = Library::open_reader(&dir.path().join("catalog.sqlite"))?;
    let unavailable = library.create_list("Absents", Some("absent:oui"), &[])?;
    let brief = library.create_list("Filtre", Some("absent:oui tag:soirée bpm:120-129"), &[])?;
    for (q, expected) in [("available:yes", 0), ("absent:oui", 50000)] {
        reader.purge_availability();
        let start = Instant::now();
        let (page, count) = reader.browse_cancellable("all", q, 49950, 50, &|| false)?;
        println!("availability-50k {q} us={}", start.elapsed().as_micros());
        assert_eq!(count, expected);
        assert_eq!(page.len(), expected.min(50));
        assert!(page.iter().all(|t| t.missing));
    }
    let mut hot = vec![];
    for idx in 0..25 {
        let start = Instant::now();
        let (rows, n) =
            reader.browse_cancellable("all", "absent:oui", idx * 1000, 50, &|| false)?;
        hot.push(start.elapsed().as_micros());
        assert_eq!((rows.len(), n), (50, 50000));
    }
    hot.sort_unstable();
    println!(
        "availability-50k warm n=25 p50={} p95={} p99={} us",
        hot[12], hot[23], hot[24]
    );
    let found = dir.path().join("moved.wav");
    std::fs::write(&found, b"updated")?;
    let (size, modified) = stamp(&found)?;
    library.db.execute("INSERT INTO locations(track,path,bytes,modified) SELECT id,?1,?2,?3 FROM tracks WHERE rowid=49999",
        params![path_bytes(&found),size,modified])?;
    // The writer's revision invalidates even pages not currently displayed.
    let (visible, n) = reader.browse_cancellable("all", "available:yes", 0, 50, &|| false)?;
    assert_eq!(n, 1);
    assert_eq!(visible[0].path, found);
    // A changed visible file is detected even with an unchanged DB revision.
    std::fs::remove_file(found)?;
    assert_eq!(
        reader
            .browse_cancellable("all", "available:yes", 0, 50, &|| false)?
            .1,
        0
    );
    reader.purge_availability();
    let checks = std::cell::Cell::new(0);
    let cancel = || {
        checks.set(checks.get() + 1);
        checks.get() > 150
    };
    assert!(
        reader
            .browse_cancellable("all", "absent:oui", 0, 50, &cancel)
            .is_err()
    );
    assert_eq!(checks.get(), 151);
    let checks = std::cell::Cell::new(0);
    let count = || {
        checks.set(checks.get() + 1);
        false
    };
    assert!(
        reader
            .materialize_cancellable(unavailable, 1024, &count)
            .is_err()
    );
    assert!(
        checks.get() <= 1030,
        "bounded materialization must stop on the first extra item"
    );
    checks.set(0);
    let start = Instant::now();
    let rows = reader.materialize_cancellable(brief, 1024, &count)?;
    assert_eq!(rows.len(), 1000);
    assert!(
        checks.get() <= 1010,
        "one database pass even beyond page 500"
    );
    println!(
        "availability-list-50k rows={} checks={} us={}",
        rows.len(),
        checks.get(),
        start.elapsed().as_micros()
    );
    Ok(())
}

#[test]
fn migrate_a_live_wal_with_edits_undo_and_abandoned_branches() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let old = dir.path().join("v1.sqlite");
    let new = dir.path().join("v2.sqlite");
    let writer = Connection::open(&old)?;
    writer.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")?;
    writer.execute_batch(schema::V1)?;
    writer.execute_batch("
        INSERT INTO tracks(id,title,artist,key_name,search_text,bpm,first,confidence,energy,
        frames,rate,analysis_version,favorite) VALUES
        ('a','Ancien titre','Artiste','Am','ancien titre artiste am',120,0,0.83,0.75,96000,48000,1,1),
        ('b','Deuxième','Artiste','A','deuxième artiste a',122,0,0.5,0.5,48000,48000,1,0);
        INSERT INTO edits VALUES
        (1,'a',NULL,130,128,'[null,null,null,null,null,null,null,200.5]'),
        (2,'a',1,131,256,'[null,null,null,null,null,null,null,200.5]'),
        (3,'b',NULL,125,75,'[null,null,null,null,null,null,null,null]'),
        (4,'a',1,133,512,'[null,null,null,null,null,null,null,200.5]');
        INSERT INTO actions(track,edit,undo) VALUES
        ('a',1,0),('a',2,0),('a',1,1),('b',3,0),('a',4,0),('a',1,1);
        UPDATE tracks SET current_edit = CASE WHEN id='a' THEN 1 ELSE 3 END;
        INSERT INTO history(track) VALUES ('b'),('a');
    ")?;
    assert!(old.with_extension("sqlite-wal").metadata()?.len() > 0);
    Library::migrate_v1(&old, &new)?;
    assert_eq!(
        writer.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?,
        1
    );
    assert_eq!(
        writer.query_row("SELECT count(*) FROM edits", [], |r| r.get::<_, u32>(0))?,
        4
    );
    let mut library = Library::open(&new)?;
    let value = library.preparation("a", None)?;
    assert_eq!(value.first, 128.);
    assert_eq!(value.cues[7], Some(200.5));
    assert!(library.get("a")?.favorite);
    assert_eq!(library.browse("history", "", 0, 10)?.1, 2);
    let next = library.revert("a", value.version, true)?;
    assert_eq!(next.bpm, 133.);
    assert_eq!(
        library.revert("b", library.get("b")?.version, false)?.bpm,
        122.
    );
    assert!(Library::migrate_v1(&old, &new).is_err());
    writer.execute("UPDATE tracks SET current_edit=2 WHERE id='a'", [])?;
    let failed = dir.path().join("failed.sqlite");
    assert!(Library::migrate_v1(&old, &failed).is_err());
    assert!(!failed.exists());
    Ok(())
}

#[test]
fn compact_wal_copy_preserves_versions_and_lists_without_peaks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let live = dir.path().join("live.sqlite");
    let copy = dir.path().join("copy.sqlite");
    let mut writer = Library::open(&live)?;
    writer.db.execute_batch(
        "PRAGMA wal_autocheckpoint=0;
        INSERT INTO tracks(id,title,artist,key_name,search_text,bpm,first,confidence,energy,
        frames,rate,analysis_version) VALUES
        ('a','Mesure','Lab','Am','mesure lab am',120,0,0.83,0.75,96000,48000,1);
        INSERT INTO waveforms(track,samples) VALUES ('a',zeroblob(32768));",
    )?;
    revisions::initial(&writer.db, "a")?;
    let mut p = writer.preparation("a", None)?;
    p.cues[7] = Some(42000.5);
    let p = writer.revise("a", p)?;
    let list = writer.create_list("Soirée", None, &["a".into(), "a".into()])?;
    assert!(live.with_extension("sqlite-wal").metadata()?.len() > 0);
    std::fs::File::create_new(&copy)?;
    Library::export_database(&live, &copy)?;
    assert!(Library::export_database(&live, &copy).is_err());
    assert!(!copy.with_extension("sqlite-wal").exists());
    let mut reader = Library::open_reader(&copy)?;
    assert_eq!(reader.preparation("a", None)?, p);
    assert_eq!(reader.materialize(list, 2)?.len(), 2);
    assert!(!reader.db.prepare("SELECT 1 FROM waveforms")?.exists([])?);
    assert!(writer.db.prepare("SELECT 1 FROM waveforms")?.exists([])?);
    assert_eq!(
        reader
            .db
            .query_row("PRAGMA freelist_count", [], |r| r.get::<_, usize>(0))?,
        0
    );
    drop(reader);
    let other = Connection::open(&copy)?;
    other.execute("UPDATE tracks SET head=NULL", [])?;
    assert!(Library::verify_database(&copy).is_err());
    other.execute_batch("PRAGMA user_version=9")?;
    assert!(Library::verify_database(&copy).is_err());
    Ok(())
}

#[test]
fn unavailable_peak_storage_cannot_reject_a_load_or_rollback_an_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("peak.wav");
    let mut wav = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )?;
    for v in [0_i16, 8192, -8192, 0] {
        wav.write_sample(v)?;
    }
    wav.finalize()?;
    let original = crate::prepare(&path)?;
    let id = &original.track.id;
    let mut db = Library::open(&dir.path().join("local.sqlite"))?;
    db.db.execute_batch(
        "CREATE TRIGGER deny_cache BEFORE INSERT ON waveforms
        BEGIN SELECT RAISE(FAIL,'Cache unavailable'); END;",
    )?;
    db.index(&original)?;
    let mut p = db.preparation(id, None)?;
    p.bpm = 124.;
    let edited = db.revise(id, p)?;
    let plan = db.load_plan(id, None)?;
    assert!(plan.needs_wave());
    let job = plan.wave_plan();
    let loaded = plan.decode(&|| false)?;
    assert!(loaded.wave.is_empty());
    assert_eq!(loaded.source.pcm.get(1), Some([0.25, 0.25]));
    assert_eq!(loaded.preparation, edited);
    let (key, peaks) = job.rebuild(&|| false)?;
    assert_eq!(id, &key);
    assert_eq!(peaks, original.wave);
    assert!(db.store_wave(&key, &peaks).is_err());
    db.index(&loaded)?;
    assert_eq!(db.prepare(id)?.preparation, edited);
    db.db.execute_batch("DROP TABLE waveforms")?;
    assert_eq!(db.prepare(id)?.preparation, edited);
    Ok(())
}

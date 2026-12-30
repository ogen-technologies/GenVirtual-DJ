//! Migration always operates on a private SQLite backup. The source, including
//! any uncheckpointed WAL, is never replaced by the migration.
use super::{Connection, Library, Preparation, revisions};
use anyhow::{Context, Result, ensure};
use rusqlite::{
    OpenFlags,
    backup::{Backup, StepResult},
    params,
};
use std::{fs::File, path::Path, time::Duration};

pub(super) const V1: &str = "
CREATE TABLE tracks (
  id TEXT PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, key_name TEXT NOT NULL,
  search_text TEXT NOT NULL, bpm REAL NOT NULL, first REAL NOT NULL, confidence REAL NOT NULL,
  energy REAL NOT NULL, frames INTEGER NOT NULL, rate INTEGER NOT NULL, analysis_version INTEGER NOT NULL,
  favorite INTEGER NOT NULL DEFAULT 0, current_edit INTEGER REFERENCES edits(id)
);
CREATE INDEX track_search ON tracks(search_text, id);
CREATE TABLE locations (
  seq INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT NOT NULL REFERENCES tracks(id),
  path BLOB NOT NULL, bytes INTEGER NOT NULL, modified INTEGER NOT NULL, UNIQUE(track,path)
);
CREATE INDEX location_order ON locations(track,seq DESC);
CREATE TABLE edits (
  id INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT NOT NULL REFERENCES tracks(id),
  previous INTEGER REFERENCES edits(id), bpm REAL NOT NULL, first REAL NOT NULL, cues TEXT NOT NULL
);
CREATE TABLE actions (
  revision INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT NOT NULL REFERENCES tracks(id),
  edit INTEGER REFERENCES edits(id), undo INTEGER NOT NULL
);
CREATE TABLE history (
  seq INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT NOT NULL REFERENCES tracks(id),
  played_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX recent ON history(track,seq DESC);
CREATE TABLE waveforms (
  seq INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT UNIQUE NOT NULL REFERENCES tracks(id),
  samples BLOB NOT NULL CHECK(length(samples) BETWEEN 1 AND 32768)
);
CREATE TRIGGER trim_cache AFTER INSERT ON waveforms BEGIN
  DELETE FROM waveforms WHERE seq <= NEW.seq - 2048;
END;
PRAGMA application_id = 1196835906;
PRAGMA user_version = 1;
";

const APP_ID: u32 = 1196835906;

const V2: &str = "
CREATE TABLE snapshots (
 id INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT NOT NULL REFERENCES tracks(id),
 parent INTEGER REFERENCES snapshots(id), data TEXT NOT NULL CHECK(length(CAST(data AS BLOB)) <= 262144),
 bpm REAL NOT NULL, key_name TEXT NOT NULL, tags TEXT NOT NULL
);
CREATE TABLE changes (
 version INTEGER PRIMARY KEY AUTOINCREMENT, track TEXT NOT NULL REFERENCES tracks(id),
 snapshot INTEGER NOT NULL REFERENCES snapshots(id), kind TEXT NOT NULL
);
CREATE INDEX change_history ON changes(track,version DESC);
CREATE INDEX change_snapshot ON changes(snapshot);
CREATE TABLE redo (
 version INTEGER PRIMARY KEY REFERENCES changes(version), track TEXT NOT NULL REFERENCES tracks(id)
);
CREATE INDEX redo_order ON redo(track,version DESC);
ALTER TABLE tracks ADD COLUMN head INTEGER REFERENCES changes(version);
ALTER TABLE tracks ADD COLUMN search_bpm REAL;
ALTER TABLE tracks ADD COLUMN search_key TEXT;
CREATE INDEX track_search_bpm ON tracks(search_bpm);
CREATE INDEX track_search_key ON tracks(search_key);
CREATE INDEX track_head ON tracks(head);
CREATE TABLE tag_index (
 snapshot INTEGER NOT NULL REFERENCES snapshots(id), tag TEXT NOT NULL,
 PRIMARY KEY(tag,snapshot)
) WITHOUT ROWID;
CREATE TABLE playlists (
 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
 query TEXT CHECK(query IS NULL OR length(query)<=2048)
);
CREATE TABLE entries (
 id INTEGER PRIMARY KEY AUTOINCREMENT, list INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
 rank INTEGER NOT NULL, track TEXT NOT NULL REFERENCES tracks(id)
);
CREATE INDEX entry_order ON entries(list,rank,id);
CREATE INDEX track_entries ON entries(track,list);
CREATE INDEX track_favorite ON tracks(favorite,search_text,id);
";

fn header(db: &Connection) -> Result<(u32, u32)> {
    let ver = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let app = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
    Ok((ver, app))
}

fn check(db: &Connection) -> Result<()> {
    ensure!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
        "Bibliothèque endommagée"
    );
    ensure!(
        !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "Liens de bibliothèque invalides"
    );
    Ok(())
}

fn copy_snapshot(from: &Connection, to: &mut Connection) -> Result<()> {
    let backup = Backup::new(from, to)?;
    loop {
        match backup.step(256)? {
            StepResult::Done => return Ok(()),
            StepResult::More => {}
            _ => anyhow::bail!("Sauvegarde SQLite occupée, réessayer après fermeture"),
        }
    }
}

impl Library {
    /// Connections owned by independent read workers never migrate a profile
    /// or request a write transaction. Live WAL changes remain visible.
    pub fn open_reader(source: &Path) -> Result<Self> {
        ensure!(
            source.symlink_metadata()?.is_file(),
            "Bibliothèque inaccessible"
        );
        let db = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.pragma_update(None, "trusted_schema", false)?;
        ensure!(header(&db)? == (2, APP_ID), "Bibliothèque v2 attendue");
        Ok(Self {
            db,
            availability: Default::default(),
        })
    }

    /// The caller reserves a fresh file in its private staging directory.
    /// Read one WAL snapshot, then compact the detached copy after dropping
    /// the disposable peaks. Never checkpoint or VACUUM the live database.
    pub fn export_database(source: &Path, target: &Path) -> Result<()> {
        let meta = target.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.len() == 0,
            "Fichier de sauvegarde déjà utilisé"
        );
        let from = Self::open_reader(source)?.db;
        from.execute_batch("BEGIN")?;
        ensure!(header(&from)? == (2, APP_ID), "Bibliothèque v2 attendue");
        let mut to = Connection::open_with_flags(target, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        to.pragma_update(None, "trusted_schema", false)?;
        copy_snapshot(&from, &mut to)?;
        from.execute_batch("ROLLBACK")?;
        to.pragma_update(None, "journal_mode", "DELETE")?;
        to.execute_batch("DELETE FROM waveforms; VACUUM")?;
        drop(to);
        File::open(target)?.sync_all()?;
        Self::verify_database(target)
    }

    pub fn verify_database(source: &Path) -> Result<()> {
        let db = Self::open_reader(source)?.db;
        db.execute_batch("BEGIN")?;
        ensure!(
            db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? == "ok",
            "Bibliothèque endommagée"
        );
        ensure!(
            !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
            "Liens de bibliothèque invalides"
        );
        db.prepare(
            "SELECT t.head,t.search_bpm,t.search_key,c.version,s.data,p.query,e.rank,
                    l.path,r.version,i.tag,h.played_at,w.samples FROM tracks t,changes c,
                    snapshots s,playlists p,entries e,locations l,redo r,tag_index i,
                    history h,waveforms w LIMIT 0",
        )?;
        ensure!(
            !db.prepare("SELECT 1 FROM tracks t LEFT JOIN changes c ON c.version=t.head AND c.track=t.id
                         LEFT JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id WHERE s.id IS NULL")?.exists([])?,
            "Révisions de titres incohérentes"
        );
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.pragma_update(None, "trusted_schema", false)?;
        db.pragma_update(None, "foreign_keys", true)?;
        match header(&db)? {
            (0, 0) => {
                ensure!(
                    !db.prepare("SELECT 1 FROM sqlite_schema")?.exists([])?,
                    "Base étrangère"
                );
                let tx = db.transaction()?;
                tx.execute_batch(V1)?;
                migrate(&tx)?;
                tx.commit()?;
            }
            (2, APP_ID) => {
                db.prepare("SELECT t.head,t.search_bpm,t.search_key,c.version,s.data,p.query FROM tracks t,changes c,snapshots s,playlists p LIMIT 0")?;
            }
            _ => anyhow::bail!("Version de bibliothèque incompatible, original préservé"),
        }
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        db.pragma_update(None, "wal_autocheckpoint", 1000)?;
        Ok(Self {
            db,
            availability: Default::default(),
        })
    }

    /// The caller publishes the entire staging directory (sets and DB)
    /// together, only after this routine has closed and checked its copy.
    pub fn migrate_v1(source: &Path, destination: &Path) -> Result<()> {
        ensure!(
            source.symlink_metadata()?.is_file(),
            "Ancienne bibliothèque inaccessible"
        );
        let from = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        from.pragma_update(None, "trusted_schema", false)?;
        from.execute_batch("BEGIN")?;
        ensure!(
            header(&from)? == (1, APP_ID),
            "Ancienne bibliothèque incompatible"
        );
        let parent = destination
            .parent()
            .context("Dossier de migration manquant")?;
        let temp = tempfile::NamedTempFile::new_in(parent)?;
        {
            let mut to = Connection::open(temp.path())?;
            to.pragma_update(None, "trusted_schema", false)?;
            copy_snapshot(&from, &mut to)?;
            from.execute_batch("ROLLBACK")?;
            to.pragma_update(None, "journal_mode", "DELETE")?;
            to.pragma_update(None, "foreign_keys", true)?;
            check(&to)?;
            let tx = to.transaction()?;
            migrate(&tx)?;
            check(&tx)?;
            tx.commit()?;
            ensure!(
                header(&to)? == (2, APP_ID),
                "Migration de bibliothèque incomplète"
            );
        }
        temp.as_file().sync_all()?;
        temp.persist_noclobber(destination)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    }
}

fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(V2)?;
    db.execute_batch("CREATE TEMP TABLE replay(track TEXT PRIMARY KEY, edit INTEGER)")?;
    {
        let mut tracks = db.prepare("SELECT id FROM tracks ORDER BY rowid")?;
        let mut rows = tracks.query([])?;
        while let Some(row) = rows.next()? {
            let track: String = row.get(0)?;
            revisions::initial(db, &track)?;
        }
    }
    // Replay the original chronological log, including abandoned branches.
    // An undo always points to the exact previous snapshot of the same title.
    let mut edits = 0i64;
    {
        let mut actions = db.prepare(
            "SELECT a.track,a.edit,a.undo,e.previous,e.bpm,e.first,
            CASE WHEN length(CAST(e.cues AS BLOB))<=1024 THEN e.cues END
            FROM actions a LEFT JOIN edits e ON e.id=a.edit AND e.track=a.track ORDER BY revision",
        )?;
        let mut rows = actions.query([])?;
        while let Some(r) = rows.next()? {
            let id: String = r.get(0)?;
            let edit: Option<i64> = r.get(1)?;
            let undo: i64 = r.get(2)?;
            let previous: Option<i64> = db.query_row(
                "SELECT (SELECT edit FROM replay WHERE track=?1)",
                [&id],
                |r| r.get(0),
            )?;
            let mut value: Preparation = revisions::read(db, &id, None)?.preparation;
            if undo == 1 {
                let current = previous.context("Annulation sans édition d’origine")?;
                let expected: Option<i64> = db.query_row(
                    "SELECT previous FROM edits WHERE id=?1 AND track=?2",
                    params![current, id],
                    |r| r.get(0),
                )?;
                ensure!(edit == expected, "Historique incohérent");
                revisions::revert(db, &id, value.version, false)?;
            } else {
                ensure!(
                    undo == 0 && edit.is_some() && previous == r.get(3)?,
                    "Édition d’origine incohérente"
                );
                value.bpm = r.get(4)?;
                value.first = r.get(5)?;
                value.cues = serde_json::from_str(&r.get::<_, String>(6)?)?;
                revisions::edit(db, &id, value, true)?;
                edits += 1;
            }
            db.execute(
                "INSERT OR REPLACE INTO replay VALUES (?1,?2)",
                params![id, edit],
            )?;
        }
    }
    ensure!(
        edits == db.query_row("SELECT count(*) FROM edits", [], |r| r.get::<_, i64>(0))?,
        "Éditions absentes de l’ancien journal"
    );
    ensure!(
        !db.prepare(
            "SELECT 1 FROM tracks t LEFT JOIN replay r ON r.track=t.id
        WHERE t.current_edit IS NOT r.edit OR t.head IS NULL"
        )?
        .exists([])?,
        "Révision initiale incohérente"
    );
    db.execute_batch(
        "DROP TABLE replay; DROP TABLE actions;
        ALTER TABLE tracks DROP COLUMN current_edit; DROP TABLE edits;
        PRAGMA user_version=2;",
    )?;
    Ok(())
}

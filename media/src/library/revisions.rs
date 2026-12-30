//! The content graph and command sequence are distinct. Undo and redo select
//! an existing snapshot but always issue a new version, preventing ABA races.
use super::{Connection, Edits, Library};
use crate::{Preparation, Prepared};
use anyhow::{Context, Result, ensure};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub(super) preparation: Preparation,
    pub(super) analysis: Analysis,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Analysis {
    pub(super) rate: u32,
    pub(super) frames: u32,
    pub(super) confidence: f64,
    pub(super) energy: f64,
    first: f64,
    bpm: f64,
    key: String,
    algorithm: i64,
}

impl Snapshot {
    pub(super) fn restore(self, media: &mut Prepared) -> Result<()> {
        let p = self.preparation;
        let a = self.analysis;
        let src = &mut media.source;
        ensure!(
            src.rate == a.rate && src.len == a.frames as usize,
            "Durée ou fréquence modifiée"
        );
        let map = p.map(src.rate)?;
        (src.bpm, src.first, src.cues, src.map) = (p.bpm, p.first, p.cues, map);
        let t = &mut media.track;
        t.version = p.version;
        t.bpm = p.bpm;
        t.key.clone_from(&p.key);
        t.tags.clone_from(&p.tags);
        t.energy = a.energy;
        t.confidence = a.confidence;
        media.preparation = p;
        Ok(())
    }
}

pub(super) fn initial(db: &Connection, id: &str) -> Result<()> {
    let a = db.query_row(
        "SELECT rate,frames,bpm,first,key_name,confidence,energy,analysis_version
        FROM tracks WHERE id=?1",
        [id],
        |r| {
            Ok(Analysis {
                rate: r.get(0)?,
                frames: r.get(1)?,
                bpm: r.get(2)?,
                first: r.get(3)?,
                key: r.get(4)?,
                confidence: r.get(5)?,
                energy: r.get(6)?,
                algorithm: r.get(7)?,
            })
        },
    )?;
    ensure!(
        (0.0..=1.0).contains(&a.confidence) && (0.0..=1.0).contains(&a.energy),
        "Analyse incohérente"
    );
    let preparation = Preparation {
        bpm: a.bpm,
        first: a.first,
        key: a.key.clone(),
        ..Default::default()
    };
    preparation.validate(a.frames as usize, a.rate)?;
    let snapshot = insert(
        db,
        id,
        Snapshot {
            preparation,
            analysis: a,
        },
        None,
    )?;
    advance(db, id, snapshot, "analysis")?;
    Ok(())
}

pub(super) fn read(db: &Connection, id: &str, version: Option<u64>) -> Result<Snapshot> {
    let (version, data, frames, rate): (u64, String, u32, u32) = db
        .query_row(
            "SELECT c.version,s.data,t.frames,t.rate FROM tracks t
        JOIN changes c ON c.version=coalesce(?2,t.head) AND c.track=t.id
        JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id
        WHERE t.id=?1 AND length(CAST(s.data AS BLOB)) <= 262144",
            params![id, version],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .context("Titre ou version de préparation introuvable")?;
    let mut snap: Snapshot = serde_json::from_str(&data)?;
    ensure!(
        snap.analysis.rate == rate && snap.analysis.frames == frames,
        "Préparation incompatible avec ce titre"
    );
    snap.preparation.version = version;
    snap.preparation.validate(frames as usize, rate)?;
    Ok(snap)
}

fn insert(db: &Connection, id: &str, mut snap: Snapshot, parent: Option<i64>) -> Result<i64> {
    let p = &mut snap.preparation;
    p.version = 0; // the immutable command row owns the public version
    let body = serde_json::to_string(&snap)?;
    let p = &snap.preparation;
    db.execute(
        "INSERT INTO snapshots(track,parent,data,bpm,key_name,tags) VALUES (?1,?2,?3,?4,?5,?6)",
        params![
            id,
            parent,
            body,
            p.bpm,
            p.key,
            serde_json::to_string(&p.tags)?
        ],
    )?;
    let snapshot = db.last_insert_rowid();
    for tag in &p.tags {
        db.execute(
            "INSERT INTO tag_index(snapshot,tag) VALUES (?1,?2)",
            params![snapshot, tag.to_lowercase()],
        )?;
    }
    Ok(snapshot)
}

fn advance(db: &Connection, id: &str, snapshot: i64, kind: &str) -> Result<u64> {
    ensure!(
        db.execute(
            "INSERT INTO changes(track,snapshot,kind)
        SELECT ?1,id,?3 FROM snapshots WHERE id=?2 AND track=?1",
            params![id, snapshot, kind]
        )? == 1,
        "Version étrangère au titre"
    );
    let version = u64::try_from(db.last_insert_rowid())?;
    db.execute(
        "UPDATE tracks SET head=?2 WHERE id=?1",
        params![id, version],
    )?;
    project(db, id)?;
    Ok(version)
}

/// Derived filter keys are rebuilt inside the same transaction as the head
/// or title change. Scanning 50k metadata rows never fetches 50k JSON bodies.
pub(super) fn project(db: &Connection, id: &str) -> Result<()> {
    let (title, artist, key, bpm): (String, String, String, f64) = db
        .prepare_cached(
            "SELECT t.title,t.artist,s.key_name,s.bpm FROM tracks t
        JOIN changes c ON c.version=t.head AND c.track=t.id
        JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id WHERE t.id=?1",
        )?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let text = format!("{title} {artist} {key} {bpm}").to_lowercase();
    db.prepare_cached("UPDATE tracks SET search_text=?2,search_key=?3,search_bpm=?4 WHERE id=?1")?
        .execute(params![id, text, key.to_lowercase(), bpm])?;
    Ok(())
}

pub(super) fn edit(
    db: &Connection,
    id: &str,
    mut next: Preparation,
    force: bool,
) -> Result<Preparation> {
    let old = read(db, id, None)?;
    ensure!(
        next.version == old.preparation.version,
        "Préparation modifiée depuis l’ouverture, rechargez le titre"
    );
    next.validate(old.analysis.frames as usize, old.analysis.rate)?;
    next.normalize();
    if next.key.is_empty() {
        next.key.clone_from(&old.analysis.key);
    }
    if !force && old.preparation == next {
        return Ok(next);
    }
    let previous: i64 = db.query_row(
        "SELECT snapshot FROM changes WHERE version=?1 AND track=?2",
        params![next.version, id],
        |r| r.get(0),
    )?;
    let snapshot = insert(
        db,
        id,
        Snapshot {
            preparation: next.clone(),
            analysis: old.analysis,
        },
        Some(previous),
    )?;
    db.execute("DELETE FROM redo WHERE track=?1", [id])?;
    next.version = advance(db, id, snapshot, "edit")?;
    Ok(next)
}

pub(super) fn revert(db: &Connection, id: &str, version: u64, redo: bool) -> Result<Preparation> {
    let (head, current, parent): (u64, i64, Option<i64>) = db.query_row(
        "SELECT c.version,s.id,s.parent FROM tracks t
         JOIN changes c ON c.version=t.head AND c.track=t.id
         JOIN snapshots s ON s.id=c.snapshot AND s.track=t.id WHERE t.id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    ensure!(
        head == version,
        "La préparation a changé, annulation refusée"
    );
    if redo {
        let (target,snapshot):(u64,i64)=db.query_row(
            "SELECT r.version,s.id FROM redo r JOIN changes c ON c.version=r.version AND r.track=c.track
            JOIN snapshots s ON s.id=c.snapshot AND s.track=c.track
            WHERE r.track=?1 AND s.parent=?2 ORDER BY r.version DESC LIMIT 1", params![id,current],
            |r|Ok((r.get(0)?,r.get(1)?))).context("Aucune modification à rétablir")?;
        db.execute("DELETE FROM redo WHERE version=?1", [target])?;
        advance(db, id, snapshot, "redo")?;
    } else {
        let target = parent.context("Aucune correction à annuler")?;
        db.execute("INSERT INTO redo VALUES (?1,?2)", params![version, id])?;
        advance(db, id, target, "undo")?;
    }
    Ok(read(db, id, None)?.preparation)
}

impl Library {
    /// Resolve every title against a single SQLite read snapshot. If another
    /// instance edits a title during the save, this set still denotes one view.
    pub fn freeze(
        &self,
        titles: std::collections::BTreeSet<String>,
        pins: &std::collections::BTreeMap<String, u64>,
    ) -> Result<std::collections::BTreeMap<String, u64>> {
        let tx = self.db.unchecked_transaction()?;
        let mut result = std::collections::BTreeMap::new();
        for id in titles {
            let item = read(&tx, &id, pins.get(&id).copied())?;
            let version = item.preparation.version;
            ensure!(
                !self.get_at(&id, Some(version))?.missing,
                "Titre introuvable, gel impossible"
            );
            result.insert(id, version);
        }
        tx.commit()?;
        Ok(result)
    }

    pub fn preparation(&self, id: &str, version: Option<u64>) -> Result<Preparation> {
        Ok(read(&self.db, id, version)?.preparation)
    }
    pub fn revise(&mut self, id: &str, p: Preparation) -> Result<Preparation> {
        let tx = self.db.transaction()?;
        let result = edit(&tx, id, p, false)?;
        tx.commit()?;
        Ok(result)
    }
    pub fn revert(&mut self, id: &str, version: u64, redo: bool) -> Result<Preparation> {
        let tx = self.db.transaction()?;
        let result = revert(&tx, id, version, redo)?;
        tx.commit()?;
        Ok(result)
    }
    pub fn edits(&mut self, id: &str) -> Result<Edits> {
        let p = self.preparation(id, None)?;
        Ok((p.bpm, p.first, p.cues))
    }
    pub fn edit(&mut self, id: &str, bpm: f64, first: f64, cues: [Option<f64>; 8]) -> Result<()> {
        let mut p = self.preparation(id, None)?;
        if p.bpm != bpm || p.first != first {
            p.anchors.clear();
            p.approved = false;
            p.extrapolate = false;
        }
        (p.bpm, p.first, p.cues) = (bpm, first, cues);
        self.revise(id, p)?;
        Ok(())
    }
    pub fn undo(&mut self) -> Result<Option<String>> {
        let tx = self.db.transaction()?;
        let candidate: Option<(String, u64)> = tx
            .query_row(
                "SELECT t.id,t.head FROM tracks t JOIN changes c ON c.version=t.head
             JOIN snapshots s ON s.id=c.snapshot WHERE s.parent IS NOT NULL
             ORDER BY s.id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((id, head)) = candidate else {
            return Ok(None);
        };
        revert(&tx, &id, head, false)?;
        tx.commit()?;
        Ok(Some(id))
    }
}

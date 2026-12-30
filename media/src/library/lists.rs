use super::{Connection, Library, Query, Track};
use crate::preparation::label;
use anyhow::{Context, Result, ensure};
use rusqlite::params;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub query: Option<String>,
}

const MAX_LISTS: usize = 1024;
pub const MAX_ITEMS: usize = 16_384;

fn manual(db: &Connection, id: u64) -> Result<()> {
    let writable: bool = db
        .query_row(
            "SELECT query IS NULL FROM playlists WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .context("Liste introuvable")?;
    ensure!(writable, "Une liste dynamique suit ses filtres");
    Ok(())
}

fn count(db: &Connection, id: u64) -> Result<usize> {
    db.query_row("SELECT count(*) FROM entries WHERE list=?1", [id], |r| {
        r.get(0)
    })
    .map_err(Into::into)
}

impl Library {
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let mut st = self
            .db
            .prepare("SELECT id,name,query FROM playlists ORDER BY id")?;
        let rows = st.query_map([], |r| {
            Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                query: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(super) fn list_query(&self, id: u64) -> Result<Option<String>> {
        self.db
            .query_row("SELECT query FROM playlists WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .context("Liste introuvable")
    }

    pub fn create_list(
        &mut self,
        name: &str,
        query: Option<&str>,
        items: &[String],
    ) -> Result<u64> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && label(name, 256),
            "Nom de liste invalide"
        );
        ensure!(items.len() <= MAX_ITEMS, "Liste trop longue");
        if let Some(filter) = query {
            ensure!(items.is_empty(), "Liste dynamique sans entrée manuelle");
            Query::parse(filter)?;
        }
        let tx = self.db.transaction()?;
        ensure!(
            tx.query_row("SELECT count(*) FROM playlists", [], |r| r
                .get::<_, usize>(0))?
                < MAX_LISTS,
            "Nombre maximal de listes atteint"
        );
        tx.execute(
            "INSERT INTO playlists(name,query) VALUES (?1,?2)",
            params![name, query],
        )?;
        let id = u64::try_from(tx.last_insert_rowid())?;
        {
            let mut add = tx.prepare("INSERT INTO entries(list,rank,track) VALUES (?1,?2,?3)")?;
            for (rank, track) in items.iter().enumerate() {
                add.execute(params![id, rank, track])?;
            }
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn delete_list(&mut self, id: u64) -> Result<()> {
        ensure!(
            self.db.execute("DELETE FROM playlists WHERE id=?1", [id])? == 1,
            "Liste introuvable"
        );
        Ok(())
    }

    pub fn append(&mut self, id: u64, track: &str) -> Result<u64> {
        let tx = self.db.transaction()?;
        manual(&tx, id)?;
        let rank = count(&tx, id)?;
        ensure!(rank < MAX_ITEMS, "Liste pleine");
        tx.execute(
            "INSERT INTO entries(list,rank,track) VALUES (?1,?2,?3)",
            params![id, rank, track],
        )?;
        let entry = u64::try_from(tx.last_insert_rowid())?;
        tx.commit()?;
        Ok(entry)
    }

    pub fn remove(&mut self, id: u64, entry: u64) -> Result<()> {
        let tx = self.db.transaction()?;
        manual(&tx, id)?;
        let rank: i64 = tx
            .query_row(
                "DELETE FROM entries WHERE list=?1 AND id=?2 RETURNING rank",
                params![id, entry],
                |r| r.get(0),
            )
            .context("Entrée introuvable")?;
        tx.execute(
            "UPDATE entries SET rank=rank-1 WHERE list=?1 AND rank>?2",
            params![id, rank],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn move_entry(&mut self, id: u64, entry: u64, to: usize) -> Result<()> {
        let tx = self.db.transaction()?;
        manual(&tx, id)?;
        let from: usize = tx
            .query_row(
                "SELECT rank FROM entries WHERE id=?1 AND list=?2",
                params![entry, id],
                |r| r.get(0),
            )
            .context("Entrée introuvable")?;
        ensure!(to < count(&tx, id)?, "Destination hors liste");
        tx.execute(
            "UPDATE entries SET rank=CASE WHEN id=?2 THEN ?3 ELSE rank+?4 END
            WHERE list=?1 AND rank BETWEEN ?5 AND ?6",
            params![
                id,
                entry,
                to,
                if from < to { -1 } else { 1 },
                from.min(to),
                from.max(to)
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn materialize(&mut self, id: u64, max: usize) -> Result<Vec<Track>> {
        self.materialize_cancellable(id, max, &|| false)
    }
    pub fn materialize_cancellable(
        &self,
        id: u64,
        max: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Track>> {
        ensure!(max <= MAX_ITEMS, "Trop d’entrées à matérialiser");
        let (tracks, total) =
            self.browse_snapshot(&format!("list:{id}"), "", 0, max, Some(max), cancelled)?;
        ensure!(tracks.len() == total, "Liste modifiée pendant la lecture");
        Ok(tracks)
    }
}

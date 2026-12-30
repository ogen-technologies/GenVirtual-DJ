//! One SQLite writer. A prepared reader can be built on a separate worker
//! from a pure-data LoadPlan. Audio workers never acquire this connection.
#[cfg(any(test, feature = "ui-test"))]
mod fixture;
mod lists;
mod revisions;
mod schema;
mod search;
#[cfg(test)]
mod tests;

use crate::{
    Discovery, Located, Preparation, Prepared, Track,
    analysis::{self, WAVE_POINTS},
    decode::Input,
    source_at, stamp,
};
use anyhow::{Context, Result, ensure};
pub use lists::Playlist;
use rusqlite::{Connection, OptionalExtension, params};
pub use search::Query;
use std::path::{Path, PathBuf};
pub type Edits = (f64, f64, [Option<f64>; 8]);

pub struct Library {
    db: Connection,
    availability: std::cell::RefCell<Option<search::Availability>>,
}

/// Owned, immutable handoff to one isolated decoder. The result is checked
/// again against the requested revision when the SQL worker receives it.
pub struct LoadPlan {
    track: Track,
    snapshot: revisions::Snapshot,
    wave: Option<Vec<u8>>,
    stamp: (i64, i64),
    pinned: bool,
}

/// Immutable metadata can still be resolved when all old paths are absent.
/// This plan cannot be decoded before a matching file has been identified.
pub struct RelocationPlan {
    track: Track,
    snapshot: revisions::Snapshot,
    wave: Option<Vec<u8>>,
}
impl RelocationPlan {
    fn plan(self, stamp: (i64, i64), pinned: bool) -> LoadPlan {
        LoadPlan {
            track: self.track,
            snapshot: self.snapshot,
            wave: self.wave,
            stamp,
            pinned,
        }
    }

    pub fn bind(
        mut self,
        path: &Path,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(LoadPlan, Located)> {
        let located = Located::identify(path, cancelled)?;
        ensure!(
            located.id == self.track.id,
            "Le fichier choisi ne correspond pas au titre recherché. Emplacement inchangé."
        );
        self.track.path.clone_from(&located.path);
        self.track.missing = false;
        // The entire file has just been hashed, including for a pinned edit.
        Ok((self.plan(located.stamp, false), located))
    }
}

fn overview(samples: &[f32]) -> Result<Vec<u8>> {
    ensure!(
        (1..=WAVE_POINTS).contains(&samples.len()) && samples.iter().all(|v| v.is_finite()),
        "Aperçu d’onde invalide"
    );
    Ok(samples
        .iter()
        .map(|s| (s.clamp(0., 1.) * 255.).round() as u8)
        .collect())
}

/// A separate data-only job. It never keeps the active PCM pool alive.
pub struct WavePlan {
    path: PathBuf,
    id: String,
    stamp: (i64, i64),
    frames: usize,
    rate: u32,
}

impl WavePlan {
    fn open(&self, cancelled: &dyn Fn() -> bool) -> Result<Input> {
        crate::check_cancel(cancelled)?;
        ensure!(
            stamp(&self.path)? == self.stamp
                && crate::fingerprint(&self.path, cancelled)? == self.id,
            "Le média a changé. Réimporter le titre."
        );
        Input::open_indexed(&self.path, self.frames, self.rate, cancelled)
    }
    pub fn rebuild(self, cancelled: &dyn Fn() -> bool) -> Result<(String, Vec<f32>)> {
        let mut input = self.open(cancelled)?;
        let wave = analysis::peaks(&mut input, cancelled)?;
        ensure!(
            stamp(&self.path)? == self.stamp,
            "Média modifié pendant la reconstruction"
        );
        Ok((self.id, wave))
    }
}

impl LoadPlan {
    pub fn version(&self) -> u64 {
        self.snapshot.preparation.version
    }

    pub fn needs_wave(&self) -> bool {
        self.wave.is_none()
    }

    pub fn wave_plan(&self) -> WavePlan {
        WavePlan {
            path: self.track.path.clone(),
            id: self.track.id.clone(),
            stamp: self.stamp,
            frames: self.snapshot.analysis.frames as usize,
            rate: self.snapshot.analysis.rate,
        }
    }

    /// Comparison only. Committing corrections is a separate revisioned command.
    pub fn compare(&self, cancelled: &dyn Fn() -> bool) -> Result<crate::AnalysisSuggestion> {
        let job = self.wave_plan();
        let mut input = job.open(cancelled)?;
        let result = analysis::analyze(&mut input, cancelled)?;
        ensure!(
            stamp(&job.path)? == job.stamp,
            "Média modifié pendant la comparaison"
        );
        Ok(result.suggestion)
    }

    pub fn decode(self, cancelled: &dyn Fn() -> bool) -> Result<Prepared> {
        self.decode_at(0., cancelled)
    }

    /// Warm a distinct decoder at an exact source position. The caller keeps
    /// its fractional component for the transport command at adoption.
    pub fn decode_at(self, frame: f64, cancelled: &dyn Fn() -> bool) -> Result<Prepared> {
        crate::check_cancel(cancelled)?;
        let input = Input::open_indexed(
            &self.track.path,
            self.snapshot.analysis.frames as usize,
            self.snapshot.analysis.rate,
            cancelled,
        )?;
        let p = &self.snapshot.preparation;
        let source = source_at(input, (p.bpm, p.first, p.cues), frame, cancelled)?;
        let wave = self
            .wave
            .unwrap_or_default()
            .into_iter()
            .map(|b| f32::from(b) / 255.)
            .collect();
        // The concert contract binds bytes, even if an external editor
        // preserved the old size, timestamps and nominal sample count.
        if self.pinned {
            ensure!(
                crate::fingerprint(&self.track.path, cancelled)? == self.track.id,
                "Contenu différent de la version figée"
            );
        }
        let mut media = Prepared {
            track: self.track,
            source,
            wave,
            preparation: p.clone(),
        };
        ensure!(
            stamp(&media.track.path)? == self.stamp,
            "Média modifié pendant le chargement"
        );
        self.snapshot.restore(&mut media)?;
        Ok(media)
    }
}

impl Library {
    pub(crate) fn indexed_format(&self, id: &str) -> Result<Option<(usize, u32)>> {
        Ok(self
            .db
            .query_row("SELECT frames,rate FROM tracks WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?)
    }

    pub fn attach_location(&mut self, located: Located) -> Result<(PathBuf, String)> {
        let Located {
            id,
            path,
            stamp: expected,
        } = located;
        ensure!(
            stamp(&path)? == expected,
            "Fichier modifié avant la mise à jour de son emplacement"
        );
        self.db.execute(
            "INSERT OR REPLACE INTO locations(track,path,bytes,modified) VALUES (?1,?2,?3,?4)",
            params![id, path_bytes(&path), expected.0, expected.1],
        )?;
        Ok((path, id))
    }

    pub fn index_discovery(&mut self, result: Discovery) -> Result<(PathBuf, String)> {
        match result {
            Discovery::Known(located) => self.attach_location(located),
            Discovery::New(media) => {
                self.index_scanned(&media)?;
                Ok((media.track.path, media.track.id))
            }
        }
    }

    pub fn index(&mut self, prepared: &Prepared) -> Result<()> {
        let src = &prepared.source;
        self.store(
            &prepared.track,
            &prepared.preparation,
            src.len,
            src.rate,
            &prepared.wave,
        )
    }

    pub fn index_scanned(&mut self, scanned: &crate::Scanned) -> Result<()> {
        ensure!(
            stamp(&scanned.track.path)? == scanned.stamp,
            "Le fichier a changé avant son indexation"
        );
        let p = Preparation {
            bpm: scanned.track.bpm,
            first: scanned.first,
            key: scanned.track.key.clone(),
            ..Default::default()
        };
        self.store(
            &scanned.track,
            &p,
            scanned.frames,
            scanned.rate,
            &scanned.wave,
        )
    }

    fn store(
        &mut self,
        t: &Track,
        preparation: &Preparation,
        len: usize,
        rate: u32,
        wave: &[f32],
    ) -> Result<()> {
        let (size, modified) = stamp(&t.path)?;
        ensure!(len > 0 && rate != 0 && !t.id.is_empty(), "Piste invalide");
        preparation.validate(len, rate)?;
        let wave = (!wave.is_empty()).then(|| overview(wave)).transpose()?;
        let text = format!("{} {}", t.title, t.artist).to_lowercase();
        let tx = self.db.transaction()?;
        let already: Option<(u32, u32)> = tx
            .query_row("SELECT frames,rate FROM tracks WHERE id=?1", [&t.id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let Some((frames, stored_rate)) = already {
            ensure!(
                frames as usize == len && stored_rate == rate,
                "Durée ou fréquence différente du média indexé"
            );
            tx.execute(
                "UPDATE tracks SET title=?2,artist=?3 WHERE id=?1",
                params![t.id, t.title, t.artist],
            )?;
            revisions::project(&tx, &t.id)?;
        } else {
            ensure!(preparation.version == 0, "Analyse d’origine manquante");
            tx.execute("INSERT INTO tracks
                (id,title,artist,key_name,search_text,bpm,first,confidence,energy,frames,rate,analysis_version)
                VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![t.id,t.title,t.artist,t.key,text,preparation.bpm,preparation.first,t.confidence,t.energy,
                    u32::try_from(len)?,rate,analysis::VERSION])?;
            revisions::initial(&tx, &t.id)?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO locations(track,path,bytes,modified) VALUES (?1,?2,?3,?4)",
            params![t.id, path_bytes(&t.path), size, modified],
        )?;
        tx.commit()?;
        // A bad or full cache must never roll back an authoritative import.
        if let Some(wave) = wave {
            let _ = self.write_wave(&t.id, wave);
        }
        Ok(())
    }

    pub fn refresh_wave(&self, media: &Prepared) -> Result<()> {
        self.store_wave(&media.track.id, &media.wave)
    }

    pub fn store_wave(&self, id: &str, samples: &[f32]) -> Result<()> {
        self.write_wave(id, overview(samples)?)
    }

    fn write_wave(&self, id: &str, wave: Vec<u8>) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO waveforms(track,samples) VALUES (?1,?2)",
            params![id, wave],
        )?;
        Ok(())
    }

    pub fn relocation_plan(&self, id: &str, version: Option<u64>) -> Result<RelocationPlan> {
        let track = self.get_at(id, version)?;
        let snapshot = revisions::read(&self.db, id, Some(track.version))?;
        let wave=self.db.query_row("SELECT samples FROM waveforms WHERE track=?1 AND length(samples) BETWEEN 1 AND 32768",
            [id],|r|r.get(0)).ok();
        Ok(RelocationPlan {
            track,
            snapshot,
            wave,
        })
    }

    pub fn load_plan(&self, id: &str, version: Option<u64>) -> Result<LoadPlan> {
        let source = self.relocation_plan(id, version)?;
        ensure!(
            !source.track.missing,
            "Média absent ou modifié. Retrouver ou réimporter le titre."
        );
        let current = stamp(&source.track.path)?;
        Ok(source.plan(current, version.is_some()))
    }

    pub fn prepare(&mut self, id: &str) -> Result<Prepared> {
        self.prepare_cancellable(id, &|| false)
    }
    pub fn prepare_cancellable(
        &mut self,
        id: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Prepared> {
        crate::check_cancel(cancelled)?;
        let plan = self.load_plan(id, None)?;
        let mut item = plan.decode(cancelled)?;
        self.restore(&mut item)?;
        Ok(item)
    }
    pub fn restore(&mut self, media: &mut Prepared) -> Result<()> {
        self.restore_version(media, None)
    }
    pub fn restore_version(&self, media: &mut Prepared, version: Option<u64>) -> Result<()> {
        revisions::read(&self.db, &media.track.id, version)?.restore(media)?;
        media.track.favorite = self.db.query_row(
            "SELECT favorite FROM tracks WHERE id=?1",
            [&media.track.id],
            |r| r.get(0),
        )?;
        Ok(())
    }
    pub fn favorite(&mut self, id: &str) -> Result<()> {
        ensure!(
            self.db
                .execute("UPDATE tracks SET favorite=1-favorite WHERE id=?1", [id])?
                == 1,
            "Titre inconnu"
        );
        Ok(())
    }

    pub fn history(&mut self, id: &str) -> Result<()> {
        self.db
            .execute("INSERT INTO history(track) VALUES (?1)", [id])
            .context("Impossible d'ajouter ce titre à l'historique")?;
        Ok(())
    }
}
#[cfg(unix)]
fn path_bytes(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_vec()
}
#[cfg(unix)]
fn native_path(bytes: Vec<u8>) -> Result<PathBuf> {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}
#[cfg(not(unix))]
fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().as_bytes().to_vec()
}
#[cfg(not(unix))]
fn native_path(bytes: Vec<u8>) -> Result<PathBuf> {
    Ok(PathBuf::from(String::from_utf8(bytes)?))
}

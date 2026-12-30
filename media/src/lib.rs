//! Local media services. Decoding, SQLite and analysis are control-worker jobs.
//! Only the `Pcm` returned in a `Source` is consumed by the audio callback.
mod analysis;
mod decode;
mod library;
mod pages;
mod preparation;

pub use analysis::{AnalysisSuggestion, AnalysisZone};
use anyhow::{Context, Result, ensure};
use decode::Input;
use gv_core::Source;
pub use library::{
    Edits, Library, LoadPlan, Playlist, Query as TrackFilter, RelocationPlan, WavePlan,
};
pub use preparation::{Anchor, Preparation, SavedLoop};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// One stable file-content identity, independent of the current native path.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub key: String,
    pub bpm: f64,
    pub energy: f64,
    pub duration: f64,
    pub confidence: f64,
    pub missing: bool,
    pub favorite: bool,
    pub path: PathBuf,
    pub version: u64,
    pub tags: Vec<String>,
    pub entry: Option<u64>,
}

#[derive(Clone)]
pub struct Prepared {
    pub source: Source,
    pub wave: Vec<f32>,
    pub track: Track,
    pub preparation: Preparation,
}

/// WAV input, including a paged reader for long tracks.
pub fn read_wav(path: &Path) -> Result<Source> {
    source(Input::wav(path)?, (120., 0., [None; 8]), &|| false)
}

/// Faster-than-real-time diagnostic renders cannot depend on worker scheduling.
pub fn read_diagnostic_wav(path: &Path) -> Result<Source> {
    let input = Input::wav(path)?;
    ensure!(
        input.frames <= pages::MEMORY_FRAMES,
        "Diagnostic trop long pour un rendu déterministe sans lecture paginée"
    );
    source(input, (120., 0., [None; 8]), &|| false)
}

fn source(input: Input, edits: Edits, cancelled: &dyn Fn() -> bool) -> Result<Source> {
    source_at(input, edits, 0., cancelled)
}
fn source_at(
    input: Input,
    (bpm, first, cues): Edits,
    frame: f64,
    cancelled: &dyn Fn() -> bool,
) -> Result<Source> {
    Ok(Source {
        len: input.frames,
        rate: input.rate,
        pcm: pages::reader_at(input, cues, frame, cancelled)?,
        bpm,
        first,
        cues,
        map: None,
    })
}

/// Uncached preparation. Index before restoring user edits. Paths never enter
/// a command line parser, including names with spaces and non-UTF-8 bytes.
pub fn prepare(path: &Path) -> Result<Prepared> {
    prepare_cancellable(path, &|| false)
}

/// Run the same estimator as a catalogue comparison on a local corpus item.
/// The returned source rate and decoded frame count allow the caller to
/// normalize absolute onset positions without building a playback reader.
pub fn analyze_local(path: &Path) -> Result<(AnalysisSuggestion, u32, usize)> {
    let path = path.canonicalize().context("Média inaccessible")?;
    let before = stamp(&path)?;
    let mut input = Input::open(&path, &|| false)?;
    let result = analysis::analyze(&mut input, &|| false)?;
    ensure!(before == stamp(&path)?, "Média modifié pendant l’analyse");
    Ok((result.suggestion, input.rate, input.frames))
}

/// Check the controller's generation between bounded chunks. A cancelled
/// subprocess is killed and reaped, and its anonymous output disappears.
pub fn prepare_cancellable(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Prepared> {
    let (input, analysis) = scan(path, cancelled)?;
    let source = source(
        input,
        (analysis.track.bpm, analysis.first, [None; 8]),
        cancelled,
    )?;
    check_cancel(cancelled)?;
    ensure!(
        analysis.stamp == stamp(&analysis.track.path)?,
        "Le média a changé pendant la préparation"
    );
    Ok(Prepared {
        preparation: Preparation::from_source(&source, analysis.track.key.clone()),
        source,
        wave: analysis.wave,
        track: analysis.track,
    })
}

/// A scan discards the decoder as soon as the last analysis block is
/// consumed. No playback thread, 32 MiB page pool or temporary PCM crosses
/// the import mailbox for a title that the user never loads.
pub struct Scanned {
    pub track: Track,
    frames: usize,
    rate: u32,
    first: f64,
    wave: Vec<f32>,
    stamp: (i64, i64),
}

pub fn scan_cancellable(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Scanned> {
    Ok(scan(path, cancelled)?.1)
}

/// Only identification of local bytes can produce a location update.
pub struct Located {
    id: String,
    path: PathBuf,
    stamp: (i64, i64),
}
impl Located {
    fn identify(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Self> {
        check_cancel(cancelled)?;
        let path = path.canonicalize().context("Média inaccessible")?;
        ensure!(
            path.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "wav" | "wave" | "flac" | "mp3"
                )),
            "Format non pris en charge. Choisir WAV, MP3 ou FLAC."
        );
        let before = stamp(&path)?;
        let id = fingerprint(&path, cancelled)?;
        ensure!(
            before == stamp(&path)?,
            "Média modifié pendant son identification"
        );
        Ok(Self {
            path,
            id,
            stamp: before,
        })
    }
}

pub enum Discovery {
    Known(Located),
    New(Box<Scanned>),
}

/// Reimporting a moved folder reuses the saved analysis after the original
/// content and audio format have been checked. New content is hashed once.
pub fn discover_cancellable(
    path: &Path,
    library: Option<&Library>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Discovery> {
    let source = Located::identify(path, cancelled)?;
    if let Some(db) = library
        && let Some((frames, rate)) = db.indexed_format(&source.id)?
    {
        Input::open_indexed(&source.path, frames, rate, cancelled)?;
        return Ok(Discovery::Known(source));
    }
    Ok(Discovery::New(Box::new(scan_file(source, cancelled)?.1)))
}

fn scan(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<(Input, Scanned)> {
    scan_file(Located::identify(path, cancelled)?, cancelled)
}

fn scan_file(source: Located, cancelled: &dyn Fn() -> bool) -> Result<(Input, Scanned)> {
    let Located {
        path,
        id,
        stamp: before,
    } = source;
    let mut input = Input::open(&path, cancelled)?;
    let features = analysis::analyze(&mut input, cancelled)?;
    let title = if input.title.is_empty() {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    } else {
        std::mem::take(&mut input.title)
    };
    let track = Track {
        id,
        title,
        artist: std::mem::take(&mut input.artist),
        key: features.suggestion.key,
        bpm: features.suggestion.bpm,
        energy: features.suggestion.energy,
        duration: input.frames as f64 / input.rate as f64,
        confidence: features.suggestion.confidence,
        missing: false,
        favorite: false,
        version: 0,
        tags: vec![],
        entry: None,
        path,
    };
    check_cancel(cancelled)?;
    ensure!(
        before == stamp(&track.path)?,
        "Le média a changé pendant l’analyse"
    );
    let analysis = Scanned {
        track,
        frames: input.frames,
        rate: input.rate,
        first: features.suggestion.first,
        wave: features.wave,
        stamp: before,
    };
    Ok((input, analysis))
}

fn stamp(path: &Path) -> Result<(i64, i64)> {
    let info = fs::metadata(path)?;
    ensure!(info.is_file(), "Un fichier local est requis");
    let modified = info
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Ok((
        i64::try_from(info.len())?,
        i64::try_from(modified.as_nanos())?,
    ))
}

fn check_cancel(cancelled: &dyn Fn() -> bool) -> Result<()> {
    ensure!(!cancelled(), "Préparation annulée");
    Ok(())
}

fn fingerprint(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<String> {
    let mut input = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        check_cancel(cancelled)?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(test)]
mod tests;

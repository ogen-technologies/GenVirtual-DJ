//! Offline annotated corpus, using the same analyzer as the preparation view.
//! Neither file paths nor track identities are included in the report.
use anyhow::{Context, Result, ensure};
use gv_media::{AnalysisSuggestion, Anchor};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corpus {
    version: u8,
    tracks: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    file: PathBuf,
    key: String,
    variable: bool,
    anchors: Vec<Anchor>,
}

#[derive(Default)]
struct Coverage {
    wav: usize,
    mp3: usize,
    flac: usize,
}

impl Coverage {
    fn add(&mut self, path: &Path) -> Result<&'static str> {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let (count, label) = match extension.to_ascii_lowercase().as_str() {
            "wav" | "wave" => (&mut self.wav, "wav"),
            "mp3" => (&mut self.mp3, "mp3"),
            "flac" => (&mut self.flac, "flac"),
            _ => anyhow::bail!("Format de corpus inconnu, choisir WAV, MP3 ou FLAC"),
        };
        *count += 1;
        Ok(label)
    }

    fn count(&self) -> usize {
        self.wav + self.mp3 + self.flac
    }

    fn complete(&self) -> bool {
        self.count() >= 8 && self.wav > 0 && self.mp3 > 0 && self.flac > 0
    }

    fn report(&self) -> Value {
        json!({"wav": self.wav, "mp3": self.mp3, "flac": self.flac})
    }
}

// Use the catalogue's identity convention, even for a byte-for-byte copy on
// another volume. The decoded sound of different encodings is not compared.
fn analyze_distinct(
    path: &Path,
    seen: &mut BTreeSet<[u8; 32]>,
) -> Result<(AnalysisSuggestion, u32, usize)> {
    ensure!(path.is_file(), "Fichier local absent");
    let file = File::open(path)?;
    let before = file.metadata()?;
    let mut sha = Sha256::new();
    ensure!(
        std::io::copy(&mut file.take(before.len()), &mut sha)? == before.len(),
        "Titre tronqué pendant son identification"
    );
    ensure!(
        seen.insert(sha.finalize().into()),
        "Titre en double dans le corpus"
    );
    let analysis = gv_media::analyze_local(path)?;
    let after = path.metadata()?;
    ensure!(
        before.dev() == after.dev()
            && before.ino() == after.ino()
            && before.len() == after.len()
            && before.modified()? == after.modified()?,
        "Titre modifié pendant la qualification"
    );
    Ok(analysis)
}

fn score(c: &Case, a: &AnalysisSuggestion, rate: u32, frames: usize) -> Result<Value> {
    ensure!(
        (2..=4096).contains(&c.anchors.len())
            && (!c.variable || c.anchors.len() >= 3)
            && !c.key.trim().is_empty()
            && c.key.len() <= 64,
        "Tonalité ou ancres manquantes"
    );
    let mut intervals = vec![];
    for pair in c.anchors.windows(2) {
        let first = pair[0];
        let last = pair[1];
        ensure!(
            first.frame >= 0.
                && last.frame < frames as f64
                && last.frame > first.frame
                && last.beat > first.beat,
            "Ancres non croissantes ou hors titre"
        );
        let beats = last
            .beat
            .checked_sub(first.beat)
            .context("Numéro de temps hors limites")?;
        let expected = 60. * rate as f64 * beats as f64 / (last.frame - first.frame);
        ensure!((20.0..=400.).contains(&expected), "Tempo annoté invalide");
        let middle = (first.frame + last.frame) / 2.;
        let local = a.zones.iter().find(|z| z.start <= middle && middle < z.end);
        let (bpm, origin, confidence) = local.map_or((a.bpm, a.first, a.confidence), |z| {
            (z.bpm, z.first, z.confidence)
        });
        let covered = local.is_some() && confidence > 0. && bpm > 0.;
        let residual = if covered {
            let period = rate as f64 * 60. / bpm;
            Some([first, last].map(|p| {
                let offset = (p.frame - origin) / period;
                (offset - offset.round()).abs() * period
            }))
        } else {
            None
        };
        intervals.push(
            json!({"expectedBpm":expected,"detectedBpm":bpm,"errorBpm":(bpm-expected).abs(),
            "halfTempo":(bpm/expected-0.5).abs()<=0.01,"doubleTempo":(bpm/expected-2.).abs()<=0.04,
            "confidence":confidence,"covered":covered,"uncertain":confidence<0.45 || !covered,
            "nearestBeatErrorsFrames":residual}),
        );
    }
    Ok(
        json!({"rate":rate,"variable":c.variable,"intervals":intervals,
        "keyKnown":!a.key.is_empty(),"keyCorrect":a.key.trim().eq_ignore_ascii_case(c.key.trim())}),
    )
}

pub fn assess(index: &Path, out: &Path) -> Result<()> {
    let source = File::open(index)?;
    ensure!(source.metadata()?.is_file(), "Sélectionnez un index local");
    let mut bytes = Vec::new();
    source.take((4 << 20) + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4 << 20, "Index trop volumineux");
    let corpus: Corpus = serde_json::from_slice(&bytes)?;
    ensure!(
        corpus.version == 1 && (1..=256).contains(&corpus.tracks.len()),
        "Index hors limites"
    );
    let mut results = vec![];
    let mut files = BTreeSet::new();
    let mut constant = Coverage::default();
    let mut variable = Coverage::default();
    for (i, c) in corpus.tracks.iter().enumerate() {
        let path = index
            .parent()
            .unwrap_or(Path::new("."))
            .join(&c.file)
            .canonicalize()
            .with_context(|| format!("Titre {} inaccessible", i + 1))?;
        let group = if c.variable {
            &mut variable
        } else {
            &mut constant
        };
        let format = group
            .add(&path)
            .with_context(|| format!("Format du titre {}", i + 1))?;
        let (analysis, rate, frames) = analyze_distinct(&path, &mut files)
            .with_context(|| format!("Analyse du titre {}", i + 1))?;
        let mut row = score(c, &analysis, rate, frames)
            .with_context(|| format!("Annotations du titre {}", i + 1))?;
        row["case"] = json!(i + 1);
        row["format"] = json!(format);
        results.push(row);
    }
    let intervals: Vec<_> = results
        .iter()
        .flat_map(|r| r["intervals"].as_array().into_iter().flatten())
        .collect();
    let count = |key: &str| intervals.iter().filter(|r| r[key] == true).count();
    let value = json!({"version":env!("CARGO_PKG_VERSION"),"variable":variable.count(),"constant":constant.count(),
        "formatCoverage":{"variable":variable.report(),"constant":constant.report()},
        "minimumCorpus":variable.complete() && constant.complete(),"intervalCount":intervals.len(),"covered":count("covered"),
        "halfTempo":count("halfTempo"),"doubleTempo":count("doubleTempo"),"uncertain":count("uncertain"),
        "keysCorrect":results.iter().filter(|v|v["keyCorrect"]==true).count(),"results":results});
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, &value)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(out)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minimum_requires_eight_items_and_all_three_formats_per_group() -> Result<()> {
        let mut group = Coverage::default();
        for name in [
            "1.WAVE", "2.wav", "3.Mp3", "4.mp3", "5.MP3", "6.wav", "7.flac",
        ] {
            group.add(Path::new(name))?;
        }
        assert!(!group.complete());
        group.add(Path::new("8.FLAC"))?;
        assert!(group.complete());
        assert_eq!(group.report(), json!({"wav":3, "mp3":3, "flac":2}));
        let mut missing = Coverage::default();
        for _ in 0..8 {
            missing.add(Path::new("case.mp3"))?;
        }
        assert!(!missing.complete());
        assert!(missing.add(Path::new("unknown.m4a")).is_err());
        Ok(())
    }

    #[test]
    fn copied_recording_is_rejected_across_groups_and_report_is_anonymous() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let path = dir.join("privé.wave");
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for i in 0..96_000 {
            writer.write_sample(if i % 24_000 == 0 { 14_000_i16 } else { 0 })?;
        }
        writer.finalize()?;
        let first = json!({"file":"privé.wave", "variable":false, "key":"Am",
            "anchors":[{"frame":0,"beat":0},{"frame":48000,"beat":2}]});
        let index = dir.join("index.json");
        let out = dir.join("rapport.json");
        std::fs::write(
            &index,
            serde_json::to_vec(&json!({"version":1,"tracks":[first]}))?,
        )?;
        assess(&index, &out)?;
        let report = std::fs::read_to_string(&out)?;
        assert!(!report.contains("privé"));
        let data: Value = serde_json::from_str(&report)?;
        assert_eq!(data["minimumCorpus"], false);
        assert_eq!(data["formatCoverage"]["constant"]["wav"], 1);
        assert_eq!(data["formatCoverage"]["variable"]["wav"], 0);
        assert_eq!(data["results"][0]["format"], "wav");
        std::fs::copy(&path, dir.join("copie.wav"))?;
        let second = json!({"file":"copie.wav","variable":true,"key":"Am",
            "anchors":[{"frame":0,"beat":0},{"frame":48000,"beat":2},{"frame":84000,"beat":4}]});
        std::fs::write(
            &index,
            serde_json::to_vec(&json!({"version":1,"tracks":[first, second]}))?,
        )?;
        let duplicate = dir.join("doublon.json");
        let err = assess(&index, &duplicate).unwrap_err();
        assert!(format!("{err:#}").contains("double"));
        assert!(!duplicate.exists());
        Ok(())
    }

    #[test]
    fn distinguishes_half_tempo_from_missing_coverage() -> Result<()> {
        let case = Case {
            file: "test.wav".into(),
            key: "Am".into(),
            variable: true,
            anchors: vec![
                Anchor { frame: 0., beat: 0 },
                Anchor {
                    frame: 48000.,
                    beat: 2,
                },
                Anchor {
                    frame: 96000.,
                    beat: 5,
                },
            ],
        };
        let a = AnalysisSuggestion {
            bpm: 60.,
            first: 0.,
            energy: 0.,
            confidence: 0.8,
            key: "Am".into(),
            zones: vec![gv_media::AnalysisZone {
                start: 0.,
                end: 48000.,
                bpm: 60.,
                first: 2.,
                confidence: 0.8,
                key: "Am".into(),
            }],
        };
        let result = score(&case, &a, 48000, 96001)?;
        assert_eq!(result["intervals"][0]["halfTempo"], true);
        assert_eq!(result["intervals"][1]["covered"], false);
        assert_eq!(result["keyCorrect"], true);
        assert!(!result.to_string().contains(".wav"));
        Ok(())
    }
}

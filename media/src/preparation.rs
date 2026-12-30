//! A version names an immutable, complete preparation and its analysis.
//! Positions are fractional source frames. The audible transport is separate.
use anyhow::{Result, ensure};
use gv_core::{BeatAnchor, BeatMap, Source};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub frame: f64,
    pub beat: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedLoop {
    pub name: String,
    pub start: f64,
    pub end: f64,
    pub beats: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preparation {
    pub version: u64,
    pub bpm: f64,
    pub first: f64,
    pub cues: [Option<f64>; 8],
    pub key: String,
    pub tags: Vec<String>,
    pub loops: [Option<SavedLoop>; 8],
    pub anchors: Vec<Anchor>,
    pub extrapolate: bool,
    pub approved: bool,
}

impl Preparation {
    pub fn from_source(source: &Source, key: String) -> Self {
        Self {
            bpm: source.bpm,
            first: source.first,
            cues: source.cues,
            key,
            ..Self::default()
        }
    }

    pub fn map(&self, rate: u32) -> Result<Option<Arc<BeatMap>>> {
        if self.anchors.is_empty() {
            return Ok(None);
        }
        ensure!(self.anchors.len() <= 4096, "Grille trop longue");
        let anchors = self
            .anchors
            .iter()
            .map(|p| BeatAnchor {
                frame: p.frame,
                beat: p.beat,
            })
            .collect();
        let map = BeatMap::new(anchors, rate, self.extrapolate).map_err(anyhow::Error::msg)?;
        Ok(Some(Arc::new(map)))
    }

    pub fn validate(&self, len: usize, rate: u32) -> Result<()> {
        ensure!(
            (8_000..=192_000).contains(&rate),
            "Fréquence de préparation invalide"
        );
        ensure!(
            (20.0..=400.0).contains(&self.bpm),
            "Tempo hors plage (20–400 BPM)"
        );
        let bounds = 0.0..len as f64;
        ensure!(bounds.contains(&self.first), "Premier temps hors du titre");
        ensure!(
            self.cues.iter().flatten().all(|v| bounds.contains(v)),
            "Repère hors du titre"
        );
        ensure!(label(&self.key, 64), "Tonalité invalide");
        ensure!(
            self.tags.len() <= 64
                && self
                    .tags
                    .iter()
                    .all(|t| !t.trim().is_empty() && label(t, 96)),
            "Étiquettes invalides"
        );
        for saved in self.loops.iter().flatten() {
            ensure!(
                label(&saved.name, 128)
                    && bounds.contains(&saved.start)
                    && saved.end <= len as f64
                    && saved.end - saved.start >= 1.
                    && saved.beats.is_none_or(|b| b > 0. && b <= 256.),
                "Boucle mémorisée invalide"
            );
        }
        ensure!(
            self.anchors.iter().all(|a| bounds.contains(&a.frame)),
            "Ancre hors du titre"
        );
        self.map(rate)?;
        Ok(())
    }

    pub(crate) fn normalize(&mut self) {
        let mut unique = std::collections::BTreeSet::new();
        for t in &mut self.tags {
            *t = t.trim().to_owned();
        }
        self.tags.retain(|t| unique.insert(t.to_lowercase()));
        self.key = self.key.trim().to_owned();
    }
}

pub(crate) fn label(value: &str, max_bytes: usize) -> bool {
    value.len() <= max_bytes && !value.chars().any(char::is_control)
}

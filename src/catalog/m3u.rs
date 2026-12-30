//! Strict UTF-8 playlists. Never pass a URI to FFmpeg, never recursively
//! expand a playlist, and never replace the target of an export.
use anyhow::{Context, Result, bail, ensure};
use gv_media::Track;
use serde::Serialize;
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 4 << 20;
const MAX_ENTRIES: usize = 16_384;
#[derive(Clone, Debug, Serialize)]
pub struct M3uPreview {
    pub token: u64,
    pub name: String,
    pub total: usize,
    pub missing: usize,
    pub duplicates: usize,
    pub examples: Vec<String>,
}

fn local(line: &str) -> Result<PathBuf> {
    ensure!(
        line.len() <= 4096 && !line.chars().any(char::is_control),
        "Chemin de liste incorrect"
    );
    if let Some(uri) = line.strip_prefix("file://") {
        let path = uri
            .strip_prefix("localhost/")
            .or_else(|| uri.strip_prefix('/'))
            .context("Seuls les fichiers locaux sont acceptés")?;
        let mut bytes = vec![b'/'];
        let mut it = path.bytes();
        while let Some(c) = it.next() {
            if c == b'%' {
                let mut hex = || {
                    it.next()
                        .and_then(|b| char::from(b).to_digit(16))
                        .context("URL locale invalide")
                };
                bytes.push((hex()? * 16 + hex()?) as u8);
            } else {
                bytes.push(c)
            }
        }
        let decoded = String::from_utf8(bytes)?;
        ensure!(
            !decoded.chars().any(char::is_control) && !decoded.starts_with("//"),
            "URL locale invalide"
        );
        return Ok(decoded.into());
    }
    if line.starts_with("//")
        || line.starts_with("\\\\")
        || line
            .split('/')
            .next()
            .is_some_and(|part| part.contains(':'))
    {
        bail!("Adresse distante refusée dans la liste");
    }
    Ok(line.into())
}

#[cfg(test)]
pub(super) fn preview(path: &Path) -> Result<(M3uPreview, Vec<PathBuf>)> {
    preview_cancellable(path, &|| false)
}
pub(super) fn preview_cancellable(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<(M3uPreview, Vec<PathBuf>)> {
    ensure!(path.is_file(), "Liste locale attendue");
    let file = File::open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX_BYTES as u64,
        "Liste trop longue"
    );
    let mut text = String::new();
    file.take(MAX_BYTES as u64 + 1).read_to_string(&mut text)?;
    ensure!(text.len() <= MAX_BYTES, "Liste trop longue");
    let base = path.parent().context("Dossier de liste absent")?;
    let mut report = M3uPreview {
        token: 0,
        name: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        total: 0,
        missing: 0,
        duplicates: 0,
        examples: Vec::new(),
    };
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        ensure!(!cancelled(), "Aperçu remplacé");
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        ensure!(
            report.total < MAX_ENTRIES,
            "Nombre maximal d’entrées dépassé"
        );
        let p = base.join(local(line)?);
        if report.examples.len() < 5 {
            report.examples.push(line.to_owned())
        }
        report.total += 1;
        let supported = p.extension().and_then(|s| s.to_str()).is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "wav" | "wave" | "flac" | "mp3"
            )
        });
        if !supported || !p.is_file() {
            report.missing += 1;
            continue;
        }
        let path = p.canonicalize()?;
        if !seen.insert(path.clone()) {
            report.duplicates += 1;
        }
        paths.push(path);
    }
    ensure!(report.total > 0, "Aucun titre dans la liste");
    Ok((report, paths))
}
pub(super) fn export(path: &Path, tracks: &[Track]) -> Result<()> {
    let dir = path.parent().context("Dossier d’export manquant")?;
    ensure!(!tracks.is_empty(), "Aucun titre à exporter");
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(file, "#EXTM3U")?;
    let mut len = 8;
    for t in tracks {
        let p = t
            .path
            .to_str()
            .context("Un chemin ne peut pas être écrit en UTF-8")?;
        ensure!(
            !t.missing
                && t.path.is_absolute()
                && !p.chars().any(char::is_control)
                && p.len() <= 4096,
            "Titre absent ou chemin invalide pour M3U8"
        );
        len += p.len() + 1;
        ensure!(len <= MAX_BYTES, "Liste trop longue");
        writeln!(file, "{p}")?;
    }
    file.as_file().sync_all()?;
    file.persist_noclobber(path)
        .context("Fichier de liste existant ou inaccessible")?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

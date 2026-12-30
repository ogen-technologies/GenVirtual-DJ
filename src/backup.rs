//! Private portable catalogue. The format is deliberately limited to known
//! v2 files. No directory walk of the media library, no symlink extraction.
use crate::catalog::Set;
use anyhow::{Context, Result, ensure};
use gv_media::Library;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Seek, Write},
    path::Path,
};
const MAGIC: &[u8; 8] = b"GVDJDB01";
const HEADER: u64 = 512 * 1024;
const MAX_ARCHIVE: u64 = 8 << 30;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    size: u64,
    digest: [u8; 32],
}

fn limit(path: &str) -> Option<u64> {
    match path {
        "library.sqlite" => Some(MAX_ARCHIVE),
        "current" => Some(64),
        "session.json" | "session.previous" => Some(16 << 20),
        "midi.json" | "preferences.json" => Some(65536),
        _ => {
            let mut pieces = path.split('/');
            if pieces.next() != Some("sets") {
                return None;
            }
            let id = pieces.next()?;
            ((1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                && matches!(pieces.next()?, "set.json" | "previous.json")
                && pieces.next().is_none())
            .then_some(512 * 1024)
        }
    }
}

fn digest(file: &mut File) -> Result<[u8; 32]> {
    file.rewind()?;
    let mut sha = Sha256::new();
    std::io::copy(file, &mut sha)?;
    file.rewind()?;
    Ok(sha.finalize().into())
}
fn inspect(path: &Path, name: &str) -> Result<()> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Fichier de données inattendu"
    );
    if name.starts_with("sets/") {
        let set: Set = serde_json::from_reader(File::open(path)?)?;
        set.validate()?;
        ensure!(
            name.split('/').nth(1) == Some(&set.id),
            "Identité du set incohérente"
        );
    }
    Ok(())
}
/// Reserve output exclusively after every file has been copied and verified.
pub fn export(root: &Path, out: &Path) -> Result<()> {
    let dir = root.join("v2");
    let lock = File::open(&dir)?;
    lock.try_lock()
        .context("Une sauvegarde est déjà en cours")?;
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    ensure!(
        !out.try_exists()?,
        "Sélectionnez un nouveau fichier de sauvegarde"
    );
    let tmp = tempfile::NamedTempFile::new_in(parent)?;
    Library::export_database(&dir.join("library.sqlite"), tmp.path())?;
    let mut names = vec!["library.sqlite".to_owned()];
    for name in [
        "current",
        "session.json",
        "session.previous",
        "midi.json",
        "preferences.json",
    ] {
        if dir.join(name).try_exists()? {
            names.push(name.to_string());
        }
    }
    let sets = dir.join("sets");
    ensure!(
        sets.symlink_metadata()?.is_dir(),
        "Répertoire des sets invalide"
    );
    for id in fs::read_dir(sets)? {
        let id = id?;
        if !id.file_type()?.is_dir() {
            continue;
        }
        let key = id
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Nom de set invalide"))?;
        for file in ["set.json", "previous.json"] {
            if id.path().join(file).try_exists()? {
                names.push(format!("sets/{key}/{file}"));
            }
        }
        ensure!(names.len() <= 2054, "Trop de manifestes");
    }
    names.sort();
    let mut entries = Vec::new();
    let mut bytes = 0;
    let source = |name: &str| {
        if name == "library.sqlite" {
            tmp.path().to_owned()
        } else {
            dir.join(name)
        }
    };
    for path in names {
        let file = source(&path);
        let size = file.symlink_metadata()?.len();
        ensure!(
            size <= limit(&path).context("Fichier non pris en charge")?,
            "Fichier hors limites"
        );
        inspect(&file, &path)?;
        bytes += size;
        ensure!(bytes <= MAX_ARCHIVE, "Sauvegarde trop volumineuse");
        entries.push(Entry {
            path,
            size,
            digest: digest(&mut File::open(file)?)?,
        });
    }
    let header = serde_json::to_vec(&entries)?;
    ensure!(header.len() <= HEADER as usize, "Manifeste trop volumineux");
    let mut archive = tempfile::NamedTempFile::new_in(parent)?;
    archive.write_all(MAGIC)?;
    archive.write_all(&(header.len() as u64).to_le_bytes())?;
    archive.write_all(&header)?;
    let mut buffer = [0; 65536];
    for e in entries {
        let mut input = File::open(source(&e.path))?.take(e.size);
        let mut sha = Sha256::new();
        while input.limit() > 0 {
            let n = input.read(&mut buffer)?;
            ensure!(n != 0, "Données modifiées pendant l’export");
            sha.update(&buffer[..n]);
            archive.write_all(&buffer[..n])?;
        }
        ensure!(
            sha.finalize()[..] == e.digest,
            "Données modifiées pendant l’export"
        );
    }
    archive.as_file().sync_all()?;
    archive.persist_noclobber(out)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

/// Import into a new data root. No active database or previous version can
/// be overwritten. Discard only the staging files on failure.
pub fn restore(archive: &Path, destination: &Path) -> Result<()> {
    ensure!(
        !destination.try_exists()?,
        "La restauration exige un dossier neuf"
    );
    let mut input = File::open(archive)?;
    let mut prefix = [0; 16];
    input.read_exact(&mut prefix)?;
    let n = u64::from_le_bytes(prefix[8..].try_into()?);
    ensure!(
        &prefix[..8] == MAGIC && n <= HEADER,
        "Format de sauvegarde inconnu"
    );
    let mut header = vec![0; n as usize];
    input.read_exact(&mut header)?;
    let entries: Vec<Entry> = serde_json::from_slice(&header)?;
    ensure!(
        (1..=2054).contains(&entries.len()),
        "Nombre de fichiers invalide"
    );
    let mut paths = BTreeSet::new();
    let mut size = 0;
    for e in &entries {
        ensure!(
            paths.insert(e.path.as_str())
                && e.size <= limit(&e.path).context("Nom de fichier refusé")?,
            "Entrée dupliquée ou hors limites"
        );
        size += e.size;
        ensure!(size <= MAX_ARCHIVE, "Sauvegarde trop volumineuse");
    }
    ensure!(
        paths.contains("library.sqlite") && input.metadata()?.len() == 16 + n + size,
        "Sauvegarde incomplète"
    );
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::tempdir_in(parent)?;
    let v2 = stage.path().join("v2");
    fs::create_dir_all(v2.join("sets"))?;
    for e in &entries {
        let path = v2.join(&e.path);
        let dir = path.parent().context("Dossier absent")?;
        fs::create_dir_all(dir)?;
        let mut file = File::create_new(&path)?;
        ensure!(
            std::io::copy(&mut (&mut input).take(e.size), &mut file)? == e.size,
            "Fichier tronqué"
        );
        file.sync_all()?;
        ensure!(
            digest(&mut File::open(&path)?)? == e.digest,
            "Empreinte invalide"
        );
        inspect(&path, &e.path)?;
        File::open(dir)?.sync_all()?;
    }
    Library::verify_database(&v2.join("library.sqlite"))?;
    if paths.contains("current") {
        let id = fs::read_to_string(v2.join("current"))?;
        ensure!(
            paths.contains(format!("sets/{id}/set.json").as_str()),
            "Set actif absent"
        );
    }
    File::open(v2.join("sets"))?.sync_all()?;
    File::open(&v2)?.sync_all()?;
    fs::create_dir(destination)?;
    fs::rename(&v2, destination.join("v2"))?;
    File::open(destination)?.sync_all()?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backup_excludes_media_checks_bytes_and_never_overwrites() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        fs::create_dir_all(root.join("v2/sets"))?;
        let _live = Library::open(&root.join("v2/library.sqlite"))?;
        fs::write(root.join("v2/private.wav"), b"audio personnel")?;
        let out = root.join("test.gvdj");
        export(root, &out)?;
        assert!(export(root, &out).is_err());
        let target = root.join("copie");
        restore(&out, &target)?;
        assert!(!target.join("v2/private.wav").exists());
        assert!(restore(&out, &target).is_err());
        let mut bytes = fs::read(&out)?;
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&out, bytes)?;
        let invalid = root.join("refus");
        assert!(restore(&out, &invalid).is_err());
        assert!(!invalid.exists());
        for path in [
            "..",
            "sets/../set.json",
            "/etc/set.json",
            "sets/x/sub/set.json",
        ] {
            assert_eq!(limit(path), None);
        }
        Ok(())
    }
}

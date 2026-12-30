//! SQLite owns shared preparations. Set manifests contain only identities,
//! optional immutable revision pins, order and performance preferences.
use super::{BTreeMap, Library, QUEUE_LIMIT, demo};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const SET_LIMIT: usize = 512 * 1024;
const MAX_SETS: usize = 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    pub schema: u8,
    pub id: String,
    pub name: String,
    pub revision: u64,
    pub decks: [Option<String>; 2],
    #[serde(with = "entries")]
    pub queue: Vec<String>,
    pub history: Vec<String>,
    pub reference: usize,
    pub quantize: bool,
    pub frozen: bool,
    pub pins: BTreeMap<String, u64>,
}

// Within one immutable set revision, an occurrence is identified by its
// one-based ordinal. Repeated titles retain separate entry IDs, while their
// immutable edit revision is shared via Set::pins.
mod entries {
    use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeSeq};
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Entry<T> {
        entry: usize,
        track: T,
    }
    pub(super) fn serialize<S: Serializer>(
        queue: &[String],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(queue.len()))?;
        for (i, track) in queue.iter().enumerate() {
            seq.serialize_element(&Entry {
                entry: i + 1,
                track,
            })?;
        }
        seq.end()
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<String>, D::Error> {
        let queue = Vec::<Entry<String>>::deserialize(deserializer)?;
        if queue.len() > super::QUEUE_LIMIT
            || queue.iter().enumerate().any(|(i, e)| e.entry != i + 1)
        {
            return Err(serde::de::Error::custom("Ordre des entrées incorrect"));
        }
        Ok(queue.into_iter().map(|e| e.track).collect())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Legacy {
    schema: u8,
    revision: u64,
    decks: [Option<String>; 2],
    queue: Vec<String>,
    #[serde(default)]
    history: Vec<String>,
    reference: usize,
    quantize: bool,
}
impl Legacy {
    fn convert(self) -> Result<Set> {
        ensure!(self.schema == 1, "Version de set inconnue");
        let s = Set {
            schema: 2,
            id: "legacy".into(),
            name: "Set 0.1.0".into(),
            revision: self.revision,
            decks: self.decks,
            queue: self.queue,
            history: self.history,
            reference: self.reference,
            quantize: self.quantize,
            frozen: false,
            pins: BTreeMap::new(),
        };
        s.validate()?;
        Ok(s)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SetInfo {
    pub id: String,
    pub name: String,
    pub frozen: bool,
    pub revision: u64,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl Set {
    fn titles(&self) -> BTreeSet<String> {
        self.queue
            .iter()
            .chain(self.decks.iter().flatten())
            .cloned()
            .collect()
    }
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.schema == 2
                && valid_id(&self.id)
                && self.revision > 0
                && self.reference < 2
                && self.queue.len() <= QUEUE_LIMIT
                && self.history.len() <= QUEUE_LIMIT,
            "Version, révision ou dimensions de set invalides"
        );
        ensure!(
            !self.name.trim().is_empty()
                && self.name.len() <= 256
                && !self.name.chars().any(char::is_control),
            "Nom de set invalide"
        );
        for id in self
            .decks
            .iter()
            .flatten()
            .chain(&self.queue)
            .chain(&self.history)
        {
            ensure!(valid_id(id), "Identifiant de titre invalide");
        }
        if self.frozen {
            ensure!(
                self.titles().iter().eq(self.pins.keys())
                    && self
                        .pins
                        .values()
                        .all(|&v| v > 0 && i64::try_from(v).is_ok()),
                "Versions figées incomplètes"
            );
        } else {
            ensure!(self.pins.is_empty(), "Versions figées inattendues");
        }
        Ok(())
    }
}

fn read_bytes(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_file() && meta.len() <= limit as u64,
        "Manifeste inaccessible ou trop grand"
    );
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "Manifeste trop grand");
    Ok(Some(bytes))
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let Some(bytes) = read_bytes(path, SET_LIMIT)? else {
        return Ok(None);
    };
    match serde_json::from_slice(&bytes) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.is_eof() || e.is_syntax() => Ok(None),
        Err(e) => Err(e).context("Schéma de set incompatible"),
    }
}

fn inspect(path: &Path, id: &str) -> Result<Option<Set>> {
    let v = read::<Set>(path)?;
    if let Some(set) = &v {
        set.validate()?;
        ensure!(set.id == id, "Manifeste associé à un autre set");
    }
    Ok(v)
}

fn replace(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() <= SET_LIMIT,
        "Le set dépasse la taille maximale"
    );
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join(name))?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn migrate_sets(source: &Path, stage: &Path) -> Result<()> {
    let sets = stage.join("sets");
    fs::create_dir(&sets)?;
    let legacy = sets.join("legacy");
    let mut found = false;
    for name in ["set.json", "previous.json"] {
        let path = source.join(name);
        if let Some(v) = read::<Legacy>(&path)? {
            let set = v.convert()?;
            if !found {
                fs::create_dir(&legacy)?;
            }
            replace(&legacy, name, &serde_json::to_vec(&set)?)?;
            inspect(&legacy.join(name), "legacy")?.context("Migration de set interrompue")?;
            found = true;
        }
    }
    if found {
        replace(stage, "current", b"legacy")?;
    } else {
        ensure!(
            !source.join("set.json").try_exists()? && !source.join("previous.json").try_exists()?,
            "Ancien set incomplet"
        );
    }
    File::open(sets)?.sync_all()?;
    Ok(())
}

pub(super) fn persistent(dir: &Path) -> Result<(Library, PathBuf)> {
    fs::create_dir_all(dir)?;
    let parent = File::open(dir)?;
    parent.try_lock().context("Migration déjà en cours")?;
    ensure!(
        !parent.metadata()?.permissions().readonly(),
        "Dossier en lecture seule"
    );
    let target = dir.join("v2");
    let sqlite = "library.sqlite";
    if !target.try_exists()? {
        let staging = tempfile::Builder::new()
            .prefix(".migration-")
            .tempdir_in(dir)?;
        let old = dir.join(sqlite);
        let copied = staging.path().join(sqlite);
        if old.try_exists()? {
            Library::migrate_v1(&old, &copied)?;
        }
        drop(Library::open(&copied)?);
        File::open(copied)?.sync_all()?;
        migrate_sets(dir, staging.path())?;
        File::open(staging.path())?.sync_all()?;
        fs::rename(staging.path(), &target)?;
        parent.sync_all()?;
    }
    ensure!(
        target.symlink_metadata()?.is_dir() && target.join("sets").symlink_metadata()?.is_dir(),
        "Dossier de bibliothèque invalide"
    );
    let db = target.join(sqlite);
    let meta = db.symlink_metadata()?;
    ensure!(
        meta.is_file() && !meta.permissions().readonly(),
        "Bibliothèque en lecture seule"
    );
    File::options().write(true).open(&db)?;
    drop(tempfile::tempfile_in(&target)?);
    Ok((Library::open(&db)?, target))
}

fn folder(dir: &Path, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), "Identifiant de set invalide");
    let folder = dir.join("sets").join(id);
    ensure!(
        folder.symlink_metadata()?.is_dir(),
        "Dossier de set invalide"
    );
    Ok(folder)
}
fn load(dir: &Path, id: &str) -> Result<(Set, bool)> {
    let root = folder(dir, id)?;
    if let Some(s) = inspect(&root.join("set.json"), id)? {
        return Ok((s, false));
    }
    Ok((
        inspect(&root.join("previous.json"), id)?.context("Aucun set complet à restaurer")?,
        true,
    ))
}

pub(super) fn restore(dir: &Path, id: Option<&str>) -> Result<(Set, bool)> {
    let current = match id {
        Some(id) => id.to_owned(),
        None => String::from_utf8(
            read_bytes(&dir.join("current"), 64)?.context("Aucun set enregistré")?,
        )?,
    };
    load(dir, &current)
}

/// Persist only the set the controller actually adopted. A delayed response
/// must not point at a different revision written by another instance.
pub(super) fn confirm(dir: &Path, id: &str, revision: u64) -> Result<()> {
    let parent = File::open(dir)?;
    parent
        .try_lock()
        .context("Une autre sauvegarde est en cours")?;
    let (selected, _) = load(dir, id)?;
    ensure!(
        selected.revision == revision,
        "Révision du set modifiée avant confirmation"
    );
    replace(dir, "current", id.as_bytes())
}

pub(super) fn list(dir: &Path) -> Result<Vec<SetInfo>> {
    let mut list = vec![];
    for entry in fs::read_dir(dir.join("sets"))? {
        let entry = entry?;
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !entry.file_type()?.is_dir() || !valid_id(&id) {
            continue;
        }
        let Ok((s, _)) = load(dir, &id) else {
            // Keep the entry discoverable for recovery. An explicit open
            // still reports the underlying error and never overwrites it.
            list.push(SetInfo {
                id,
                name: "Set illisible ou incompatible".into(),
                frozen: true,
                revision: 0,
            });
            ensure!(list.len() <= MAX_SETS, "Nombre maximal de sets dépassé");
            continue;
        };
        list.push(SetInfo {
            id: s.id,
            name: s.name,
            frozen: s.frozen,
            revision: s.revision,
        });
        ensure!(list.len() <= MAX_SETS, "Nombre maximal de sets dépassé");
    }
    list.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(list)
}

pub(super) fn save(dir: &Path, mut set: Set, db: &Library) -> Result<Set> {
    let parent = File::open(dir)?;
    parent
        .try_lock()
        .context("Une autre sauvegarde est en cours")?;
    let sets = dir.join("sets");
    ensure!(
        set.queue.len() <= QUEUE_LIMIT && set.history.len() <= QUEUE_LIMIT,
        "File ou historique trop long"
    );
    if set.name.trim().is_empty() {
        set.name = "Mon set".into()
    }
    if set.frozen {
        let titles = set.titles();
        ensure!(
            titles.iter().all(|id| !demo::IDS.contains(&id.as_str())),
            "Le gel requiert des titres locaux, sans démo"
        );
        set.pins = db.freeze(titles, &set.pins)?;
    } else {
        set.pins.clear();
    }
    let fresh = if set.id.is_empty() {
        ensure!(set.revision == 0, "Nouveau set avec révision étrangère");
        ensure!(
            list(dir)?.len() < MAX_SETS,
            "Nombre maximal de sets atteint"
        );
        let folder = tempfile::Builder::new()
            .prefix(".set-")
            .rand_bytes(16)
            .tempdir_in(&sets)?;
        set.id = folder
            .path()
            .file_name()
            .context("Nom de set manquant")?
            .to_string_lossy()
            .trim_start_matches('.')
            .to_owned();
        Some(folder)
    } else {
        None
    };
    let root = match fresh.as_ref() {
        Some(staging) => {
            ensure!(
                !sets.join(&set.id).try_exists()?,
                "Identifiant de set déjà utilisé"
            );
            staging.path().to_owned()
        }
        None => folder(dir, &set.id)?,
    };
    let path = root.join("set.json");
    let backup = root.join("previous.json");
    let current = inspect(&path, &set.id)?;
    let last = inspect(&backup, &set.id)?;
    if fresh.is_none() && last.is_none() && current.is_none() {
        bail!("Aucune révision complète, fichiers préservés")
    }
    ensure!(
        !current.as_ref().or(last.as_ref()).is_some_and(|s| s.frozen),
        "Un set figé se modifie par duplication"
    );
    let expected = current.as_ref().or(last.as_ref()).map_or(0, |s| s.revision);
    ensure!(
        expected == set.revision,
        "Une révision plus récente du set existe. Rouvrez ce set."
    );
    set.revision = expected
        .checked_add(if current.is_none() && last.is_some() {
            2
        } else {
            1
        })
        .context("Limite de révision atteinte")?;
    set.validate()?;
    let bytes = serde_json::to_vec(&set)?;
    ensure!(
        bytes.len() <= SET_LIMIT,
        "Le set dépasse la taille maximale"
    );
    if let Some(old) = current {
        ensure!(
            last.is_none_or(|s| s.revision < old.revision),
            "Révisions de set incohérentes"
        );
        replace(&root, "previous.json", &serde_json::to_vec(&old)?)?;
    }
    replace(&root, "set.json", &bytes)?;
    if let Some(dir) = fresh {
        fs::rename(dir.path(), sets.join(&set.id))?;
        File::open(sets)?.sync_all()?;
    }
    Ok(set)
}

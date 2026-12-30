//! MIDI profile edits are staged. Only an explicit connection activates
//! bindings, so a partially edited profile cannot control a running mix.
use super::*;
use crate::midi::{Mapping, Midi};
use std::{io::Write, path::Path};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Keyboard {
    azerty: bool,
    french: Option<[u8; 9]>,
    english: Option<[u8; 9]>,
}
impl Keyboard {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let profile: Self = serde_json::from_slice(bytes)?;
        for keys in [profile.french, profile.english].into_iter().flatten() {
            for (i, k) in keys.iter().enumerate() {
                ensure!(
                    (32..=126).contains(k) && !keys[..i].contains(k),
                    "Affectation clavier invalide"
                );
            }
        }
        Ok(profile)
    }
}
pub(super) struct Devices {
    pub keyboard: Option<Keyboard>,
    mapping: Mapping,
    port: String,
    ports: Vec<String>,
    revision: u64,
    editing: bool,
    changed: bool,
    warning: String,
}
impl Devices {
    pub fn new(dir: &Path) -> Self {
        let path = dir.join("midi.json");
        let mut warning = String::new();
        let mapping = if path.exists() {
            Mapping::read(Some(&path)).unwrap_or_else(|e| {
                warning = format!("Profil ignoré · {e:#}");
                Mapping::standard()
            })
        } else {
            Mapping::standard()
        };
        let keyboard = super::safety::read_small(&dir.join("preferences.json"), 65536)
            .ok()
            .and_then(|v| Keyboard::parse(&v).ok());
        Self {
            keyboard,
            mapping,
            ports: vec![],
            port: String::new(),
            revision: 1,
            editing: false,
            changed: false,
            warning,
        }
    }
    pub fn view(&self, midi: Option<&Midi>) -> Value {
        if !self.editing {
            return Value::Null;
        }
        json!({"attached":midi.is_some(),"connected":midi.is_some_and(Midi::connected),"port":self.port,"ports":self.ports,
            "profile":self.mapping,"revision":self.revision.to_string(),"changed":self.changed,
            "warning":self.warning,"learning":midi.is_some_and(Midi::learning),
            "source":midi.and_then(Midi::learned).map(|(s,n)|json!({"status":s,"number":n,"channel":(s&15)+1,"note":s&240==144}))})
    }
}
impl Control {
    fn end_midi(&mut self) {
        if let Some(mut midi) = self.midi.take() {
            self.origin = GestureId(1);
            for command in midi.neutralize() {
                if let Err(e) = self.command(&command.name, command.deck, command.value, "") {
                    self.problem(e.to_string());
                }
            }
            self.origin = GestureId(0);
        }
    }
    pub(super) fn connect_midi(&mut self, port: &str, path: Option<&Path>) -> Result<()> {
        let map = if path.is_some() {
            Mapping::read(path)?
        } else {
            self.devices.mapping.clone()
        };
        self.end_midi();
        let midi = Midi::open_profile(port, map.clone())?;
        self.devices.port = port.into();
        self.devices.mapping = map;
        self.devices.changed = false;
        self.info(midi.status());
        self.midi = Some(midi);
        Ok(())
    }
    pub(super) fn midi_command(&mut self, name: &str, v: f64, text: &str) -> Result<()> {
        match name {
            "keyboardSave" => {
                let value = Keyboard::parse(text.as_bytes())?;
                if !self.db.read_only {
                    safety::atomic(
                        &self.safety.dir,
                        "preferences.json",
                        &serde_json::to_vec(&value)?,
                    )?;
                }
                self.devices.keyboard = Some(value);
            }
            "midiSetup" => {
                self.devices.editing = v != 0.;
                if self.devices.editing {
                    self.devices.ports = crate::midi::devices();
                } else if let Some(midi) = self.midi.as_mut()
                    && midi.learning()
                {
                    midi.learn(false);
                }
            }
            "midiConnect" => {
                self.require_idle()?;
                self.connect_midi(text.trim(), None)?;
            }
            "midiDisconnect" => {
                self.end_midi();
                self.info("Contrôleur déconnecté");
            }
            "midiLearn" => {
                if v != 0. {
                    self.require_idle()?;
                    ensure!(
                        self.midi.as_ref().is_some_and(Midi::connected),
                        "Port MIDI déconnecté"
                    );
                }
                self.midi
                    .as_mut()
                    .context("Connectez un contrôleur")?
                    .learn(v != 0.);
            }
            "midiReset" | "midiImport" | "midiRemove" | "midiAssign" => {
                match name {
                    "midiReset" => self.devices.mapping = Mapping::standard(),
                    "midiImport" => self.devices.mapping = Mapping::read(Some(&local(text)?))?,
                    "midiRemove" => {
                        ensure!(
                            text == self.devices.revision.to_string() && v >= 0. && v.fract() == 0.,
                            "Affectation périmée"
                        );
                        self.devices.mapping.remove(v as usize)?;
                    }
                    _ => {
                        let midi = self.midi.as_mut().context("Contrôleur absent")?;
                        let source = midi.learned().context("Actionnez une commande MIDI")?;
                        self.devices.mapping = self.devices.mapping.edit(source, text)?;
                        midi.learn(false);
                    }
                }
                self.devices.revision += 1;
                self.devices.warning.clear();
                self.devices.changed = true;
                self.info("Profil modifié · reconnectez le port pour activer ces commandes");
            }
            "midiSave" | "midiExport" => {
                let bytes = serde_json::to_vec_pretty(&self.devices.mapping)?;
                Mapping::parse(&bytes)?;
                if name == "midiSave" {
                    ensure!(!self.db.read_only, "Bibliothèque en lecture seule");
                    safety::atomic(&self.safety.dir, "midi.json", &bytes)?;
                } else {
                    let path = local(text)?;
                    let root = path.parent().context("Dossier absent")?;
                    let mut file = tempfile::NamedTempFile::new_in(root)?;
                    file.write_all(&bytes)?;
                    file.as_file().sync_all()?;
                    file.persist_noclobber(path.clone())?;
                    std::fs::File::open(root)?.sync_all()?;
                }
                self.info("Profil MIDI enregistré");
            }
            _ => bail!("Commande MIDI inconnue"),
        }
        Ok(())
    }
}

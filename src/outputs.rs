//! Read-only discovery. Only opaque, per-server port identities leave this
//! module. No parsing translated terminal output or changing desktop settings.
use crate::jack::{self, Client, Profile};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const MAX_DUMP: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(crate) struct Destination {
    pub id: String,
    pub label: String,
    pub muted: bool,
    serials: [u64; 2],
    server: Option<u64>,
    node_name: String,
    default: bool,
    komplete: bool,
    logitech: bool,
}
impl Destination {
    pub fn same_target(&self, other: &Self) -> bool {
        self.server == other.server
            && self.node_name == other.node_name
            && self.label == other.label
            && self.id == other.id
    }

    // Match the exact ports seen in the desktop graph. Never infer the
    // target from the number/order of JACK ports, or a previous default.
    pub fn resolve(&self, c: &Client) -> Result<[String; 2]> {
        ensure!(
            c.backend() == "PipeWire-JACK",
            "L’écoute Ubuntu requiert PipeWire-JACK"
        );
        ensure!(
            !self.muted,
            "Sortie en sourdine · réactivez le volume dans Ubuntu"
        );
        let matches: Vec<_> = jack::stereo_pairs(&c.available)
            .into_iter()
            .filter(|pair| {
                pair.iter()
                    .zip(self.serials)
                    .all(|(p, s)| c.port_serial(p) == Some(s))
            })
            .collect();
        ensure!(
            matches.len() == 1,
            "La paire stéréo a changé ou n’est pas accessible à JACK · actualisez les sorties"
        );
        matches.into_iter().next().context("Paire non résolue")
    }
}
#[derive(Debug)]
pub(crate) struct Inventory {
    pub destinations: Vec<Destination>,
    pub default_id: String,
    pub suggested: Profile,
}
impl Default for Inventory {
    fn default() -> Self {
        Self {
            destinations: Vec::new(),
            default_id: String::new(),
            suggested: Profile::Stereo,
        }
    }
}
impl Inventory {
    pub fn selection(&self, c: &Client) -> Vec<String> {
        // JACK names can omit the manufacturer. Prefer actual node identity
        // over textual hints for the two named desktop interfaces.
        let match_pair = |filter: fn(&Destination) -> bool| {
            let mut candidates = self.destinations.iter().filter(|d| filter(d));
            let one = candidates.next()?;
            if candidates.next().is_some() {
                return None;
            }
            one.resolve(c).ok()
        };
        match c.profile {
            Profile::Stereo
                if let Ok(d) = self.by_id(&self.default_id)
                    && let Ok(pair) = d.resolve(c) =>
            {
                Vec::from(pair)
            }
            Profile::Desktop
                if let (Some(a), Some(b)) =
                    (match_pair(|d| d.komplete), match_pair(|d| d.logitech)) =>
            {
                let ports = [a, b].concat();
                if jack::check_ports(&ports, c.profile).is_ok() {
                    ports
                } else {
                    vec![]
                }
            }
            _ => jack::preferred(&c.available, c.profile),
        }
    }
    pub fn choices(&self) -> Vec<Value> {
        self.destinations
            .iter()
            .map(|d| json!({"id":d.id,"label":d.label,"muted":d.muted}))
            .collect()
    }
    pub fn by_id(&self, id: &str) -> Result<&Destination> {
        self.destinations
            .iter()
            .find(|d| d.id == id)
            .context("Sortie remplacée ou débranchée · actualisez les sorties")
    }
    pub fn scan() -> Result<Self> {
        ensure!(
            !std::env::var_os("GVDJ_JACK").is_some_and(|s| s == "native"),
            "JACK natif sélectionné · choisissez les ports dans l’assistant"
        );
        #[cfg(test)]
        if let Some(path) = std::env::var_os("GVDJ_MOCK_GRAPH") {
            return parse(&std::fs::read(path)?);
        }
        let mut child = Command::new("/usr/bin/pw-dump")
            .arg("-N")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("pw-dump indisponible · vérifiez le paquet pipewire-bin")?;
        let pipe = child
            .stdout
            .take()
            .context("Lecture PipeWire indisponible")?;
        let read = thread::Builder::new()
            .name("lecture-graphe".into())
            .spawn(move || {
                let mut buf = Vec::new();
                pipe.take(MAX_DUMP + 1).read_to_end(&mut buf).map(|_| buf)
            });
        let result = (|| -> Result<()> {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(2) {
                if let Some(status) = child.try_wait()? {
                    ensure!(
                        status.success(),
                        "PipeWire inaccessible · vérifiez la session audio Ubuntu puis actualisez"
                    );
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(10));
            }
            bail!("PipeWire ne répond pas · actualisez les sorties")
        })();
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let dump = read?
            .join()
            .map_err(|_| anyhow::anyhow!("Lecture du graphe interrompue"))??;
        ensure!(
            dump.len() as u64 <= MAX_DUMP,
            "Graphe PipeWire trop volumineux"
        );
        result?;
        parse(&dump)
    }
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn active_sink(objects: &[Value]) -> Option<String> {
    for obj in objects {
        if obj["type"] != "PipeWire:Interface:Metadata"
            || obj["props"]["metadata.name"] != "default"
        {
            continue;
        }
        for entry in obj["metadata"].as_array().into_iter().flatten() {
            if entry["key"] != "default.audio.sink" || number(&entry["subject"]) != Some(0) {
                continue;
            }
            let v = &entry["value"];
            let decoded;
            let name = if let Some(s) = v.as_str() {
                decoded = serde_json::from_str::<Value>(s).ok()?;
                decoded["name"].as_str()
            } else {
                v["name"].as_str()
            };
            return name.map(str::to_owned);
        }
    }
    None
}

fn parse(buf: &[u8]) -> Result<Inventory> {
    ensure!(
        buf.len() as u64 <= MAX_DUMP,
        "Graphe PipeWire trop volumineux"
    );
    let objects: Vec<Value> =
        serde_json::from_slice(buf).context("Description PipeWire invalide")?;
    ensure!(objects.len() <= 16_384, "Trop d’objets audio");
    let active = active_sink(&objects);
    let server = objects
        .iter()
        .find(|o| o["type"] == "PipeWire:Interface:Core")
        .and_then(|o| number(&o["info"]["cookie"]));
    let mut ports = std::collections::BTreeMap::<u64, Vec<(&str, u64)>>::new();
    for port in &objects {
        let p = &port["info"]["props"];
        if port["type"] != "PipeWire:Interface:Port"
            || p["port.direction"] != "in"
            || p["port.monitor"] == true
        {
            continue;
        }
        if let (Some(node), Some(channel), Some(serial)) = (
            number(&p["node.id"]),
            p["audio.channel"].as_str(),
            number(&p["object.serial"]),
        ) {
            ports.entry(node).or_default().push((channel, serial));
        }
    }
    let mut inventory = Inventory::default();
    let mut concert = false;
    for node in &objects {
        let info = &node["info"];
        let props = &info["props"];
        if node["type"] != "PipeWire:Interface:Node"
            || props["media.class"] != "Audio/Sink"
            || info["state"] == "error"
            || props["node.disabled"] == true
            || props["node.virtual"] == true
        {
            continue;
        }
        let (Some(name), Some(serial), Some(id)) = (
            props["node.name"].as_str(),
            number(&props["object.serial"]),
            number(&node["id"]),
        ) else {
            continue;
        };
        let Some(channels) = ports.get(&id) else {
            continue;
        };
        let lookup = |key: &str| {
            let mut candidates = channels.iter().filter(|(k, _)| *k == key);
            let one = candidates.next()?.1;
            candidates.next().is_none().then_some(one)
        };
        let Some((l, r)) = lookup("FL")
            .zip(lookup("FR"))
            .or_else(|| lookup("AUX0").zip(lookup("AUX1")))
        else {
            continue;
        };
        if l == r {
            continue;
        }
        let Some(label) = props["node.description"]
            .as_str()
            .or_else(|| props["node.nick"].as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        let mut label = label
            .chars()
            .filter(|c| !c.is_control())
            .take(108)
            .collect::<String>();
        let vendor = format!("{name} {label}").to_lowercase();
        let komplete =
            vendor.contains("komplete") && !vendor.contains("out-cd") && !vendor.contains("out-ef");
        let logitech =
            vendor.contains("logitech") && (vendor.contains("pro x") || vendor.contains("pro_x"));
        if komplete
            && (name.contains("analog-stereo-out-ab")
                || lookup("AUX0").is_some() && lookup("FL").is_none())
            && !label.contains("1/2")
            && !label.contains("1–2")
        {
            label.push_str(" · 1–2");
        }
        let muted = info["params"]["Props"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| {
                p["mute"] == true
                    || p["softMute"] == true
                    || p["volume"].as_f64() == Some(0.)
                    || p["channelVolumes"].as_array().is_some_and(|v| {
                        !v.is_empty() && v.iter().take(2).all(|v| v.as_f64() == Some(0.))
                    })
            });
        let default = active.as_deref() == Some(name);
        let id = format!("{serial}.{l}.{r}");
        concert |= komplete && lookup("AUX3").is_some() && lookup("AUX2").is_some();
        inventory.destinations.push(Destination {
            id,
            label,
            muted,
            serials: [l, r],
            default,
            komplete,
            logitech,
            server,
            node_name: name.to_string(),
        });
        ensure!(
            inventory.destinations.len() <= 128,
            "Trop de destinations audio"
        );
    }
    let d = &mut inventory.destinations;
    d.sort_by(|a, b| {
        b.default
            .cmp(&a.default)
            .then_with(|| a.label.cmp(&b.label))
    });
    if d.iter().filter(|x| x.default).count() == 1 {
        inventory.default_id = d[0].id.clone();
    }
    if d.iter().filter(|x| x.komplete).count() == 1 && d.iter().filter(|x| x.logitech).count() == 1
    {
        inventory.suggested = Profile::Desktop
    } else if concert {
        inventory.suggested = Profile::Komplete
    }
    Ok(inventory)
}

/// Local diagnostic, without opening playback streams, activating callbacks,
/// starting a JACK server or writing configuration, reports or device names to disk.
pub fn diagnostic() -> Value {
    let backend = jack::backend_info();
    let mut report =
        json!({"version":env!("CARGO_PKG_VERSION"),"backend":backend.as_ref().ok(),"armed":false});
    let graph = Inventory::scan();
    match &graph {
        Ok(inv) => {
            report["outputs"] = json!(inv.choices());
            report["defaultId"] = json!(inv.default_id);
            report["suggested"] = json!(inv.suggested.label());
        }
        Err(e) => report["graphError"] = json!(e.to_string()),
    }
    match Client::open(Profile::Stereo) {
        Ok(c) => {
            report["rate"] = json!(c.rate());
            report["quantum"] = json!(c.quantum());
            report["physicalPorts"] = json!(c.available.len());
            report["pairs"] = json!(jack::stereo_pairs(&c.available).len());
            if let Ok(inv) = graph {
                report["readyForListening"] = json!(
                    inv.destinations
                        .iter()
                        .filter(|d| d.resolve(&c).is_ok())
                        .map(|d| &d.id)
                        .collect::<Vec<_>>()
                );
            }
        }
        Err(e) => report["driverError"] = json!(format!("{e:#}")),
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    fn nodes() -> Vec<Value> {
        vec![
            json!({"type":"PipeWire:Interface:Core","info":{"cookie":1039}}),
            json!({"type":"PipeWire:Interface:Metadata","props":{"metadata.name":"default"},"metadata":[{"subject":0,"key":"default.audio.sink","value":"{\"name\":\"alsa.komplete.analog-stereo-out-ab\"}"}]}),
            json!({"type":"PipeWire:Interface:Node","id":97,"info":{"props":{
                "object.serial":"33","node.name":"alsa.komplete.analog-stereo-out-ab","media.class":"Audio/Sink","node.description":"Komplete Audio 6 MK2"},"params":{"Props":[{"mute":true}]}}}),
            json!({"type":"PipeWire:Interface:Port","info":{"props":{"node.id":97,"object.serial":101,"port.direction":"in","audio.channel":"FR"}}}),
            json!({"type":"PipeWire:Interface:Port","info":{"props":{"node.id":"97","object.serial":102,"port.direction":"in","audio.channel":"FL"}}}),
        ]
    }
    fn inventory(objects: &[Value]) -> Inventory {
        parse(&serde_json::to_vec(objects).unwrap()).unwrap()
    }
    #[test]
    fn current_default_uses_channels_and_server_identity() {
        let mut objects = nodes();
        let before = inventory(&objects);
        assert_eq!(before.default_id, "33.102.101");
        let d = before.by_id(&before.default_id).unwrap();
        assert!(d.muted && d.label.ends_with("1–2"));
        objects[0]["info"]["cookie"] = json!(1040);
        objects[1]["metadata"][0]["key"] = json!("default.configured.audio.sink");
        let after = inventory(&objects);
        assert_eq!(after.default_id, "");
        assert!(!d.same_target(&after.destinations[0]));
    }

    #[test]
    fn guessing_a_side_or_device_is_forbidden() {
        let mut objects = nodes();
        objects.push(objects[4].clone());
        assert!(inventory(&objects).destinations.is_empty());
        objects.pop();
        objects[4]["info"]["props"]["audio.channel"] = json!("LFE");
        assert!(inventory(&objects).destinations.is_empty());
        objects[3]["info"]["props"]["audio.channel"] = json!("AUX1");
        objects[4]["info"]["props"]["audio.channel"] = json!("AUX0");
        assert_eq!(inventory(&objects).default_id, "33.102.101");
        objects[2]["info"]["props"]["node.virtual"] = json!(true);
        assert!(inventory(&objects).destinations.is_empty());
        assert!(parse(b"[] garbage").is_err());
    }
}

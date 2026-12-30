//! Selection uses names only to suggest channels. The binding is checked
//! again against live JACK identities before activation and before every test.
use super::Profile;
use anyhow::{Result, ensure};
use std::collections::BTreeMap;

pub fn group(name: &str) -> &str {
    name.split_once(':').map_or("", |v| v.0)
}

#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Family {
    Front,
    Auxiliary,
    Numbered,
}

// Strictly adjacent stereo pairs. AUX numbering is zero-based, ordinary
// numbered playback ports are one-based. Never pair two different schemes.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
struct Pair<'a> {
    device: &'a str,
    family: Family,
    prefix: &'static str,
    index: u16,
}

fn parse(name: &str) -> Option<(Pair<'_>, usize)> {
    let (device, port) = name.split_once(':')?;
    if device.trim().is_empty() {
        return None;
    }
    let lower = port.to_ascii_lowercase();
    let prefix = ["playback_", "out_", ""]
        .into_iter()
        .find(|&p| lower.starts_with(p))?;
    let token = &lower[prefix.len()..];
    let (family, n) = match token {
        "fl" => (Family::Front, 0),
        "fr" => (Family::Front, 1),
        _ => {
            let aux = token.strip_prefix("aux");
            let digits = aux.unwrap_or(token);
            if !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n = digits.parse::<u16>().ok()?;
            if aux.is_some() {
                (Family::Auxiliary, n)
            } else {
                (Family::Numbered, n.checked_sub(1)?)
            }
        }
    };
    Some((
        Pair {
            device,
            family,
            prefix,
            index: n / 2,
        },
        usize::from(n % 2),
    ))
}

fn ordered_pair(left: &str, right: &str) -> bool {
    matches!((parse(left), parse(right)), (Some((a, 0)), Some((b, 1))) if a == b)
}

/// Physical order, left then right, regardless of enumeration order.
/// Ambiguous aliases (for example AUX0 and AUX00) invalidate the whole pair.
pub fn stereo_pairs(available: &[String]) -> Vec<[String; 2]> {
    #[derive(Default)]
    struct Candidates<'a> {
        names: [Option<&'a str>; 2],
        ambiguous: bool,
    }
    let mut groups = BTreeMap::<Pair<'_>, Candidates<'_>>::new();
    for name in available {
        if let Some((key, side)) = parse(name) {
            let entry = groups.entry(key).or_default();
            entry.ambiguous |= entry.names[side].replace(name).is_some();
        }
    }
    groups
        .into_values()
        .filter_map(|pair| {
            let [Some(a), Some(b)] = pair.names else {
                return None;
            };
            (!pair.ambiguous).then(|| [a.to_owned(), b.to_owned()])
        })
        .collect()
}

fn surround(name: &str) -> bool {
    let last = name.rsplit([':', '_', '-', '.']).next().unwrap_or_default();
    matches!(
        last.to_ascii_lowercase().as_str(),
        "fc" | "flc"
            | "frc"
            | "lfe"
            | "lfe1"
            | "lfe2"
            | "rl"
            | "rr"
            | "rc"
            | "sl"
            | "sr"
            | "tc"
            | "tfl"
            | "tfr"
            | "tfc"
            | "trl"
            | "trr"
            | "trc"
            | "mono"
            | "center"
            | "subwoofer"
    )
}

pub(crate) fn check_ports(ports: &[String], profile: Profile) -> Result<()> {
    ensure!(
        ports.len() == profile.channels(),
        "Sélectionnez les canaux nécessaires"
    );
    for (i, p) in ports.iter().enumerate() {
        ensure!(
            !group(p).trim().is_empty()
                && p.split_once(':')
                    .is_some_and(|(_, channel)| !channel.trim().is_empty()),
            "Nom de port incomplet"
        );
        ensure!(!ports[..i].contains(p), "Les canaux doivent être distincts");
        ensure!(
            !surround(p),
            "Canal surround détecté. Activez le profil Pro Audio avec sorties discrètes"
        );
    }
    if profile == Profile::Desktop {
        ensure!(
            group(&ports[0]) != group(&ports[2]),
            "Choisissez deux périphériques distincts pour le master et le casque"
        );
        ensure!(
            ports
                .as_chunks::<2>()
                .0
                .iter()
                .all(|[l, r]| ordered_pair(l, r)),
            "Chaque sortie doit être une paire stéréo gauche puis droite du même périphérique"
        );
    } else {
        ensure!(
            ports.iter().all(|p| group(p) == group(&ports[0])),
            "Utilisez un seul périphérique"
        );
    }
    Ok(())
}

pub(super) fn available_pair(available: &[String], names: &[String]) -> bool {
    stereo_pairs(available)
        .iter()
        .any(|pair| pair.as_slice() == names)
}

fn single<'a>(mut values: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let v = values.next()?;
    values.next().is_none().then_some(v)
}

pub fn preferred(available: &[String], profile: Profile) -> Vec<String> {
    let pairs = stereo_pairs(available);
    let mut devices: Vec<_> = pairs.iter().map(|p| group(&p[0])).collect();
    devices.dedup();
    let komplete = single(devices.iter().copied().filter(|s| {
        let name = s.to_ascii_lowercase();
        name.contains("komplete")
            && !["out-cd", "out-ef", "spdif", "s/pdif"]
                .iter()
                .any(|&suffix| name.contains(suffix))
    }));
    if profile == Profile::Desktop {
        let headset = single(devices.iter().copied().filter(|s| {
            let compact: String = s.chars().filter(char::is_ascii_alphanumeric).collect();
            let compact = compact.to_ascii_lowercase();
            compact.contains("logitech") && compact.contains("prox")
        }));
        let other = |device| single(devices.iter().copied().filter(|s| *s != device));
        let master = komplete.or_else(|| headset.and_then(other));
        let phones = headset.or_else(|| master.and_then(other));
        let (Some(a), Some(b)) = (master, phones) else {
            return vec![];
        };
        let selection: Vec<_> = [a, b]
            .into_iter()
            .filter_map(|g| pairs.iter().find(|p| group(&p[0]) == g))
            .flatten()
            .cloned()
            .collect();
        return if check_ports(&selection, profile).is_ok() {
            selection
        } else {
            vec![]
        };
    }
    let device = if profile == Profile::Komplete {
        komplete.or_else(|| single(devices.iter().copied()))
    } else {
        single(devices.iter().copied())
    };
    let Some(device) = device else { return vec![] };
    let mut candidates = pairs.iter().filter(|p| group(&p[0]) == device);
    if profile == Profile::Stereo {
        return candidates.next().map(|p| p.to_vec()).unwrap_or_default();
    }
    // A four-channel preset requires both of the first contiguous pairs,
    // from one scheme. Never silently combine FL/FR and unrelated AUX ports.
    for first in candidates {
        let Some((mut key, _)) = parse(&first[0]) else {
            continue;
        };
        if key.index != 0 || key.family == Family::Front {
            continue;
        }
        key.index = 1;
        if let Some(second) = pairs.iter().find(|p| parse(&p[0]) == Some((key, 0))) {
            return first.iter().chain(second).cloned().collect();
        }
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo_labels_numbers_and_ambiguity() {
        let available = [
            "HP:playback_FR",
            "HP:playback_FL",
            "HP:playback_LFE",
            "HP:playback_FC",
        ]
        .map(String::from);
        assert_eq!(
            preferred(&available, Profile::Stereo),
            ["HP:playback_FL", "HP:playback_FR"]
        );
        assert!(preferred(&available, Profile::Standard).is_empty());
        let available = [
            "X:AUX3",
            "X:AUX2",
            "X:AUX0",
            "X:AUX00",
            "X:AUX1",
            "Z:out_2",
            "Z:out_1",
            "Y:playback_1",
            "Y:out_2",
        ]
        .map(String::from);
        assert_eq!(
            stereo_pairs(&available),
            [["X:AUX2", "X:AUX3"], ["Z:out_1", "Z:out_2"]]
        );
        assert!(preferred(&available, Profile::Stereo).is_empty());
    }
    #[test]
    fn desktop_requires_independent_ordered_pairs() {
        let ports = [
            "Komplete:playback_AUX0",
            "Komplete:playback_AUX1",
            "Logitech PRO X:playback_FL",
            "Logitech PRO X:playback_FR",
        ]
        .map(String::from);
        let mut available = ports.clone().to_vec();
        available.extend(["Built-in:FL".into(), "Built-in:FR".into()]);
        available.reverse();
        assert_eq!(preferred(&available, Profile::Desktop), ports);
        assert!(check_ports(&ports, Profile::Desktop).is_ok());
        assert!(check_ports(&ports, Profile::Standard).is_err());
        assert!(check_ports(&ports, Profile::Komplete).is_err());
        assert!(check_ports(&[ports[0].clone(), ports[2].clone()], Profile::Stereo).is_err());
        let mut wrong = ports.clone();
        wrong.swap(0, 1);
        assert!(check_ports(&wrong, Profile::Desktop).is_err());
        for p in [
            "Komplete:playback_AUX2",
            "Komplete:out_2",
            "Logitech PRO X:FR",
            "Komplete:playback_FC",
            "Komplete:playback_LFE",
        ] {
            let mut list = ports.clone();
            list[1] = p.into();
            assert!(check_ports(&list, Profile::Desktop).is_err());
        }
        let same = ["X:AUX0", "X:AUX1", "X:AUX2", "X:AUX3"].map(String::from);
        assert!(check_ports(&same, Profile::Desktop).is_err());
        assert_eq!(
            [0, 1, 2, 3].map(|i| Profile::Desktop.physical(i)),
            [0, 1, 2, 3]
        );
    }
}

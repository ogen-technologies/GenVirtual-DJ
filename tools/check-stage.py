"""Audit local des retours analogiques et des horodatages externes d’un profil."""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import re
from statistics import median

from stage import HEADER, RATE, checks, require, reserve_json


def validate_returns(data):
    jack = data["jack"]
    require(data["mode"] == "jack" and jack["profile"] == "komplete", "Rapport physique Komplete requis")
    require(not jack["armed"] and not jack["failed"] and not jack["phonesLost"], "Configuration non exploitable")
    rate, quantum = data["rate"], data["quantum"]
    require(rate == jack["rate"] and quantum == jack["quantum"]
            and rate in (44100, RATE) and quantum in (64, 128, 256, 512), "Profil non pris en charge")
    results = []
    for pair, row in enumerate(jack["lineReturns"]):
        require(row and row["pair"] == pair and row["status"] == "conforme", "Paire non qualifiée")
        require(row["configuration"] == dict(rate=rate, quantum=quantum, generation=jack["graphGeneration"]),
                "Mesure provenant d’une autre configuration")
        require(len(row["channels"]) == 2, "Paire incomplète")
        for channel in row["channels"]:
            samples = channel["roundTripMs"]
            require(channel["usable"] and channel["physical"] == 1+len(results)
                    and math.isfinite(channel["rejectionDb"]) and channel["rejectionDb"] >= 60,
                    "Canal non identifié ou séparation inférieure à 60 dB")
            require(len(samples) == 5 and all(math.isfinite(x) and 0 <= x < 250 for x in samples),
                    "Mesures de retour incomplètes")
            results.append(dict(channel=channel["physical"], rejectionDb=channel["rejectionDb"],
                                medianMs=median(samples), p99Ms=max(samples), roundTripMs=samples))
    require(len(results) == 4, "Deux paires distinctes sont requises")
    return results


def validate_latency(path, rate, quantum):
    # Externally measured pairs must share a monotonic acquisition clock.
    values = []
    previous = -1
    with path.open(encoding="utf-8", newline="") as stream:
        for record in csv.DictReader(stream):
            require(len(values) < 100000, "Série trop longue")
            require(int(record["rate"]) == rate and int(record["quantum"]) == quantum,
                    "Les latences proviennent de profils différents")
            trigger, sound = int(record["trigger_ns"]), int(record["sound_ns"])
            require(previous < trigger <= sound and sound-trigger <= 1_000_000_000, "Déclenchement non apparié")
            values.append((sound-trigger)/1_000_000)
            previous = sound
    require(len(values) >= 100, "Au moins 100 gestes externes appariés par profil")
    return dict(count=len(values), medianMs=median(values), p99Ms=sorted(values)[math.ceil(len(values)*.99)-1],
                worstMs=max(values), rawMs=values)


def validate_desktop_offsets(path):
    """Compare simultaneous captures of the same cue in both USB outputs."""
    times = []
    differences = []
    previous = -1
    with path.open(encoding="utf-8", newline="") as stream:
        for record in csv.DictReader(stream):
            require(len(times) < 100000, "Série trop longue")
            require(int(record["rate"]) == RATE and int(record["quantum"]) == 128,
                    "Le montage Bureau doit être mesuré à 48 kHz et 128 trames")
            speaker, headset = int(record["speaker_ns"]), int(record["headset_ns"])
            require(previous < min(speaker, headset) and abs(headset - speaker) <= 1_000_000_000,
                    "Couple casque et façade non apparié")
            previous = max(speaker, headset)
            times.append(speaker)
            differences.append((headset - speaker) / 1_000_000)
    require(len(times) >= 100 and times[-1] - times[0] >= 3300 * 10**9,
            "Répartissez au moins 100 couples sur 55 minutes de la répétition Bureau")
    mid = median(differences)
    width = max(10, len(times) // 10)
    return dict(count=len(times), spanSeconds=(times[-1] - times[0]) / 10**9,
                medianOffsetMs=mid, changeMs=median(differences[-width:]) - median(differences[:width]),
                p99DeviationMs=sorted(abs(d - mid) for d in differences)[math.ceil(len(times)*.99)-1],
                rawMs=differences)


def load(path):
    require(not path.is_symlink() and path.is_file() and path.stat().st_size <= 2**22, "Rapport hors limites")
    return json.loads(path.read_bytes())


def verified_frames(root, summary):
    rows = summary["segments"]
    require(1 <= len(rows) <= 10, "Nombre de segments inattendu")
    total = 0
    for index, row in enumerate(rows, 1):
        require(row == load(root / f"segment-{index:02d}.json")
                and row["index"] == index and re.fullmatch("[0-9a-f]{64}", row["sha256"]),
                "Preuve de segment incohérente")
        frames = row["frames"]
        require(type(frames) is int and 0 < frames <= RATE * 1800
                and (index == len(rows) or frames == RATE * 1800), "Segment incomplet")
        excerpt = root / f"extrait-{index:02d}.wav"
        require(not excerpt.is_symlink() and excerpt.is_file()
                and row["excerptFrames"] == min(frames, RATE)
                and excerpt.stat().st_size == HEADER + 8 * row["excerptFrames"]
                and hashlib.sha256(excerpt.read_bytes()).hexdigest() == row["excerptSha256"],
                "Extrait manquant ou altéré")
        total += frames
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("returns", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--events", type=Path)
    parser.add_argument("--hour", type=Path)
    parser.add_argument("--concert", type=Path)
    parser.add_argument("--desktop", type=Path, help="Répétition Bureau de 60 minutes")
    parser.add_argument("--desktop-events", type=Path, help="Captures synchrones du casque et de la façade")
    args = parser.parse_args()
    require(bool(args.hour) == bool(args.concert), "Les deux répétitions doivent être vérifiées ensemble")
    require(bool(args.desktop) == bool(args.desktop_events), "Associez la séance Bureau et ses mesures")
    data = load(args.returns)
    rate, quantum = data["rate"], data["quantum"]
    result = dict(rate=rate, quantum=quantum, version=data["version"], returns=validate_returns(data))
    if args.events:
        result["gestureToSound"] = validate_latency(args.events, rate, quantum)
    if args.hour:
        require(rate == RATE and quantum == 128, "Endurance réservée au profil de référence")
        for root, minutes in [(args.hour,60),(args.concert,240)]:
            summary = load(root / "bilan.json")
            session = load(root / "session.json")
            require(data["version"] == session["initial"]["version"] == session["final"]["version"],
                    "Les versions des applications diffèrent")
            frames = verified_frames(root, summary)
            passed = checks(session, minutes, frames)
            require(summary["checks"] == passed and all(passed.values()), "Endurance non conforme")
            result[f"minutes{minutes}"] = passed
    if args.desktop:
        require(rate == RATE and quantum == 128, "Bureau exige le profil de référence")
        summary = load(args.desktop / "bilan.json")
        session = load(args.desktop / "session.json")
        require(data["version"] == session["initial"]["version"] == session["final"]["version"],
                "La version de la séance Bureau diffère")
        frames = verified_frames(args.desktop, summary)
        passed = checks(session, 60, frames, "desktop")
        require(summary["checks"] == passed and all(passed.values()), "Endurance Bureau non conforme")
        result["desktop"] = dict(checks=passed, offsets=validate_desktop_offsets(args.desktop_events))
    reserve_json(args.output, result)
    print("Mesures cohérentes. Le contrôle auditif et la validation de scène restent distincts.")


if __name__ == "__main__":
    main()

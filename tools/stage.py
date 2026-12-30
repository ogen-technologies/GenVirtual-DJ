"""Vérifier une répétition physique sans conserver plusieurs heures de WAV."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import tempfile
import time

RATE = 48000
HEADER = 68
MINIMUM_FREE = 10 * 1024**3


def require(test, message):
    if not test:
        raise ValueError(message)


def reserve_json(path, data):
    with path.open("x", encoding="utf-8") as file:
        json.dump(data, file, ensure_ascii=False, indent=2, allow_nan=False)
        file.flush()
        os.fsync(file.fileno())


def sync_directory(path):
    directory = os.open(path, os.O_DIRECTORY | os.O_RDONLY)
    try:
        os.fsync(directory)
    finally:
        os.close(directory)


def segment(directory, index, frames):
    """Only numeric names below our private run directory, never paths from a log."""
    require(1 <= index <= 10 and 0 < frames <= 1800 * RATE, "Segment hors limites")
    path = directory / ("essai.wav" if index == 1 else f"essai.{index:03d}.wav")
    original = path.lstat()
    require(stat.S_ISREG(original.st_mode) and original.st_nlink == 1, "Segment inattendu")
    with path.open("rb") as wav:
        require(os.path.samestat(original, os.fstat(wav.fileno())), "Segment remplacé")
        header = bytearray(wav.read(HEADER))
        size = HEADER + frames * 8
        require(original.st_size == size and len(header) == HEADER, "Taille WAV incohérente")
        require(header[:4] == b"RIFF" and header[8:16] == b"WAVEfmt " and header[60:64] == b"data"
                and struct.unpack_from("<I", header, 4)[0] == size - 8
                and struct.unpack_from("<HHIIHH", header, 20) == (65534, 2, RATE, RATE*8, 8, 32)
                and struct.unpack_from("<I", header, 44)[0] == 3
                and struct.unpack_from("<I", header, 64)[0] == frames*8,
                "En-tête de capture incompatible")
        wav.seek(0)
        digest = hashlib.file_digest(wav, "sha256").hexdigest()
        # One second per segment stays available for local inspection.
        kept = min(RATE, frames)
        wav.seek(HEADER + 8*((frames-kept)//2))
        excerpt = wav.read(kept*8)
        require(len(excerpt) == kept*8, "Lecture incomplète")
        struct.pack_into("<I", header, 4, kept*8 + HEADER-8)
        struct.pack_into("<I", header, 64, kept*8)
        with (directory / f"extrait-{index:02d}.wav").open("xb") as file:
            file.write(header)
            file.write(excerpt)
            file.flush()
            os.fsync(file.fileno())
    proof = dict(index=index, frames=frames, sha256=digest, excerptFrames=kept,
                 excerptSha256=hashlib.sha256(header + excerpt).hexdigest())
    reserve_json(directory / f"segment-{index:02d}.json", proof)
    # Commit the evidence directory entries before releasing the full WAV.
    sync_directory(directory)
    current = path.lstat()
    require(os.path.samestat(original, current) and current.st_mtime_ns == original.st_mtime_ns
            and current.st_size == original.st_size and current.st_nlink == 1,
            "Le segment a changé pendant le contrôle")
    path.unlink()
    sync_directory(directory)
    return proof


def checks(data, minutes, frames, profile="komplete"):
    first, last = data["initial"], data["final"]
    require(first["mode"] == last["mode"] == "jack" and first.get("jack") and last.get("jack"),
            "La qualification exige une session JACK complète")
    initial, final = first["jack"], last["jack"]
    rec, perf = last["recording"], final["callback"]
    return {
        "hardware": initial["profile"] == final["profile"] == data.get("profile") == profile
                    and (profile == "komplete" or (profile == "desktop" and minutes == 60)),
        "session": first["epoch"] == last["epoch"] and initial["graphGeneration"] == final["graphGeneration"],
        "routing": all(j["armed"] and not j["failed"] and not j["phonesLost"]
                       and j["heardMask"] == j["emittedMask"] == 15 for j in (initial, final)),
        "rate": all(s["rate"] == RATE and s["quantum"] == 128 for s in (first, last, initial, final)),
        "duration": (minutes*60*RATE <= frames and minutes*60 == data["durationSeconds"]
                     and data["elapsedSeconds"] >= minutes*60 - 1),
        "xruns": initial["xruns"] == final["xruns"],
        "recording": (data["recordingFinalized"] and frames == rec["accepted"] == rec["written"] == rec["synced"]
                      and rec["lost"] == 0 and not rec["active"]),
        "pcm": first["underruns"] == last["underruns"] and first["previewUnderruns"] == last["previewUnderruns"],
        "load": data["pollsUnderLoad"] == data["polls"] and data["polls"] > 0 and data.get("indexedTracks", 0) > 0,
        "pitch": (len(first["pitch"]) == len(last["pitch"]) == 2 and
                  all(d["active"] and d["ready"] for d in first["pitch"] + last["pitch"]) and
                  [p["fallbacks"] for p in first["pitch"]] == [p["fallbacks"] for p in last["pitch"]]),
        "callback": (final.get("trialTiming") is True and perf.get("blocks", 0) >= minutes*60*RATE//128 - 1
                     and perf["p99BudgetPct"] is not None and perf["p99BudgetPct"] <= 50
                     and perf["p999BudgetPct"] is not None and perf["p999BudgetPct"] <= 75),
    }


def monitor(root, process, minutes, profile):
    log = root / "essai.wav.segments"
    report = root / "session.json"
    evidence = []
    total = 0
    while True:
        if log.exists():
            require(log.lstat().st_size <= 2**21 and not log.is_symlink(), "Journal de test invalide")
            closed = [s for s in log.read_text(encoding="ascii").splitlines(keepends=True)
                      if s.startswith("done ") and s.endswith("\n")]
            for line in closed[len(evidence):]:
                _, number, end = line.split()
                require(int(number) == len(evidence) + 1 and int(end) >= total, "Ordre de clôture invalide")
                evidence.append(segment(root, int(number), int(end)-total))
                total = int(end)
                print("Segment vérifié", number, "· trames cumulées", total, flush=True)
        if report.exists():
            # The report is reserved exclusively, then filled by the controller.
            try:
                require(not report.is_symlink() and report.is_file() and report.lstat().st_size < 2**22,
                        "Rapport de session non valable")
                data = json.loads(report.read_bytes())
            except json.JSONDecodeError:
                if process.poll() is not None:
                    raise
            else:
                if not data["recordingFinalized"] or total >= data["final"]["recording"]["synced"] or process.poll() is not None:
                    result = checks(data, minutes, total, profile)
                    reserve_json(root / "bilan.json", dict(segments=evidence, checks=result))
                    require(all(result.values()), "À examiner · " + ", ".join(k for k,v in result.items() if not v))
                    return
        if process.poll() is not None:
            raise RuntimeError("Essai incomplet · les segments non vérifiés sont conservés")
        time.sleep(1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("minutes", type=int, choices=[60, 240])
    parser.add_argument("parent", type=Path, help="Volume local de qualification")
    parser.add_argument("--binary", type=Path, default=Path("target/release/genvirtual-dj"))
    parser.add_argument("--profile", choices=["komplete", "desktop"], default="komplete",
                        help="komplete pour le concert, desktop pour la répétition Bureau")
    args = parser.parse_args()
    require(args.profile != "desktop" or args.minutes == 60, "Bureau exige une répétition de 60 minutes")
    require(Path("/dev/snd").is_dir(), "Accès matériel ALSA requis pour cette qualification")
    require(shutil.disk_usage(args.parent).free > MINIMUM_FREE + 2*1024**3, "Prévoir 12 Gio libres")
    root = Path(tempfile.mkdtemp(prefix="gvdj-test-", dir=args.parent.resolve()))
    print("Banc privé", root, flush=True)
    env = dict(os.environ, GVDJ_TEST_RUN=str(root), GVDJ_TEST_MINUTES=str(args.minutes), GVDJ_TEST_PROFILE=args.profile)
    program = subprocess.Popen(["pw-jack", str(args.binary.resolve()), "--diagnostic"], env=env)
    print("Profil", args.profile, "· armez les sorties, lancez A, B et la préécoute en boucle avec verrous, EQ et inserts.")
    print("Démarrez le banc dans … → Sécurité et suivi → Récupération. Importez un dossier pendant l’essai.", flush=True)
    monitor(root, program, args.minutes, args.profile)
    print("Bilan d’endurance disponible. Vérifiez séparément le routage et les délais physiques.")


if __name__ == "__main__":
    main()

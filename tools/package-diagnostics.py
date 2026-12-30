#!/usr/bin/env python3
"""Replay the numerical reference case and package the two isolated buses."""
import argparse
from datetime import datetime, timezone
from hashlib import sha256
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import wave
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "packaging"))
from artifacts import DIST, VERSION, parse_options
from documents import INTEGRATION, shared_files

EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "1798585200"))
BINARY = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release/genvirtual-dj"


def inputs(directory):
    (directory / "cas.json").write_bytes((ROOT / "docs/proofs/cas-rc.json").read_bytes())
    for name, step, left, right in [("deck-a", 24000, 1024, 0), ("deck-b", 22500, 0, -1024)]:
        with wave.open(str(directory / (name + ".wav")), "wb") as stream:
            stream.setparams((2, 2, 48000, 0, "NONE", "not compressed"))
            impulse = struct.pack("<hh", left, right) + bytes(4 * (step - 1))
            for pos in range(0, 384000, step):
                stream.writeframesraw(impulse[:4 * min(step, 384000 - pos)])


def main():
    options = parse_options(argparse.ArgumentParser(description=__doc__))
    proof = json.loads((ROOT / "docs" / INTEGRATION).read_text())
    if proof["version"] != VERSION or subprocess.check_output(
            [BINARY, "--version"], text=True).strip() != "GenVirtual DJ " + VERSION:
        raise ValueError("Versions différentes")
    DIST.mkdir(exist_ok=True)
    target = options.diagnostics
    with tempfile.TemporaryDirectory(dir=DIST) as work:
        base = Path(work)
        inputs(base)
        out = base / "output"
        subprocess.run([BINARY, "simulate", "--case", base / "cas.json", "--out", out],
                       stdout=subprocess.DEVNULL, check=True)
        for name in ("master.wav", "headphones.wav", "report.json"):
            if sha256((out / name).read_bytes()).hexdigest() != proof["render"]["sha256"][name]:
                raise ValueError(f"Rendu différent de la référence ({name})")
        archive = base / "diagnostic.zip"
        files = [(f"inputs/{f}", base / f) for f in ("cas.json", "deck-a.wav", "deck-b.wav")]
        files += [(f, out / f) for f in ("master.wav", "headphones.wav", "report.json")]
        files += [(name, ROOT / name) for name in shared_files()]
        stamp = datetime.fromtimestamp(EPOCH, timezone.utc).timetuple()[:6]
        with ZipFile(archive, "x") as bundle:
            for name, path in files:
                entry = ZipInfo(name, stamp)
                entry.external_attr = 0o100644 << 16
                bundle.writestr(entry, path.read_bytes(), compress_type=ZIP_DEFLATED)
        with archive.open("rb") as package:
            os.fsync(package.fileno())
        digest = sha256(archive.read_bytes()).hexdigest()
        try:
            os.link(archive, target)
        except FileExistsError:
            if target.is_symlink() or not target.is_file() or sha256(target.read_bytes()).hexdigest() != digest:
                raise
        print(f"{digest}  {target.name}")


if __name__ == "__main__":
    main()

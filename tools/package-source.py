#!/usr/bin/env python3
"""Build a deterministic archive of the standalone Rust workspace only."""
import argparse
import gzip
import hashlib
import os
from pathlib import Path
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "1798585200"))
sys.path.insert(0, str(ROOT / "packaging"))
from artifacts import DIST, parse_options
from sources import sources


def main():
    options = parse_options(argparse.ArgumentParser(description=__doc__))
    folder = options.base
    DIST.mkdir(exist_ok=True)
    target = options.sources
    with tempfile.NamedTemporaryFile(dir=DIST) as stage:
        with gzip.GzipFile(filename="", fileobj=stage, mode="wb", mtime=EPOCH, compresslevel=6) as archive:
            with tarfile.open(fileobj=archive, mode="w|", format=tarfile.PAX_FORMAT) as tar:
                for path in sources():
                    if not path.is_file() or path.resolve() != path:
                        raise ValueError(f"Fichier manquant ou lien ({path.name})")
                    if path.suffix not in (".png", ".gz") and os.fsencode(ROOT) in path.read_bytes():
                        raise ValueError(f"Chemin de développement dans {path.name}")
                    info = tar.gettarinfo(str(path), arcname=f"{folder}/{path.relative_to(ROOT)}")
                    info.mtime = EPOCH
                    info.uid = info.gid = 0
                    info.uname = info.gname = "root"
                    info.mode = 0o755 if os.access(path, os.X_OK) else 0o644
                    with path.open("rb") as source:
                        tar.addfile(info, source)
        stage.flush()
        os.fchmod(stage.fileno(), 0o644)
        os.fsync(stage.fileno())
        stage.seek(0)
        digest = hashlib.file_digest(stage, "sha256").hexdigest()
        try:
            os.link(stage.name, target)
        except FileExistsError:
            if target.is_symlink() or not target.is_file():
                raise
            with target.open("rb") as previous:
                if hashlib.file_digest(previous, "sha256").hexdigest() != digest:
                    raise
    print(f"{digest}  {target.name}")


if __name__ == "__main__":
    main()

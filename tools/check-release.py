#!/usr/bin/env python3
"""Check all three artifacts. Only the measured build can seal the release."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "packaging"))
from artifacts import DIST, VERSION, parse_options
from documents import GUIDES, INTEGRATION, shared_files
from sources import sources as source_files


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(ok, message):
    if not ok:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--local-build", action="store_true",
                        help="Contrôler une recompilation locale sans produire de manifeste de référence.")
    args = parse_options(parser)
    if args.revision and not args.local_build:
        parser.error("Les révisions locales se vérifient avec --local-build")
    package, sources, diag = args.package, args.sources, args.diagnostics
    artifacts = (package, sources, diag)
    for path in artifacts:
        require(path.is_file() and not path.is_symlink(), f"Fichier manquant ou lié · {path.name}")
    initial = [digest(p) for p in artifacts]
    proof = json.loads((ROOT / "docs" / INTEGRATION).read_bytes())
    require(proof["version"] == VERSION, "Rapport d’une autre version")
    for name, expected in proof["timingFilesSha256"].items():
        require("proofs/" + name in GUIDES and digest(ROOT / "docs/proofs" / name) == expected,
                f"Mesure différente ou absente · {name}")
    require(subprocess.check_output(["dpkg-deb", "-f", package, "Version"], text=True).strip() == args.deb_version,
            "Version Debian inattendue")
    with tempfile.TemporaryDirectory() as work, zipfile.ZipFile(diag) as archive:
        subprocess.run(["dpkg-deb", "-x", package, work], check=True)
        executable = Path(work) / "usr/bin/genvirtual-dj"
        built = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "release/genvirtual-dj"
        require(digest(executable) == digest(built), "Binaire différent de la compilation locale")
        if not args.local_build:
            require(digest(executable) == proof["desktopBinarySha256"], "Binaire différent du rapport")
        require((ROOT / "LICENSE").read_bytes() in executable.read_bytes(),
                "La licence manque dans le programme")
        require(archive.testzip() is None, "Archive de diagnostic endommagée")
        for file, expected in proof["render"]["sha256"].items():
            require(hashlib.sha256(archive.read(file)).hexdigest() == expected, f"Rendu différent · {file}")
        docs = Path(work) / "usr/share/doc/genvirtual-dj"
        require((docs / "copyright").read_bytes() == (ROOT / "docs/LICENCES.md").read_bytes(),
                "Notice de distribution différente")
        for name in shared_files():
            require((docs / name).read_bytes() == archive.read(name) == (ROOT / name).read_bytes(),
                    f"Fichier différent entre le paquet et le diagnostic · {name}")
    # Compare every source with the working copy, including the test fixture.
    with tarfile.open(sources, "r:gz") as archive:
        expected = {p.relative_to(ROOT) for p in source_files()}
        paths = set()
        for entry in archive:
            relative = Path(entry.name).relative_to(args.base)
            require(entry.isfile() and relative in expected and relative not in paths,
                    f"Entrée source invalide · {relative}")
            require(bool(entry.mode & 0o111) == os.access(ROOT / relative, os.X_OK),
                    f"Droit d’exécution incorrect · {relative}")
            paths.add(relative)
            with archive.extractfile(entry) as stream:
                require(hashlib.file_digest(stream, "sha256").hexdigest() == digest(ROOT / relative),
                        f"Source obsolète · {relative}")
        require(paths == expected, "Archive source incomplète")
    require(initial == [digest(p) for p in artifacts], "Un fichier a changé pendant le contrôle")
    if args.local_build:
        print("Recompilation locale cohérente. Aucun manifeste de référence créé.")
        return
    manifest = DIST / f"SHA256SUMS-{VERSION}"
    content = "".join(f"{h}  {p.name}\n" for p, h in zip(artifacts, initial)).encode()
    with tempfile.NamedTemporaryFile(dir=DIST) as temp:
        temp.write(content)
        temp.flush()
        os.fchmod(temp.fileno(), 0o644)
        os.fsync(temp.fileno())
        try:
            os.link(temp.name, manifest)
        except FileExistsError:
            require(not manifest.is_symlink() and manifest.is_file() and manifest.read_bytes() == content,
                    "Un manifeste différent existe déjà")
    subprocess.run(["sha256sum", "--check", manifest.name], cwd=DIST, check=True)


if __name__ == "__main__":
    main()

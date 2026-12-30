"""Stage a local Debian package without installing or publishing anything."""

import argparse
import hashlib
import io
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
from datetime import datetime
from zoneinfo import ZoneInfo
from pathlib import Path

from artifacts import APP, DIST, PACKAGE, ROOT, VERSION, parse_options
from documents import shared_files
from notices import collect

PACKAGING = ROOT / "packaging"
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "1798585200"))
# AppStream uses the calendar date at the project's release location.
DATE = datetime.fromtimestamp(EPOCH, ZoneInfo("Europe/Paris")).date().isoformat()
PROGRAM = Path("usr/bin") / PACKAGE
DESKTOP = Path(f"usr/share/applications/{APP}.desktop")
EXTRA = [
    "ffmpeg (>= 7:8.0)", "libasound2t64", "pipewire-jack", "pipewire-bin", "librubberband3 (>= 4)",
    "qt6-qpa-plugins", "qt6-svg-plugins", "qt6-wayland",
    "qml6-module-qtcore", "qml6-module-qtqml", "qml6-module-qtqml-models",
    "qml6-module-qtqml-workerscript", "qml6-module-qtquick",
    "qml6-module-qtquick-controls", "qml6-module-qtquick-dialogs",
    "qml6-module-qtquick-layouts", "qml6-module-qtquick-templates",
    "qml6-module-qtquick-window", "qml6-module-qtquick-shapes",
]


def install(source, target, mode=0o644):
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)
    target.chmod(mode)


def assets(stage):
    install(PACKAGING / DESKTOP.name, stage / DESKTOP)
    icon = f"{APP}.svg"
    install(ROOT / "resources" / icon, stage / "usr/share/icons/hicolor/scalable/apps" / icon)
    metadata = stage / f"usr/share/metainfo/{APP}.metainfo.xml"
    metadata.parent.mkdir(parents=True)
    metadata.write_text((PACKAGING / f"{metadata.name}.in").read_text()
                        .replace("@VERSION@", VERSION).replace("@DATE@", DATE))
    docs = stage / "usr/share/doc" / PACKAGE
    install(ROOT / "docs/LICENCES.md", docs / "copyright")
    for name in shared_files():
        install(ROOT / name, docs / name)
    collect(docs)
    subprocess.run(["desktop-file-validate", stage / DESKTOP], check=True)
    subprocess.run(["appstreamcli", "validate-tree", "--no-net", stage], check=True)


def binary(stage):
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    built = target / "release" / PACKAGE
    if not built.is_file():
        raise ValueError("Construire le binaire avec cargo build --locked --release --features desktop")
    # Inspect the exact bytes that will be shipped, even if a concurrent build
    # replaces the output in the Cargo target directory.
    executable = stage / PROGRAM
    install(built, executable, mode=0o755)
    data = executable.read_bytes()
    if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\x3e\x00":
        raise ValueError("Un exécutable ELF amd64 est requis")
    files = [p.name for p in (ROOT / "ui").glob("*.qml")]
    files.extend([f"{APP}.svg", "genvirtual-dj.svg", "genvirtual-dj-symbol.svg"])
    for name in files:
        if name.encode("utf-16-be") not in data:
            raise ValueError(f"Ressource Qt absente du binaire, reconstruire avec desktop ({name})")
    paths = [ROOT, Path.home(), Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]
    if any(os.fsencode(p.resolve()) + b"/" in data for p in paths):
        raise ValueError("Chemin de développement dans le binaire. Activer les remappages Rust et C++.")
    env = os.environ.copy()
    for variable in ("LD_LIBRARY_PATH", "LD_PRELOAD"):
        env.pop(variable, None)
    linking = subprocess.check_output(["readelf", "-d", executable], text=True, env=env)
    if "libQt6Quick.so.6" not in linking or re.search(r"\((?:RUNPATH|RPATH)\)", linking):
        raise ValueError("Vérifier le lien dynamique Qt Quick et les chemins de recherche")
    actual = subprocess.check_output([executable.resolve(), "--version"], env=env, text=True).strip()
    if actual != f"GenVirtual DJ {VERSION}":
        raise ValueError("Le binaire et le manifeste Cargo ont des versions différentes")
    (stage / "DEBIAN").mkdir()
    # Let the installed Debian symbol tables resolve the real ELF dependencies.
    # The extra list covers QML imports, Qt plugins, dlopen and subprocesses.
    (stage.parent / "control").write_text(
        f"Source: {PACKAGE}\n\nPackage: {PACKAGE}\nArchitecture: amd64\n"
    )
    deps = subprocess.check_output(
        ["dpkg-shlibdeps", "-O", f"-edebian/{PACKAGE}/{PROGRAM}"],
        cwd=stage.parent.parent, env=env, text=True,
    )
    native = next(s.split("=", 1)[1] for s in deps.splitlines() if s.startswith("shlibs:Depends="))
    return ", ".join(sorted(set(native.split(", ") + EXTRA)))


def metadata(stage, dependencies, version):
    control = stage / "DEBIAN"
    control.mkdir(exist_ok=True)
    size = 0
    checksums = []
    for path in sorted((stage / "usr").rglob("*")):
        if path.is_file():
            size += (path.stat().st_size + 1023) // 1024
            checksum = hashlib.md5(path.read_bytes(), usedforsecurity=False).hexdigest()
            checksums.append(f"{checksum}  {path.relative_to(stage)}\n")
        else:
            size += 1
    (control / "md5sums").write_text("".join(checksums))
    (control / "control").write_text((PACKAGING / "control.in").read_text()
                                     .replace("@VERSION@", version).replace("@SIZE@", str(size))
                                     .replace("@DEPENDS@", dependencies).rstrip() + "\n")


def verify_permissions(stage):
    for path in [stage, *stage.rglob("*")]:
        mode = 0o755 if path.is_dir() or path == stage / PROGRAM else 0o644
        if path.is_symlink() or stat.S_IMODE(path.stat().st_mode) != mode:
            raise ValueError(f"Droits ou type incorrects pour {path.relative_to(stage)}")
        os.utime(path, (EPOCH, EPOCH))


def archive(stage, package):
    directory = package.parent
    filename = package.name
    output = stage.parent.parent / filename
    subprocess.run(["dpkg-deb", "--root-owner-group", "--threads-max=1", "-Zxz", "-z6",
                    "--build", stage, output], check=True)
    content = subprocess.check_output(["dpkg-deb", "--fsys-tarfile", output])
    with tarfile.open(fileobj=io.BytesIO(content)) as tree:
        for item in tree:
            if item.uid or item.gid or not (item.isfile() or item.isdir()):
                raise ValueError(f"Propriétaire ou type incorrect dans le paquet ({item.name})")
    checksum = hashlib.sha256(output.read_bytes()).hexdigest()
    digest = output.with_suffix(".deb.sha256")
    digest.write_text(f"{checksum}  {filename}\n")
    # Hard links publish complete files on the same volume with exclusive
    # creation. An identical rebuild is a no-op, different bytes are refused.
    for source in (output, digest):
        destination = directory / source.name
        if destination.exists() and (destination.is_symlink() or
                                     destination.read_bytes() != source.read_bytes()):
            raise FileExistsError(f"Sortie différente déjà présente ({source.name})")
    for source in (output, digest):
        destination = directory / source.name
        if not destination.exists():
            os.link(source, destination)
    subprocess.run(["sha256sum", "--check", digest.name], check=True, cwd=directory)


def main():
    parser = argparse.ArgumentParser(description="Assembler le paquet Ubuntu amd64 local.")
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--check", action="store_true", help="Valider ressources et notices sans binaire.")
    action.add_argument("--build", action="store_true", help="Compiler puis créer le paquet sans l’installer.")
    options = parse_options(parser)
    if options.build:
        subprocess.run([ROOT / "tools/build-release.sh"], cwd=ROOT, check=True)
    if not options.check:
        DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".gv-deb-", dir=None if options.check else DIST) as tmp:
        stage = Path(tmp) / "debian" / PACKAGE
        assets(stage)
        if not options.check:
            metadata(stage, binary(stage), options.deb_version)
        verify_permissions(stage)
        if not options.check:
            archive(stage, options.package)
            print(f"Paquet prêt. Depuis la racine du dépôt, lancez sudo apt install ./{options.package.relative_to(ROOT)}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Échec du conditionnement · {error}")

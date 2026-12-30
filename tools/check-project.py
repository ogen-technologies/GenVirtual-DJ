#!/usr/bin/env python3
"""Check the local source distribution before committing. No network or Cargo."""
import gzip
import hashlib
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "packaging"))
from documents import shared_files
from sources import sources

GPL3_SHA256 = "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"
SENSITIVE = re.compile(
    rb"/(?:home|Users)/[\w.-]+/|-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|"
    rb"(?:gh[pousr]_|github_pat_)[a-zA-Z0-9_]{30,}"
)


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def check_metadata():
    require(hashlib.sha256((ROOT / "LICENSE").read_bytes()).hexdigest() == GPL3_SHA256,
            "Texte de la GNU GPL v3 absent ou modifié")
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
    project = cargo["workspace"]["package"]
    info = ET.parse(next((ROOT / "packaging").glob("*.metainfo.xml.in")))
    require(project["license"] == info.findtext("project_license") == "GPL-3.0-or-later",
            "Discordance de licence Cargo et AppStream")
    require(info.findtext("metadata_license") == "CC0-1.0", "Licence des métadonnées incorrecte")
    require(project["repository"] == info.findtext("url[@type='homepage']"), "URL du projet différente")
    for folder in [".", *cargo["workspace"]["members"]]:
        package = tomllib.loads((ROOT / folder / "Cargo.toml").read_text())["package"]
        for field in ("version", "license", "repository"):
            require(package[field] == {"workspace": True}, f"{folder} · vérifier le champ {field}")
    for path in (ROOT / "README.md", ROOT / "docs/LICENCES.md"):
        text = path.read_text()
        require(project["version"] in text and project["license"] in text,
                f"{path.name} · licence ou version à mettre à jour")


def check_tree():
    files = set(sources())
    if (ROOT / ".git").exists():
        raw = subprocess.check_output(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=ROOT
        )
        git = {ROOT / name.decode() for name in raw.split(b"\0") if name}
        require(git == files, "Écart entre Git et l’archive source · " +
                ", ".join(sorted(str(p.relative_to(ROOT)) for p in git ^ files)[:10]))
    guides = {ROOT / name for name in shared_files()}
    require(guides <= files, "Guides manquants")
    for path in sorted(files):
        name = path.relative_to(ROOT)
        require(path.is_file() and path.resolve() == path, f"Fichier absent ou lié · {name}")
        # A guard for accidental local paths and credentials, not a substitute
        # for reviewing screenshots, file names and the actual staged diff.
        if path.suffix == ".png":
            continue
        if path.suffix == ".gz":
            with gzip.open(path) as stream:
                data = stream.read(16 * 1024 * 1024 + 1)
            require(len(data) <= 16 * 1024 * 1024, f"Rapport compressé à revoir · {name}")
        else:
            data = path.read_bytes()
        require(not SENSITIVE.search(data), f"Contenu potentiellement privé · {name}")
        if path.suffix == ".md":
            text = data.decode()
            links = re.findall(r"\]\(([^)]+)\)", text)
            links.extend(re.findall(r'(?:src|srcset)="([^"]+)"', text))
            for link in links:
                if link.startswith(("https://", "#")):
                    continue
                target = (path.parent / link.split("#", 1)[0]).resolve()
                require(target in files, f"Lien hors archive ou manquant dans {name} · {link}")
                if path in guides:
                    require(target in guides, f"Lien absent des guides distribués · {name} · {link}")
    print(f"{len(files)} fichiers source vérifiés avec licences et liens locaux.")


if __name__ == "__main__":
    try:
        check_metadata()
        check_tree()
    except (OSError, ValueError, KeyError, ET.ParseError, subprocess.CalledProcessError) as error:
        sys.exit(f"Contrôle du dépôt impossible · {error}")

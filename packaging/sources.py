"""Allowlist for an independent source checkout, also usable without Git."""
from pathlib import Path

from documents import GUIDES, ROOT_GUIDES

ROOT = Path(__file__).resolve().parents[1]
DIRECTORIES = {
    ".github": {".md", ".yml"},
    "core": {".rs", ".toml"}, "media": {".rs", ".toml"}, "src": {".rs", ".h"},
    "ui": {".qml"}, "resources": {".svg"}, "tests": {".rs", ".c"},
    "tools": {".py", ".sh"}, "packaging": {".in", ".desktop", ".py"},
    "docs": {".md", ".png"},
}


# Only measurements reviewed for publication belong in the repository.
# A local JSON under docs/ must never be picked up automatically.
HISTORICAL_REPORTS = (
    "callback-02.json.gz", "cas-rc.json", "diagnostic.json", "endurance-02.json",
    "engine.json.gz", "feedback-02.json.gz", "feedback.json.gz", "hour-02.json.gz",
    "hour-rc.json.gz", "hour.json.gz", "media-02.json", "media.json",
    "paired-hour-02.json.gz", "windows-02.json.gz", "windows.json.gz",
)


def sources():
    for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".gitignore", ".gitattributes",
                 "build.rs", *ROOT_GUIDES):
        yield ROOT / name
    reports = {"proofs/" + f for f in HISTORICAL_REPORTS}
    reports.update(f for f in GUIDES if f.startswith("proofs/"))
    for name in sorted(reports):
        yield ROOT / "docs" / name
    for folder, extensions in DIRECTORIES.items():
        base = ROOT / folder
        if base.is_symlink() or not base.is_dir():
            raise ValueError(f"Dossier de sources incorrect ({folder})")
        for path in sorted(base.rglob("*")):
            parts = path.relative_to(base).parts
            if any(p.startswith(".") or p in {"target", "dist", "__pycache__"} for p in parts):
                continue
            if path.is_symlink():
                raise ValueError(f"Lien interdit dans les sources ({path.name})")
            if path.is_file() and any(path.name.endswith(ext) for ext in extensions):
                yield path

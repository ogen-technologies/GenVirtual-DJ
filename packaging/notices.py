"""List the locked Linux desktop graph and collect local attribution files."""

import gzip
import json
import re
import subprocess
from pathlib import Path

TARGET = "x86_64-unknown-linux-gnu"
LOCKED = ["--offline", "--locked", "--features", "desktop"]


def graph(edges):
    lines = subprocess.check_output(
        ["cargo", "tree", *LOCKED, "-p", "genvirtual-dj", "--target", TARGET,
         "--edges", edges, "--prefix", "none", "--format", "{p}", "--no-dedupe"],
        text=True,
    )
    return {(line.split()[0], line.split()[1].removeprefix("v")) for line in lines.splitlines()}


def texts(root, package):
    files = []
    for path in sorted(root.iterdir()):
        if path.name.lower().startswith(("license", "copying", "copyright", "notice")):
            files.extend(sorted(path.iterdir()) if path.is_dir() else [path])
    for path in files:
        if path.is_file():
            yield str(path.relative_to(root)), path.read_text(encoding="utf-8")
    if not files:
        # Some archives declare Apache-2.0 but ship only per-file SPDX headers.
        if "Apache-2.0" not in package["license"]:
            raise ValueError(f"Notice introuvable pour {package['name']}")
        holders = set()
        for path in root.rglob("*"):
            if path.suffix in (".rs", ".h", ".cpp", ".md"):
                for line in path.read_text(encoding="utf-8").splitlines()[:20]:
                    if "SPDX-FileCopyrightText:" in line:
                        holders.add(line.split("SPDX-FileCopyrightText:", 1)[1].strip())
        if holders:
            yield "SPDX-FileCopyrightText", "\n".join(sorted(holders))
        yield "Apache-2.0", Path("/usr/share/common-licenses/Apache-2.0").read_text()
    if package["name"] == "libsqlite3-sys":
        with (root / "sqlite3/sqlite3.c").open(encoding="utf-8") as amalgamation:
            header = amalgamation.read(8192)
        version = re.search(r"version ([0-9.]+)\.", header)[1]
        start = header.index("** The author disclaims")
        yield f"SQLite {version}", header[start:header.index("*****", start)]


def collect(directory):
    resolved = json.loads(subprocess.check_output(
        ["cargo", "metadata", *LOCKED, "--format-version", "1", "--filter-platform", TARGET]
    ))
    packages = {(p["name"], p["version"]): p for p in resolved["packages"]}
    selected = graph("normal,build")
    normal = graph("normal,no-proc-macro")
    rows = ["package\tversion\tphase\tlicence déclarée"]
    notices = []
    for key in sorted(selected):
        package = packages[key]
        if package["source"] is None:
            continue
        name, version = key
        license_id = package["license"]
        if not license_id:
            raise ValueError(f"Licence à vérifier pour {name}")
        role = "normal" if key in normal else "build"
        rows.append(f"{name}\t{version}\t{role}\t{license_id}")
        root = Path(package["manifest_path"]).parent
        for label, body in texts(root, package):
            notices.append(f"===== {name} {version} · {label} =====\n{body}\n")
    (directory / "cargo-licences.tsv").write_text("\n".join(rows) + "\n")
    (directory / "notices.txt.gz").write_bytes(
        gzip.compress("\n".join(notices).encode("utf-8"), mtime=0)
    )
    sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    rust = sysroot / "share/doc/rust/COPYRIGHT-library.html"
    if rust.is_file():
        (directory / "rust-library.html.gz").write_bytes(gzip.compress(rust.read_bytes(), mtime=0))
    else:
        raise ValueError("Notice de la bibliothèque standard Rust absente de la chaîne de compilation")
    print(f"{len(rows) - 1} dépendances Cargo documentées hors ligne.")

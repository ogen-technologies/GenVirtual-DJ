"""Names shared by the Ubuntu package, matching archives and their checks."""
import re
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
PACKAGE = "genvirtual-dj"
APP = "io.github.ogen_technologies.genvirtualdj"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]


def parse_options(parser):
    parser.add_argument("--revision", type=int, help="Révision locale positive du paquet et des archives.")
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-(?:alpha|rc)\.[0-9]+)?", VERSION):
        parser.error("Version de livraison invalide")
    if args.revision is not None and args.revision < 1:
        parser.error("Révision positive attendue")
    suffix = f"-{args.revision}" if args.revision else ""
    args.base = f"{PACKAGE}-{VERSION}{suffix}"
    args.deb_version = VERSION.replace("-", "~", 1) + suffix
    args.package = DIST / f"{PACKAGE}_{args.deb_version}_amd64.deb"
    args.sources = DIST / f"{args.base}-source.tar.gz"
    args.diagnostics = DIST / f"{args.base}-diagnostic.zip"
    return args

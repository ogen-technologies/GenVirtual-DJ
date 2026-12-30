#!/usr/bin/python3
"""Exercise a locally built .deb in a private desktop profile without installing it."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "packaging"))
from artifacts import APP, PACKAGE, VERSION, parse_options


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check_desktop(directory):
    # GIO caches the XDG directories on first access, before loading a file.
    # Let GTK use the system hicolor index, but require our extracted SVG.
    share = directory / "usr/share"
    executable = directory / "usr/bin" / PACKAGE
    os.environ.clear()
    os.environ.update(
        HOME=str(directory), XDG_DATA_HOME=str(share), XDG_DATA_DIRS="/usr/share",
        XDG_CONFIG_HOME=str(directory / "config"), XDG_CACHE_HOME=str(directory / "cache"),
        XDG_RUNTIME_DIR=str(directory.parent), PATH=f"{executable.parent}:/usr/bin:/bin",
        LANG="C.UTF-8", XDG_CURRENT_DESKTOP="GNOME", QT_QPA_PLATFORM="offscreen",
        QT_QUICK_BACKEND="software",
    )
    import cairo
    import gi
    gi.require_version("GioUnix", "2.0")
    gi.require_version("Gtk", "3.0")
    gi.require_version("Rsvg", "2.0")
    from gi.repository import GioUnix, GLib, Gtk, Rsvg

    info = ET.parse(share / f"metainfo/{APP}.metainfo.xml")
    desktop = f"{APP}.desktop"
    require(info.findtext("id") == APP and
            info.findtext("launchable[@type='desktop-id']") == desktop, "Identifiant AppStream incohérent")
    app = GioUnix.DesktopAppInfo.new(desktop)
    require(app and app.should_show() and Path(app.get_filename()) == share / "applications" / desktop,
            "Lanceur absent ou invisible dans le menu GNOME")
    require(app.get_startup_wm_class() == APP and app.get_string("Icon") == APP,
            "Le dock, le lanceur et l’icône doivent partager le même identifiant")
    require(app.get_commandline() == PACKAGE and shutil.which(app.get_executable()) == str(executable),
            "Le lanceur doit ouvrir le binaire du paquet")
    actions = {"Demo": "--demo", "Diagnostic": "--diagnostic"}
    require(set(app.list_actions()) == actions.keys(), "Actions du lanceur incomplètes")
    entry = GLib.KeyFile.new()
    entry.load_from_file(app.get_filename(), GLib.KeyFileFlags.NONE)
    theme = Gtk.IconTheme.new()
    theme.set_custom_theme("hicolor")
    svg = share / f"icons/hicolor/scalable/apps/{APP}.svg"
    handle = Rsvg.Handle.new_from_file(str(svg))
    for size in (32, 64, 128):
        icon = theme.lookup_by_gicon(app.get_icon(), size, Gtk.IconLookupFlags.FORCE_SIZE)
        require(icon and Path(icon.get_filename()) == svg, f"Icône du paquet non résolue à {size} pixels")
        # Render the project SVG directly with librsvg, also on headless CI.
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
        viewport = Rsvg.Rectangle()
        viewport.width = viewport.height = size
        handle.render_document(cairo.Context(surface), viewport)
        require(any(surface.get_data()), f"Icône vide à {size} pixels")
    version = subprocess.check_output([PACKAGE, "--version"], text=True).strip()
    require(version == f"{app.get_name()} {VERSION}", "Nom ou version différent dans le lanceur")
    help_text = subprocess.check_output([PACKAGE, "--help"], text=True)
    for action, flag in actions.items():
        command = entry.get_string(f"Desktop Action {action}", "Exec")
        require(app.get_action_name(action) and flag in help_text and command == f"{PACKAGE} {flag}",
                f"Action invalide · {action}")
    capture = directory / "console.png"
    subprocess.run([PACKAGE, "--snapshot", capture, "1366", "768"], check=True, timeout=30)
    require(capture.stat().st_size > 0, "Rendu Qt absent")
    print(f"{version} · lanceur GNOME, deux actions, icône 32/64/128 px et démarrage Qt hors écran vérifiés.")


def main():
    args = parse_options(argparse.ArgumentParser(description=__doc__))
    with tempfile.TemporaryDirectory(prefix="gv-ubuntu-") as work:
        directory = Path(work) / "installed"
        subprocess.run(["dpkg-deb", "--extract", args.package, directory], check=True)
        check_desktop(directory)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, ImportError, ET.ParseError, subprocess.CalledProcessError) as error:
        sys.exit(f"Contrôle Ubuntu impossible · {error}")

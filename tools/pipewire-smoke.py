#!/usr/bin/env python3
"""Vérifie PipeWire-JACK sur deux puits audio privés, sans gestionnaire de session.

Depuis app/, avec la console déjà compilée :
    python3 tools/pipewire-smoke.py [--binary target/release/genvirtual-dj] [--inspect-only]
"""
import argparse
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time


APP = Path(__file__).resolve().parents[1]
JACK = Path("/usr/lib/x86_64-linux-gnu/pipewire-0.3/jack")
TEST = "control::audio::tests::isolated_pipewire"
SINKS = {"gvdj_komplete": "GVDJ Test Komplete", "gvdj_logitech_pro_x": "GVDJ Test Logitech PRO X"}


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def configure(root, remote):
    # Configurations privées aussi pour pw-dump et libjack. Pas de modules
    # ALSA, Pulse, portail, RTKit ou détection de matériel, ni de context.exec.
    modules = ["protocol-native", "metadata", "client-node"]
    libraries = {"support.*": "support/libspa-support",
                 "audio.convert.*": "audioconvert/libspa-audioconvert",
                 "audio.adapt": "audioconvert/libspa-audioconvert"}

    def write(name, properties, loaded, sections):
        config = {
            "context.properties": {"support.dbus": False, **properties},
            "context.spa-libs": libraries,
            "context.modules": [{"name": "libpipewire-module-" + m} for m in loaded],
            **sections,
        }
        (root / name).write_text(json.dumps(config), encoding="utf-8")

    objects = [
        {"factory": "metadata", "args": {"metadata.name": "default", "metadata.values": [
            {"id": 0, "key": "default.audio.sink", "type": "Spa:String:JSON",
             "value": {"name": "gvdj_komplete"}}
        ]}},
        {"factory": "spa-node-factory", "args": {
            "factory.name": "support.node.driver", "node.name": "Dummy-Driver",
            "node.group": "pipewire.dummy", "priority.driver": 20000,
        }},
    ]
    for name, label in SINKS.items():
        objects.append({"factory": "adapter", "args": {
            "factory.name": "support.null-audio-sink", "media.class": "Audio/Sink",
            "node.name": name, "node.description": label, "node.nick": label,
            # Ces attributs propagent les drapeaux JACK des ports, sans périphérique.
            "node.virtual": False, "node.physical": True, "node.terminal": True,
            "audio.position": "FL,FR", "audio.channels": 2,
            "adapter.auto-port-config": {"mode": "dsp", "monitor": False, "position": "preserve"},
        }})
    write("gvdj.conf", {
        "core.daemon": True, "core.name": remote, "default.clock.rate": 48000,
        "default.clock.quantum": 128, "default.clock.min-quantum": 128,
        "default.clock.max-quantum": 128,
    }, modules + ["spa-node-factory", "access", "adapter", "link-factory"], {"context.objects": objects})
    write("client.conf", {"remote.name": remote}, modules, {})
    write("jack.conf", {"remote.name": remote}, modules, {"jack.properties": {
        "jack.default-as-system": False, "jack.show-monitor": False,
    }})


def environment(root, remote):
    # Une liste positive exclut descripteurs de session, mocks, préchargements
    # et surcharges JACK/PipeWire hérités. Le répertoire est privé (mode 0700).
    return dict(PATH="/usr/bin:/bin", LANG="C.UTF-8", HOME=root, TMPDIR=root,
                XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root, XDG_CACHE_HOME=root,
                XDG_DATA_HOME=root, XDG_STATE_HOME=root, PIPEWIRE_CONFIG_DIR=root,
                PIPEWIRE_RUNTIME_DIR=root, PIPEWIRE_REMOTE=remote,
                JACK_DEFAULT_SERVER=remote, JACK_NO_START_SERVER="1")


def build_environment(env):
    keep = ("PATH", "CARGO_HOME", "CARGO_BUILD_JOBS", "CARGO_TARGET_DIR",
            "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "RUSTFLAGS", "QTROOT", "QMAKE",
            "LIBCLANG_PATH", "PKG_CONFIG_PATH")
    build = dict(env, CARGO_NET_OFFLINE="true", CARGO_TERM_COLOR="never",
                 RUSTUP_AUTO_INSTALL="0", RUSTUP_NO_UPDATE_CHECK="1",
                 CARGO_HOME=Path.home() / ".cargo", RUSTUP_HOME=Path.home() / ".rustup")
    build.update({k: os.environ[k] for k in keep if k in os.environ})
    return build


def wait_for_server(process, path):
    deadline = time.monotonic() + 5
    while process.poll() is None and time.monotonic() < deadline:
        try:
            with socket.socket(socket.AF_UNIX) as probe:
                probe.settimeout(1)
                probe.connect(str(path))
                pid, uid, _ = struct.unpack("3i", probe.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
                require((pid, uid) == (process.pid, os.geteuid()), "Le socket ne correspond pas au serveur privé")
                return
        except (FileNotFoundError, ConnectionRefusedError):
            time.sleep(0.025)
    raise RuntimeError("Le serveur PipeWire privé ne répond pas")


def graph_ids(graph):
    def objects(kind):
        return [v for v in graph if v["type"] == "PipeWire:Interface:" + kind]

    require(not objects("Device") and not objects("Link"), "Périphérique ou connexion inattendue")
    nodes = {v["info"]["props"]["node.name"]: v for v in objects("Node")}
    require(set(nodes) == set(SINKS) | {"Dummy-Driver"} and len(objects("Node")) == 3,
            "Nœuds étrangers ou manquants dans le graphe privé")
    ports = [p["info"]["props"] for p in objects("Port")]
    require(len(ports) == len({int(p["object.serial"]) for p in ports}) == 4,
            "Quatre ports privés distincts attendus")
    ids = {}
    for name, label in SINKS.items():
        node = nodes[name]
        props = node["info"]["props"]
        require(props["media.class"] == "Audio/Sink" and props["node.description"] == label,
                f"Sortie inattendue pour {name}")
        pair = {p["audio.channel"]: p["object.serial"] for p in ports
                if int(p["node.id"]) == int(node["id"]) and p.get("port.physical") in (True, "true")
                and p["port.direction"] == "in" and p.get("port.monitor") not in (True, "true")}
        require(set(pair) == {"FL", "FR"}, f"Paire FL/FR physique absente pour {name}")
        ids[label] = f"{props['object.serial']}.{pair['FL']}.{pair['FR']}"
    return ids


def verify(report, ids):
    expected = {"backend": "PipeWire-JACK", "armed": False, "suggested": "desktop",
                "rate": 48000, "quantum": 128, "physicalPorts": 4, "pairs": 2,
                "defaultId": ids[SINKS["gvdj_komplete"]]}
    for key, value in expected.items():
        require(report.get(key) == value, f"Diagnostic inattendu pour {key}")
    outputs = report["outputs"]
    require(len(outputs) == 2 and {d["label"]: d["id"] for d in outputs if not d["muted"]} == ids
            and sorted(report["readyForListening"]) == sorted(ids.values()),
            "Les destinations JACK ne correspondent pas aux ports du graphe privé")


def exercise(env, binary, inspect_only):
    def run(command, variables, timeout=10):
        try:
            return subprocess.check_output(command, cwd=APP, env=variables, timeout=timeout,
                                           stdin=subprocess.DEVNULL, text=True)
        except subprocess.CalledProcessError as error:
            print(error.output, file=sys.stderr)
            raise

    ids = graph_ids(json.loads(run(["/usr/bin/pw-dump", "-N"], env)))
    lib = os.environ.get("LD_LIBRARY_PATH", "")
    env["LD_LIBRARY_PATH"] = str(JACK) + (":" + lib if lib else "")
    result = run([binary, "--audio-info"], env)
    print(result, flush=True)
    verify(json.loads(result), ids)
    if not inspect_only:
        test = ["cargo", "test", "--locked", "-p", "genvirtual-dj", "--lib", TEST,
                "--", "--ignored", "--exact", "--nocapture"]
        output = run(test, dict(build_environment(env), GVDJ_PRIVATE_PIPEWIRE="1"), 600)
        print(output, flush=True)
        require("GVDJ_PIPEWIRE_VERIFIED=1" in output and "test result: ok. 1 passed" in output,
                "Le test Rust n’a pas confirmé le graphe privé")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    target = APP / os.environ.get("CARGO_TARGET_DIR", "target")
    parser.add_argument("--binary", type=Path, default=target / "debug/genvirtual-dj")
    parser.add_argument("--inspect-only", action="store_true", help="Diagnostic uniquement, sans test Rust")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="gvdj-pw-", dir="/tmp") as directory:
        root = Path(directory)
        with socket.socket(socket.AF_UNIX) as probe:
            try:
                probe.bind(str(root / "probe"))
            except OSError as error:
                raise RuntimeError(f"Socket AF_UNIX privé refusé, aucun serveur lancé ({error})") from error
        require((JACK / "libjack.so.0").is_file(), "PipeWire-JACK Ubuntu amd64 est requis")
        require(os.access(args.binary, os.X_OK), f"Binaire précompilé requis, chemin tenté {args.binary}")
        remote = "gvdj-test-" + root.name.removeprefix("gvdj-pw-")
        configure(root, remote)
        env = environment(root, remote)
        with subprocess.Popen(["/usr/bin/pipewire", "-c", "gvdj.conf"], cwd=root, env=env,
                              stdin=subprocess.DEVNULL) as process:
            try:
                wait_for_server(process, root / remote)
                exercise(env, args.binary.resolve(), args.inspect_only)
            finally:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()


if __name__ == "__main__":
    for stop in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(stop, lambda sig, frame: sys.exit(128 + sig))
    try:
        main()
    except (OSError, RuntimeError, subprocess.SubprocessError, ValueError, KeyError, TypeError) as error:
        sys.exit(f"Échec du test PipeWire privé · {error}")

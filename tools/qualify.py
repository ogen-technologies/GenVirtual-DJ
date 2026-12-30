#!/usr/bin/env python3
"""Measure a local build. Never starts JACK, requests hardware or overwrites results."""
import argparse
import gzip
import json
import math
import os
import re
from pathlib import Path
import subprocess
import tempfile
import time


def summarize(values):
    samples = sorted(values)
    def pct(q):
        return samples[math.ceil(q * len(samples)) - 1]
    return dict(count=len(values), median=pct(.5), p95=pct(.95), p99=pct(.99),
                p999=pct(.999), maximum=max(values))


def measure_callback():
    result = subprocess.run(["cargo", "test", "--release", "--locked", "-p", "genvirtual-dj",
                             "--lib", "jack::bench::callback_profiles", "--", "--ignored",
                             "--nocapture", "--test-threads=1"], stdout=subprocess.PIPE,
                            text=True, check=True)
    passes = [json.loads(v) for v in re.findall(r"CALLBACK (.+)", result.stdout)]
    if len(passes) != 40:
        raise RuntimeError("Huit profils et cinq passages attendus")
    aggregates = {}
    for rate in [44100, 48000]:
        for quantum in [64, 128, 256, 512]:
            rows = [r["callback"] for r in passes if (r["rate"], r["quantum"]) == (rate, quantum)]
            assert len(rows) == 5
            values = [v for r in rows for v in r["recentNs"]]
            assert len(values) == sum(r["blocks"] for r in rows)
            stats = summarize(values)
            stats.update(overBudget=sum(r["overBudget"] for r in rows),
                         p99Budget=round(stats["p99"] * rate / quantum / 1e7, 3),
                         p999Budget=round(stats["p999"] * rate / quantum / 1e7, 3))
            aggregates[f"{rate}/{quantum}"] = stats
    return {"runs": passes, "profilesNs": aggregates}


def measure_engine(program, seconds, runs):
    passes = []
    for _ in range(runs):
        data = subprocess.check_output([program, 'bench', str(seconds)])
        report = json.loads(data)
        assert len(report["rawNs"]) == report["blocks"]
        passes.append(report)
    samples = [v for report in passes for v in report["rawNs"]]
    return {"runs": passes, "aggregateNs": summarize(samples),
            "overBudget": sum(p["overBudget"] for p in passes)}


def measure_windows(program, runs):
    passes = []
    with tempfile.TemporaryDirectory() as test:
        env = dict(os.environ, XDG_DATA_HOME=test, XDG_CONFIG_HOME=test, XDG_CACHE_HOME=test,
                   QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   QML_DISABLE_DISK_CACHE="1", GVDJ_SNAPSHOT_STATS="1")
        for idx in range(runs):
            image = Path(test) / f"view-{idx}.png"
            rss = threads = 0
            before = time.monotonic_ns()
            with subprocess.Popen([program, "--snapshot", image, "1366", "768"], env=env,
                                  stderr=subprocess.PIPE, text=True) as proc:
                root = Path(f"/proc/{proc.pid}")
                while proc.poll() is None:
                    if time.monotonic_ns() - before > 12_000_000_000:
                        proc.kill()
                        raise RuntimeError("Délai de capture dépassé")
                    try:
                        status = dict(line.split(":", 1) for line in (root / "status").read_text().splitlines())
                        rss = max(rss, int(status.get("VmHWM", "0").split()[0]))
                        threads = max(threads, int(status.get("Threads", "0")))
                    except (FileNotFoundError, ProcessLookupError):
                        pass
                    time.sleep(.025)
                err = proc.stderr.read()
                if proc.returncode or "qrc:/" in err:
                    raise RuntimeError(err)
            assert image.read_bytes().startswith(b"\x89PNG")
            image.unlink()
            fds = dict(re.findall(r"SNAPSHOT_FDS (start|end) (\d+)", err))
            events = re.search(r"SNAPSHOT_FDS end \d+ (\d+)", err)
            passes.append(dict(peakKiB=rss, startFd=int(fds["start"]), endFd=int(fds["end"]),
                               endEventFd=int(events[1]), threads=threads,
                               lifetimeMs=(time.monotonic_ns()-before)//1_000_000))
    return {"cycles":passes,"stats":{k:summarize([d[k] for d in passes]) for k in passes[0]}}


def measure_feedback(program, runs):
    passes = []
    with tempfile.TemporaryDirectory() as test:
        env = dict(os.environ, XDG_DATA_HOME=test, XDG_CONFIG_HOME=test, XDG_CACHE_HOME=test,
                   QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   QML_DISABLE_DISK_CACHE="1")
        for idx in range(runs):
            for reference in ((True, False) if idx % 2 == 0 else (False, True)):
                env.pop("GVDJ_REFERENCE_UI", None)
                if reference:
                    env["GVDJ_REFERENCE_UI"] = "1"
                result = subprocess.run([program, "--ui-test"], env=env, timeout=30,
                                        capture_output=True, text=True)
                samples = [int(x) for x in re.findall(r"PFL_US (\d+)", result.stderr)]
                swaps = [int(x) for x in re.findall(r"SYNC_SWAP_US (\d+)", result.stderr)]
                delta = re.search(r"delta de A (\d+) trames", result.stderr)
                if result.returncode or len(samples) != 30 or len(swaps) != 30 or not delta or any(
                        end < swap for end, swap in zip(samples, swaps)):
                    raise RuntimeError(result.stderr)
                profile = "reference" if reference else "live"
                passes.append(dict(profile=profile, freezeFrames=int(delta[1]), rawUs=samples, syncSwapUs=swaps))
                print(idx, profile, summarize(samples), flush=True)
    stats = {profile:summarize([v for p in passes if profile == p["profile"] for v in p["rawUs"]])
             for profile in ("reference", "live")}
    return dict(runs=passes, statsUs=stats)


def measure_reloads():
    """Sample the same Linux process after each group of five WAV replacements."""
    build = subprocess.check_output(["cargo", "test", "--release", "--locked", "--lib",
                                    "-p", "genvirtual-dj", "--no-run", "--message-format=json"],
                                    text=True)
    binaries = [m["executable"] for m in map(json.loads, build.splitlines())
                if m.get("executable") and m["target"]["name"] == "genvirtual_dj"
                and m["profile"]["test"]]
    if len(binaries) != 1:
        raise RuntimeError("Exécutable du banc WAV introuvable")
    command = [binaries[0], "--exact", "control::tests::indexed_wav_to_first_master_sample",
               "--ignored", "--nocapture", "--test-threads=1"]
    passes = []
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as proc:
        root = Path(f"/proc/{proc.pid}")
        for line in proc.stdout:
            if "WAV_US " not in line:
                continue
            status = dict(line.split(":", 1) for line in (root / "status").read_text().splitlines())
            times = json.loads(line.split("WAV_US ", 1)[1])
            passes.append(dict(rawUs=times, rssKiB=int(status["VmRSS"].split()[0]),
                               threads=int(status["Threads"]), fds=len(list((root / "fd").iterdir()))))
        if proc.wait() or len(passes) != 6 or any(len(p["rawUs"]) != 5 for p in passes):
            raise RuntimeError("Trente chargements dans la même session sont attendus")
    return dict(runs=passes, warmUs=summarize([v for p in passes[1:] for v in p["rawUs"]]),
                resources=[{k:v for k,v in p.items() if k != "rawUs"} for p in passes])


def combined_run(program, env, folder):
    """Create short, distinct impulse files and check the finalized private master."""
    import wave
    from stage import HEADER, RATE, segment
    inputs = folder / "import"
    inputs.mkdir()
    for index in range(1, 13):
        with wave.open(str(inputs / f"{index:02}.wav"), "wb") as wav:
            wav.setparams((1, 2, RATE, 0, "NONE", ""))
            pulse = (index * 1000).to_bytes(2, "little") + bytes(2 * (RATE - 1))
            wav.writeframes(pulse * 5)
    result = subprocess.run([program, "--ui-stage"], env=dict(env, GVDJ_UI_LOAD_DIR=str(folder)),
                            timeout=35, capture_output=True, text=True)
    matches = re.findall(r"STRESS import=(\d+) keys=(\d+) overlap=(\d+) gestures=(\d+) direct=(\d+)", result.stderr)
    if result.returncode or len(matches) != 1:
        raise RuntimeError(result.stderr)
    imports, keys, overlap, gestures, direct = map(int, matches[0])
    frames = ((folder / "essai.wav").stat().st_size - HEADER) // 8
    if frames < 2 * RATE or frames % 128:
        raise RuntimeError("Durée ou frontière de la prise incorrecte")
    proof = segment(folder, 1, frames)
    excerpt = (folder / "extrait-01.wav").read_bytes()
    samples = memoryview(excerpt)[HEADER:].cast("f")
    if not all(map(math.isfinite, samples)) or max(map(abs, samples)) < 0.001:
        raise RuntimeError("Échantillons invalides ou silence dans la prise")
    return result, dict(withImport=imports, bothKeys=keys, overlap=overlap, gestures=gestures,
                        directFrames=direct, masterFrames=frames, masterSha256=proof["sha256"])


def measure_search(program, runs, stress=False):
    """Observe the actual result and PFL indicator while three readers play."""
    passes = []
    with tempfile.TemporaryDirectory() as test:
        screen = Path(test) / "monitor.json"
        screen.write_text(json.dumps({"screens": [dict(name="test", width=1366, height=768,
                                                       logicalDpi=96, logicalBaseDpi=96, dpr=1)]}))
        env = dict(os.environ, XDG_DATA_HOME=test, XDG_CONFIG_HOME=test, XDG_CACHE_HOME=test,
                   XDG_RUNTIME_DIR=test, QT_QPA_PLATFORM=f"offscreen:configfile={screen}",
                   QT_QUICK_BACKEND="software", QT_SCALE_FACTOR="1", QML_DISABLE_DISK_CACHE="1",
                   GVDJ_UI_50K="1", GVDJ_WAVE_RENDERER="canvas")
        for key in ("GVDJ_UI_PROOFS", "GVDJ_REFERENCE_UI"):
            env.pop(key, None)
        for idx in range(runs):
            order = ("reference", "list", "stage") if idx % 2 == 0 else ("stage", "list", "reference")
            for profile in (("stress",) if stress else order):
                env["GVDJ_UI_50K"] = profile
                load = {}
                if stress:
                    with tempfile.TemporaryDirectory(dir=test) as run:
                        result, load = combined_run(program, env, Path(run))
                else:
                    result = subprocess.run([program, "--ui-stage"], env=env, timeout=35,
                                            capture_output=True, text=True)
                samples = [dict(mode=mode, page=int(page), pfl=int(pfl))
                           for mode, page, pfl in re.findall(r"SEARCH_US (auto|submit) (\d+) (\d+)", result.stderr)]
                delay = re.search(r"SEARCH_DELAY_MS (\d+)", result.stderr)
                if (result.returncode or "qrc:/" in result.stderr or not delay or
                        int(delay[1]) != (80 if profile in ("stage", "stress") else 115) or
                        [s["mode"] for s in samples] != ["submit", "auto"] * 15):
                    raise RuntimeError(result.stderr)
                passes.append(dict(profile=profile, delayMs=int(delay[1]), rawUs=samples, **load))
                print(idx, profile, "auto", summarize([s["page"] for s in samples if s["mode"] == "auto"]), flush=True)
    stats = {}
    for profile in dict.fromkeys(run["profile"] for run in passes):
        group = [s for run in passes if run["profile"] == profile for s in run["rawUs"]]
        stats[profile] = {}
        for mode, key, limit in [("submit", "page", 100000), ("auto", "page", 200000), ("all", "pfl", 50000)]:
            values = [s[key] for s in group if mode == "all" or s["mode"] == mode]
            stats[profile][key if mode == "all" else mode] = dict(**summarize(values), over=sum(x > limit for x in values))
    return dict(runs=passes, statsUs=stats)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("test", choices=("engine", "windows", "feedback", "callback", "search", "stress", "reloads"))
    parser.add_argument("output", type=Path, help="Nouveau fichier JSON compressé avec gzip")
    parser.add_argument("--binary", type=Path, default=Path("target/release/genvirtual-dj"))
    parser.add_argument("--runs", type=int)
    parser.add_argument("--seconds", type=int, default=30)
    args = parser.parse_args()
    if args.runs is not None and not 1 <= args.runs <= 100:
        parser.error("Nombre de passages entre 1 et 100")
    if args.output.exists():
        parser.error("Le fichier de résultats existe déjà")
    if args.test == "engine":
        if not 1 <= args.seconds <= 14400 or args.seconds * (args.runs or 5) > 14400:
            parser.error("Maximum cumulé de quatre heures simulées")
        report = measure_engine(args.binary.resolve(), args.seconds, args.runs or 5)
    elif args.test == "callback":
        report = measure_callback()
    elif args.test == "reloads":
        report = measure_reloads()
    elif args.test == "feedback":
        report = measure_feedback(args.binary.resolve(), args.runs or 5)
    elif args.test in ("search", "stress"):
        report = measure_search(args.binary.resolve(), args.runs or 5, args.test == "stress")
    else:
        report = measure_windows(args.binary.resolve(), args.runs or 30)
    with args.output.open("xb") as file:
        file.write(gzip.compress(json.dumps(report, separators=(",",":")).encode(), mtime=0))
    print({k:v for k,v in report.items() if k not in ("cycles", "runs")})


if __name__ == "__main__":
    main()

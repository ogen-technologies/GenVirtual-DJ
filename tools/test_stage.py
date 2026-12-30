"""Des fichiers éphémères vérifient le banc de scène sans dispositif audio."""
import importlib.util
import json
from copy import deepcopy
from pathlib import Path
import struct
from tempfile import TemporaryDirectory
import unittest

from stage import RATE, checks, segment

spec = importlib.util.spec_from_file_location("check_stage", Path(__file__).with_name("check-stage.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def diagnostic(frames):
    size = 8*frames
    return (struct.pack("<4sI8sIHHIIHHHHII", b"RIFF", size+60, b"WAVEfmt ", 40, 65534, 2,
                        RATE, RATE*8, 8, 32, 22, 32, 3, 3)
            + bytes.fromhex("00001000800000aa00389b71") + b"data" + struct.pack("<I",size) + bytes(size))


class Tests(unittest.TestCase):
    def test_endurance_requires_the_whole_profile(self):
        # A counter fixture only. No WAV or qualification files are produced.
        n = 3600 * RATE
        initial = dict(mode="jack", rate=RATE, quantum=128, epoch=1, underruns=[0, 0],
                       previewUnderruns=0, pitch=[dict(ready=True, active=True, fallbacks=0) for _ in range(2)],
                       jack=dict(rate=RATE, quantum=128, armed=True, profile="komplete", xruns=0,
                                 heardMask=15, emittedMask=15, graphGeneration=1, failed=False, phonesLost=False))
        final = deepcopy(initial)
        final["jack"]["trialTiming"] = True
        final["jack"]["callback"] = dict(blocks=n//128, p99BudgetPct=50, p999BudgetPct=75)
        final["recording"] = dict(accepted=n, written=n, synced=n, lost=0, active=False)
        data = dict(initial=initial, final=final, durationSeconds=3600, elapsedSeconds=3600,
                    recordingFinalized=True, pollsUnderLoad=123, polls=123, profile="komplete", indexedTracks=1)
        self.assertTrue(all(checks(data, 60, n).values()))
        self.assertFalse(checks(data, 240, n)["duration"])
        desk=deepcopy(data)
        desk["profile"]=desk["initial"]["jack"]["profile"]=desk["final"]["jack"]["profile"]="desktop"
        self.assertFalse(checks(desk,60,n)["hardware"])
        self.assertTrue(all(checks(desk,60,n,"desktop").values()))
        self.assertFalse(checks(desk,240,n,"desktop")["hardware"])
        for field, key, wrong, label in [
                (final["jack"], "heardMask", 7, "routing"),
                (initial["jack"], "graphGeneration", 2, "session"),
                (final["jack"], "xruns", 1, "xruns"),
                (final["jack"], "quantum", 256, "rate"),
                (final["jack"]["callback"], "p999BudgetPct", 75.1, "callback"),
                (final["recording"], "synced", n - 1, "recording"),
                (final["pitch"][1], "fallbacks", 1, "pitch"),
                (final, "previewUnderruns", 1, "pcm"),
                (final["jack"],"trialTiming",False,"callback"),
                (final["jack"]["callback"],"blocks",2,"callback"),
                (data, "indexedTracks", 0, "load"), (data, "pollsUnderLoad", 122, "load")]:
            with self.subTest(key=key):
                old, field[key] = field[key], wrong
                self.assertFalse(checks(data, 60, n)[label])
                field[key] = old

    def test_only_verified_private_segments_are_released(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "essai.wav"
            other = root / "concert.wav"
            other.write_bytes(b"untouched")
            target.write_bytes(diagnostic(97))
            with self.assertRaises(ValueError):
                segment(root, 1, 96)
            self.assertTrue(target.exists())
            proof = segment(root, 1, 97)
            self.assertFalse(target.exists())
            self.assertEqual(other.read_bytes(),b"untouched")
            self.assertEqual(proof["frames"],97)
            self.assertEqual(json.loads((root / "segment-01.json").read_bytes()),proof)
            self.assertEqual((root / "extrait-01.wav").read_bytes(),diagnostic(97))
            summary = dict(segments=[proof])
            self.assertEqual(audit.verified_frames(root, summary), 97)
            (root / "extrait-01.wav").write_bytes(diagnostic(97)[:-1] + b"X")
            with self.assertRaises(ValueError):
                audit.verified_frames(root, summary)
            (root / "essai.002.wav").symlink_to(other)
            with self.assertRaises(ValueError):
                segment(root, 2, 97)
            self.assertTrue(other.exists())

    def test_no_simulation_or_mixed_routes(self):
        config = dict(rate=RATE, quantum=128, generation=4)
        jack = dict(rate=RATE, quantum=128, profile="komplete", armed=False, graphGeneration=4,
                    phonesLost=False, failed=False, lineReturns=[])
        for pair in [0,1]:
            jack["lineReturns"].append(dict(status="conforme", configuration=config.copy(), pair=pair,
                                            channels=[dict(physical=2*pair+c, usable=True, rejectionDb=60,
                                                           roundTripMs=[8.0]*5) for c in [1,2]]))
        report = dict(jack=jack,rate=RATE,quantum=128,mode="simulation")
        with self.assertRaises(ValueError):
            audit.validate_returns(report)
        report["mode"]="jack"
        self.assertEqual(len(audit.validate_returns(report)),4)
        jack["lineReturns"][1]["configuration"]["generation"]+=1
        with self.assertRaises(ValueError):
            audit.validate_returns(report)

    def test_desktop_offset_is_signed_and_drift_spans_the_session(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "paire.csv"
            header = "rate,quantum,speaker_ns,headset_ns\n"
            def capture(spacing, quantum=128):
                rows = [f"48000,{quantum},{i*spacing},{i*spacing+i*10000-500000}\n"
                        for i in range(1, 101)]
                path.write_text(header + "".join(rows), encoding="utf-8")
            capture(35 * 10**9)
            result = audit.validate_desktop_offsets(path)
            self.assertAlmostEqual(result["medianOffsetMs"], .005)
            self.assertAlmostEqual(result["changeMs"], .9)
            with self.assertRaises(ValueError):
                capture(10**9)
                audit.validate_desktop_offsets(path)
            with self.assertRaises(ValueError):
                capture(35 * 10**9, 512)
                audit.validate_desktop_offsets(path)

    def test_external_latency_needs_consistent_clocks(self):
        with TemporaryDirectory() as tmp:
            path=Path(tmp)/"events.csv"
            events="rate,quantum,trigger_ns,sound_ns\n"
            events+="".join(f"48000,128,{n*20000000},{n*20000000+3500000}\n" for n in range(100))
            path.write_text(events,encoding="utf-8")
            self.assertEqual(audit.validate_latency(path,48000,128)["p99Ms"],3.5)
            with self.assertRaises(ValueError):
                audit.validate_latency(path,48000,64)


if __name__ == "__main__":
    unittest.main()

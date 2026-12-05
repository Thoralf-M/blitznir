#!/usr/bin/env -S /Users/t/.venvs/mlx-audio-061/bin/python
"""Builds the test recordings of fixtures/edit-audio.json: each segment spoken by
Gradium Phonon through the tts-fast daemon (:8010, Hugh EN / Anton DE), joined with
the case's pauses, a little speed and pitch drift, room reverb and noise, as
16 kHz mono 16-bit WAVs in target/edit-audio/ (cached: a case is rebuilt only when
its entry changes). Run under the GPU lock:
  ~/Dev/ai-lab-run/lab.sh run edit-audio-gen 900 300 gpu -- scripts/edit-audio/gen.py
"""
import hashlib, json, sys, urllib.request
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target" / "edit-audio"
TTS = "http://127.0.0.1:8010/speak"
SR_TTS, SR = 24000, 16000
LEAD, TAIL = 1.0, 7.0  # quiet before the wake phrase; after: the dictation ends after 5 s


def speak(text: str, voice: str) -> np.ndarray:
    body = json.dumps({"text": text, "voice": voice}).encode()
    req = urllib.request.Request(TTS, data=body, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as r:
        pcm = np.frombuffer(r.read(), dtype="<i2").astype(np.float32) / 32768
    return pcm


def drift(x: np.ndarray, factor: float) -> np.ndarray:
    """24 kHz speech to 16 kHz, played `factor` faster (pitch moves with it, as a tape)."""
    up, down = 200, round(300 * factor)
    return resample_poly(x, up, down).astype(np.float32)


def room(x: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    """A small room's tail (exponential decay, ~0.25 s) and its noise at ~-48 dBFS."""
    n = int(0.25 * SR)
    ir = rng.standard_normal(n) * np.exp(-np.arange(n) / (0.05 * SR))
    ir[0] = 1.0
    ir /= np.abs(ir).sum() / 4
    wet = np.convolve(x, ir)[: len(x)]
    y = 0.75 * x + 0.25 * wet / (np.abs(wet).max() + 1e-9) * np.abs(x).max()
    noise = np.cumsum(rng.standard_normal(len(y))) # brown-ish hum and rumble
    noise -= np.convolve(noise, np.ones(400) / 400, mode="same")
    noise = noise / (np.abs(noise).max() + 1e-9) * 10 ** (-48 / 20)
    hiss = rng.standard_normal(len(y)) * 10 ** (-60 / 20)
    return (y + noise + hiss).astype(np.float32)


def build(case: dict) -> Path:
    key = hashlib.sha1(json.dumps(case, sort_keys=True).encode()).hexdigest()[:10]
    path = OUT / f"{case['id']}.wav"
    stamp = OUT / f"{case['id']}.key"
    if path.exists() and stamp.exists() and stamp.read_text() == key:
        return path
    rng = np.random.default_rng(int(key, 16))
    base = case.get("speed", 1.0)
    segs = ([["anton", "Hey Blitz.", 0.6]] if case.get("wake", True) else []) + case["segments"]
    parts = [np.zeros(int(LEAD * SR), np.float32)]
    for voice, text, pause in segs:
        speech = drift(speak(text, voice), base * rng.uniform(0.96, 1.04))
        parts.append(speech * rng.uniform(0.6, 1.0))
        parts.append(np.zeros(int(pause * SR), np.float32))
    parts.append(np.zeros(int(TAIL * SR), np.float32))
    y = np.concatenate(parts)
    # "background": [voice, text, dB, from s]: someone else talking from
    # then on, as words in music (the speech detector then never pauses)
    if bg := case.get("background"):
        voice, text, db, start = bg
        at = int(start * SR)
        b = drift(speak(text, voice), 1.0)
        b = np.tile(b, (len(y) - at) // len(b) + 1)[: len(y) - at]
        y[at:] += b / (np.abs(b).max() + 1e-9) * np.abs(y).max() * 10 ** (db / 20)
    y = room(y, rng)
    y = np.clip(y, -1, 1)
    sf.write(path, y, SR, subtype="PCM_16")
    stamp.write_text(key)
    return path


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    cases = json.loads((ROOT / "fixtures" / "edit-audio.json").read_text())["cases"]
    only = set(sys.argv[1:])
    for c in cases:
        if not only or c["id"] in only:
            p = build(c)
            print(f"{c['id']:30s} {sf.info(p).duration:5.1f} s", flush=True)


if __name__ == "__main__":
    main()

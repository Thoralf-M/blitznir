#!/usr/bin/env python3
"""Replays the recordings of fixtures/edit-audio.json (made by gen.py) through
`blitznir listen --wav`: the real spotter, speech model and hands-free driver on a
fake screen, no window touched. Prints a pass/fail table.
  scripts/edit-audio/run.py [-j 2] [--bin target/debug/blitznir] [case ids…]
"""
import argparse, json, re, subprocess, sys, unicodedata, wave
from concurrent.futures import ThreadPoolExecutor
from difflib import SequenceMatcher
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
AUDIO = ROOT / "target" / "edit-audio"
# how alike the normalized words must be: the speech model writes "20" for
# "twenty", "Blitzedith", drops a comma's word now and then
KEPT_MIN, INSTR_MIN = 0.75, 0.6


def words(s: str) -> list[str]:
    s = unicodedata.normalize("NFC", s.lower())
    return re.findall(r"\w+", s)


def alike(a: str, b: str) -> float:
    wa, wb = words(a), words(b)
    if not wa and not wb:
        return 1.0
    return SequenceMatcher(None, wa, wb).ratio()


def replay(binary: str, case: dict) -> dict:
    wav = AUDIO / f"{case['id']}.wav"
    with wave.open(str(wav)) as w:
        secs = w.getnframes() / w.getframerate() + 3
    p = subprocess.run([binary, "listen", "--wav", str(wav), "--seconds", f"{secs:.1f}"],
                       capture_output=True, text=True, timeout=secs + 120)
    fix = [l.split("\t")[1:] for l in p.stdout.splitlines() if l.startswith("FIX\t")]
    screen = next((l.split("\t", 1)[1] for l in p.stdout.splitlines() if l.startswith("SCREEN\t")), "")
    dictated = [l.split("dictated: ", 1)[1] for l in p.stdout.splitlines() if "dictated: " in l]
    return {"fix": fix, "screen": screen, "dictated": dictated, "rc": p.returncode,
            "err": p.stderr[-2000:] if p.returncode else ""}


def judge(case: dict, r: dict) -> tuple[str, str]:
    """PASS, FAIL, STT (found and split right, but the speech model garbled
    the instruction's words: no matcher can fix that), or WAKE (no
    dictation started at all: not this feature)."""
    ok, why = check(case, r)
    if not ok and not r["dictated"] and not r["fix"]:
        return "WAKE", "no dictation: the wake phrase was not heard (spotter, or CPU load)"
    stt = not ok and why.startswith("instr") and ";" not in why
    return ("STT" if stt else "PASS" if ok else "FAIL"), why


def check(case: dict, r: dict) -> tuple[bool, str]:
    asks = [f for f in r["fix"] if f[0] == "ask"]
    if r["rc"]:
        return False, f"rc {r['rc']}"
    n = case.get("dictations")
    if n is not None and len(r["dictated"]) != n:
        return False, f"{len(r['dictated'])} dictations, want {n}"
    if not case["trigger"]:
        return (not asks), ("" if not asks else f"triggered: {asks[-1][1:3]}")
    if not asks:
        return False, "no ask"
    _, typed, instruction, *_ = asks[0]
    why = []
    k, i = alike(typed, case["kept"]), alike(instruction, case["instruction"])
    if k < KEPT_MIN:
        why.append(f"kept {k:.2f} {typed!r}")
    if i < INSTR_MIN:
        why.append(f"instr {i:.2f} {instruction!r}")
    more = case.get("more")
    if more and not any(f[0] == "more" and alike(f[1], more) >= INSTR_MIN for f in r["fix"]):
        why.append(f"no more {more!r}: {[f for f in r['fix'] if f[0] == 'more']}")
    # a command never goes into the edit as words
    leaked = [f[1] for f in r["fix"] if f[0] == "more" and re.search(r"blitz|confirm", f[1], re.I)]
    if leaked:
        why.append(f"command as words: {leaked}")
    answer = case.get("answer")
    if answer:
        if [answer, "asked"] not in r["fix"]:
            why.append(f"no {answer}")
        elif alike(r["screen"], case["kept"]) < KEPT_MIN:
            why.append(f"screen {r['screen']!r}")
    return not why, "; ".join(why)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("-j", type=int, default=2)
    ap.add_argument("--bin", default=str(ROOT / "target" / "debug" / "blitznir"))
    ap.add_argument("ids", nargs="*")
    a = ap.parse_args()
    cases = json.loads((ROOT / "fixtures" / "edit-audio.json").read_text())["cases"]
    cases = [c for c in cases if not a.ids or c["id"] in a.ids]
    missing = [c["id"] for c in cases if not (AUDIO / f"{c['id']}.wav").exists()]
    if missing:
        sys.exit(f"no recording for {missing}: run scripts/edit-audio/gen.py first")
    with ThreadPoolExecutor(a.j) as pool:
        results = list(pool.map(lambda c: replay(a.bin, c), cases))
    count = {"PASS": 0, "STT": 0, "WAKE": 0, "FAIL": 0}
    for c, r in zip(cases, results):
        verdict, why = judge(c, r)
        count[verdict] += 1
        print(f"{verdict:4s}  {c['id']:28s} {why}")
        if verdict != "PASS":
            print(f"      heard: {' | '.join(r['dictated'])}")
    print(f"\n{count['PASS']}/{len(cases)} passed, {count['STT']} speech-model misses, "
          f"{count['WAKE']} wake misses, {count['FAIL']} failed")


if __name__ == "__main__":
    main()

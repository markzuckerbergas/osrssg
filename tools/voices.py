"""Cuts one long recording of a voice into the clips the game plays. Needs ffmpeg.

    python3 tools/voices.py recordings/jose.m4a jose

Say the lines of LINES in this order, with about two seconds of silence between them. The clips go to
assets/voices/<name>/ and are listed in web/assets.txt. To record more variations, pass the names:

    python3 tools/voices.py take.m4a jose --lines select_1,select_2,select_3

--lines jobs stands for the second script, JOBS: two for each kind of job and each event.

If the number of phrases does not fit, nothing is written and the phrases are listed with their
times. Choose the good ones with --keep 1,2,4,...
"""

import argparse
import array
import math
import pathlib
import subprocess
import sys

LINES = [f"{line}_{n}" for line in ("select", "move", "work", "fight", "refuse") for n in (1, 2)]
JOBS = [f"{line}_{n}" for line in (
    "chop", "mine", "smelt", "forge", "cook", "hunt", "bank", "pickup",
    "needtool", "bagfull", "nothingleft", "attacked", "levelup") for n in (1, 2)]
ROOT = pathlib.Path(__file__).resolve().parent.parent
RATE = 16000
STEP = RATE // 100  # 10 ms
GAP = 0.6  # a shorter silence belongs to the phrase
SHORTEST = 0.1
BEFORE, AFTER = 0.06, 0.16  # kept around a phrase, for soft beginnings and ends
LOUDNESS = -17.0  # average level of the loud half of a phrase, in dB below full scale


def decibel(power):
    return 10 * math.log10(power + 1e-12)


def levels(take):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", take, "-af", "highpass=f=90",
         "-ac", "1", "-ar", str(RATE), "-f", "s16le", "-"],
        check=True, stdout=subprocess.PIPE).stdout
    samples = array.array("h", raw)
    return [decibel(sum((s / 32768) ** 2 for s in samples[i:i + STEP]) / STEP)
            for i in range(0, len(samples) - STEP, STEP)]


def phrases(level):
    """Start and end of everything clearly louder than the room, in steps of 10 ms."""
    ordered = sorted(level)
    room, loud = ordered[len(ordered) // 4], ordered[-len(ordered) // 100]
    threshold = room + 0.45 * (loud - room)
    found = []
    for i, db in enumerate(level):
        if db < threshold:
            continue
        if found and i - found[-1][1] < GAP * 100:
            found[-1][1] = i + 1
        else:
            found.append([i, i + 1])
    return [(a, b) for a, b in found if b - a >= SHORTEST * 100]


def cut(take, level, start, end, to):
    loud = sorted(level[start:end])[(end - start) // 2:]
    gain = LOUDNESS - sum(loud) / len(loud)
    begin = max(0, start / 100 - BEFORE)
    length = end / 100 + AFTER - begin
    filters = ",".join([
        "highpass=f=90", "afftdn=nr=12:nt=w", f"atrim={begin}:{begin + length}", "asetpts=PTS-STARTPTS",
        f"volume={gain:.1f}dB", "alimiter=limit=0.9:level=false",
        "afade=t=in:d=0.02", f"afade=t=out:st={length - 0.08}:d=0.08"])
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-i", take, "-af", filters, "-ac", "1", "-ar", "44100",
         "-map_metadata", "-1", "-c:a", "libvorbis", "-q:a", "3", to], check=True)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("take")
    p.add_argument("name", help="folder of this voice, for example jose")
    p.add_argument("--lines", default=",".join(LINES))
    p.add_argument("--keep", help="numbers of the phrases to use")
    args = p.parse_args()

    level = levels(args.take)
    found = phrases(level)
    names = JOBS if args.lines == "jobs" else args.lines.split(",")
    keep = [int(n) for n in args.keep.split(",")] if args.keep else range(1, len(found) + 1)
    if len(keep) != len(names) or not all(1 <= n <= len(found) for n in keep):
        for n, (a, b) in enumerate(found, 1):
            print(f"{n:3}  {a / 100:6.2f} s to {b / 100:6.2f} s")
        sys.exit(f"{len(found)} phrases for {len(names)} lines: {', '.join(names)}.\n"
                 "Choose with --keep, or record again. Nothing was written.")

    folder = ROOT / "assets/voices" / args.name
    folder.mkdir(parents=True, exist_ok=True)
    for name, n in zip(names, keep):
        a, b = found[n - 1]
        to = folder / f"{name}.ogg"
        cut(args.take, level, a, b, to)
        print(f"{name:10} {a / 100:6.2f} s to {b / 100:6.2f} s  {to.stat().st_size:6} bytes")

    listing = ROOT / "web/assets.txt"
    here = f"voices/{args.name}/"
    rest = [line for line in listing.read_text().splitlines() if not line.startswith(here)]
    clips = [here + f.name for f in sorted(folder.glob("*.ogg"))]
    listing.write_text("\n".join(rest + clips) + "\n")


if __name__ == "__main__":
    main()

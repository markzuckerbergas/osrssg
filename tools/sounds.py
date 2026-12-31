"""Builds the sound effects in assets/sounds from public-domain (CC0) recordings. Needs ffmpeg.

    python3 tools/sounds.py            # all of them
    python3 tools/sounds.py moo pick   # only these

The recordings are clips of FSD50K (Fonseca et al.), a collection of Freesound recordings that names
the licence of each clip; every one in SOURCES is CC0. They are fetched once into recordings/sounds/,
which git ignores. A .wav put there by hand under the same name is used instead.

Also writes assets/sounds/SOURCES.md and the list of files in web/assets.txt.
"""

import array
import concurrent.futures
import math
import pathlib
import subprocess
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
CACHE = ROOT / "recordings/sounds"
OUT = ROOT / "assets/sounds"
FSD50K = "https://huggingface.co/datasets/Fhrozen/FSD50k/resolve/main/clips"

# Freesound number: part of FSD50K, author, title. For a recording of your own the part is None.
SOURCES = {
    59992: ("dev", "qubodup", "Swosh Sword Swing"),
    60004: ("dev", "qubodup", "Fast Sword Swing Sound"),
    233128: ("dev", "JarredGibb", "Cow - Moo 3"),
    233129: ("dev", "JarredGibb", "Cow - Moo 2"),
    233130: ("dev", "JarredGibb", "Cow - Moo 1"),
    233133: ("dev", "JarredGibb", "Cow - Moo 6"),
    337167: ("dev", "akiuee", "my dog growling"),
    341937: ("dev", "Qwirkie", "Sizzling meat 2"),
    346692: ("dev", "Adam_N", "Body fall_04"),
    346694: ("dev", "Adam_N", "Body fall_02"),
    346695: ("dev", "Adam_N", "Body fall_01"),
    348243: ("dev", "newagesoup", "PUNCH-BOXING-02"),
    348244: ("dev", "newagesoup", "PUNCH-BOXING-01"),
    348911: ("dev", "cabled_mess", "Glockenspiel_32_c4_01"),
    354099: ("dev", "Bini_trns", "pile of boughs and branches breaks, close up"),
    354104: ("dev", "Bini_trns", "splitting an old tree trunk, close up, one single crack"),
    362249: ("dev", "DSOADigital", "grass footsteps fast"),
    364105: ("dev", "Rudmer_Rotteveel", "Wooden_Drawer_open_close_2"),
    364106: ("dev", "Rudmer_Rotteveel", "Wooden_Drawer_open_close_1"),
    369981: ("eval", "northern87", "Stone dropping to ground"),
    370938: ("eval", "jmehlferber", "fire-crackling"),
    371719: ("dev", "Iamgiorgio", "F8_wind leaves"),
    379343: ("dev", "Leafs67", "Carrot Crunching"),
    386113: ("dev", "ldezem", "Anvil - Lokomo 125 kg - Hammer on 3mm steel 1 time short"),
    386117: ("dev", "ldezem", "Anvil - Lokomo A 100 kg - Forging hot steel 1 time short"),
    386163: ("dev", "ldezem", "Gas furnace - Ignition tight"),
    386222: ("dev", "ldezem", "Wood - Chopping 4"),
    389692: ("dev", "meggiepie", "Tiny Hammer on Stone"),
    395266: ("dev", "Pinball_Wiz", "Sword Movement Single 1"),
    395883: ("dev", "jokallset", "flame in furnace"),
    396429: ("dev", "SoundEffEcks", "ClothingEquip"),
    398736: ("dev", "Anthousai", "birds 01"),
    406272: ("dev", "Anthousai", "hit - wooden 02"),
    406273: ("dev", "Anthousai", "hit - wooden 01"),
    434339: ("dev", "draftcraft", "Hammer hitting an anvil"),
}


def part(source, start, seconds, db=0.0, delay=0.0, pitch=1.0, extra="highpass=f=60"):
    """A piece of a recording. The loudest 10 ms of each piece are brought to the same level, then
    `db` is added. `pitch` 2.0 is an octave up and half as long."""
    return dict(source=source, start=start, seconds=seconds, db=db, delay=delay, pitch=pitch, extra=extra)


def each(source, starts, seconds, **more):
    return [[part(source, start, seconds, **more)] for start in starts]


def notes(ratios, step, seconds):
    return [part(348911, 0.0, seconds * r, delay=i * step, pitch=r) for i, r in enumerate(ratios)]


STEP = "highpass=f=250"
# Name: its variations, each a list of parts that sound together.
EFFECTS = {
    "chop": each(386222, [0.37, 2.97, 5.96, 8.90], 0.55),
    "pick": [
        [part(369981, stone, 0.4), part(389692, steel, 0.12, db=-5, extra="highpass=f=1200")]
        for stone, steel in [(0.46, 0.39), (4.57, 0.72), (7.03, 1.07), (9.51, 1.48)]
    ],
    "anvil": [[part(386117, 0.0, 0.75)], [part(386113, 0.0, 0.75)]] + each(434339, [0.21, 2.37], 0.8),
    "punch": [[part(348243, 0.0, 0.5)], [part(348244, 0.0, 0.5)]],
    "slash": [
        [part(60004, 0.0, 0.38), part(348243, 0.0, 0.4, db=-3, delay=0.08)],
        [part(59992, 0.0, 0.42), part(348244, 0.0, 0.4, db=-3, delay=0.08)],
    ],
    "miss": [[part(59992, 0.0, 0.42)], [part(60004, 0.0, 0.38)], [part(395266, 0.0, 0.49)]],
    "fall": [[part(346692, 0.45, 0.9)], [part(346694, 0.44, 1.1)]],
    "timber": [[
        part(354104, 2.31, 0.9),
        part(354099, 0.2, 1.9, db=-4, delay=0.45),
        part(346695, 0.6, 0.9, db=-1, delay=1.35, pitch=0.7),
    ]],
    "item": [[part(396429, 0.34, 0.4)], [part(396429, 0.34, 0.4, pitch=1.12)]],
    "bite": each(379343, [0.05, 1.17, 2.01], 0.6),
    "bank": [[part(364106, 2.9, 1.25)], [part(364105, 2.48, 1.0)]],
    "growl": each(337167, [3.05, 5.85, 9.75], 2.4, pitch=0.85),
    "moo": [
        [part(233130, 0.9, 1.75)], [part(233129, 0.0, 1.65)],
        [part(233128, 0.15, 1.55)], [part(233133, 0.55, 1.6)],
    ],
    "step": each(362249, [0.97, 1.29, 1.62, 2.09], 0.24, extra=STEP),
    "level": [notes([1.0, 1.26, 1.498, 2.0], 0.11, 1.5)],
    "down": [[part(346692, 0.45, 0.8, db=-3)] + [
        dict(n, delay=n["delay"] + 0.35) for n in notes([0.75, 0.63, 0.5], 0.3, 1.6)]],
    "ignite": [[part(386163, 0.0, 1.3)]],
    "click": [[part(406273, 0.0, 0.25)], [part(406272, 0.0, 0.25)]],
}
# Name: source, start, length and filters. The end runs into the beginning without a seam.
LOOPS = {
    "fire": (370938, 2.0, 14.0, "highpass=f=250"),
    "sizzle": (341937, 0.4, 7.0, "highpass=f=200"),
    "furnace": (395883, 2.5, 8.0, "highpass=f=50,lowpass=f=3000"),
    "birds": (398736, 2.5, 24.0, "highpass=f=1200,afftdn=nr=12:nt=w"),
    "wind": (371719, 1.0, 11.0, "highpass=f=120,lowpass=f=5000"),
}
SEAM = 1.0
PEAK, MEAN = -9.0, -24.0  # loudest 10 ms of an effect, average of a loop; dB below full scale


def fetch(source):
    to = CACHE / f"{source}.wav"
    if not to.exists():
        CACHE.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(f"{FSD50K}/{SOURCES[source][0]}/{source}.wav", timeout=60) as r:
            to.write_bytes(r.read())
    return str(to)


def run(inputs, filters, *output):
    names = [x for i in inputs for x in ("-i", i)]
    return subprocess.run(["ffmpeg", "-v", "error", "-y", *names, "-filter_complex", filters, *output],
                          check=True, stdout=subprocess.PIPE).stdout


def levels(inputs, filters):
    raw = run(inputs, filters + ",aresample=16000", "-ac", "1", "-f", "s16le", "-")
    samples, n = array.array("h", raw), 160
    return [sum((s / 32768) ** 2 for s in samples[i:i + n]) / n for i in range(0, len(samples) - n, n)]


def decibel(power):
    return 10 * math.log10(power + 1e-12)


def write(inputs, filters, gain, name, quality):
    run(inputs, f"{filters},volume={gain:.1f}dB,alimiter=limit=0.9:level=false", "-ac", "1", "-ar", "44100",
        "-map_metadata", "-1", "-c:a", "libvorbis", "-q:a", str(quality), str(OUT / f"{name}.ogg"))


def effect(name, parts):
    inputs, chains = [], []
    for i, p in enumerate(parts):
        file, length = fetch(p["source"]), p["seconds"] / p["pitch"]
        cut = (f"aresample=44100,atrim={p['start']}:{p['start'] + p['seconds']},asetpts=PTS-STARTPTS,"
               f"{p['extra']},asetrate={44100 * p['pitch']:.0f},aresample=44100,"
               f"afade=t=in:d=0.004,afade=t=out:st={length * 0.6:.3f}:d={length * 0.4:.3f}")
        gain = p["db"] - decibel(max(levels([file], "[0:a]" + cut)))
        inputs.append(file)
        chains.append(f"[{i}:a]{cut},volume={gain - 12:.1f}dB,adelay={p['delay'] * 1000:.0f}:all=1[p{i}]")
    mix = "".join(f"[p{i}]" for i in range(len(parts)))
    filters = ";".join(chains) + f";{mix}amix=inputs={len(parts)}:normalize=0:duration=longest"
    write(inputs, filters, PEAK - decibel(max(levels(inputs, filters))), name, 3)


def loop(name, source, start, seconds, extra):
    file = fetch(source)
    # Two inputs of the same file: the recording from SEAM on, and its first SEAM seconds laid over
    # the end, one fading into the other.
    filters = (f"[0:a]aresample=44100,{extra},atrim={start + SEAM}:{start + SEAM + seconds},asetpts=PTS-STARTPTS,"
               f"afade=t=out:st={seconds - SEAM}:d={SEAM}:curve=qsin[body];"
               f"[1:a]aresample=44100,{extra},atrim={start}:{start + SEAM},asetpts=PTS-STARTPTS,"
               f"afade=t=in:d={SEAM}:curve=qsin,adelay={(seconds - SEAM) * 1000:.0f}:all=1[head];"
               f"[body][head]amix=inputs=2:normalize=0:duration=longest")
    found = levels([file, file], filters)
    write([file, file], filters, MEAN - decibel(sum(found) / len(found)), name, 2)


def main():
    wanted = set(sys.argv[1:]) or {*EFFECTS, *LOOPS}
    if unknown := wanted - {*EFFECTS, *LOOPS}:
        sys.exit(f"No such sound: {', '.join(sorted(unknown))}")
    OUT.mkdir(parents=True, exist_ok=True)
    for name in wanted:
        for old in [*OUT.glob(f"{name}_[0-9].ogg"), OUT / f"{name}.ogg"]:
            old.unlink(missing_ok=True)
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        # Every recording first, so that no two jobs fetch the same one.
        used = {p["source"] for n in wanted & {*EFFECTS} for v in EFFECTS[n] for p in v}
        list(pool.map(fetch, used | {LOOPS[n][0] for n in wanted & {*LOOPS}}))
        jobs = [pool.submit(effect, f"{name}_{i}", parts)
                for name in wanted & {*EFFECTS} for i, parts in enumerate(EFFECTS[name], 1)]
        jobs += [pool.submit(loop, name, *LOOPS[name]) for name in wanted & {*LOOPS}]
        for job in jobs:
            job.result()

    uses = {}
    for name, variations in EFFECTS.items():
        for p in (p for v in variations for p in v):
            uses.setdefault(p["source"], set()).add(name)
    for name, (source, *_) in LOOPS.items():
        uses.setdefault(source, set()).add(name)
    rows = [f"| {', '.join(sorted(uses[n]))} | "
            + (f"[{title}](https://freesound.org/s/{n}/)" if part_of else title) + f" | {author} |"
            for n, (part_of, author, title) in sorted(SOURCES.items(), key=lambda s: sorted(uses[s[0]]))]
    (OUT / "SOURCES.md").write_text(
        "# Where the sounds come from\n\n"
        "Written by `tools/sounds.py`, which cut, filtered and mixed these recordings. Those with a link are "
        "from Freesound, by way of the FSD50K collection. All are in the public domain under "
        "[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Thanks to everyone who recorded them.\n\n"
        "| Sound | Recording | By |\n|---|---|---|\n" + "\n".join(rows) + "\n")

    listing = ROOT / "web/assets.txt"
    rest = [line for line in listing.read_text().splitlines() if not line.startswith("sounds/")]
    files = [f"sounds/{f.name}" for f in sorted(OUT.glob("*.ogg"))]
    at = next((i for i, line in enumerate(rest) if line.startswith("voices/")), len(rest))
    listing.write_text("\n".join(rest[:at] + files + rest[at:]) + "\n")
    print(f"{len(files)} files, {sum((ROOT / 'assets' / f).stat().st_size for f in files):,} bytes")


if __name__ == "__main__":
    main()

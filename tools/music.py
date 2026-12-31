"""Builds the music in assets/music from the original files in recordings/music. Needs ffmpeg.

    python3 tools/music.py

All tracks get the same loudness and a size that suits the web. Also writes assets/music/CREDITS.md,
which the licence asks for and which is part of the web bundle, and the list in web/assets.txt.
"""

import concurrent.futures
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
FROM, OUT = ROOT / "recordings/music", ROOT / "assets/music"
LOUDNESS = -20.0  # LUFS

# File name without the ending: title, author, where it is from.
SITE = "https://incompetech.com/music/royalty-free/mp3-royaltyfree/"
TRACKS = {
    "midnight_tale": ("Midnight Tale", "Kevin MacLeod", SITE + "Midnight%20Tale.mp3"),
    "suonatore_di_liuto": ("Suonatore di Liuto", "Kevin MacLeod", SITE + "Suonatore%20di%20Liuto.mp3"),
    "teller_of_the_tales": ("Teller of the Tales", "Kevin MacLeod", SITE + "Teller%20of%20the%20Tales.mp3"),
    "village_consort": ("Village Consort", "Kevin MacLeod", SITE + "Village%20Consort.mp3"),
}


def build(name):
    source, to = FROM / f"{name}.mp3", OUT / f"{name}.ogg"
    if not source.exists():
        raise SystemExit(f"{source} is missing. Download it from {TRACKS[name][2]}")
    # -vn: the files carry a cover picture.
    measured = subprocess.run(
        ["ffmpeg", "-hide_banner", "-nostats", "-i", source, "-vn", "-af", "ebur128", "-f", "null", "-"],
        check=True, capture_output=True, text=True, errors="replace").stderr
    gain = LOUDNESS - float(re.findall(r"I:\s+(-?[\d.]+) LUFS", measured)[-1])
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-i", source, "-vn", "-map_metadata", "-1",
         "-af", f"volume={gain:.1f}dB,alimiter=limit=0.9:level=false",
         "-ar", "44100", "-c:a", "libvorbis", "-q:a", "0", to], check=True)
    return f"{name}: {gain:+.1f} dB, {to.stat().st_size:,} bytes"


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        print("\n".join(pool.map(build, TRACKS)))
    (OUT / "CREDITS.md").write_text(
        "# Music\n\n" + "\n".join(
            f"- \"{title}\" by {author} (incompetech.com), licensed under Creative Commons: By Attribution 4.0, "
            f"https://creativecommons.org/licenses/by/4.0/\n  Source: {url}"
            for title, author, url in TRACKS.values())
        + "\n\nChanged for this game: loudness evened out, and converted to Ogg Vorbis.\n")
    listing = ROOT / "web/assets.txt"
    rest = [line for line in listing.read_text().splitlines() if not line.startswith("music/")]
    at = next(i for i, line in enumerate(rest) if line.startswith("sounds/"))
    files = ["music/CREDITS.md", *(f"music/{name}.ogg" for name in sorted(TRACKS))]
    listing.write_text("\n".join(rest[:at] + files + rest[at:]) + "\n")


if __name__ == "__main__":
    main()

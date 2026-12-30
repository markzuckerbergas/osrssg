"""Comparison sheets for the item models. Standard library only.

    python3 -m modelgen.item_sheets icons  <icons dir> <out.png> [name ...]
        every icon side by side on a dark and on a light background, at 1:1
        and enlarged (nearest neighbour), so pairs that could be confused can
        be compared at the size a player sees them.

    python3 -m modelgen.item_sheets strip  <out.png> <a.png> <b.png> ... [--scale N] [--bg dark|light]
        pastes pictures of any size side by side (game-view frames).

    python3 -m modelgen.item_sheets scene  <out.glb> [name ...]
        a PREVIEW-ONLY .glb with every ground item on its own tile in a 5-wide
        grid, to render with the viewer's game view. Not a game asset: it
        breaks the triangle budget on purpose and must not go into models/.

    python3 -m modelgen.item_sheets grounds <out.glb> [name ...]
        a PREVIEW-ONLY .glb: every ground item on four strips of other ground
        colours (dirt, sand, stone, dark dirt), to check contrast away from grass.

    python3 -m modelgen.item_sheets stats  <icons dir> [name ...]
        mean colour and luminance of each icon, and the gaps between the pairs
        that must not be confused (a gap of 30 in luminance survives without hue).

    python3 -m modelgen.item_sheets hand   <out.glb> <held name>
        a PREVIEW-ONLY .glb: a plain block arm and fist holding the in-hand
        model, to check where the grip is and which way the tool faces.
"""

import os
import struct
import sys
import zlib

from . import shapes
from .glb import write_model
from .mesh import MeshBuilder
from .model import Model, build_model
from .png import write_png

ITEMS = ["hatchet", "pickaxe", "bronze_sword", "logs", "copper_ore", "tin_ore", "bronze_bar", "raw_meat", "cooked_meat", "burnt_meat"]

DARK = (38, 34, 32)  # an inventory panel
LIGHT = (226, 214, 188)  # parchment
BACKGROUNDS = {"dark": DARK, "light": LIGHT}


def read_png(path):
    """-> (width, height, rows) with rows as bytearrays of RGBA. 8-bit RGB or RGBA, not interlaced."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat, header = 8, b"", None
    while pos < len(data):
        (length,) = struct.unpack_from(">I", data, pos)
        tag = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        if tag == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif tag == b"IDAT":
            idat += body
        pos += 12 + length
    width, height, depth, colour_type, _, _, interlace = header
    if depth != 8 or colour_type not in (2, 6) or interlace:
        raise ValueError(f"{path}: only 8-bit RGB/RGBA, not interlaced, is supported")
    bpp = 4 if colour_type == 6 else 3
    raw = zlib.decompress(idat)
    stride = width * bpp
    rows, prev = [], bytearray(stride)
    for y in range(height):
        start = y * (stride + 1)
        kind = raw[start]
        line = bytearray(raw[start + 1 : start + 1 + stride])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if kind == 1:
                line[i] = (line[i] + a) & 255
            elif kind == 2:
                line[i] = (line[i] + b) & 255
            elif kind == 3:
                line[i] = (line[i] + ((a + b) >> 1)) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if bpp == 3:
            rgba = bytearray(width * 4)
            for x in range(width):
                rgba[x * 4 : x * 4 + 3] = line[x * 3 : x * 3 + 3]
                rgba[x * 4 + 3] = 255
            rows.append(rgba)
        else:
            rows.append(line)
    return width, height, rows


class Canvas:
    def __init__(self, width, height, colour):
        self.w, self.h = width, height
        self.rows = [bytearray(bytes([colour[0], colour[1], colour[2], 255]) * width) for _ in range(height)]

    def fill(self, x0, y0, w, h, colour):
        px = bytes([colour[0], colour[1], colour[2], 255])
        for y in range(max(y0, 0), min(y0 + h, self.h)):
            x1 = min(x0 + w, self.w)
            self.rows[y][x0 * 4 : x1 * 4] = px * (x1 - x0)

    def paste(self, image, x0, y0, scale=1):
        """Alpha-blends an image (straight alpha) at (x0, y0), enlarged `scale` times, nearest neighbour."""
        w, h, rows = image
        for y in range(h * scale):
            ty = y0 + y
            if not 0 <= ty < self.h:
                continue
            src, dst = rows[y // scale], self.rows[ty]
            for x in range(w * scale):
                tx = x0 + x
                if not 0 <= tx < self.w:
                    continue
                s = (x // scale) * 4
                a = src[s + 3]
                if a == 0:
                    continue
                d = tx * 4
                if a == 255:
                    dst[d : d + 3] = src[s : s + 3]
                else:
                    for k in range(3):
                        dst[d + k] = (src[s + k] * a + dst[d + k] * (255 - a) + 127) // 255

    def save(self, path):
        os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
        write_png(path, self.w, self.h, self.rows)


def icon_sheet(icon_dir, out, names):
    icons = [read_png(os.path.join(icon_dir, n + ".png")) for n in names]
    size = icons[0][0]
    gap = 8
    strips = [(1, DARK), (1, LIGHT), (2, DARK), (2, LIGHT)]
    width = max(len(icons) * (size * s + gap) + gap for s, _ in strips)
    height = sum(size * s + 2 * gap for s, _ in strips)
    canvas = Canvas(width, height, (90, 90, 96))
    y = 0
    for scale, bg in strips:
        canvas.fill(0, y, width, size * scale + 2 * gap, bg)
        for i, icon in enumerate(icons):
            canvas.paste(icon, gap + i * (size * scale + gap), y + gap, scale)
        y += size * scale + 2 * gap
    canvas.save(out)
    print(f"wrote {out} ({width} x {height}): {', '.join(names)}; strips: 1:1 dark, 1:1 light, x2 dark, x2 light")


def strip(out, paths, scale, bg):
    images = [read_png(p) for p in paths]
    gap = 6
    width = sum(i[0] * scale + gap for i in images) + gap
    height = max(i[1] for i in images) * scale + 2 * gap
    canvas = Canvas(width, height, bg)
    x = gap
    for image in images:
        canvas.paste(image, x, gap + (height - 2 * gap - image[1] * scale) // 2, scale)
        x += image[0] * scale + gap
    canvas.save(out)
    print(f"wrote {out} ({width} x {height})")


def scene(out, names, columns=5):
    """Every ground item on its own tile. Rows run towards the camera's lower
    left, columns to its lower right, so nothing hides anything."""
    m = MeshBuilder()
    for i, name in enumerate(names):
        col, row = i % columns, i // columns
        item = build_model(name).mesh.copy()
        m.add(item.translate(col - (columns - 1) // 2, 0.0, row * 2 - 1))
    model = Model(m, notes="PREVIEW ONLY: " + ", ".join(names), name=os.path.splitext(os.path.basename(out))[0], kind="object")
    size, _ = write_model(model, out)
    print(f"wrote {out} ({size} bytes, {m.triangle_count()} triangles, preview only)")


GROUNDS = ["dirt", "sand", "stone", "dirt_dark"]


def grounds(out, names):
    """Every ground item on a strip of each ground colour. Strips run along X
    (down-right on screen), one tile wide, stacked towards the camera."""
    m = MeshBuilder()
    n = len(names)
    for s, colour in enumerate(GROUNDS):
        z = s - (len(GROUNDS) - 1) // 2
        m.add(shapes.box(n, 0.012, 1.0, colour, anchor="bottom", skip=("bottom",)).set_vary(0.0).translate((n - 1) * 0.5 - (n - 1) // 2, 0.0, z))
        for i, name in enumerate(names):
            m.add(build_model(name).mesh.copy().translate(i - (n - 1) // 2, 0.012, z))
    model = Model(m, notes="PREVIEW ONLY: items on " + ", ".join(GROUNDS), name=os.path.splitext(os.path.basename(out))[0], kind="object")
    size, _ = write_model(model, out)
    print(f"wrote {out} ({size} bytes, {m.triangle_count()} triangles, preview only); strips from the back: {', '.join(GROUNDS)}")


PAIRS = [("copper_ore", "tin_ore"), ("raw_meat", "cooked_meat"), ("cooked_meat", "burnt_meat"), ("raw_meat", "burnt_meat"), ("hatchet", "pickaxe"), ("bronze_bar", "cooked_meat"), ("bronze_bar", "copper_ore")]


def stats(icon_dir, names):
    """Alpha-weighted mean sRGB and Rec.709 luminance (0..255, on the stored values) per icon."""
    found = {}
    for name in names:
        w, h, rows = read_png(os.path.join(icon_dir, name + ".png"))
        total = [0.0, 0.0, 0.0]
        alpha = 0.0
        for row in rows:
            for x in range(w):
                a = row[x * 4 + 3]
                if a:
                    alpha += a
                    for k in range(3):
                        total[k] += row[x * 4 + k] * a
        rgb = [t / alpha for t in total]
        lum = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
        found[name] = (rgb, lum)
        print(f"{name:13s} {w}x{h}  cover {alpha / 255.0 / (w * h) * 100.0:3.0f}%  mean rgb ({rgb[0]:3.0f}, {rgb[1]:3.0f}, {rgb[2]:3.0f})  luminance {lum:3.0f}")
    for a, b in PAIRS:
        if a in found and b in found:
            d = sum((x - y) ** 2 for x, y in zip(found[a][0], found[b][0])) ** 0.5
            print(f"  {a} / {b}: colour distance {d:3.0f}, luminance gap {abs(found[a][1] - found[b][1]):3.0f}")


def hand(out, held_name):
    """A block forearm and fist at the origin holding the in-hand model, as a
    character's hand node would: the forearm comes down from above and behind."""
    m = MeshBuilder()
    m.add(build_model(held_name).mesh.copy())
    m.add(shapes.box(0.15, 0.15, 0.15, "skin").set_vary(0.02))  # the fist, centred on the grip
    m.add(shapes.beam((0.0, 0.05, -0.05), (0.0, 0.30, -0.45), across=0.13, colour="cloth_blue"))
    lo, _ = m.bounds()
    m.translate(0.0, -lo[1], 0.0)
    model = Model(m, notes="PREVIEW ONLY: " + held_name + " in a block fist", name=os.path.splitext(os.path.basename(out))[0], kind="object")
    size, _ = write_model(model, out)
    print(f"wrote {out} ({size} bytes, preview only)")


def main(argv):
    if len(argv) < 2:
        print(__doc__.strip())
        return 2
    cmd, args = argv[1], argv[2:]
    if cmd == "icons" and len(args) >= 2:
        icon_sheet(args[0], args[1], args[2:] or ITEMS)
    elif cmd == "strip" and len(args) >= 2:
        scale, bg, paths = 1, DARK, []
        it = iter(args[1:])
        for a in it:
            if a == "--scale":
                scale = int(next(it))
            elif a == "--bg":
                bg = BACKGROUNDS[next(it)]
            else:
                paths.append(a)
        strip(args[0], paths, scale, bg)
    elif cmd == "scene" and len(args) >= 1:
        scene(args[0], args[1:] or ITEMS)
    elif cmd == "grounds" and len(args) >= 1:
        grounds(args[0], args[1:] or ITEMS)
    elif cmd == "stats" and len(args) >= 1:
        stats(args[0], args[1:] or ITEMS)
    elif cmd == "hand" and len(args) == 2:
        hand(args[0], args[1])
    else:
        print(__doc__.strip())
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

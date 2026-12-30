"""Iron and coal, as rocks and as carried items: the ores found far from home.

They use the common boulder (see _rocks.py) and must be told apart from copper
and tin and from each other at game size:

    iron   dark slate stone with big rust-RED plates, blocky outline
    coal   PALE stone with glossy BLACK lumps
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

from . import _itemkit as kit
from . import _rocks

IRON_STONE = palette.mix("slate", "stone_dark", 0.35)
COAL_STONE = "stone_light"


def _chunk(radius, at, seed, body, top, under, n=6, squash=0.8):
    """A blunt, faceted lump: lighter where it looks up, darker below."""
    b = shapes.lathe([(radius * 0.8, 0.0), (radius, radius * 0.55), (radius * 0.55, radius * 1.5 * squash)], n=n, colour=body)
    b.jitter(radius * 0.16, seed=seed)
    b.rotate_y(seed * 37.0).rotate_x(12.0 - seed % 5 * 6.0)
    b.paint_facing("y", top, min_dot=0.6)
    b.paint_facing("-y", under, min_dot=0.3)
    return b.translate(at).set_vary(0.05)


def _iron(radius, at, seed):
    return _chunk(radius, at, seed, "iron_ore", "iron_ore_light", "iron_ore_dark", n=5)


def _coal(radius, at, seed):
    return _chunk(radius, at, seed, "coal", "coal_light", "black", n=6, squash=0.7)


def _rock(stone, vein, vein_dark, lump, notes):
    m = MeshBuilder()
    m.add(_rocks.boulder(stone, vein, vein_dark))
    for radius, angle, y, sink, seed in [
        (0.21, 310, 0.52, 0.06, 5),
        (0.18, 45, 0.40, 0.05, 11),
        (0.15, 100, 0.20, 0.05, 2),
        (0.14, 350, 0.20, 0.05, 8),
        (0.15, 215, 0.30, 0.05, 14),
    ]:
        m.add(lump(radius, _rocks.surface(angle, y, sink), seed))
    m.add(lump(0.10, (0.36, 0.0, 0.40), 21).flatten_below(0.0))
    m.add(_rocks.pebble(0.11, stone, (-0.36, 0.34), 4))
    return Model(m, notes=notes)


@register("rock_iron", kind="object")
def rock_iron():
    return _rock(IRON_STONE, "iron_ore", "iron_ore_dark", _iron, "iron ore rock; swap for rock_depleted when mined out")


@register("rock_coal", kind="object")
def rock_coal():
    return _rock(COAL_STONE, "coal", "coal_light", _coal, "coal rock; swap for rock_depleted when mined out")


def _pile(lump, notes):
    m = MeshBuilder()
    m.add(lump(0.20, (-0.03, 0.0, -0.06), 11).flatten_below(0.0))
    m.add(lump(0.15, (0.20, 0.0, 0.12), 23).flatten_below(0.0))
    m.add(lump(0.13, (-0.16, 0.0, 0.19), 31).flatten_below(0.0))
    return kit.resting(m, notes, icon_view=(35.0, 38.0), yaw=0.0)


@register("iron_ore", kind="item")
def iron_ore():
    return _pile(_iron, "blocky rust-red chunks; smelted with coal into an iron bar")


@register("coal", kind="item")
def coal():
    return _pile(_coal, "black lumps with grey facets; fuel for smelting iron")

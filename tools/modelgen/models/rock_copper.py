"""Copper rock: warm grey-brown stone with orange veins and round nuggets.

Outline: low and knobbly (round lumps). See _rocks.py for how the three rocks
relate.
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

from . import _rocks

STONE = _rocks.COPPER_STONE


def nugget(radius, at, seed):
    b = shapes.blob(radius, "copper_ore", seed=seed, lumpiness=0.14)
    b.paint_facing("y", palette.shade("copper_ore", 1.14), min_dot=0.55)
    b.paint_facing("-y", "copper_ore_dark", min_dot=0.3)
    return b.translate(at).set_vary(0.04)


@register("rock_copper", kind="object")
def build():
    m = MeshBuilder()
    m.add(_rocks.boulder(STONE, "copper_ore", "copper_ore_dark"))
    # Nuggets: half sunk into the stone. Three face the game camera (+X, +Z),
    # one crowns the rock, one sits behind so it is not bare from the back.
    spots = [
        # radius, compass angle (0 = +Z, 90 = +X), height, sink, seed
        (0.19, 300, 0.60, 0.02, 5),  # the crown, off centre
        (0.16, 40, 0.47, 0.03, 11),
        (0.14, 100, 0.24, 0.04, 2),
        (0.13, 345, 0.26, 0.04, 8),
        (0.14, 215, 0.36, 0.04, 14),
    ]
    for radius, angle, y, sink, seed in spots:
        m.add(nugget(radius, _rocks.surface(angle, y, sink), seed))
    # a loose lump of ore and a chip of stone on the ground
    loose = nugget(0.10, (0.36, 0.05, 0.40), 21)
    loose.flatten_below(0.0)
    m.add(loose)
    m.add(_rocks.pebble(0.11, STONE, (-0.36, 0.34), 4))
    return Model(m, notes="copper ore rock; swap for rock_copper_depleted (same stone) or rock_depleted (generic grey) when mined out; keep the Y rotation")

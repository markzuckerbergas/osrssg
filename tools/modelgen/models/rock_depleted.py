"""Mined-out rocks: the same boulder as the ore rocks with the ore dug out.

No lumps and no shards, so the outline is lower and plainer than both ore rocks,
and every face that carried ore is now a pit with a pale chipped rim and a dark
floor, with sharp rubble lying round the foot. See _rocks.py.

Three files, one shape:
- rock_depleted         neutral grey; the generic one, for either ore;
- rock_copper_depleted  the copper rock's warm grey-brown stone;
- rock_tin_depleted     the tin rock's dark cool stone.
Use the generic one everywhere, or the matching one per ore so the stone keeps
its colour and only the ore goes. Keep the ore rock's Y rotation when swapping.
"""

from modelgen import MeshBuilder, Model, palette, register

from . import _rocks


def depleted(stone, ore_name):
    stone = palette.srgb(stone)
    rim = palette.shade(palette.mix(stone, "stone_light", 0.6), 1.16)  # freshly broken stone is paler than the weathered skin
    floor = palette.mix(stone, "coal", 0.70)  # the sun lifts dark colours a lot: this has to be very dark to read as a hollow
    m = MeshBuilder()
    m.add(_rocks.boulder(stone, sockets=(rim, floor)))
    # the chip of stone every rock has, then rubble left by the pick
    m.add(_rocks.pebble(0.11, stone, (-0.36, 0.34), 4))
    m.add(_rocks.rubble(0.10, rim, (0.38, 0.35), 9))
    m.add(_rocks.rubble(0.075, rim, (0.43, 0.10), 13))
    m.add(_rocks.rubble(0.085, stone, (0.14, 0.44), 6))
    m.add(_rocks.rubble(0.07, rim, (-0.10, -0.43), 17))
    return Model(m, notes=f"mined-out rock ({ore_name}); same boulder as the ore rocks, ore faces cut out as pits; shown until the ore respawns")


@register("rock_depleted", kind="object")
def build():
    return depleted(_rocks.PLAIN_STONE, "generic grey stone, for either ore")


@register("rock_copper_depleted", kind="object")
def build_copper():
    return depleted(_rocks.COPPER_STONE, "the copper rock's stone")


@register("rock_tin_depleted", kind="object")
def build_tin():
    return depleted(_rocks.TIN_STONE, "the tin rock's stone")

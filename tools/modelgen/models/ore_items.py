"""Copper ore and tin ore as carried items: what a rock gives when mined.

They follow the two rock models, so a player learns one rule for both:

    copper_ore  ROUND orange-brown nuggets, a low knobbly pile
    tin_ore     ANGULAR silvery-grey chunks with flat chamfered tops, a taller cluster

Colour alone tells them apart (warm orange against cool grey metal), and the
outline does too, for anyone who cannot rely on the colour.
"""

from modelgen import MeshBuilder, palette, register, shapes

from . import _itemkit as kit


def nugget(radius, at, seed, squash=(1.0, 0.82, 1.0)):
    b = shapes.blob(radius, "copper_ore", seed=seed, lumpiness=0.2, squash=squash)
    # a warmer, lighter top; shade(copper_ore, 1.13) clipped the red channel to a flat salmon
    b.paint_facing("y", palette.mix("copper_ore", "bronze_light", 0.30), min_dot=0.55)
    b.paint_facing("-y", "copper_ore_dark", min_dot=-0.15)
    b.translate(at[0], radius * squash[1] * 0.80, at[1])
    return b.flatten_below(0.0)


@register("copper_ore", kind="item")
def copper_ore():
    m = MeshBuilder()
    # a chip of the warm host stone under the pile
    stone = shapes.blob(0.17, palette.mix("stone", "dirt", 0.45), seed=5, lumpiness=0.25, squash=(1.25, 0.6, 1.0))
    m.add(stone.translate(-0.17, 0.06, -0.10).flatten_below(0.0))
    # three nuggets: a big one, a middle one in front, a small one beside
    m.add(nugget(0.215, (-0.02, -0.02), seed=11))
    m.add(nugget(0.150, (0.19, 0.15), seed=23))
    m.add(nugget(0.115, (-0.14, 0.21), seed=31, squash=(1.0, 0.9, 1.0)))
    m.set_vary(0.07)
    return kit.resting(m, "round orange-brown nuggets; smelted with tin ore into a bronze bar", icon_view=(35.0, 40.0), yaw=0.0)


#: Tin in three values of cool grey: it must read as METAL, not as chalk or
#: quartz, so the body is a clear mid grey and only the facets that look up
#: are pale. (Under the game's warm sun anything paler washes out to white.)
TIN_TOP = "tin_ore"
TIN_BODY = "tin_ore_dark"
TIN_SHADE = palette.mix("iron", "iron_dark", 0.40)


def shard(height, across, at, lean, turn):
    """A blunt five-sided chunk: an angular lump with a chamfered, flat top
    (not a needle). Its faces are coloured by where they look once it is in
    place: up is pale, towards the game camera the grey body, towards +X and
    the back a clear step darker, so every chunk shows a light, a mid and a
    dark side."""
    r = across * 0.5
    s = shapes.lathe([(r * 0.84, 0.0), (r, height * 0.32), (r * 0.86, height * 0.74), (r * 0.42, height)], n=5, colour=TIN_BODY, cap_bottom=False)
    s.rotate_y(turn).rotate_x(lean[0]).rotate_z(lean[1])
    for f in s.faces:
        n = f.normal()
        if n[1] > 0.45:
            f.colour = palette.srgb(TIN_TOP)
        elif n[2] < 0.35 * abs(n[0]) or n[0] > 0.8:
            f.colour = palette.srgb(TIN_SHADE)
    s.translate(at[0], -0.02, at[1])
    return s.flatten_below(0.0)


@register("tin_ore", kind="item")
def tin_ore():
    m = MeshBuilder()
    # a chip of the dark host stone, big enough to show between and beside the chunks
    stone = shapes.blob(0.21, palette.mix("stone_dark", "slate", 0.40), seed=8, lumpiness=0.25, squash=(1.35, 0.5, 1.05))
    m.add(stone.translate(-0.10, 0.05, -0.10).flatten_below(0.0))
    # three chunks leaning a little apart, close enough to be one mass: tall
    # at the back, two shorter ones in front
    m.add(shard(0.42, 0.29, (0.00, -0.06), lean=(-5, 6), turn=10))
    m.add(shard(0.31, 0.25, (0.20, 0.10), lean=(10, -15), turn=40))
    m.add(shard(0.26, 0.23, (-0.13, 0.15), lean=(14, 15), turn=70))
    m.set_vary(0.06)
    return kit.resting(m, "blunt silvery-grey chunks; smelted with copper ore into a bronze bar", icon_view=(35.0, 34.0), yaw=0.0)

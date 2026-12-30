"""A campfire for cooking: a ring of stones, crossed logs, flames, and a pot
hanging from a spit. One tile.

The flames are three colours (ember, fire, yellow core) and keep their exact
colours. The spit runs along X, so the pot hangs in clear view from the game
camera and the flames show underneath it.
"""

import math

from modelgen import MeshBuilder, Model, palette, register, shapes

RING = 0.31  # radius of the stone ring
POST_X = 0.41
BAR_Y = 0.90


def flame(radius, height, colour, at, lean=(0.0, 0.0), turn=0.0):
    """A four-sided tongue of flame: widest a third of the way up."""
    f = shapes.lathe([(radius * 0.55, 0.0), (radius, height * 0.30), (0.0, height)], n=4, colour=colour, cap_bottom=False, phase=turn)
    f.rotate_x(lean[0]).rotate_z(lean[1])
    return f.translate(at).set_vary(0.0)


@register("cooking_fire", kind="object")
def build():
    m = MeshBuilder()

    # Scorched ground inside the ring.
    m.add(shapes.plate([(RING * math.sin(a), RING * math.cos(a)) for a in [i * math.tau / 7 for i in range(7)]], "soot", y=0.012).set_vary(0.0))

    # Ring of stones: seven, no two alike.
    for i in range(7):
        a = i * math.tau / 7 + 0.2
        w = 0.19 + 0.04 * ((i * 5) % 3)
        h = 0.11 + 0.03 * ((i * 7) % 3)
        col = ("stone", "stone_light", "stone_dark")[(i * 2) % 3]
        stone = shapes.box(w, h, 0.16, col, anchor="bottom", taper=0.72, skip=("bottom",))
        stone.rotate_y(math.degrees(a) + 90 + (i % 2) * 14)
        stone.shade_group(f"stone{i}")
        m.add(stone.translate(RING * math.sin(a), 0.0, RING * math.cos(a)))

    # Three logs crossed over the middle, charred where they meet.
    for i, ang in enumerate((20, 80, 140)):
        a = math.radians(ang)
        dx, dz = math.sin(a) * 0.27, math.cos(a) * 0.27
        log = shapes.beam((-dx, 0.065, -dz), (dx, 0.14, dz), across=0.11, colour="bark_dark", n=4, cap_colour="wood_cut", roll=20 * i)
        m.add(log.shade_group(f"log{i}"))

    # Flames: ember red outside and low, orange in the middle, yellow at the
    # heart on the side the camera sees.
    m.add(flame(0.20, 0.56, "fire", (0.0, 0.10, 0.0), turn=20))
    m.add(flame(0.14, 0.40, "ember", (-0.15, 0.08, -0.07), lean=(-8, 16), turn=50))
    m.add(flame(0.13, 0.36, "ember", (0.12, 0.08, -0.15), lean=(-16, -12), turn=10))
    m.add(flame(0.13, 0.42, "fire_core", (0.08, 0.10, 0.10), lean=(6, -6), turn=45))
    m.add(flame(0.10, 0.30, "fire", (-0.12, 0.09, 0.15), lean=(14, 12), turn=30))

    # The spit: two forked posts and a bar.
    for s in (1, -1):
        x = s * POST_X
        m.add(shapes.beam((x * 1.04, 0.0, 0.0), (x, BAR_Y - 0.02, 0.0), across=0.075, colour="wood_dark", n=4, cap=False))
        for dz in (0.09, -0.09):  # the fork
            m.add(shapes.beam((x, BAR_Y - 0.06, 0.0), (x, BAR_Y + 0.11, dz), across=0.06, across_end=0.045, colour="wood_dark", n=3, cap=False))
    m.add(shapes.beam((-POST_X - 0.07, BAR_Y, 0.0), (POST_X + 0.07, BAR_Y, 0.0), across=0.06, colour="wood", n=4, cap_colour="wood_cut"))

    # The pot: black iron, a pale rim, something warm inside.
    pot_top = 0.74
    pot = shapes.lathe([(0.0, pot_top - 0.24), (0.15, pot_top - 0.19), (0.19, pot_top - 0.08), (0.16, pot_top)], n=6, colours=["coal", "iron_dark", "iron_dark"], cap_top=False)
    m.add(pot.set_vary(0.04))
    ring = shapes._ring(6, 0.16, 0.16, pot_top, 0.0)
    inner = shapes._ring(6, 0.115, 0.115, pot_top, 0.0)
    for i in range(6):
        j = (i + 1) % 6
        m.face([ring[i], ring[j], inner[j], inner[i]], "iron", outward=(0, 1, 0), key="potrim")
    m.face(inner, "meat_cooked", outward=(0, 1, 0), vary=0.0)
    # the hook it hangs from
    m.add(shapes.beam((0.0, pot_top, 0.0), (0.0, BAR_Y, 0.0), across=0.035, colour="iron_dark", n=3, cap=False))

    m.flatten_below(0.0)
    return Model(m, notes="cooking fire with a pot on a spit; flame colours are plain vertex colour; the spit runs along X")

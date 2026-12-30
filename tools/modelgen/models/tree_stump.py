"""What is left of a tree after it is cut, until it regrows.

The bark IS the trunk of tree.py cut off at TOP (same profile, same six sides,
taken from that module), so swapping the tree for the stump moves nothing. The pale cut top is the
whole point: it is what the game camera sees.
"""

from modelgen import MeshBuilder, Model, register, shapes

from . import tree

TOP = 0.40  # height of the cut on the low side


@register("tree_stump", kind="object")
def build():
    m = MeshBuilder()

    # Bark: the tree's own trunk profile up to the cut.
    n = tree.TRUNK_SIDES
    r_top = tree.trunk_radius(TOP)
    profile = [p for p in tree.TRUNK if p[1] < TOP] + [(r_top, TOP)]
    bark = shapes.lathe(profile, n=n, colours=["bark_dark"] + ["bark"] * (len(profile) - 2), cap_bottom=False, cap_top=False)
    bark.set_vary(0.08)
    m.add(bark)

    # The cut: a rim of sapwood, a darker heart, the whole thing tilted a
    # little (nobody saws level) by raising the back edge.
    def tilt(p):
        return (p[0], p[1] + 0.07 * (r_top - p[2]) / (2 * r_top) + 0.03 * (p[0] + r_top) / (2 * r_top), p[2])

    outer = shapes._ring(n, r_top, r_top, TOP, 0.0)
    mid = shapes._ring(n, r_top - 0.05, r_top - 0.05, TOP, 0.0)
    inner = shapes._ring(n, r_top * 0.4, r_top * 0.4, TOP, 0.0)
    top = MeshBuilder()
    for i in range(n):
        j = (i + 1) % n
        # the bark's top edge follows the tilt: a strip from the level ring up to the cut
        top.face([outer[i], outer[j], tilt(outer[j]), tilt(outer[i])], "bark", interior=(0.0, 0.2, 0.0))
        top.face([tilt(outer[i]), tilt(outer[j]), tilt(mid[j]), tilt(mid[i])], "wood_light", outward=(0.0, 1.0, 0.0), key="rim")
        top.face([tilt(mid[i]), tilt(mid[j]), tilt(inner[j]), tilt(inner[i])], "wood_cut", outward=(0.0, 1.0, 0.0), key="sap")
    top.face([tilt(p) for p in inner], "wood", outward=(0.0, 1.0, 0.0), key="heart")
    m.add(top)

    # Three roots, uneven, running out over the tile.
    for (x, z), length, across in (((0.80, 0.60), 0.50, 0.17), ((-0.90, 0.35), 0.46, 0.15), ((0.15, -1.0), 0.42, 0.14)):
        d = (x * x + z * z) ** 0.5
        ux, uz = x / d, z / d
        root = shapes.beam(
            (ux * 0.16, 0.16, uz * 0.16),
            (ux * length, -0.03, uz * length),
            across=across,
            across_end=0.07,
            colour="bark_dark",
            n=4,
            cap=False,
        )
        root.flatten_below(0.0)
        root.set_vary(0.08)
        m.add(root)

    # A sprout on the cut side: the promise that it grows back.
    # The stem is capped (an open end shows the culled inside from above); the
    # cap at its foot faces the ground and is dropped.
    sprout = shapes.beam((0.0, 0.0, 0.0), (0.03, 0.20, 0.02), across=0.045, colour="leaf", n=3, cap=True)
    sprout.remove_facing("-y", min_dot=0.9)
    leaf_a = shapes.lathe([(0.0, 0.0), (0.055, 0.07), (0.0, 0.17)], n=3, colour="leaf_light").rotate_z(-55).translate(0.03, 0.18, 0.02)
    leaf_b = shapes.lathe([(0.0, 0.0), (0.05, 0.06), (0.0, 0.14)], n=3, colour="leaf_sun").rotate_z(50).translate(0.03, 0.19, 0.02)
    twig = MeshBuilder().add(sprout, leaf_a, leaf_b).rotate_y(40).translate(0.32, 0.02, 0.24)
    m.add(twig)

    return Model(m, notes="cut tree; same foot as tree.glb, swap in place while the tree regrows")

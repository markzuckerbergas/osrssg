"""Two daisies and a leaf: ground clutter for scattering. 40 triangles.

White petals with a gold heart: the strongest contrast there is against grass.
The heads are tipped towards the game camera so their tops show.
"""

from modelgen import MeshBuilder, Model, register, shapes


def daisy(n, height, radius, at, tip_x, tip_z, turn):
    m = MeshBuilder()
    # head: a shallow dish. Underside a cone down to the stem, petals sloping
    # up to a flat gold heart.
    head = shapes.lathe(
        [(0.0, -0.05), (radius, 0.0), (radius * 0.45, 0.045)],
        n=n,
        colours=["cloth_cream", "white"],
        cap_top=False,
        phase=turn,
    )
    heart = shapes.plate([(x, z) for x, z in shapes.regular_outline(n, radius * 0.45, turn)], "gold", y=0.045)
    head.add(heart).set_vary(0.02)
    head.rotate_x(tip_x).rotate_z(tip_z).translate(0.0, height, 0.0)
    # stem: a three-sided spike, thick at the ground
    stem = shapes.cone(3, height - 0.02, radius=0.04, colour="leaf", cap_bottom=False)
    m.add(stem, head)
    return m.translate(at)


@register("flower", kind="object")
def build():
    m = MeshBuilder()
    m.add(daisy(5, 0.31, 0.135, (0.03, 0.0, -0.03), 16, -16, 0))
    m.add(daisy(4, 0.19, 0.105, (-0.10, 0.0, 0.11), 20, -8, 45))
    # one leaf lying out to the side, as two thin triangles back to back
    tip, a, b = (0.21, 0.035, 0.10), (0.05, 0.11, 0.07), (0.07, 0.0, -0.02)
    m.face([a, b, tip], "leaf_light", outward=(0.0, 1.0, 0.0))
    m.face([a, b, tip], "leaf", outward=(0.0, -1.0, 0.0))
    return Model(m, notes="decorative flowers; no gameplay; scatter with a random turn about Y")

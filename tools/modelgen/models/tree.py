"""A broadleaf tree: a tall flared trunk under a compact clump of leafy lobes.

One tile of footprint (the trunk). The canopy is a cluster of lumps round a
central mass rather than a stack of plates: dark lobes low and to the sides,
the lightest one on top, each a full palette step from its neighbours so they
stay apart at game size.

The canopy is carried HIGH on purpose. The game camera looks down from
(5, 5, 5), so anything low over the trunk covers whoever stands on the tiles
behind it. The lobes to screen-left and screen-right (the ones that would cover
a unit on the tile at -X or at -Z) sit at y 2.5 and above; only the lobes on
the camera's own axis hang lower. No leaf is lower than LEAF_MIN_Y or further
from the trunk's axis than LEAF_MAX_R (both checked when the model is built).
Measured with a z-buffer from the game camera: a 1.7 character on the -X or -Z
tile is 96 to 98 % visible. The tile diagonally behind (-X and -Z) is still
covered from the thighs up: at this camera angle no tree of this height can
avoid that, the game has to (fade the tree or outline the unit).
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

LEAF_MIN_Y = 1.80  # nothing leafy below this
LEAF_MAX_R = 1.00  # nothing leafy further than this from the axis

#: The trunk, as (radius, y) from the ground up. tree_stump.py cuts the same
#: profile off at its own height, so the swap does not make the base jump.
TRUNK = [(0.38, 0.0), (0.29, 0.17), (0.23, 1.00), (0.19, 2.25)]
TRUNK_SIDES = 6


def trunk_radius(y):
    """Radius of the trunk at height y (for the stump)."""
    for (r0, y0), (r1, y1) in zip(TRUNK, TRUNK[1:]):
        if y0 <= y <= y1:
            return r0 + (r1 - r0) * (y - y0) / (y1 - y0)
    return TRUNK[-1][0]


@register("tree", kind="object")
def build():
    m = MeshBuilder()

    # Trunk: six sides, flared at the foot. Open at both ends: the foot is on
    # the ground and the top is inside the canopy.
    trunk = shapes.lathe(TRUNK, n=TRUNK_SIDES, colours=["bark_dark", "bark", "bark"], cap_bottom=False, cap_top=False)
    trunk.set_vary(0.07)
    m.add(trunk)
    # One stub of a branch, pointing to screen-right in the game view (+X, -Z)
    # and below the leaves, so the outline is not symmetrical. Kept short: a long
    # one would lie across a unit standing on the -Z tile.
    m.add(shapes.beam((0.08, 1.12, -0.08), (0.30, 1.50, -0.30), across=0.15, across_end=0.10, colour="bark_light", n=4))

    # Canopy lobes: radius, colour, seed, centre, squash.
    lobes = [
        (0.68, "leaf", 12, (0.00, 2.66, 0.00), (1.0, 0.88, 1.0)),  # the central mass
        (0.40, "leaf_deep", 4, (-0.40, 2.52, 0.36), (1.0, 0.74, 1.0)),  # screen-left, carried high
        (0.40, "leaf_dark", 21, (0.42, 2.58, -0.36), (1.0, 0.74, 1.0)),  # screen-right, carried high
        (0.40, "leaf_dark", 9, (0.26, 2.20, 0.28), (1.0, 0.74, 1.0)),  # low, towards the camera
        (0.38, "leaf_deep", 17, (-0.28, 2.30, -0.30), (1.0, 0.74, 1.0)),  # low, behind, so the back is not flat
        (0.44, "leaf_light", 7, (-0.06, 3.00, 0.04), (1.0, 0.82, 1.0)),  # the crown
        (0.34, "leaf_light", 30, (0.28, 2.86, 0.26), (1.0, 0.80, 1.0)),  # a sunlit shoulder
    ]
    canopy = MeshBuilder()
    for radius, colour, seed, at, squash in lobes:
        lobe = shapes.blob(radius, colour, seed=seed, lumpiness=0.15, squash=squash)
        # sunlit caps: faces that look up are a step lighter than their lobe,
        # faces that look down a step darker, so each lobe keeps its own value
        lobe.paint_facing("y", palette.shade(colour, 1.15), min_dot=0.75)
        lobe.paint_facing("-y", palette.shade(colour, 0.84), min_dot=0.5)
        canopy.add(lobe.translate(at))

    # The promise in the docstring, enforced.
    low = min(p[1] for f in canopy.faces for p in f.points)
    reach = max((p[0] ** 2 + p[2] ** 2) ** 0.5 for f in canopy.faces for p in f.points)
    if low < LEAF_MIN_Y - 1e-6 or reach > LEAF_MAX_R + 1e-6:
        raise ValueError(f"tree canopy out of its envelope: lowest leaf {low:.3f} (min {LEAF_MIN_Y}), reach {reach:.3f} (max {LEAF_MAX_R})")
    m.add(canopy)

    return Model(
        m,
        notes=f"broadleaf tree; chop target is the trunk; no leaf below y = {LEAF_MIN_Y} or further than {LEAF_MAX_R} from the axis (lowest {low:.2f}, reach {reach:.2f}); "
        "units on the tile diagonally behind (-X -Z) are still covered from the thighs up: fade the tree or outline the unit",
    )

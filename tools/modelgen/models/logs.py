"""Logs: a small stack of three cut logs, two on the ground and one on top.

Dark bark round the sides, pale cut wood on the ends with a darker heart: the
pale ends are what says "logs" at game size, so the stack is turned to show
them to the game camera (which looks from +X, +Z).
"""

from modelgen import MeshBuilder, palette, register, shapes

from . import _itemkit as kit

RADIUS = 0.15  # to the corners of the six-sided section


def log(length, bark, seed):
    """One log lying along X, resting on y = 0, its ends at x = -length/2 and +length/2."""
    m = shapes.prism(6, length, radius=RADIUS, colour=bark, cap_bottom=False, cap_top=False)
    m.set_vary(0.09)
    # The ends: a ring of pale sapwood round a darker heart, slightly domed.
    for y, out in ((0.0, -1.0), (length, 1.0)):
        ring = shapes.lathe(
            [(RADIUS, 0.0), (RADIUS * 0.52, 0.012), (0.0, 0.012)],
            n=6,
            colours=["wood_cut", "wood"],
            cap_bottom=False,
        )
        ring.shade_group(f"end{seed}{out}")
        if out < 0.0:
            ring.scale(1.0, -1.0, 1.0)
        m.add(ring.translate(0.0, y, 0.0))
    m.translate(0.0, -length * 0.5, 0.0).rotate_z(-90)
    return m.snap_to_ground()


@register("logs", kind="item")
def build():
    m = MeshBuilder()
    flat = RADIUS * 0.866  # centre height of a log lying on a flat side
    # two on the ground, a little out of line with each other
    m.add(log(0.60, "bark_dark", 1).rotate_y(4).translate(0.02, 0.0, 0.15))
    m.add(log(0.56, "bark_dark", 2).rotate_y(-5).translate(-0.03, 0.0, -0.15))
    # one in the groove between them, lighter, pushed towards the camera end
    top = log(0.58, palette.mix("bark", "bark_light", 0.4), 3).rotate_x(30).snap_to_ground()
    m.add(top.rotate_y(-2).translate(0.05, flat * 2.0 - 0.045, 0.0))
    return kit.resting(m, "three cut logs; chopped from a tree, burnt to cook meat", icon_view=(-59.0, 32.0), yaw=-14.0)

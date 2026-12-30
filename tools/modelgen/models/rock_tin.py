"""Tin rock: cool grey stone with pale silvery veins and pointed shards.

Outline: taller and spiky (angular shards). See _rocks.py for how the three
rocks relate.
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

from . import _rocks

STONE = _rocks.TIN_STONE  # dark and cool, so the pale ore stands out


def shard(radius, height, at, lean_x=0.0, lean_z=0.0, turn=0.0, closed=False):
    """A stubby four-sided crystal: straight sides, then a point. `closed` gives
    it a base, for one that is not sunk into the rock."""
    s = shapes.lathe([(radius, 0.0), (radius * 0.86, height * 0.55), (0.0, height)], n=4, colour="tin_ore", cap_bottom=closed)
    if closed:
        s.paint_facing("-y", "tin_ore_dark", min_dot=0.9)
    s.paint_facing("-x", "tin_ore_dark", min_dot=0.2)
    s.paint_facing("-z", "tin_ore_dark", min_dot=0.5)
    s.paint("steel_edge", lambda f: f.centroid()[1] > height * 0.6 and f.normal()[0] + f.normal()[2] > 0.3)
    s.rotate_y(turn).rotate_x(lean_x).rotate_z(lean_z)
    return s.translate(at).set_vary(0.03)


@register("rock_tin", kind="object")
def build():
    m = MeshBuilder()
    m.add(_rocks.boulder(STONE, "tin_ore", "tin_ore_dark"))
    spots = [
        # radius, height, compass angle, y on the rock, sink, lean about x, lean about z, turn
        (0.15, 0.48, 330, 0.50, 0.12, -4, 6, 20),  # the tall one: the peak of the outline
        (0.12, 0.36, 290, 0.50, 0.10, -10, 30, 45),  # its neighbour, leaning away: one cluster, not two ears
        (0.12, 0.32, 60, 0.44, 0.10, 20, -30, 50),
        (0.11, 0.30, 105, 0.22, 0.10, 8, -48, 10),
        (0.11, 0.30, 350, 0.22, 0.10, 46, 6, 35),
        (0.13, 0.24, 195, 0.24, 0.10, -62, 18, 0),  # behind: low on the flank and lying well over, so the back view has no second ear
    ]
    for radius, height, angle, y, sink, lx, lz, turn in spots:
        m.add(shard(radius, height, _rocks.surface(angle, y, sink), lx, lz, turn))
    # a broken-off shard and a chip of stone on the ground
    loose = shard(0.08, 0.22, (0.25, 0.06, 0.41), 0, -82, 40, closed=True)  # lying on its side: its base shows
    loose.flatten_below(0.0)
    m.add(loose)
    m.add(_rocks.pebble(0.11, STONE, (-0.36, 0.34), 4))
    return Model(m, notes="tin ore rock; swap for rock_tin_depleted (same stone) or rock_depleted (generic grey) when mined out; keep the Y rotation")

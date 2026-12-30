"""Shared by the three rock models: one boulder, dressed three ways.

rock_copper, rock_tin and the depleted rocks are the SAME boulder (so mining one
out does not make the rock jump), told apart at game size by two things at once:

- colour: warm grey-brown stone with orange copper / cool grey stone with pale
  silvery tin / stone with dark, empty sockets;
- outline: copper grows ROUND lumps (a low, knobbly outline), tin grows POINTED
  shards (a taller, spiky outline), the depleted rock is the bare boulder.

A depleted rock is the boulder with its seven ore faces CUT OUT: each becomes a
pit with a pale, freshly chipped rim and a dark floor, so it reads as dug out
and not as a rock with a shadow on it. There are three of them: rock_depleted
(neutral grey, the generic one) and rock_copper_depleted / rock_tin_depleted,
which keep the host stone of their ore rock so that only the ore disappears.
"""

import math

from modelgen import MeshBuilder, palette, shapes
from modelgen.mesh import _hash01
from modelgen.vec import polygon_normal, v_add, v_centroid, v_norm, v_scale, v_sub

#: Host stone of the copper rock (warm grey-brown) and of the tin rock (dark, cool).
COPPER_STONE = palette.mix("stone", "dirt", 0.42)
TIN_STONE = palette.mix("stone_dark", "slate", 0.40)
#: Host stone of the generic depleted rock: a neutral grey between the two.
PLAIN_STONE = palette.mix("stone", "stone_dark", 0.75)

SOCKET_PULL = (0.22, 0.62)  # each corner of a pit's floor is pulled this fraction of the way in (varies per corner)
SOCKET_DEPTH = 0.07  # and sunk this far into the rock

SIDES = 7
# (radius, y) from the ground up; jittered afterwards
PROFILE = [(0.47, 0.0), (0.46, 0.17), (0.39, 0.40), (0.25, 0.57), (0.0, 0.64)]
PHASE = 20.0

#: Faces of the boulder that carry ore, as (band from the ground, segment). The
#: segments are counted from PHASE degrees round from +Z towards +X, so 0..2
#: look at the game camera. Two streaks: one climbing the camera side, one behind.
VEINS = [(0, 0), (1, 1), (2, 1), (2, 2), (1, 4), (2, 5), (0, 5)]


def _segment(p):
    """Which of the SIDES segments a point's direction falls in."""
    a = math.degrees(math.atan2(p[0], p[2])) - PHASE
    return int((a % 360.0) // (360.0 / SIDES))


def _band(y):
    for i in range(len(PROFILE) - 1):
        if y < PROFILE[i + 1][1]:
            return i
    return len(PROFILE) - 2


def boulder(stone, vein=None, vein_dark=None, seed=3, sockets=None):
    """The common rock. `stone` is the host colour; `vein` (and `vein_dark`,
    used on every other vein face) paint the ore-bearing faces. With
    `sockets=(rim colour, floor colour)` the ore faces are cut out instead:
    see `_socket`. The outline is the same either way."""
    m = shapes.lathe(PROFILE, n=SIDES, colour=stone, phase=PHASE, cap_bottom=False)
    # tag the faces before they are jittered out of their neat bands
    tags = [(_band(f.centroid()[1]), _segment(f.centroid())) for f in m.faces]
    m.tint_by_height(0.84, 1.12)
    ore_faces = []
    for f, tag in zip(m.faces, tags):
        if tag in VEINS:
            ore_faces.append(f)
            if vein is not None:
                f.colour = palette.srgb(vein if (VEINS.index(tag) % 2 == 0 or vein_dark is None) else vein_dark)
                f.vary = 0.03
    m.jitter(0.055, seed=seed)
    # lean it: one shoulder higher than the other, so it is not a turned shape
    for f in m.faces:
        f.points = [(p[0], p[1] * (1.0 + 0.22 * p[0] - 0.10 * p[2]), p[2]) for p in f.points]
    m.flatten_below(0.0)
    for f in m.faces:
        if f.vary is None:
            f.vary = 0.07
    if sockets is not None:
        ore_ids = {id(f) for f in ore_faces}
        cut = [f for f in m.faces if id(f) in ore_ids]
        m.faces = [f for f in m.faces if id(f) not in ore_ids]
        _dig(m, [f.points for f in cut], *sockets)
    return m


def _dig(m, faces, rim, floor):
    """Replaces the ore faces by pits. Faces that share an edge become ONE pit
    (no wall between them), so the rock shows a few irregular gouges and not a
    row of square windows. Walls are in the pale `rim` colour (freshly broken
    stone) and slope down to the sunken `floor`. The outer edge of every pit is
    the old faces' edge, so the boulder stays closed and keeps its outline."""

    def key(p):
        return (round(p[0], 5), round(p[1], 5), round(p[2], 5))

    normals = [polygon_normal(pts) for pts in faces]
    centres = [v_centroid(pts) for pts in faces]
    touching = {}  # vertex -> the pit faces that use it
    edges = {}  # undirected edge -> how many pit faces use it
    for k, pts in enumerate(faces):
        for i, p in enumerate(pts):
            touching.setdefault(key(p), []).append(k)
            e = tuple(sorted((key(p), key(pts[(i + 1) % len(pts)]))))
            edges[e] = edges.get(e, 0) + 1

    def sunk(p):
        ks = touching[key(p)]
        n = v_norm(v_centroid([normals[k] for k in ks]))
        target = v_centroid([centres[k] for k in ks])
        # an uneven pull per corner: a gouge, not a neat rectangular recess
        pull = SOCKET_PULL[0] + (SOCKET_PULL[1] - SOCKET_PULL[0]) * _hash01("pit", *key(p))
        return v_sub(v_add(p, v_scale(v_sub(target, p), pull)), v_scale(n, SOCKET_DEPTH))

    for k, pts in enumerate(faces):
        inner = [sunk(p) for p in pts]
        for i in range(len(pts)):
            j = (i + 1) % len(pts)
            if edges[tuple(sorted((key(pts[i]), key(pts[j]))))] > 1:
                continue  # shared with the next pit face: the floor runs through
            mid = v_scale(v_add(pts[i], pts[j]), 0.5)
            # a wall faces out of the rock and in towards the middle of the pit
            m.face([pts[i], pts[j], inner[j], inner[i]], rim, outward=v_add(v_scale(normals[k], 0.6), v_sub(centres[k], mid)), vary=0.05)
        m.face(inner, floor, outward=normals[k], vary=0.03)


def rubble(radius, colour, at, seed):
    """A sharp chip knocked off by the pick: lighter than the rock it came from."""
    b = shapes.blob(radius, colour, seed=seed, lumpiness=0.30, squash=(1.0, 0.62, 0.8))
    b.paint_facing("y", palette.shade(colour, 1.14), min_dot=0.5)
    b.translate(at[0], radius * 0.30, at[1])
    b.flatten_below(0.0)
    return b.set_vary(0.05)


def pebble(radius, colour, at, seed):
    """A small stone lying beside the boulder."""
    b = shapes.blob(radius, colour, seed=seed, lumpiness=0.22, squash=(1.0, 0.7, 1.0))
    b.paint_facing("y", palette.shade(colour, 1.12), min_dot=0.6)
    b.translate(at[0], radius * 0.35, at[1])
    b.flatten_below(0.0)
    return b.set_vary(0.06)


def surface(angle_deg, y, sink=0.0):
    """A point on the (unjittered) boulder at a compass angle (0 = +Z, 90 = +X)
    and height, pulled `sink` towards the axis."""
    r = 0.0
    for (r0, y0), (r1, y1) in zip(PROFILE, PROFILE[1:]):
        if y0 <= y <= y1:
            r = r0 + (r1 - r0) * (y - y0) / (y1 - y0)
            break
    r = max(r * math.cos(math.pi / SIDES) - sink, 0.0)
    a = math.radians(angle_deg)
    lean = 1.0 + 0.22 * r * math.sin(a) - 0.10 * r * math.cos(a)
    return (r * math.sin(a), y * lean, r * math.cos(a))

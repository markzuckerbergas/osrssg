"""Primitive shapes. Every function returns a NEW MeshBuilder, wound outward,
that you then move into place and merge:

    m.add(shapes.box(0.4, 0.2, 0.4, "stone", anchor="bottom").translate(0, 0.5, 0))

Shared conventions
- `colour`: a palette name, "#rrggbb", or an sRGB tuple.
- `anchor`: where the origin sits vertically: "bottom" (stands on y = 0),
  "center", or "top".
- Round things are n-sided. A vertex points to +Z unless `flat_front=True`,
  which turns the shape half a step so a flat side faces +Z.
- `radius` is the distance to the corners. `across` is the distance between
  opposite flat sides (give one or the other): a 4-sided prism with
  across=0.2 and flat_front=True is a 0.2 x 0.2 square post.
- Named faces of a box: top (+Y), bottom (-Y), front (+Z), back (-Z),
  left (+X, the model's left), right (-X).
"""

import math

from .mesh import MeshBuilder, MeshError, _hash01
from .vec import Y, polygon_normal, q_between, v_add, v_centroid, v_cross, v_dot, v_len, v_norm, v_scale, v_sub


def _y_range(height, anchor):
    if anchor == "bottom":
        return 0.0, height
    if anchor == "top":
        return -height, 0.0
    if anchor == "center":
        return -height * 0.5, height * 0.5
    raise MeshError(f"anchor must be bottom, center or top, not {anchor!r}")


def _pair(v):
    if isinstance(v, (tuple, list)):
        return float(v[0]), float(v[1])
    return float(v), float(v)


def _radius(n, radius, across):
    """-> (rx, rz) corner radii."""
    if (radius is None) == (across is None):
        raise MeshError("give exactly one of radius= or across=")
    if radius is not None:
        return _pair(radius)
    ax, az = _pair(across)
    k = 0.5 / math.cos(math.pi / n)
    return ax * k, az * k


def _ring(n, rx, rz, y, phase_deg):
    out = []
    for i in range(n):
        a = math.radians(phase_deg) + 2.0 * math.pi * i / n
        out.append((rx * math.sin(a), y, rz * math.cos(a)))
    return out


# ------------------------------------------------------------------- boxes


def box(sx, sy, sz, colour=None, anchor="center", taper=1.0, bevel=0.0, colours=None, skip=()):
    """A box sx wide (X), sy tall (Y), sz deep (Z).

    taper: scale of the TOP face relative to the bottom, one number or (x, z).
           0.7 gives a trunk or a plinth, 0 a pyramid, more than 1 a flare.
    bevel: chamfers all 12 edges by this distance (44 triangles instead of 12).
           Use it on hero pieces only; at game size a taper reads better.
    colours: {"top": ..., "front": ...} overrides for named faces.
    skip: names of faces to leave out, e.g. ("bottom",) for things on the ground.
    """
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    colours = colours or {}
    y0, y1 = _y_range(sy, anchor)
    tx, tz = _pair(taper)
    hx, hz = sx * 0.5, sz * 0.5
    span = max(y1 - y0, 1e-12)

    def tapered(p):
        t = (p[1] - y0) / span
        return (p[0] * (1.0 + (tx - 1.0) * t), p[1], p[2] * (1.0 + (tz - 1.0) * t))

    names = {
        (0, 1): "left",
        (0, -1): "right",
        (1, 1): "top",
        (1, -1): "bottom",
        (2, 1): "front",
        (2, -1): "back",
    }
    half = (hx, (y1 - y0) * 0.5, hz)
    cy = (y0 + y1) * 0.5
    b = min(max(bevel, 0.0), min(half) * 0.999)
    centre = (0.0, cy, 0.0)

    def corner(signs, flat_axis):
        """Corner of the face perpendicular to flat_axis, inset by the bevel on the other axes."""
        p = [0.0, 0.0, 0.0]
        for a in range(3):
            p[a] = signs[a] * (half[a] if a == flat_axis else half[a] - b)
        return tapered((p[0], p[1] + cy, p[2]))

    # six faces
    for axis in range(3):
        u, v = [a for a in range(3) if a != axis]
        for sign in (1, -1):
            name = names[(axis, sign)]
            if name in skip:
                continue
            pts = []
            for su, sv in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                s = [0, 0, 0]
                s[axis], s[u], s[v] = sign, su, sv
                pts.append(corner(s, axis))
            out = [0.0, 0.0, 0.0]
            out[axis] = float(sign)
            m.face(pts, colours.get(name), outward=tuple(out))
    if b > 0.0:
        # twelve edge strips
        for axis in range(3):  # the edge runs along this axis
            u, v = [a for a in range(3) if a != axis]
            for su in (1, -1):
                for sv in (1, -1):
                    pts = []
                    for sa, flat in ((-1, u), (1, u), (1, v), (-1, v)):
                        s = [0, 0, 0]
                        s[axis], s[u], s[v] = sa, su, sv
                        pts.append(corner(s, flat))
                    out = [0.0, 0.0, 0.0]
                    out[u], out[v] = float(su), float(sv)
                    name_u, name_v = names[(u, su)], names[(v, sv)]
                    if name_u in skip and name_v in skip:
                        continue
                    m.face(pts, colours.get("bevel"), outward=tuple(out))
        # eight corner triangles
        for sx_ in (1, -1):
            for sy_ in (1, -1):
                for sz_ in (1, -1):
                    s = [sx_, sy_, sz_]
                    pts = [corner(s, a) for a in range(3)]
                    m.face(pts, colours.get("bevel"), outward=(float(sx_), float(sy_), float(sz_)))
    return m


def wedge(sx, sy, sz, colour=None, anchor="bottom", colours=None, skip=()):
    """A ramp: full height sy at the BACK (-Z), running down to nothing at the
    front (+Z). Faces: slope, bottom, back, left, right."""
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    colours = colours or {}
    y0, y1 = _y_range(sy, anchor)
    hx, hz = sx * 0.5, sz * 0.5
    a, b = (-hx, y0, -hz), (hx, y0, -hz)
    c, d = (hx, y0, hz), (-hx, y0, hz)
    e, f = (-hx, y1, -hz), (hx, y1, -hz)
    inside = (0.0, y0 + (y1 - y0) / 3.0, -hz / 3.0)
    parts = {
        "bottom": [a, b, c, d],
        "back": [a, b, f, e],
        "slope": [d, c, f, e],
        "left": [b, c, f],
        "right": [a, d, e],
    }
    for name, pts in parts.items():
        if name not in skip:
            m.face(pts, colours.get(name), interior=inside)
    return m


def gable(sx, sy, sz, colour=None, anchor="bottom", colours=None, skip=(), overhang=0.0):
    """A triangular prism with its ridge along Z: a pitched roof sx wide, sy
    tall, sz long. Faces: left (the +X slope), right, front, back, bottom."""
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    colours = colours or {}
    y0, y1 = _y_range(sy, anchor)
    hx, hz = sx * 0.5, sz * 0.5 + overhang
    a, b = (-hx, y0, -hz), (hx, y0, -hz)
    c, d = (hx, y0, hz), (-hx, y0, hz)
    r0, r1 = (0.0, y1, -hz), (0.0, y1, hz)
    inside = (0.0, y0 + (y1 - y0) / 3.0, 0.0)
    parts = {
        "bottom": [a, b, c, d],
        "left": [b, c, r1, r0],
        "right": [a, d, r1, r0],
        "front": [d, c, r1],
        "back": [a, b, r0],
    }
    for name, pts in parts.items():
        if name not in skip:
            m.face(pts, colours.get(name), interior=inside)
    return m


def pyramid(sx, sy, sz, colour=None, anchor="bottom", skip=()):
    """A four-sided pyramid on an sx by sz base."""
    return box(sx, sy, sz, colour, anchor=anchor, taper=0.0, skip=skip)


# ---------------------------------------------------- prisms and revolved


def lathe(profile, n=8, colour=None, colours=None, phase=0.0, flat_front=False, cap_bottom=True, cap_top=True, squash=(1.0, 1.0)):
    """Revolves a profile around the Y axis in n segments.

    profile: [(radius, y), ...] listed from the BOTTOM of the object to the top
             (the solid is on the axis side of the line). A radius of 0 closes
             the end in a point; otherwise the end is capped (unless told not to).
    colours: one colour per profile segment (len(profile) - 1), for bands.
    squash:  (x, z) factors for an oval cross-section.
    """
    if n < 3:
        raise MeshError("a lathe needs at least 3 segments")
    if len(profile) < 2:
        raise MeshError("a lathe profile needs at least 2 points")
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    if flat_front:
        phase = phase + 180.0 / n
    qx, qz = squash
    rings = [_ring(n, r * qx, r * qz, y, phase) for r, y in profile]
    for s in range(len(profile) - 1):
        (r0, y0), (r1, y1) = profile[s], profile[s + 1]
        col = None if colours is None else colours[s]
        dr, dy = r1 - r0, y1 - y0
        if abs(dr) < 1e-12 and abs(dy) < 1e-12:
            continue
        for i in range(n):
            j = (i + 1) % n
            pts = [rings[s][i], rings[s][j], rings[s + 1][j], rings[s + 1][i]]
            # outward normal of the surface of revolution at the middle of this panel
            mid = math.radians(phase) + 2.0 * math.pi * (i + 0.5) / n
            out = (dy * math.sin(mid) * qz, -dr, dy * math.cos(mid) * qx)
            m.face(pts, col, outward=out)
    r_first, y_first = profile[0]
    r_last, y_last = profile[-1]
    if cap_bottom and r_first > 1e-9:
        m.face(rings[0], None if colours is None else colours[0], outward=(0.0, -1.0 if y_last >= y_first else 1.0, 0.0))
    if cap_top and r_last > 1e-9:
        m.face(rings[-1], None if colours is None else colours[-1], outward=(0.0, 1.0 if y_last >= y_first else -1.0, 0.0))
    return m


def prism(n, height, radius=None, across=None, colour=None, radius_top=None, across_top=None, anchor="bottom", phase=0.0, flat_front=False, cap_bottom=True, cap_top=True, cap_colour=None):
    """An n-sided prism standing on the XZ plane: cylinder, post, log, frustum
    (give radius_top/across_top) or cone (radius_top=0). Radii may be (x, z)
    pairs for an oval."""
    rx, rz = _radius(n, radius, across)
    if radius_top is None and across_top is None:
        tx, tz = rx, rz
    else:
        tx, tz = _radius(n, radius_top, across_top)
    y0, y1 = _y_range(height, anchor)
    if flat_front:
        phase = phase + 180.0 / n
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    bottom = _ring(n, rx, rz, y0, phase)
    top = _ring(n, tx, tz, y1, phase)
    inside = (0.0, (y0 + y1) * 0.5, 0.0)
    for i in range(n):
        j = (i + 1) % n
        m.face([bottom[i], bottom[j], top[j], top[i]], interior=inside)
    if cap_bottom and max(rx, rz) > 1e-9:
        m.face(bottom, cap_colour, outward=(0.0, -1.0, 0.0))
    if cap_top and max(tx, tz) > 1e-9:
        m.face(top, cap_colour, outward=(0.0, 1.0, 0.0))
    return m


def cylinder(n, height, radius=None, across=None, colour=None, **kw):
    """Alias of prism: 6 sides for anything thinner than 0.25, 8 for bigger."""
    return prism(n, height, radius, across, colour, **kw)


def frustum(n, height, radius_bottom, radius_top, colour=None, **kw):
    return prism(n, height, radius_bottom, None, colour, radius_top=radius_top, **kw)


def cone(n, height, radius=None, across=None, colour=None, **kw):
    return prism(n, height, radius, across, colour, radius_top=0.0, **kw)


def sphere(radius, colour=None, segments=6, rings=4, anchor="center", **kw):
    """A low-poly ball: `segments` around, `rings` bands from pole to pole.
    6 x 4 (36 triangles) is the default and plenty at game size; 8 x 5 for a
    hero piece. Triangles: segments * (2 * rings - 2)."""
    return ellipsoid(radius, radius, radius, colour, segments, rings, anchor, **kw)


def ellipsoid(rx, ry, rz, colour=None, segments=6, rings=4, anchor="center", **kw):
    """A low-poly ball squashed to radii rx, ry, rz."""
    y0, _ = _y_range(2.0 * ry, anchor)
    profile = []
    for i in range(rings + 1):
        a = math.pi * i / rings
        r = math.sin(a)
        profile.append((0.0 if i in (0, rings) else r, y0 + ry - ry * math.cos(a)))
    return lathe(profile, segments, colour, squash=(rx, rz), **kw)


_ICO_T = (1.0 + math.sqrt(5.0)) / 2.0
_ICO_VERTS = [
    (-1, _ICO_T, 0), (1, _ICO_T, 0), (-1, -_ICO_T, 0), (1, -_ICO_T, 0),
    (0, -1, _ICO_T), (0, 1, _ICO_T), (0, -1, -_ICO_T), (0, 1, -_ICO_T),
    (_ICO_T, 0, -1), (_ICO_T, 0, 1), (-_ICO_T, 0, -1), (-_ICO_T, 0, 1),
]  # fmt: skip
_ICO_FACES = [
    (0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11),
    (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6), (7, 1, 8),
    (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9),
    (4, 9, 5), (2, 4, 11), (6, 2, 10), (8, 6, 7), (9, 8, 1),
]  # fmt: skip


def icosphere(radius, colour=None, subdivisions=0):
    """A ball of 20 (subdivisions=0) or 80 (subdivisions=1) even triangles,
    centred on the origin. Rounder-looking than a lathed sphere for the same
    budget, with no poles."""
    verts = [v_norm(v) for v in _ICO_VERTS]
    faces = list(_ICO_FACES)
    for _ in range(subdivisions):
        cache, new_faces = {}, []

        def midpoint(a, b):
            key = (min(a, b), max(a, b))
            if key not in cache:
                verts.append(v_norm(v_add(verts[a], verts[b])))
                cache[key] = len(verts) - 1
            return cache[key]

        for a, b, c in faces:
            ab, bc, ca = midpoint(a, b), midpoint(b, c), midpoint(c, a)
            new_faces += [(a, ab, ca), (b, bc, ab), (c, ca, bc), (ab, bc, ca)]
        faces = new_faces
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    for a, b, c in faces:
        pts = [v_scale(verts[i], radius) for i in (a, b, c)]
        m.face(pts, outward=v_centroid(pts))
    return m


def blob(radius, colour=None, seed=0, lumpiness=0.18, squash=(1.0, 1.0, 1.0), subdivisions=0):
    """A lumpy ball: an icosphere whose corners are pushed in and out by up to
    `lumpiness` (fraction of the radius), deterministically from `seed`. The
    building block for tree canopies, bushes, rocks, ore lumps, smoke.
    20 triangles (80 with subdivisions=1)."""
    m = icosphere(1.0, colour, subdivisions)
    cache = {}

    def moved(p):
        k = (round(p[0], 5), round(p[1], 5), round(p[2], 5))
        if k not in cache:
            f = 1.0 + lumpiness * (_hash01("blob", seed, *k) * 2.0 - 1.0)
            cache[k] = (p[0] * f * radius * squash[0], p[1] * f * radius * squash[1], p[2] * f * radius * squash[2])
        return cache[k]

    for f in m.faces:
        f.points = [moved(p) for p in f.points]
    return m


def beam(p0, p1, radius=None, across=None, colour=None, n=4, radius_end=None, across_end=None, flat_front=True, cap=True, roll=0.0, cap_colour=None):
    """A prism running from point p0 to point p1: limbs, handles, branches,
    rails, fence posts. n=4 with `across` gives a square bar. `radius_end` /
    `across_end` taper it towards p1. `roll` turns it about its own axis (degrees)."""
    d = v_sub(p1, p0)
    length = v_len(d)
    if length < 1e-9:
        raise MeshError("beam: p0 and p1 are the same point")
    m = prism(n, length, radius, across, colour, radius_top=radius_end, across_top=across_end, flat_front=flat_front, cap_bottom=cap, cap_top=cap, cap_colour=cap_colour)
    if roll:
        m.rotate_y(roll)
    m.rotate_q(q_between(Y, d))
    return m.translate(p0)


# --------------------------------------------------------------- extrusion


def _signed_area(outline):
    return 0.5 * sum(outline[i][0] * outline[(i + 1) % len(outline)][1] - outline[(i + 1) % len(outline)][0] * outline[i][1] for i in range(len(outline)))


def triangulate_outline(outline):
    """Ear clipping for a simple polygon given counter-clockwise.
    Returns triangles as index triples into `outline`."""
    idx = list(range(len(outline)))
    tris = []

    def cross(o, a, b):
        return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])

    def inside(p, a, b, c):
        return cross(a, b, p) >= -1e-12 and cross(b, c, p) >= -1e-12 and cross(c, a, p) >= -1e-12

    guard = 0
    while len(idx) > 3 and guard < 10000:
        guard += 1
        best = None
        for k in range(len(idx)):
            i0, i1, i2 = idx[k - 1], idx[k], idx[(k + 1) % len(idx)]
            a, b, c = outline[i0], outline[i1], outline[i2]
            area2 = cross(a, b, c)
            if area2 <= 1e-12:
                continue  # reflex or flat corner
            if any(inside(outline[j], a, b, c) for j in idx if j not in (i0, i1, i2)):
                continue
            # prefer the fattest ear: fewer slivers
            la = math.dist(a, b) + math.dist(b, c) + math.dist(c, a)
            quality = area2 / (la * la)
            if best is None or quality > best[0]:
                best = (quality, k, (i0, i1, i2))
        if best is None:
            # collinear leftovers: drop a flat corner and carry on
            for k in range(len(idx)):
                a, b, c = outline[idx[k - 1]], outline[idx[k]], outline[idx[(k + 1) % len(idx)]]
                if abs(cross(a, b, c)) <= 1e-12:
                    del idx[k]
                    break
            else:
                raise MeshError("extrude: could not triangulate the outline (does it cross itself?)")
            continue
        tris.append(best[2])
        del idx[best[1]]
    if len(idx) == 3:
        tris.append(tuple(idx))
    return tris


def extrude(outline, depth, colour=None, depth_at=None, side_colour=None, cap_front=True, cap_back=True):
    """Extrudes a 2D outline, drawn in the XY plane, along Z (centred on z = 0).

    outline:  [(x, y), ...], any simple polygon (concave is fine), either winding.
    depth:    total thickness.
    depth_at: optional per-point thickness: a list as long as the outline, or a
              function (x, y) -> thickness. A blade is thick at the back and 0
              (or nearly) at the edge.
    The caps are the flat sides at +Z (front) and -Z (back). For something lying
    on the ground, draw it as seen from above and finish with
    `.rotate_x(-90)`, which lays the XY plane down so outline +Y points to -Z
    (use rotate_x(90) for +Z).
    """
    pts = [(float(x), float(y)) for x, y in outline]
    if len(pts) < 3:
        raise MeshError("extrude: the outline needs at least 3 points")
    if depth_at is None:
        depths = [float(depth)] * len(pts)
    elif callable(depth_at):
        depths = [float(depth_at(x, y)) for x, y in pts]
    else:
        depths = [float(d) for d in depth_at]
        if len(depths) != len(pts):
            raise MeshError("extrude: depth_at must have one value per outline point")
    if _signed_area(pts) < 0.0:
        pts.reverse()
        depths.reverse()
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    flat = all(abs(d - depths[0]) < 1e-12 for d in depths)
    tris = triangulate_outline(pts)
    key_front = None
    key_back = None
    if flat:
        # one shade for the whole cap, so the triangulation does not show
        key_front = "cap+%r" % (pts,)
        key_back = "cap-%r" % (pts,)
    for a, b, c in tris:
        if cap_front:
            m.face([(pts[i][0], pts[i][1], depths[i] * 0.5) for i in (a, b, c)], outward=(0.0, 0.0, 1.0), key=key_front)
        if cap_back:
            m.face([(pts[i][0], pts[i][1], -depths[i] * 0.5) for i in (a, b, c)], outward=(0.0, 0.0, -1.0), key=key_back)
    n = len(pts)
    for i in range(n):
        j = (i + 1) % n
        (x0, y0), (x1, y1) = pts[i], pts[j]
        d0, d1 = depths[i] * 0.5, depths[j] * 0.5
        if d0 < 1e-9 and d1 < 1e-9:
            continue
        quad = [(x0, y0, d0), (x0, y0, -d0), (x1, y1, -d1), (x1, y1, d1)]
        m.face(quad, side_colour, outward=(y1 - y0, -(x1 - x0), 0.0))
    return m


def plate(outline, colour=None, y=0.0):
    """A flat, single-sided polygon lying in the XZ plane at height y, facing up.
    outline: [(x, z), ...]. For decals, puddles, shadows, rugs."""
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    pts = [(float(x), float(z)) for x, z in outline]
    if _signed_area(pts) < 0.0:
        pts.reverse()
    key = "plate%r" % (pts,)
    for a, b, c in triangulate_outline(pts):
        m.face([(pts[i][0], y, pts[i][1]) for i in (a, b, c)], outward=(0.0, 1.0, 0.0), key=key)
    return m


def regular_outline(n, radius, phase=0.0):
    """Corner points of a regular polygon, as an outline for extrude/plate."""
    return [(radius * math.sin(math.radians(phase) + 2 * math.pi * i / n), radius * math.cos(math.radians(phase) + 2 * math.pi * i / n)) for i in range(n)]


__all__ = [
    "box",
    "wedge",
    "gable",
    "pyramid",
    "lathe",
    "prism",
    "cylinder",
    "frustum",
    "cone",
    "sphere",
    "ellipsoid",
    "icosphere",
    "blob",
    "beam",
    "extrude",
    "plate",
    "regular_outline",
    "triangulate_outline",
]

_ = (polygon_normal, v_cross, v_dot)  # re-exported helpers kept for model authors

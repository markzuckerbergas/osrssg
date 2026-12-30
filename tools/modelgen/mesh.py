"""MeshBuilder: collects flat-shaded, coloured faces and turns them into the
vertex arrays the glb writer needs.

A face is a planar polygon (3 or more points, convex, counter-clockwise when
seen from outside), one colour, and optionally the joint it belongs to. Nothing
is shared between faces until export, so parts can be transformed, mirrored,
recoloured and merged freely. Normals are never stored: they are computed from
the final geometry at export, so they are always right for the winding.

Typical use:

    from modelgen import MeshBuilder, shapes
    m = MeshBuilder()
    m.add(shapes.box(0.3, 1.0, 0.3, "bark", anchor="bottom"))
    m.add(shapes.blob(0.6, "leaf", seed=3).translate(0, 1.4, 0))
"""

import math
import struct
import zlib

from . import palette
from .vec import (
    Q_ID,
    axis_vector,
    m_det3,
    m_dir,
    m_mul,
    m_point,
    m_trs,
    polygon_area,
    polygon_normal,
    q_axis,
    v_add,
    v_centroid,
    v_dot,
    v_len,
    v_scale,
    v_sub,
)

#: Default strength of the per-face shade variation (fraction of the sRGB value).
DEFAULT_VARY = 0.05


class MeshError(Exception):
    pass


def _hash01(*parts):
    """Deterministic hash of numbers/strings -> float in [0, 1). Never uses
    Python's hash(), which changes between runs for strings."""
    data = bytearray()
    for p in parts:
        if isinstance(p, str):
            data += p.encode("utf-8") + b"\0"
        elif isinstance(p, int):
            data += struct.pack("<q", p)
        else:
            data += struct.pack("<q", int(round(float(p) * 4096.0)))
    return (zlib.crc32(bytes(data)) & 0xFFFFFFFF) / 4294967296.0


def swap_side(name):
    """Left/right counterpart of a joint name: 'hand_l' <-> 'hand_r' (also
    '.L'/'.R' and 'Left'/'Right'). Names without a side are returned unchanged."""
    if name is None:
        return None
    for a, b in (("_l", "_r"), (".L", ".R"), (".l", ".r")):
        if name.endswith(a):
            return name[: -len(a)] + b
        if name.endswith(b):
            return name[: -len(b)] + a
    if "Left" in name:
        return name.replace("Left", "Right")
    if "Right" in name:
        return name.replace("Right", "Left")
    return name


class Face:
    __slots__ = ("points", "colour", "vary", "key", "joint", "weights")

    def __init__(self, points, colour, vary=None, key=None, joint=None, weights=None):
        self.points = [tuple(float(c) for c in p) for p in points]
        self.colour = colour  # sRGB (r, g, b, a)
        self.vary = vary  # None = builder default at export
        self.key = key  # faces with the same key get the same shade variation
        self.joint = joint  # joint name for rigid skinning
        self.weights = weights  # optional per-point [(joint, weight), ...]

    def copy(self):
        w = None if self.weights is None else [list(x) for x in self.weights]
        return Face(self.points, self.colour, self.vary, self.key, self.joint, w)

    def normal(self):
        return polygon_normal(self.points)

    def centroid(self):
        return v_centroid(self.points)


class MeshBuilder:
    def __init__(self, colour="magenta_debug", vary=DEFAULT_VARY):
        self.faces = []
        self.default_colour = palette.srgb(colour)
        self.vary = vary
        self.notes = []  # things worth telling the author at export (dropped faces...)

    # ------------------------------------------------------------ adding

    def face(self, points, colour=None, interior=None, outward=None, vary=None, key=None, joint=None, on_inward="flip"):
        """Adds one polygon.

        Winding decides the front side (counter-clockwise seen from outside). To
        be safe, give `interior` (a point inside the solid this face bounds) or
        `outward` (a rough outward direction): a face that would point the wrong
        way is then flipped (on_inward="flip", the default) or rejected
        (on_inward="error")."""
        pts = [tuple(float(c) for c in p) for p in points]
        if len(pts) < 3:
            raise MeshError("a face needs at least 3 points")
        n = polygon_normal(pts)
        if n is not None and (interior is not None or outward is not None):
            direction = outward if outward is not None else v_sub(v_centroid(pts), interior)
            if v_dot(n, direction) < -1e-9:
                if on_inward == "error":
                    raise MeshError(f"face points inward: {pts}")
                pts.reverse()
        col = self.default_colour if colour is None else palette.srgb(colour)
        f = Face(pts, col, vary, key, joint)
        self.faces.append(f)
        return f

    def tri(self, a, b, c, colour=None, **kw):
        return self.face([a, b, c], colour, **kw)

    def quad(self, a, b, c, d, colour=None, **kw):
        return self.face([a, b, c, d], colour, **kw)

    def add(self, *others):
        """Merges copies of other builders' faces into this one. Returns self."""
        for other in others:
            for f in other.faces:
                g = f.copy()
                if g.vary is None and other.vary != self.vary:
                    g.vary = other.vary
                self.faces.append(g)
            self.notes.extend(other.notes)
        return self

    def copy(self):
        m = MeshBuilder(vary=self.vary)
        m.default_colour = self.default_colour
        m.faces = [f.copy() for f in self.faces]
        m.notes = list(self.notes)
        return m

    # -------------------------------------------------------- transforms

    def transform(self, matrix):
        """Applies a 4x4 affine matrix (row-major). Winding is fixed when the
        matrix mirrors (negative determinant)."""
        flip = m_det3(matrix) < 0.0
        for f in self.faces:
            f.points = [m_point(matrix, p) for p in f.points]
            if flip:
                f.points.reverse()
                if f.weights is not None:
                    f.weights.reverse()
        return self

    def translate(self, x=0.0, y=0.0, z=0.0):
        if isinstance(x, (tuple, list)):
            x, y, z = x
        for f in self.faces:
            f.points = [(p[0] + x, p[1] + y, p[2] + z) for p in f.points]
        return self

    def rotate(self, axis, degrees, about=(0.0, 0.0, 0.0)):
        """Rotates about an axis ('x', 'y', 'z' or a vector) through `about`.
        Right-hand rule; see vec.q_axis for what positive means on each axis."""
        return self.rotate_q(q_axis(axis, degrees), about)

    def rotate_x(self, degrees, about=(0.0, 0.0, 0.0)):
        return self.rotate("x", degrees, about)

    def rotate_y(self, degrees, about=(0.0, 0.0, 0.0)):
        return self.rotate("y", degrees, about)

    def rotate_z(self, degrees, about=(0.0, 0.0, 0.0)):
        return self.rotate("z", degrees, about)

    def rotate_q(self, q, about=(0.0, 0.0, 0.0)):
        m = m_mul(m_trs(about, q), m_trs(v_scale(about, -1.0)))
        return self.transform(m)

    def scale(self, sx, sy=None, sz=None, about=(0.0, 0.0, 0.0)):
        """Uniform (one number) or per-axis scale about a point. A negative
        factor mirrors, and the winding is fixed for you."""
        if sy is None and sz is None:
            sy = sz = sx
        elif sy is None or sz is None:
            raise MeshError("scale takes one factor or three")
        m = m_mul(m_trs(about, Q_ID, (sx, sy, sz)), m_trs(v_scale(about, -1.0)))
        return self.transform(m)

    def mirror(self, axis="x", rename=swap_side):
        """Mirrors in place across the plane through the origin whose normal is
        `axis`. Winding is fixed. Joint names are passed through `rename`
        ('hand_l' -> 'hand_r' by default; pass None to keep them)."""
        a = axis_vector(axis)
        s = tuple(-1.0 if abs(c) > 0.5 else 1.0 for c in a)
        self.transform(m_trs((0.0, 0.0, 0.0), Q_ID, s))
        if rename is not None:
            for f in self.faces:
                f.joint = rename(f.joint)
                if f.weights is not None:
                    f.weights = [[(rename(j), w) for j, w in vw] for vw in f.weights]
        return self

    def mirrored(self, axis="x", rename=swap_side):
        """A mirrored COPY (this builder is left alone). Typical: build the left
        arm at +X, then `m.add(arm, arm.mirrored())`."""
        return self.copy().mirror(axis, rename)

    def snap_to_ground(self):
        """Moves the mesh so its lowest point is at y = 0."""
        lo, _ = self.bounds()
        return self.translate(0.0, -lo[1], 0.0)

    def centre_xz(self):
        """Moves the mesh so its bounding box is centred on the Y axis."""
        lo, hi = self.bounds()
        return self.translate(-(lo[0] + hi[0]) * 0.5, 0.0, -(lo[2] + hi[2]) * 0.5)

    def jitter(self, amount, seed=0, axes=(1.0, 1.0, 1.0)):
        """Moves every vertex by up to `amount` in a deterministic pseudo-random
        direction. Vertices at the same position move together, so the mesh
        stays closed. Good for rocks, foliage, anything that should not look
        machined. Faces that stop being planar are split into triangles at export."""
        cache = {}

        def moved(p):
            k = (round(p[0], 5), round(p[1], 5), round(p[2], 5))
            if k not in cache:
                d = tuple((_hash01(seed, i, *k) * 2.0 - 1.0) * amount * axes[i] for i in range(3))
                cache[k] = v_add(p, d)
            return cache[k]

        for f in self.faces:
            f.points = [moved(p) for p in f.points]
        return self

    def flatten_below(self, y=0.0, drop=True):
        """Clamps every vertex below `y` up to `y` (a flat base for rocks, piles,
        bushes). Faces that end up entirely in that plane face the ground and
        are dropped when `drop` is true."""
        kept = []
        for f in self.faces:
            clamped = sum(1 for p in f.points if p[1] <= y + 1e-9)
            f.points = [(p[0], max(p[1], y), p[2]) for p in f.points]
            if drop and clamped == len(f.points):
                continue
            kept.append(f)
        self.faces = kept
        return self

    def remove(self, where):
        """Drops the faces for which `where(face)` is true: the hidden side of a
        part that sits against another, the underside of something on the ground."""
        self.faces = [f for f in self.faces if not where(f)]
        return self

    def remove_facing(self, direction, min_dot=0.99, at=None, tolerance=1e-4):
        """Drops faces whose normal points along `direction`. With `at`, only
        those whose centre lies in the plane through that coordinate along the
        direction's axis (e.g. remove_facing('-y', at=0.0): the faces lying on
        the ground)."""
        d = axis_vector(direction)

        def pick(f):
            n = f.normal()
            if n is None or v_dot(n, d) < min_dot:
                return False
            return at is None or abs(abs(v_dot(f.centroid(), d)) - abs(at)) <= tolerance

        return self.remove(pick)

    # ----------------------------------------------------------- colours

    def paint(self, colour, where=None):
        """Recolours faces. `where(face)` picks them (default: all)."""
        col = palette.srgb(colour)
        for f in self.faces:
            if where is None or where(f):
                f.colour = col
        return self

    def paint_facing(self, direction, colour, min_dot=0.7):
        """Recolours faces whose normal points along `direction` ('y' for tops,
        '-y' for undersides, 'z' for fronts...)."""
        d = axis_vector(direction)

        def pick(f):
            n = f.normal()
            return n is not None and v_dot(n, d) >= min_dot

        return self.paint(colour, pick)

    def set_vary(self, amount):
        """Shade variation for every face of this builder (0 = dead flat, for
        eyes, glowing things and small details that must keep their exact colour)."""
        for f in self.faces:
            f.vary = amount
        return self

    def shade_group(self, key):
        """All faces of this builder get the SAME shade variation (one plank, one
        stone), instead of one per face."""
        for f in self.faces:
            f.key = key
        return self

    def tint_by_height(self, bottom=0.88, top=1.08, y0=None, y1=None):
        """Multiplies each face's colour by a factor that runs from `bottom` at
        the lowest point to `top` at the highest: a cheap grounding gradient
        that makes tall things read under flat light."""
        lo, hi = self.bounds()
        y0 = lo[1] if y0 is None else y0
        y1 = hi[1] if y1 is None else y1
        span = max(y1 - y0, 1e-9)
        for f in self.faces:
            t = min(max((f.centroid()[1] - y0) / span, 0.0), 1.0)
            f.colour = palette.shade(f.colour, bottom + (top - bottom) * t)
        return self

    # ------------------------------------------------------------ skinning

    def assign(self, joint):
        """Binds every face of this builder rigidly to one joint. Returns self."""
        for f in self.faces:
            f.joint = joint
            f.weights = None
        return self

    def assign_by(self, fn):
        """Binds each face rigidly to the joint `fn(centroid)` returns."""
        for f in self.faces:
            f.joint = fn(f.centroid())
            f.weights = None
        return self

    def weights_by(self, fn):
        """Smooth skinning: `fn(point)` returns [(joint, weight), ...] (at most 4,
        any positive scale; they are normalised at export). Use sparingly:
        rigid parts suit this style and cost nothing to reason about."""
        for f in self.faces:
            f.weights = [list(fn(p)) for p in f.points]
            f.joint = None
        return self

    # ------------------------------------------------------------ queries

    def bounds(self):
        if not self.faces:
            return (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)
        xs = [p[0] for f in self.faces for p in f.points]
        ys = [p[1] for f in self.faces for p in f.points]
        zs = [p[2] for f in self.faces for p in f.points]
        return (min(xs), min(ys), min(zs)), (max(xs), max(ys), max(zs))

    def size(self):
        lo, hi = self.bounds()
        return v_sub(hi, lo)

    def triangle_count(self):
        return len(self.triangulate()[0])

    def check_outward(self, interior):
        """Faces whose normal points towards `interior` instead of away from it.
        Only meaningful for a convex (or star-shaped) part: use it on parts, not
        on a whole model."""
        bad = []
        for f in self.faces:
            n = f.normal()
            if n is not None and v_dot(n, v_sub(f.centroid(), interior)) < -1e-9:
                bad.append(f)
        return bad

    def signed_volume(self):
        """Volume enclosed by the faces (divergence theorem). Positive when a
        closed mesh is wound outward; clearly negative means inside-out."""
        total = 0.0
        for f in self.faces:
            p0 = f.points[0]
            for i in range(1, len(f.points) - 1):
                a, b = f.points[i], f.points[i + 1]
                total += (
                    p0[0] * (a[1] * b[2] - a[2] * b[1])
                    - p0[1] * (a[0] * b[2] - a[2] * b[0])
                    + p0[2] * (a[0] * b[1] - a[1] * b[0])
                )
        return total / 6.0

    # ------------------------------------------------------------- export

    def _clean(self, f):
        """Drops repeated points; returns [] for a degenerate face."""
        pts, wts = [], []
        n = len(f.points)
        for i in range(n):
            p = f.points[i]
            if pts and v_len(v_sub(p, pts[-1])) < 1e-7:
                continue
            pts.append(p)
            wts.append(None if f.weights is None else f.weights[i])
        while len(pts) > 1 and v_len(v_sub(pts[0], pts[-1])) < 1e-7:
            pts.pop()
            wts.pop()
        if len(pts) < 3 or polygon_area(pts) < 1e-9:
            return [], []
        return pts, wts

    def triangulate(self):
        """-> (triangles, dropped). Each triangle is (points3, normal, face,
        weights3). A planar polygon becomes a fan that shares one normal; a
        polygon that is not planar is split into triangles with their own
        normals, so the shading is always truly flat."""
        tris, dropped = [], 0
        for f in self.faces:
            pts, wts = self._clean(f)
            if not pts:
                dropped += 1
                continue
            n = polygon_normal(pts)
            c = v_centroid(pts)
            size = max(v_len(v_sub(p, c)) for p in pts)
            planar = all(abs(v_dot(v_sub(p, c), n)) <= 1e-4 * max(size, 1e-6) + 1e-7 for p in pts)
            for i in range(1, len(pts) - 1):
                tp = (pts[0], pts[i], pts[i + 1])
                if polygon_area(tp) < 1e-10:
                    continue
                tn = n if planar else polygon_normal(tp)
                tw = (wts[0], wts[i], wts[i + 1])
                tris.append((tp, tn, f, tw))
        return tris, dropped

    def _face_colour(self, f):
        """sRGB colour of a face after shade variation."""
        amount = self.vary if f.vary is None else f.vary
        r, g, b, a = f.colour
        if amount:
            if f.key is not None:
                u = _hash01("key", str(f.key))
            else:
                c = f.centroid()
                n = f.normal() or (0.0, 1.0, 0.0)
                u = _hash01("face", c[0], c[1], c[2], n[0], n[1], n[2])
            k = 1.0 + amount * (u * 2.0 - 1.0)
            r, g, b = min(r * k, 1.0), min(g * k, 1.0), min(b * k, 1.0)
        return (r, g, b, a)

    def build_arrays(self, joint_index=None, default_joint=None):
        """Flattens the faces into indexed arrays.

        joint_index: {joint name: index} for a rigged model, else None.
        Returns a dict: positions, normals, colours (LINEAR rgba floats),
        indices, and for rigged models joints (4 ints) and weights (4 ints that
        sum to 255) per vertex. Vertices are shared only where position, normal,
        colour and skinning are all identical, which keeps the shading flat."""
        tris, dropped = self.triangulate()
        if dropped:
            self.notes.append(f"{dropped} degenerate face(s) dropped")
        positions, normals, colours, joints, weights, indices = [], [], [], [], [], []
        lookup = {}
        colour_cache = {}
        unassigned = 0
        for tp, tn, f, tw in tris:
            fid = id(f)
            if fid not in colour_cache:
                lin = palette.linear(self._face_colour(f))
                colour_cache[fid] = tuple(int(round(min(max(c, 0.0), 1.0) * 65535.0)) for c in lin)
            col = colour_cache[fid]
            nrm = tuple(struct.unpack("<3f", struct.pack("<3f", *tn)))
            for k in range(3):
                pos = tuple(struct.unpack("<3f", struct.pack("<3f", *tp[k])))
                skin = None
                if joint_index is not None:
                    if tw[k] is not None:
                        skin = _quantise_weights(tw[k], joint_index)
                    else:
                        j = f.joint if f.joint is not None else default_joint
                        if j is None:
                            unassigned += 1
                            j = next(iter(joint_index))
                        if j not in joint_index:
                            raise MeshError(f"a face is bound to joint {j!r}, which is not in the rig ({', '.join(joint_index)})")
                        skin = ((joint_index[j], 0, 0, 0), (255, 0, 0, 0))
                key = (pos, nrm, col, skin)
                idx = lookup.get(key)
                if idx is None:
                    idx = len(positions)
                    lookup[key] = idx
                    positions.append(pos)
                    normals.append(nrm)
                    colours.append(col)
                    if skin is not None:
                        joints.append(skin[0])
                        weights.append(skin[1])
                indices.append(idx)
        if unassigned:
            raise MeshError(
                f"{unassigned} vertices belong to faces with no joint. Call .assign(joint) on every part, or give the Model a default_joint."
            )
        out = {"positions": positions, "normals": normals, "colours": colours, "indices": indices}
        if joint_index is not None:
            out["joints"] = joints
            out["weights"] = weights
        return out


def _quantise_weights(pairs, joint_index):
    """[(joint, weight)...] -> ((j0..j3), (w0..w3)) with 8-bit weights summing to 255."""
    merged = {}
    for name, w in pairs:
        if name not in joint_index:
            raise MeshError(f"weight refers to joint {name!r}, which is not in the rig")
        if w > 0.0:
            merged[joint_index[name]] = merged.get(joint_index[name], 0.0) + float(w)
    if not merged:
        raise MeshError("a vertex has no positive weight")
    top = sorted(merged.items(), key=lambda kv: (-kv[1], kv[0]))[:4]
    total = sum(w for _, w in top)
    exact = [w / total * 255.0 for _, w in top]
    q = [int(math.floor(e)) for e in exact]
    rest = 255 - sum(q)
    order = sorted(range(len(q)), key=lambda i: (-(exact[i] - q[i]), i))
    for i in range(rest):
        q[order[i % len(q)]] += 1
    js = [j for j, _ in top]
    pairs_q = [(j, w) for j, w in zip(js, q) if w > 0]
    while len(pairs_q) < 4:
        pairs_q.append((0, 0))
    return tuple(j for j, _ in pairs_q), tuple(w for _, w in pairs_q)

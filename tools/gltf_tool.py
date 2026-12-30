#!/usr/bin/env python3
"""glTF/GLB helper for the game's models. Standard library only.

    python3 tools/gltf_tool.py inspect <file.glb>
    python3 tools/gltf_tool.py build-player <in.glb> <out.glb>

`inspect` prints what a file contains (and what it will cost at runtime).
`build-player` turns the raw rigged player export into the game-ready model
described in tools/README.md: one primitive, one material, deform bones only,
scale and origin baked in, and procedurally authored looping "Idle" and "Walk"
clips. It checks the walk it authored (crouch, foot slide, float) and writes
nothing if a check fails.

The output is deterministic: the same input gives the same bytes on the same
machine, whatever the hash seed or working directory. Across operating systems
or Python builds the last bits of sin/cos may differ, so do not compare bytes
between machines; compare `inspect` output and renders.

Conventions used throughout: glTF space, y up, right-handed, the character
faces +Z, quaternions are (x, y, z, w), matrices are 4x4 row-major nested
tuples in memory and column-major in the file (as glTF stores them).
"""

import json
import math
import os
import struct
import sys

# ----------------------------------------------------------------------------
# Small maths library (vectors are tuples, quaternions are (x, y, z, w))
# ----------------------------------------------------------------------------


def f32(x):
    """Round a Python float to the nearest 32-bit float."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


def v_add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def v_sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def v_scale(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def v_dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def v_cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def v_len(a):
    return math.sqrt(v_dot(a, a))


def v_norm(a):
    n = v_len(a)
    return (a[0] / n, a[1] / n, a[2] / n) if n > 0.0 else (0.0, 0.0, 0.0)


Q_ID = (0.0, 0.0, 0.0, 1.0)


def q_mul(a, b):
    """Rotation b followed by rotation a."""
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def q_conj(q):
    return (-q[0], -q[1], -q[2], q[3])


def q_norm(q):
    n = math.sqrt(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3])
    return (q[0] / n, q[1] / n, q[2] / n, q[3] / n)


def q_rot(q, v):
    """Rotate vector v by quaternion q."""
    u = (q[0], q[1], q[2])
    t = v_scale(v_cross(u, v), 2.0)
    return v_add(v_add(v, v_scale(t, q[3])), v_cross(u, t))


def q_axis(axis, angle):
    """Rotation of `angle` radians about a unit axis (right-hand rule)."""
    s = math.sin(angle * 0.5)
    return (axis[0] * s, axis[1] * s, axis[2] * s, math.cos(angle * 0.5))


def q_between(a, b):
    """Shortest rotation that takes direction a to direction b."""
    a, b = v_norm(a), v_norm(b)
    d = v_dot(a, b)
    if d < -0.999999:
        # Opposite directions: any perpendicular axis will do.
        axis = v_cross((1.0, 0.0, 0.0), a)
        if v_len(axis) < 1e-6:
            axis = v_cross((0.0, 1.0, 0.0), a)
        return q_axis(v_norm(axis), math.pi)
    c = v_cross(a, b)
    return q_norm((c[0], c[1], c[2], 1.0 + d))


def q_dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]


AXIS_X = (1.0, 0.0, 0.0)
AXIS_Y = (0.0, 1.0, 0.0)
AXIS_Z = (0.0, 0.0, 1.0)

M_ID = ((1.0, 0.0, 0.0, 0.0), (0.0, 1.0, 0.0, 0.0), (0.0, 0.0, 1.0, 0.0), (0.0, 0.0, 0.0, 1.0))


def m_mul(a, b):
    return tuple(
        tuple(a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c] for c in range(4))
        for r in range(4)
    )


def m_point(m, p):
    return (
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    )


def m_trs(t=(0.0, 0.0, 0.0), q=Q_ID, s=(1.0, 1.0, 1.0)):
    x, y, z, w = q
    r = (
        (1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)),
        (2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)),
        (2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)),
    )
    return (
        (r[0][0] * s[0], r[0][1] * s[1], r[0][2] * s[2], t[0]),
        (r[1][0] * s[0], r[1][1] * s[1], r[1][2] * s[2], t[1]),
        (r[2][0] * s[0], r[2][1] * s[1], r[2][2] * s[2], t[2]),
        (0.0, 0.0, 0.0, 1.0),
    )


def m_from_gltf(values):
    """16 column-major numbers -> row-major nested tuples."""
    return tuple(tuple(values[c * 4 + r] for c in range(4)) for r in range(4))


def m_to_gltf(m):
    return [m[r][c] for c in range(4) for r in range(4)]


def m_inverse(m):
    """General 4x4 inverse (Gauss-Jordan with partial pivoting)."""
    a = [list(m[r]) + [1.0 if r == c else 0.0 for c in range(4)] for r in range(4)]
    for col in range(4):
        pivot = max(range(col, 4), key=lambda r: abs(a[r][col]))
        if abs(a[pivot][col]) < 1e-12:
            raise ValueError("singular matrix")
        a[col], a[pivot] = a[pivot], a[col]
        p = a[col][col]
        a[col] = [x / p for x in a[col]]
        for r in range(4):
            if r != col and a[r][col] != 0.0:
                k = a[r][col]
                a[r] = [x - k * y for x, y in zip(a[r], a[col])]
    return tuple(tuple(a[r][4:]) for r in range(4))


def m_translation(m):
    return (m[0][3], m[1][3], m[2][3])


def m_rotation(m):
    """Rotation of a matrix as a quaternion (the matrix may carry scale)."""
    cols = [v_norm((m[0][c], m[1][c], m[2][c])) for c in range(3)]
    r = [[cols[c][row] for c in range(3)] for row in range(3)]
    tr = r[0][0] + r[1][1] + r[2][2]
    if tr > 0.0:
        s = math.sqrt(tr + 1.0) * 2.0
        q = ((r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s, 0.25 * s)
    elif r[0][0] > r[1][1] and r[0][0] > r[2][2]:
        s = math.sqrt(1.0 + r[0][0] - r[1][1] - r[2][2]) * 2.0
        q = (0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s, (r[2][1] - r[1][2]) / s)
    elif r[1][1] > r[2][2]:
        s = math.sqrt(1.0 + r[1][1] - r[0][0] - r[2][2]) * 2.0
        q = ((r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s, (r[0][2] - r[2][0]) / s)
    else:
        s = math.sqrt(1.0 + r[2][2] - r[0][0] - r[1][1]) * 2.0
        q = ((r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s, (r[1][0] - r[0][1]) / s)
    return q_norm(q)


# ----------------------------------------------------------------------------
# GLB reading and writing
# ----------------------------------------------------------------------------

COMPONENT_FORMAT = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
TYPE_COUNT = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}
GLB_MAGIC = 0x46546C67
CHUNK_JSON = 0x4E4F534A
CHUNK_BIN = 0x004E4942


def read_glb(path):
    """Returns (gltf_json_dict, binary_chunk_bytes)."""
    with open(path, "rb") as f:
        data = f.read()
    if len(data) < 12:
        raise ValueError(f"{path}: not a glTF 2.0 binary (.glb) file")
    magic, version, length = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC or version != 2:
        raise ValueError(f"{path}: not a glTF 2.0 binary (.glb) file")
    if length > len(data):
        raise ValueError(f"{path}: the file is cut short ({len(data)} bytes, its header says {length})")
    offset, gltf, blob = 12, None, b""
    while offset + 8 <= length:
        size, kind = struct.unpack_from("<II", data, offset)
        chunk = data[offset + 8 : offset + 8 + size]
        if kind == CHUNK_JSON:
            try:
                gltf = json.loads(chunk.decode("utf-8"))
            except ValueError as e:
                raise ValueError(f"{path}: the JSON chunk is damaged ({e})") from None
        elif kind == CHUNK_BIN:
            blob = chunk
        offset += 8 + size
    if gltf is None:
        raise ValueError(f"{path}: no JSON chunk")
    return gltf, blob


def write_glb(path, gltf, blob):
    text = json.dumps(gltf, separators=(",", ":"), ensure_ascii=True).encode("ascii")
    text += b" " * (-len(text) % 4)
    blob = bytes(blob) + b"\0" * (-len(blob) % 4)
    total = 12 + 8 + len(text) + 8 + len(blob)
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "wb") as f:
        f.write(struct.pack("<III", GLB_MAGIC, 2, total))
        f.write(struct.pack("<II", len(text), CHUNK_JSON))
        f.write(text)
        f.write(struct.pack("<II", len(blob), CHUNK_BIN))
        f.write(blob)
    return total


def read_accessor(gltf, blob, index):
    """Returns the accessor's elements as a list of tuples (scalars as 1-tuples)."""
    acc = gltf["accessors"][index]
    if "sparse" in acc:
        raise ValueError("sparse accessors are not supported")
    view = gltf["bufferViews"][acc["bufferView"]]
    n = TYPE_COUNT[acc["type"]]
    fmt = "<" + COMPONENT_FORMAT[acc["componentType"]] * n
    size = struct.calcsize(fmt)
    stride = view.get("byteStride", size)
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    out = [struct.unpack_from(fmt, blob, start + i * stride) for i in range(acc["count"])]
    if acc.get("normalized"):
        scale = {5120: 127.0, 5121: 255.0, 5122: 32767.0, 5123: 65535.0}[acc["componentType"]]
        out = [tuple(max(c / scale, -1.0) for c in e) for e in out]
    return out


class BufferBuilder:
    """Accumulates accessors into a single binary buffer."""

    def __init__(self):
        self.blob = bytearray()
        self.views = []
        self.accessors = []

    def add(self, elements, kind, component, target=None, normalized=False, minmax=False):
        n = TYPE_COUNT[kind]
        fmt = "<" + COMPONENT_FORMAT[component] * n
        self.blob += b"\0" * (-len(self.blob) % 4)
        offset = len(self.blob)
        for e in elements:
            self.blob += struct.pack(fmt, *e)
        view = {"buffer": 0, "byteOffset": offset, "byteLength": len(self.blob) - offset}
        if target is not None:
            view["target"] = target
        self.views.append(view)
        acc = {"bufferView": len(self.views) - 1, "componentType": component, "count": len(elements), "type": kind}
        if normalized:
            acc["normalized"] = True
        if minmax:
            stored = [struct.unpack(fmt, struct.pack(fmt, *e)) for e in elements]
            acc["min"] = [min(e[i] for e in stored) for i in range(n)]
            acc["max"] = [max(e[i] for e in stored) for i in range(n)]
        self.accessors.append(acc)
        return len(self.accessors) - 1


# ----------------------------------------------------------------------------
# Scene helpers
# ----------------------------------------------------------------------------


def node_local(node):
    if "matrix" in node:
        return m_from_gltf(node["matrix"])
    return m_trs(
        tuple(node.get("translation", (0.0, 0.0, 0.0))),
        tuple(node.get("rotation", Q_ID)),
        tuple(node.get("scale", (1.0, 1.0, 1.0))),
    )


def parent_map(gltf):
    parents = {}
    for i, node in enumerate(gltf.get("nodes", [])):
        for child in node.get("children", []):
            parents[child] = i
    return parents


def world_matrices(gltf):
    """World matrix of every node (rest pose)."""
    nodes = gltf.get("nodes", [])
    parents = parent_map(gltf)
    cache = {}

    def world(i):
        if i not in cache:
            local = node_local(nodes[i])
            cache[i] = m_mul(world(parents[i]), local) if i in parents else local
        return cache[i]

    return [world(i) for i in range(len(nodes))]


def weighted_joints(gltf, blob):
    """For each skin: the set of joint slots that at least one vertex is weighted to."""
    used = {}
    for node in gltf.get("nodes", []):
        if "mesh" not in node or "skin" not in node:
            continue
        slots = used.setdefault(node["skin"], set())
        for prim in gltf["meshes"][node["mesh"]]["primitives"]:
            attrs = prim["attributes"]
            if "JOINTS_0" not in attrs or "WEIGHTS_0" not in attrs:
                continue
            joints = read_accessor(gltf, blob, attrs["JOINTS_0"])
            weights = read_accessor(gltf, blob, attrs["WEIGHTS_0"])
            for js, ws in zip(joints, weights):
                for j, w in zip(js, ws):
                    if w > 0.0:
                        slots.add(j)
    return used


# ----------------------------------------------------------------------------
# inspect
# ----------------------------------------------------------------------------


def inspect(path):
    gltf, blob = read_glb(path)
    size = os.path.getsize(path)
    nodes = gltf.get("nodes", [])
    meshes = gltf.get("meshes", [])
    prims = [p for m in meshes for p in m["primitives"]]
    print(f"file:        {path}")
    print(f"size:        {size} bytes ({size / 1024:.1f} KiB), binary chunk {len(blob)} bytes")
    print(f"generator:   {gltf.get('asset', {}).get('generator', '?')}")
    print(f"extensions:  {', '.join(gltf.get('extensionsUsed', [])) or '(none)'}")
    scenes = gltf.get("scenes", [])
    print(f"scenes:      {len(scenes)} (default {gltf.get('scene', 0)})")
    for i, scene in enumerate(scenes):
        roots = ", ".join(nodes[r].get("name", f"#{r}") for r in scene.get("nodes", []))
        print(f"  scene {i} {scene.get('name', '')!r}: roots [{roots}]")
    print(f"nodes:       {len(nodes)}")
    print(f"meshes:      {len(meshes)}")
    print(f"primitives:  {len(prims)}")

    vertices = triangles = 0
    lo, hi = [math.inf] * 3, [-math.inf] * 3
    attribute_names = set()
    for prim in prims:
        attribute_names.update(prim["attributes"].keys())
        pos = gltf["accessors"][prim["attributes"]["POSITION"]]
        vertices += pos["count"]
        count = gltf["accessors"][prim["indices"]]["count"] if "indices" in prim else pos["count"]
        if prim.get("mode", 4) == 4:
            triangles += count // 3
        if "min" in pos and "max" in pos:
            lo = [min(a, b) for a, b in zip(lo, pos["min"])]
            hi = [max(a, b) for a, b in zip(hi, pos["max"])]
    print(f"vertices:    {vertices}")
    print(f"triangles:   {triangles}")
    print(f"attributes:  {', '.join(sorted(attribute_names)) or '(none)'}")
    if vertices:
        fmt = lambda v: "(" + ", ".join(f"{x:.4f}" for x in v) + ")"
        print(f"bounds:      min {fmt(lo)} max {fmt(hi)} (mesh space, bind pose)")
        print(f"             size {fmt([b - a for a, b in zip(lo, hi)])}")
    print(f"materials:   {len(gltf.get('materials', []))}")
    print(f"textures:    {len(gltf.get('textures', []))}, images: {len(gltf.get('images', []))}")

    skins = gltf.get("skins", [])
    used = weighted_joints(gltf, blob)
    print(f"skins:       {len(skins)}")
    for i, skin in enumerate(skins):
        weighted = used.get(i, set())
        print(f"  skin {i} {skin.get('name', '')!r}: {len(skin['joints'])} joints, {len(weighted)} carry weight")

    animations = gltf.get("animations", [])
    print(f"animations:  {len(animations)}")
    for i, anim in enumerate(animations):
        start, end, keys = math.inf, -math.inf, 0
        for sampler in anim["samplers"]:
            acc = gltf["accessors"][sampler["input"]]
            keys = max(keys, acc["count"])
            if "min" in acc and "max" in acc:
                start, end = min(start, acc["min"][0]), max(end, acc["max"][0])
        targets = {c["target"].get("node") for c in anim["channels"]}
        span = f"{start:.4f} to {end:.4f} s" if end >= start else "no keys"
        print(
            f"  {i} {anim.get('name', '')!r}: {span}, {len(anim['channels'])} channels "
            f"on {len(targets)} nodes, up to {keys} keys per channel"
        )

    # What Bevy's glTF loader spawns for one instance of the default scene:
    # one entity per node reachable from the scene roots, plus one entity per
    # primitive of each mesh node (the scene root entity itself is not counted).
    if scenes:
        scene = scenes[gltf.get("scene", 0)]
        reachable, stack = 0, list(scene.get("nodes", []))
        extra = 0
        while stack:
            n = stack.pop()
            reachable += 1
            if "mesh" in nodes[n]:
                extra += len(meshes[nodes[n]["mesh"]]["primitives"])
            stack.extend(nodes[n].get("children", []))
        print(f"entities:    about {reachable + extra} per spawned instance ({reachable} nodes + {extra} primitives)")
    return 0


# ----------------------------------------------------------------------------
# build-player
# ----------------------------------------------------------------------------
#
# Everything below is tuning for the player model. Lengths are in WORLD units
# (one tile = 1.0) and are converted to the source file's units internally.

TARGET_HEIGHT = 1.70  # standing height of the character, sole to top of head

# Roles -> bone name suffix (the part after "mixamorig:" in the source rig).
BONES = {
    "hips": "Hips",
    "spine": ("Spine", "Spine1", "Spine2"),
    "neck": "Neck",
    "head": "Head",
    "shoulder": {"L": "LeftShoulder", "R": "RightShoulder"},
    "arm": {"L": "LeftArm", "R": "RightArm"},
    "forearm": {"L": "LeftForeArm", "R": "RightForeArm"},
    "hand": {"L": "LeftHand", "R": "RightHand"},
    "thigh": {"L": "LeftUpLeg", "R": "RightUpLeg"},
    "shin": {"L": "LeftLeg", "R": "RightLeg"},
    "foot": {"L": "LeftFoot", "R": "RightFoot"},
    "toe": {"L": "LeftToeBase", "R": "RightToeBase"},
}

WALK_KEY_RATE = 30.0  # keyframes per second
IDLE_KEY_RATE = 10.0  # the idle moves slowly: fewer keys, smaller file

# --- Walk -------------------------------------------------------------------
WALK_SPEED = 2.0  # world units per second the cycle is authored for
WALK_DURATION = 0.7  # seconds per cycle (two steps)
WALK_STRIDE = WALK_SPEED * WALK_DURATION  # world units covered per cycle
WALK_STANCE = 0.55  # fraction of the cycle each foot spends on the ground
WALK_WIDTH = 0.80  # step width as a fraction of the standing foot spacing
WALK_STRIKE_PITCH = math.radians(16.0)  # toe-up angle at heel strike
WALK_TOEOFF_PITCH = math.radians(-62.0)  # steepest toe-down angle, reached just after toe-off
WALK_TOEOFF_SHARE = 0.86  # share of that angle the foot has reached when it leaves the ground
WALK_TOE_ROLL = 0.4  # how far the toes have followed the foot at toe-off (0 = flat on the ground, 1 = in line)
WALK_TOEOFF_KNEE = math.radians(28.0)  # the trailing knee is at least this bent when its foot leaves
WALK_CLEARANCE = 0.05  # height of the lowest point of the swinging foot at mid swing
WALK_RETRACTION = 0.7  # share of the ground speed the foot has already picked up when it lands
WALK_MAX_BOB = 0.07  # upper bound for the vertical hip travel (top to bottom)
WALK_SWAY = 0.018  # sideways hip shift towards the standing leg
WALK_PELVIS_YAW = math.radians(6.0)
WALK_PELVIS_ROLL = math.radians(2.5)
WALK_CHEST_YAW = math.radians(7.0)
WALK_LEAN = math.radians(3.0)  # forward lean of the trunk
WALK_ARM_SWING = math.radians(22.0)
WALK_ELBOW_BASE = math.radians(0.0)
WALK_ELBOW_SWING = math.radians(10.0)
LEG_STRETCH = 0.995  # legs never extend past this fraction of their length

# The build stops when the authored walk misses these (see measure_walk).
WALK_MAX_MIDSTANCE_KNEE = 18.0  # degrees of knee flexion allowed at mid-stance (a crouch check)
WALK_MAX_CONTACT_ERROR = 0.006  # world units a planted foot may slide, float or sink per key

# --- Idle -------------------------------------------------------------------
IDLE_DURATION = 3.2  # seconds, one breath and one weight shift
IDLE_SWAY = 0.02
IDLE_BOB = 0.003  # the breath shows in the chest and shoulders; the hips barely move
IDLE_ROLL = math.radians(1.2)  # pelvis roll of the weight shift
IDLE_STRETCH = 0.999  # standing legs are this fraction of their full length (about 5 deg of knee)

# 8-bit vertex colours are used when they reproduce the source colours this
# closely (true for colours authored as n/255); otherwise 16-bit ones.
COLOUR_8BIT_TOLERANCE = 2.0e-4


class BuildError(Exception):
    pass


def smoothstep(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3.0 - 2.0 * x)


def curve_keys(keys, x):
    """Periodic curve through (position, value) keys on [0, 1).

    Monotone cubic interpolation: the curve only stops at keys that are local
    extremes or ends of a flat stretch, and it never overshoots a key.
    """
    n = len(keys)
    xs = [k[0] for k in keys] + [keys[0][0] + 1.0]
    ys = [k[1] for k in keys] + [keys[0][1]]
    secants = [(ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]) for i in range(n)]
    tangents = []
    for i in range(n):
        d0, d1 = secants[i - 1], secants[i]
        tangents.append(0.0 if d0 * d1 <= 0.0 else 2.0 * d0 * d1 / (d0 + d1))
    xx = x if x >= xs[0] else x + 1.0
    for i in range(n):
        if xs[i] <= xx <= xs[i + 1]:
            h = xs[i + 1] - xs[i]
            return hermite(ys[i], ys[i + 1], tangents[i] * h, tangents[(i + 1) % n] * h, (xx - xs[i]) / h)
    return ys[0]


def hermite(p0, p1, m0, m1, u):
    u2, u3 = u * u, u * u * u
    return (2 * u3 - 3 * u2 + 1) * p0 + (u3 - 2 * u2 + u) * m0 + (-2 * u3 + 3 * u2) * p1 + (u3 - u2) * m1


class Rig:
    """The deform skeleton in source units, with forward kinematics."""

    def __init__(self, names, parents, rest_world):
        self.names = names  # bone name per joint, parents before children
        self.parents = parents  # index into names, -1 for the root bone
        self.index = {n.split(":")[-1]: i for i, n in enumerate(names)}
        self.rest_wq = [m_rotation(m) for m in rest_world]
        self.rest_wp = [m_translation(m) for m in rest_world]
        self.rest_lq, self.rest_lt = [], []
        for i, parent in enumerate(parents):
            if parent < 0:
                self.rest_lq.append(self.rest_wq[i])
                self.rest_lt.append(self.rest_wp[i])
            else:
                inv = q_conj(self.rest_wq[parent])
                self.rest_lq.append(q_norm(q_mul(inv, self.rest_wq[i])))
                self.rest_lt.append(q_rot(inv, v_sub(self.rest_wp[i], self.rest_wp[parent])))

    def bone(self, role, side=None):
        name = BONES[role] if side is None else BONES[role][side]
        return self.index[name]

    def solve(self, root_position, deltas):
        """Forward kinematics.

        `deltas` maps a joint index to a WORLD-space rotation applied on top of
        that bone's rest orientation. Bones without an entry keep their rest
        rotation relative to their parent. Returns (world rotations, world
        positions, local rotations).
        """
        wq, wp, lq = [], [], []
        for i, parent in enumerate(self.parents):
            if parent < 0:
                q = q_mul(deltas[i], self.rest_wq[i]) if i in deltas else self.rest_wq[i]
                wq.append(q_norm(q))
                wp.append(tuple(root_position))
                lq.append(wq[i])
                continue
            if i in deltas:
                q = q_norm(q_mul(deltas[i], self.rest_wq[i]))
                local = q_norm(q_mul(q_conj(wq[parent]), q))
            else:
                local = self.rest_lq[i]
                q = q_norm(q_mul(wq[parent], local))
            wq.append(q)
            lq.append(local)
            wp.append(v_add(wp[parent], q_rot(wq[parent], self.rest_lt[i])))
        return wq, wp, lq


def load_player_source(path):
    """Reads the raw export: merged vertex data, kept joints, rest pose."""
    gltf, blob = read_glb(path)
    nodes = gltf["nodes"]
    skinned = [i for i, n in enumerate(nodes) if "mesh" in n and "skin" in n]
    if len(skinned) != 1:
        raise BuildError(f"expected exactly one skinned mesh node, found {len(skinned)}")
    mesh_node = nodes[skinned[0]]
    mesh = gltf["meshes"][mesh_node["mesh"]]
    skin = gltf["skins"][mesh_node["skin"]]
    joints = skin["joints"]
    world = world_matrices(gltf)
    mesh_world = world[skinned[0]]
    if any(abs(mesh_world[r][c] - M_ID[r][c]) > 1e-6 for r in range(4) for c in range(4)):
        raise BuildError("the mesh node has a transform; apply it in the source file first")
    if "inverseBindMatrices" not in skin:
        raise BuildError("the skin has no inverse bind matrices")
    ibm = [m_from_gltf(e) for e in read_accessor(gltf, blob, skin["inverseBindMatrices"])]
    # The pose generators measure the character from the vertex positions, so
    # the rest pose (node transforms) has to be the bind pose.
    size = max(abs(c) for e in read_accessor(gltf, blob, mesh["primitives"][0]["attributes"]["POSITION"]) for c in e)
    for slot, node in enumerate(joints):
        rest_skin = m_mul(world[node], ibm[slot])
        if any(abs(rest_skin[r][c] - M_ID[r][c]) > 1e-3 * (size if c == 3 else 1.0) for r in range(3) for c in range(4)):
            raise BuildError(
                f"bone {nodes[node].get('name', node)!r} is posed away from its bind pose; "
                "apply the pose as the rest pose in the source file first"
            )

    # One shared look for every material, apart from its flat base colour.
    def look(material):
        m = json.loads(json.dumps(material))
        m.pop("name", None)
        m.get("pbrMetallicRoughness", {}).pop("baseColorFactor", None)
        return m

    material_look = None
    vertices, triangles = [], []
    for prim in mesh["primitives"]:
        if prim.get("mode", 4) != 4:
            raise BuildError("only triangle primitives are supported")
        if "material" not in prim:
            raise BuildError("a primitive has no material; this tool takes each face's colour from its material")
        material = gltf["materials"][prim["material"]]
        pbr = material.get("pbrMetallicRoughness", {})
        if any(k.endswith("Texture") for k in list(material) + list(pbr)):
            raise BuildError("textured materials are not supported; this tool bakes flat colours")
        if material_look is None:
            material_look = look(material)
        elif look(material) != material_look:
            raise BuildError("materials differ in more than base colour; cannot merge into one")
        colour = tuple(pbr.get("baseColorFactor", (1.0, 1.0, 1.0, 1.0)))
        attrs = prim["attributes"]
        for required in ("POSITION", "NORMAL", "JOINTS_0", "WEIGHTS_0"):
            if required not in attrs:
                raise BuildError(f"a primitive has no {required} attribute")
        if "JOINTS_1" in attrs or "WEIGHTS_1" in attrs:
            raise BuildError(
                "the mesh has more than 4 bone influences per vertex (JOINTS_1/WEIGHTS_1); "
                "limit it to 4 in the source file (Blender: Limit Total) and export again"
            )
        pos = read_accessor(gltf, blob, attrs["POSITION"])
        nor = read_accessor(gltf, blob, attrs["NORMAL"])
        jnt = read_accessor(gltf, blob, attrs["JOINTS_0"])
        wgt = read_accessor(gltf, blob, attrs["WEIGHTS_0"])
        if "COLOR_0" in attrs:
            raise BuildError("the source already has vertex colours")
        base = len(vertices)
        for p, n, j, w in zip(pos, nor, jnt, wgt):
            vertices.append((p, n, j, w, colour))
        if "indices" in prim:
            idx = [i[0] for i in read_accessor(gltf, blob, prim["indices"])]
        else:
            idx = list(range(len(pos)))
        triangles.extend(base + i for i in idx)

    # Joints that carry weight, plus the ancestors needed to reach them.
    parents = parent_map(gltf)
    joint_slot = {node: slot for slot, node in enumerate(joints)}
    weighted = set()
    for _, _, j, w, _ in vertices:
        weighted.update(slot for slot, weight in zip(j, w) if weight > 0.0)
    keep_nodes = set()
    for slot in weighted:
        node = joints[slot]
        while node in joint_slot and node not in keep_nodes:
            keep_nodes.add(node)
            node = parents.get(node, -1)
    # A kept joint whose parent is not a kept joint hangs off the skeleton root.
    # Its local transform then absorbs every dropped ancestor (rest world pose
    # is preserved because locals are recomputed from world matrices).
    order = []

    def visit(node):
        if node in keep_nodes:
            order.append(node)
        for child in nodes[node].get("children", []):
            visit(child)

    scene = gltf["scenes"][gltf.get("scene", 0)]
    for root in scene["nodes"]:
        visit(root)

    def kept_parent(node):
        node = parents.get(node, -1)
        while node != -1 and node not in keep_nodes:
            node = parents.get(node, -1)
        return node

    new_index = {node: i for i, node in enumerate(order)}
    rig_parents = [new_index.get(kept_parent(node), -1) for node in order]
    if rig_parents.count(-1) != 1:
        raise BuildError("the weighted bones do not form a single tree")
    slot_to_new = {joint_slot[node]: new_index[node] for node in order}

    return {
        "gltf": gltf,
        "vertices": vertices,
        "triangles": triangles,
        "material_look": material_look,
        "names": [nodes[n].get("name", f"bone{n}") for n in order],
        "parents": rig_parents,
        "rest_world": [world[n] for n in order],
        "ibm": [ibm[joint_slot[n]] for n in order],
        "slot_to_new": slot_to_new,
        "source_joint_count": len(joints),
    }


def skin_positions(src, skin_matrices):
    """Linear blend skinning of every source vertex with the given joint matrices."""
    out = []
    remap = src["slot_to_new"]
    for p, _, joints, weights, _ in src["vertices"]:
        x = y = z = 0.0
        for slot, w in zip(joints, weights):
            if w > 0.0:
                q = m_point(skin_matrices[remap[slot]], p)
                x, y, z = x + q[0] * w, y + q[1] * w, z + q[2] * w
        out.append((x, y, z))
    return out


def pose_skin_matrices(src, wq, wp):
    return [m_mul(m_trs(wp[i], wq[i]), src["ibm"][i]) for i in range(len(wq))]


class Character:
    """Measurements taken from the rest pose, and the pose generators."""

    def __init__(self, src):
        self.src = src
        self.rig = rig = Rig(src["names"], src["parents"], src["rest_world"])
        missing = [
            n
            for role in BONES.values()
            for n in ([role] if isinstance(role, str) else role if isinstance(role, tuple) else role.values())
            if n not in rig.index
        ]
        if missing:
            raise BuildError(f"bones not found in the skin: {missing}")
        pos = rig.rest_wp

        # Which way does the character face? Left hip minus right hip is the
        # lateral axis, toes point forward. The tool expects +X left, +Z forward.
        lateral = v_norm(v_sub(pos[rig.bone("thigh", "L")], pos[rig.bone("thigh", "R")]))
        toes = v_add(
            v_sub(pos[rig.bone("toe", "L")], pos[rig.bone("foot", "L")]),
            v_sub(pos[rig.bone("toe", "R")], pos[rig.bone("foot", "R")]),
        )
        forward = v_norm((toes[0], 0.0, toes[2]))
        if lateral[0] < 0.98 or forward[2] < 0.9:
            raise BuildError(
                f"expected a character facing +Z with its left side on +X; found left {lateral}, forward {forward}"
            )
        self.hips_rest = pos[rig.bone("hips")]

        # Per-leg measurements.
        self.leg = {}
        for side in ("L", "R"):
            thigh, shin, foot, toe = (rig.bone(r, side) for r in ("thigh", "shin", "foot", "toe"))
            info = {
                "thigh": thigh,
                "shin": shin,
                "foot": foot,
                "toe": toe,
                "l1": v_len(v_sub(pos[shin], pos[thigh])),
                "l2": v_len(v_sub(pos[foot], pos[shin])),
                "thigh_dir": v_norm(v_sub(pos[shin], pos[thigh])),
                "shin_dir": v_norm(v_sub(pos[foot], pos[shin])),
                "hip_offset": v_sub(pos[thigh], self.hips_rest),
            }
            # Foot shape from the vertices that mostly follow the foot and toe bones.
            remap = src["slot_to_new"]
            pts, parts = [], []
            for number, (p, _, joints, weights, _) in enumerate(src["vertices"]):
                pairs = [(remap[slot], wt) for slot, wt in zip(joints, weights) if wt > 0.0]
                w = sum(wt for j, wt in pairs if j in (foot, toe))
                if w > 0.5:
                    pts.append(v_sub(p, pos[foot]))
                    toe_share = sum(wt for j, wt in pairs if j == toe) / sum(wt for _, wt in pairs)
                    parts.append((v_sub(p, pos[foot]), v_sub(p, pos[toe]), toe_share, number, pairs))
            if len(pts) < 6:
                raise BuildError(f"cannot find the {side} foot geometry")
            z_min, z_max = min(p[2] for p in pts), max(p[2] for p in pts)
            third = (z_max - z_min) * 0.3
            heel = [p for p in pts if p[2] <= z_min + third]
            front = [p for p in pts if p[2] >= z_max - third]
            heel_low = min(heel, key=lambda p: p[1])
            front_low = min(front, key=lambda p: p[1])
            # Toe-up rotation that puts the heel and the front of the sole level.
            flatten = math.atan2(heel_low[1] - front_low[1], front_low[2] - heel_low[2])
            q = q_axis(AXIS_X, -flatten)
            flat = [q_rot(q, p) for p in pts]
            ball = q_rot(q, v_sub(pos[toe], pos[foot]))
            info.update(
                flatten=flatten,
                drop=-min(p[1] for p in flat),  # ankle height above the sole
                ball_forward=ball[2],  # toe joint ahead of the ankle
                ball_up=ball[1],  # toe joint above (+) or below (-) the ankle
                toe_tip=max(p[2] for p in flat),
                ankle_x=pos[foot][0] - self.hips_rest[0],
                parts=parts,  # foot vertices: (from ankle, from toe joint, toe share, vertex, weights)
                toe_from_ankle=v_sub(pos[toe], pos[foot]),
            )
            self.leg[side] = info
            # The point the foot rocks about while the toes are up: the vertex
            # that is lowest at the heel-strike angle (flat-foot coordinates).
            info["heel"] = min(self.foot_points(side, WALK_STRIKE_PITCH, WALK_STRIKE_PITCH), key=lambda yz: yz[0])[2]
            # ... and the tip of the toes, which it rolls over last of all.
            tip = math.radians(-30.0)
            info["tip"] = min(self.foot_points(side, tip, tip), key=lambda yz: yz[0])[2]
        # Symmetric foot spacing about the hips.
        half = (self.leg["L"]["ankle_x"] - self.leg["R"]["ankle_x"]) * 0.5
        self.leg["L"]["ankle_x"], self.leg["R"]["ankle_x"] = half, -half
        # Ankles stand under the hip joints (average of both sides).
        self.ankle_z = (self.leg["L"]["hip_offset"][2] + self.leg["R"]["hip_offset"][2]) * 0.5
        self.ground = 0.0  # the poses are built on a ground plane at y = 0 (source units)
        self.unit = 1.0  # set by fit(): source units per world unit
        # The two legs of a rig are rarely the same length. A constant pelvis
        # roll puts each hip joint at the height its own leg reaches, so both
        # knees straighten equally and neither stands bent.
        self.level = 0.0
        hx, _, hz = self.hips_rest
        targets = self.stand_targets()
        lo, hi = math.radians(-8.0), math.radians(8.0)
        for _ in range(40):
            mid = (lo + hi) * 0.5
            roll = q_axis(AXIS_Z, mid)
            left = self.max_hips_y("L", (hx, hz), roll, targets["L"], 1.0)
            right = self.max_hips_y("R", (hx, hz), roll, targets["R"], 1.0)
            if left is None or right is None:
                raise BuildError("the legs cannot reach the ground in the standing pose")
            # A positive roll raises the left hip joint: it lowers what the left leg allows.
            if left > right:
                lo = mid
            else:
                hi = mid
        self.level = (lo + hi) * 0.5
        self.level_q = q_axis(AXIS_Z, self.level)

    # -- legs ---------------------------------------------------------------

    def hip_joint(self, side, hips_pos, hips_delta):
        return v_add(hips_pos, q_rot(hips_delta, self.leg[side]["hip_offset"]))

    def max_hips_y(self, side, hips_xz, hips_delta, ankle, stretch):
        """Highest hip (root bone) height at which this leg still reaches `ankle`."""
        leg = self.leg[side]
        off = q_rot(hips_delta, leg["hip_offset"])
        dx = hips_xz[0] + off[0] - ankle[0]
        dz = hips_xz[1] + off[2] - ankle[2]
        reach = (leg["l1"] + leg["l2"]) * stretch
        horizontal = dx * dx + dz * dz
        if horizontal >= reach * reach:
            return None
        return ankle[1] + math.sqrt(reach * reach - horizontal) - off[1]

    def leg_deltas(self, side, hip, ankle, foot_pitch, toe_pitch, deltas):
        """Two-bone IK in the plane through the hip, the ankle and straight ahead."""
        leg = self.leg[side]
        l1, l2 = leg["l1"], leg["l2"]
        to_ankle = v_sub(ankle, hip)
        d = min(v_len(to_ankle), (l1 + l2) * 0.9999)
        e = v_norm(to_ankle)
        cos_a = max(-1.0, min(1.0, (l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)))
        a = math.acos(cos_a)
        n = v_norm(v_sub(AXIS_Z, v_scale(e, v_dot(AXIS_Z, e))))  # the knee bends forwards
        knee = v_add(hip, v_scale(v_add(v_scale(e, math.cos(a)), v_scale(n, math.sin(a))), l1))
        reached = v_add(hip, v_scale(e, d))
        deltas[leg["thigh"]] = q_between(leg["thigh_dir"], v_sub(knee, hip))
        deltas[leg["shin"]] = q_between(leg["shin_dir"], v_sub(reached, knee))
        deltas[leg["foot"]] = q_axis(AXIS_X, -(leg["flatten"] + foot_pitch))
        deltas[leg["toe"]] = q_axis(AXIS_X, -(leg["flatten"] + toe_pitch))

    def foot_points(self, side, pitch, toe_pitch):
        """Foot vertices relative to the ankle for the given foot and toe angles.

        Returns (y, z, flat) per vertex, where `flat` is the vertex's (y, z)
        on the flat foot. Angles are toe-up, measured from the flat foot.
        """
        leg = self.leg[side]
        cf, sf = math.cos(leg["flatten"] + pitch), math.sin(leg["flatten"] + pitch)
        ct, st = math.cos(leg["flatten"] + toe_pitch), math.sin(leg["flatten"] + toe_pitch)
        c0, s0 = math.cos(leg["flatten"]), math.sin(leg["flatten"])
        joint = leg["toe_from_ankle"]
        jy, jz = joint[1] * cf + joint[2] * sf, -joint[1] * sf + joint[2] * cf
        out = []
        for from_ankle, from_toe, toe_share, _, _ in leg["parts"]:
            y = from_ankle[1] * cf + from_ankle[2] * sf
            z = -from_ankle[1] * sf + from_ankle[2] * cf
            if toe_share > 0.0:
                ty = jy + from_toe[1] * ct + from_toe[2] * st
                tz = jz - from_toe[1] * st + from_toe[2] * ct
                y, z = y + (ty - y) * toe_share, z + (tz - z) * toe_share
            flat = (from_ankle[1] * c0 + from_ankle[2] * s0, -from_ankle[1] * s0 + from_ankle[2] * c0)
            out.append((y, z, flat))
        return out

    def ankle_from_sole(self, side, x, ground_y, ref_z, pitch, toe_pitch):
        """Ankle position for a foot whose flat ankle would stand over (x, ref_z).

        Height: the lowest vertex of the foot, at these angles, is put exactly
        on `ground_y`. Along the path the foot rolls without slipping: a toe-up
        pitch rocks it about the bottom of the heel; a toe-down pitch about the
        toe joint while the toes lie flat, and about the tip of the toes for
        whatever angle the toes themselves have turned.
        """
        leg = self.leg[side]
        low = min(p[0] for p in self.foot_points(side, pitch, toe_pitch))

        def turned_z(point, angle):
            return -point[0] * math.sin(angle) + point[1] * math.cos(angle)

        if pitch > 0.0:
            heel = leg["heel"]
            z = heel[1] - turned_z(heel, pitch)
        else:
            ball, tip = (leg["ball_up"], leg["ball_forward"]), leg["tip"]
            z = tip[1] + turned_z((ball[0] - tip[0], ball[1] - tip[1]), toe_pitch) - turned_z(ball, pitch)
        return (x, ground_y - low, ref_z + z)

    # -- standing -----------------------------------------------------------

    def stand_targets(self):
        hx, _, hz = self.hips_rest
        return {
            s: self.ankle_from_sole(s, hx + self.leg[s]["ankle_x"], self.ground, hz + self.ankle_z, 0.0, 0.0)
            for s in ("L", "R")
        }

    def stand_height(self, stretch):
        hx, _, hz = self.hips_rest
        targets = self.stand_targets()
        return min(self.max_hips_y(s, (hx, hz), self.level_q, targets[s], stretch) for s in ("L", "R"))

    def stand_pose(self):
        hx, _, hz = self.hips_rest
        hips = (hx, self.stand_height(IDLE_STRETCH), hz)
        deltas = {self.rig.bone("hips"): self.level_q}
        targets = self.stand_targets()
        for s in ("L", "R"):
            self.leg_deltas(s, self.hip_joint(s, hips, self.level_q), targets[s], 0.0, 0.0, deltas)
        return hips, deltas

    def fit(self):
        """Finds the ground plane and the scale from the standing pose."""
        hips, deltas = self.stand_pose()
        wq, wp, _ = self.rig.solve(hips, deltas)
        ys = [p[1] for p in skin_positions(self.src, pose_skin_matrices(self.src, wq, wp))]
        height = max(ys) - min(ys)
        self.unit = height / TARGET_HEIGHT
        return height

    # -- idle ---------------------------------------------------------------

    def idle_pose(self, t):
        u = self.unit
        rig = self.rig
        phase = 2.0 * math.pi * t / IDLE_DURATION
        breath = 0.5 - 0.5 * math.cos(phase)  # 0 = exhaled, 1 = inhaled
        shift = math.sin(phase + 0.9)  # weight shift, +1 = towards the left foot
        hx, _, hz = self.hips_rest
        base = self._idle_top - IDLE_BOB * u
        hips = (hx + IDLE_SWAY * u * shift, base + IDLE_BOB * u * breath, hz)
        deltas = {}
        roll = IDLE_ROLL * shift  # the hip over the loaded leg rises a little
        hips_delta = q_axis(AXIS_Z, self.level + roll)
        deltas[rig.bone("hips")] = hips_delta
        # The trunk leans back against the hip shift, and the chest lifts on the in-breath.
        for k, name in enumerate(BONES["spine"], start=1):
            f = k / 3.0
            deltas[rig.index[name]] = q_mul(
                q_axis(AXIS_Z, roll * (1.0 - 1.4 * f)),
                q_axis(AXIS_X, math.radians(-2.5) * f * breath),
            )
        chest = deltas[rig.index[BONES["spine"][-1]]]
        head = q_axis(AXIS_Y, math.radians(5.0) * math.sin(phase + 2.4))
        deltas[rig.bone("head")] = head
        deltas[rig.bone("neck")] = q_norm(tuple((a + b) * 0.5 for a, b in zip(chest, head)))
        for s, sign in (("L", 1.0), ("R", -1.0)):
            # Shoulders rise with the breath, arms keep hanging and drift a little.
            deltas[rig.bone("shoulder", s)] = q_mul(chest, q_axis(AXIS_Z, sign * math.radians(2.5) * breath))
            drift = math.radians(2.5) * math.sin(phase - 0.6 + (0.5 if s == "L" else 0.0))
            arm = q_axis(AXIS_X, -drift)
            deltas[rig.bone("arm", s)] = arm
            deltas[rig.bone("forearm", s)] = q_mul(arm, q_axis(AXIS_X, math.radians(-1.5) * breath))
        targets = self.stand_targets()
        for s in ("L", "R"):
            self.leg_deltas(s, self.hip_joint(s, hips, hips_delta), targets[s], 0.0, 0.0, deltas)
        return hips, deltas

    def prepare_idle(self):
        """Highest standing height that keeps both legs within reach all through the loop."""
        self._idle_top = 0.0
        top = math.inf
        hx, _, hz = self.hips_rest
        targets = self.stand_targets()
        for i in range(64):
            hips, deltas = self.idle_pose(IDLE_DURATION * i / 64)
            for s in ("L", "R"):
                limit = self.max_hips_y(s, (hips[0], hips[2]), deltas[self.rig.bone("hips")], targets[s], IDLE_STRETCH)
                top = min(top, limit - (hips[1] - self._idle_top))
        # idle_pose() puts the hips at _idle_top at the top of the breath.
        self._idle_top = top

    # -- walk ---------------------------------------------------------------

    def walk_foot(self, side, p):
        """Ankle target and foot/toe pitch at cycle phase p (right heel strikes at 0)."""
        u = self.unit
        leg = self.leg[side]
        q = (p if side == "R" else p + 0.5) % 1.0  # phase since this foot's heel strike
        stance = WALK_STANCE
        stride = WALK_STRIDE * u
        travel = stride * stance  # distance the planted foot slides back under the hips
        centre = self.hips_rest[2] + self.ankle_z + self._walk_bias * u
        z_strike, z_off = centre + travel * 0.5, centre - travel * 0.5
        swing = 1.0 - stance
        # The foot is still rolling onto its toes when it leaves the ground, so
        # the knee is already bending and nothing stops and restarts at toe-off.
        pitch = curve_keys(
            [
                (0.0, WALK_STRIKE_PITCH),
                (stance * 0.17, 0.0),
                (stance * 0.50, 0.0),
                (stance, WALK_TOEOFF_PITCH * WALK_TOEOFF_SHARE),
                (stance + swing * 0.14, WALK_TOEOFF_PITCH),
                (stance + swing * 0.72, WALK_STRIKE_PITCH * 0.4),
            ],
            q,
        )
        x = self.hips_rest[0] + leg["ankle_x"] * WALK_WIDTH
        if q <= stance:
            ref_z = z_strike - stride * q
            lift = 0.0
            # The toes stay flat while the heel rises and start to follow the
            # foot just before it leaves: the last contact is the tip of the toes.
            roll = WALK_TOE_ROLL * smoothstep((q - stance * 0.75) / (stance * 0.25))
            toe_pitch = pitch if pitch > 0.0 else pitch * roll
        else:
            s = (q - stance) / swing
            # Leave the ground at ground speed and arrive with most of it, so
            # the foot is not still travelling forwards when it touches down.
            m = -stride * swing
            ref_z = hermite(z_off, z_strike, m, m * WALK_RETRACTION, s)
            # The lowest point of the foot leaves the ground at once and comes
            # down onto it at heel strike: no skimming at either end.
            lift = WALK_CLEARANCE * u * math.sin(math.pi * s)
            toe_pitch = pitch if pitch > 0.0 else pitch * (WALK_TOE_ROLL + (1.0 - WALK_TOE_ROLL) * smoothstep(s / 0.3))
        ankle = self.ankle_from_sole(side, x, self.ground + lift, ref_z, pitch, toe_pitch)
        return ankle, pitch, toe_pitch

    def walk_trunk(self, p):
        """Hip position (without height) and the trunk/arm rotations at phase p."""
        u = self.unit
        rig = self.rig
        a = 2.0 * math.pi * p
        hx, _, hz = self.hips_rest
        # Right heel strikes at p = 0: the right hip leads, the chest counter-rotates.
        pelvis_yaw = WALK_PELVIS_YAW * math.cos(a)
        chest_yaw = -WALK_CHEST_YAW * math.cos(a)
        # Mid right stance is near p = 0.3: the pelvis drops on the swinging (left) side
        # and shifts over the standing foot.
        side_wave = math.sin(a - 0.3)
        pelvis_roll = -WALK_PELVIS_ROLL * side_wave
        sway = -WALK_SWAY * u * side_wave
        deltas = {}
        hips_delta = q_mul(
            q_axis(AXIS_Y, pelvis_yaw),
            q_mul(q_axis(AXIS_Z, self.level + pelvis_roll), q_axis(AXIS_X, WALK_LEAN * 0.5)),
        )
        deltas[rig.bone("hips")] = hips_delta
        for k, name in enumerate(BONES["spine"], start=1):
            f = k / 3.0
            deltas[rig.index[name]] = q_mul(
                q_axis(AXIS_Y, pelvis_yaw + (chest_yaw - pelvis_yaw) * f),
                q_mul(
                    q_axis(AXIS_Z, pelvis_roll * (1.0 - 1.5 * f)),
                    q_axis(AXIS_X, WALK_LEAN * (0.5 + 0.5 * f)),
                ),
            )
        chest = deltas[rig.index[BONES["spine"][-1]]]
        # The head keeps looking where the character is going.
        head = q_axis(AXIS_X, WALK_LEAN * 0.3)
        deltas[rig.bone("head")] = head
        deltas[rig.bone("neck")] = q_norm(tuple((x + y) * 0.5 for x, y in zip(chest, head)))
        for s, sign in (("L", 1.0), ("R", -1.0)):
            # The left arm is forward when the right leg is; arms trail the legs slightly.
            swing = sign * WALK_ARM_SWING * math.cos(a - 0.25)
            forward = 0.5 + 0.5 * sign * math.cos(a - 0.45)  # 1 = arm fully forward
            elbow = WALK_ELBOW_BASE + WALK_ELBOW_SWING * forward
            deltas[rig.bone("arm", s)] = q_mul(chest, q_axis(AXIS_X, -swing))
            deltas[rig.bone("forearm", s)] = q_mul(chest, q_axis(AXIS_X, -(swing + elbow)))
        return (hx + sway, hz), deltas

    def walk_stretch(self, side, p):
        """How far this leg may straighten at phase p, as a fraction of its length.

        Nearly all the way from heel strike to late stance. Around toe-off it
        has to keep some bend, so the knee is already folding when the foot
        leaves the ground and does not snap straight and back.
        """
        q = (p if side == "R" else p + 0.5) % 1.0
        stance, swing = WALK_STANCE, 1.0 - WALK_STANCE
        bent = min(LEG_STRETCH, math.cos(WALK_TOEOFF_KNEE * 0.5))
        return curve_keys(
            [
                (0.0, LEG_STRETCH),
                (stance * 0.60, LEG_STRETCH),
                (stance, bent),
                (stance + swing * 0.30, bent),
                (stance + swing * 0.75, LEG_STRETCH),
            ],
            q,
        )

    def walk_limits(self, samples):
        """Highest hip height at which both legs reach their targets, per phase."""
        limits = []
        for i in range(samples):
            p = i / samples
            (x, z), deltas = self.walk_trunk(p)
            hips_delta = deltas[self.rig.bone("hips")]
            per_leg = []
            for s in ("L", "R"):
                ankle, _, _ = self.walk_foot(s, p)
                m = self.max_hips_y(s, (x, z), hips_delta, ankle, self.walk_stretch(s, p))
                if m is None:
                    raise BuildError(
                        f"the {s} leg cannot reach its footstep at phase {p:.2f}: "
                        "shorten WALK_DURATION (the stride) or WALK_STANCE"
                    )
                per_leg.append(m)
            limits.append(per_leg)
        return limits

    def prepare_walk(self):
        """Chooses where the feet land and the hip height curve.

        The planted range is slid forwards or backwards under the hips to the
        place where the legs need the least crouching over the whole cycle.
        """
        u = self.unit
        samples = 96

        def floor_for(bias):
            self._walk_bias = bias
            try:
                return min(min(pair) for pair in self.walk_limits(48))
            except BuildError:
                return -math.inf

        # Ternary search: the lowest point of the limit is highest for one bias.
        lo, hi = -0.5 * WALK_STRIDE, 0.5 * WALK_STRIDE
        for _ in range(48):
            a, b = lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0
            fa, fb = floor_for(a), floor_for(b)
            if fa == -math.inf and fb == -math.inf:
                lo, hi = a, b  # both ends out of reach: the answer is in the middle
            elif fa < fb:
                lo = a
            else:
                hi = b
        self._walk_bias = (lo + hi) * 0.5
        limits = [min(pair) for pair in self.walk_limits(samples)]
        # Both steps get the same hip motion, whichever leg is the shorter one.
        half = samples // 2
        limits = [min(limits[i], limits[(i + half) % samples]) for i in range(half)]
        # The hips ride a smooth wave, once per step: lowest while both feet are
        # down, highest as the body passes over the standing foot. The wave is
        # the sum of two sines (so it can have broad tops and a quicker rise
        # than fall). Of all such waves that the legs can follow, take the one
        # that keeps the hips highest on average: it hugs the limit from below,
        # which keeps the standing knee as straight as the stride allows.
        table = [
            (math.cos(a), math.sin(a), math.cos(2.0 * a), math.sin(2.0 * a))
            for a in (2.0 * math.pi * i / half for i in range(half))
        ]
        bob = WALK_MAX_BOB * u

        def score(c):
            wave = [c[0] * t[0] + c[1] * t[1] + c[2] * t[2] + c[3] * t[3] for t in table]
            base = min(l - w for l, w in zip(limits, wave))
            # Staying within the allowed hip travel matters more than height.
            return base - 10.0 * max(0.0, max(wave) - min(wave) - bob), base

        c = [0.0, 0.0, 0.0, 0.0]
        directions = []
        for i in range(4):
            for si in (1.0, -1.0):
                directions.append(tuple(si if k == i else 0.0 for k in range(4)))
                for j in range(i + 1, 4):
                    for sj in (1.0, -1.0):
                        directions.append(tuple(si if k == i else sj if k == j else 0.0 for k in range(4)))
        best = score(c)[0]
        size = 0.25 * bob
        while size > 1e-6 * bob:
            improved = False
            for d in directions:
                trial = [c[k] + d[k] * size for k in range(4)]
                value = score(trial)[0]
                if value > best + 1e-12 * u:
                    c, best, improved = trial, value, True
            if not improved:
                size *= 0.5
        self._walk_hips = (score(c)[1], tuple(c))

    def walk_hips_y(self, p):
        base, c = self._walk_hips
        a = 4.0 * math.pi * p
        return base + c[0] * math.cos(a) + c[1] * math.sin(a) + c[2] * math.cos(2.0 * a) + c[3] * math.sin(2.0 * a)

    def walk_pose(self, p):
        (x, z), deltas = self.walk_trunk(p)
        hips = (x, self.walk_hips_y(p), z)
        hips_delta = deltas[self.rig.bone("hips")]
        for s in ("L", "R"):
            ankle, pitch, toe_pitch = self.walk_foot(s, p)
            self.leg_deltas(s, self.hip_joint(s, hips, hips_delta), ankle, pitch, toe_pitch, deltas)
        return hips, deltas


def sample_clip(character, pose_fn, duration, key_rate):
    """Samples a pose function into per-bone local rotations and hip positions."""
    count = max(2, int(round(duration * key_rate)))
    times = [duration * i / count for i in range(count + 1)]
    rotations = [[] for _ in character.rig.names]
    hips = []
    for i in range(count):
        position, deltas = pose_fn(duration * i / count)
        _, _, local = character.rig.solve(position, deltas)
        for b, q in enumerate(local):
            if rotations[b] and q_dot(rotations[b][-1], q) < 0.0:
                q = tuple(-c for c in q)  # keep neighbouring keys on the same hemisphere
            rotations[b].append(q)
        hips.append(position)
    for track in rotations:
        # Loop rule: the last key is the first key. Flipping every sign of the
        # first key would be the same rotation but not the same numbers, so
        # check the seam interpolates the short way round.
        if q_dot(track[-1], track[0]) < 0.0:
            raise BuildError("a rotation track does not close on the same hemisphere")
        track.append(track[0])
    hips.append(hips[0])
    return {"times": times, "rotations": rotations, "hips": hips}


def quantise_weights(weights):
    """Four weights -> unsigned 16-bit values that sum to exactly 65535."""
    total = sum(weights)
    exact = [w / total * 65535.0 for w in weights]
    q = [int(math.floor(e)) for e in exact]
    order = sorted(range(4), key=lambda i: (exact[i] - q[i], -i), reverse=True)
    for i in range(65535 - sum(q)):
        q[order[i % 4]] += 1
    return tuple(q)


def build_player(src_path, out_path):
    try:
        return _build_player(src_path, out_path)
    except BuildError as e:
        print(f"build-player: {e}", file=sys.stderr)
    except (KeyError, IndexError, TypeError, struct.error) as e:
        # A file this tool was not written for: say so instead of a traceback.
        print(
            f"build-player: {src_path} is not laid out the way this tool expects "
            f"({type(e).__name__}: {e}). Run `inspect` on it; see tools/README.md for what build-player needs.",
            file=sys.stderr,
        )
    return 1


def _build_player(src_path, out_path):
    src = load_player_source(src_path)
    character = Character(src)
    rig = character.rig

    stand_height = character.fit()
    unit = character.unit  # source units per world unit
    scale = 1.0 / unit
    character.prepare_idle()
    character.prepare_walk()
    walk = measure_walk(character)
    problems = walk_problems(walk)
    if problems:
        print_walk(walk)
        raise BuildError("the walk does not meet the tool's checks, nothing was written:\n  " + "\n  ".join(problems))

    # Source space -> model space: uniform scale, then put the point on the
    # ground below the hips (standing pose) at the origin.
    stand_hips, stand_deltas = character.stand_pose()
    wq, wp, _ = rig.solve(stand_hips, stand_deltas)
    stand = skin_positions(src, pose_skin_matrices(src, wq, wp))
    ground = min(p[1] for p in stand)
    offset = (-stand_hips[0] * scale, -ground * scale, -stand_hips[2] * scale)
    to_model = m_mul(m_trs(offset), m_trs(s=(scale, scale, scale)))
    from_model = m_inverse(to_model)

    def model_point(p):
        return (p[0] * scale + offset[0], p[1] * scale + offset[1], p[2] * scale + offset[2])

    # ---- skeleton: rest pose kept, scale dropped from the bones ------------
    rest_world_new = [m_trs(model_point(rig.rest_wp[i]), rig.rest_wq[i]) for i in range(len(rig.names))]
    ibm_new = []
    rest_error = 0.0
    for i in range(len(rig.names)):
        # Same skinning matrix at rest as the source: W' * IBM' = A * (W * IBM) * A^-1
        rest_skin = m_mul(src["rest_world"][i], src["ibm"][i])
        target = m_mul(m_mul(to_model, rest_skin), from_model)
        ibm = m_mul(m_inverse(rest_world_new[i]), target)
        ibm = tuple(tuple(ibm[r]) if r < 3 else (0.0, 0.0, 0.0, 1.0) for r in range(4))
        ibm_new.append(ibm)
        check = m_mul(rest_world_new[i], ibm)
        rest_error = max(rest_error, max(abs(check[r][c] - target[r][c]) for r in range(3) for c in range(4)))

    # ---- mesh: one primitive, vertex colours --------------------------------
    remap = src["slot_to_new"]
    unique, vertex_index, out_vertices = {}, [], []
    clamp = lambda c: min(1.0, max(0.0, c))
    error_8bit = max(abs(round(clamp(c) * 255.0) / 255.0 - c) for v in src["vertices"] for c in v[4])
    colour_steps = 255 if error_8bit <= COLOUR_8BIT_TOLERANCE else 65535
    colour_error = 0.0
    for p, n, joints, weights, colour in src["vertices"]:
        pairs = [(remap[slot], w) for slot, w in zip(joints, weights) if w > 0.0]
        pairs.sort(key=lambda jw: (-jw[1], jw[0]))
        pairs += [(0, 0.0)] * (4 - len(pairs))
        qw = quantise_weights([w for _, w in pairs])
        qj = tuple(j if w > 0 else 0 for (j, _), w in zip(pairs, qw))
        rgba = tuple(int(round(clamp(c) * colour_steps)) for c in colour)
        colour_error = max(colour_error, max(abs(a / colour_steps - b) for a, b in zip(rgba, colour)))
        key = (tuple(f32(c) for c in model_point(p)), tuple(f32(c) for c in v_norm(n)), qj, qw, rgba)
        if key not in unique:
            unique[key] = len(out_vertices)
            out_vertices.append(key)
        vertex_index.append(unique[key])
    indices = [vertex_index[i] for i in src["triangles"]]
    if len(out_vertices) > 65535:
        raise BuildError("too many vertices for 16-bit indices")

    buf = BufferBuilder()
    ARRAY, ELEMENT = 34962, 34963
    a_position = buf.add([v[0] for v in out_vertices], "VEC3", 5126, ARRAY, minmax=True)
    a_normal = buf.add([v[1] for v in out_vertices], "VEC3", 5126, ARRAY)
    a_colour = buf.add(
        [v[4] for v in out_vertices], "VEC4", 5121 if colour_steps == 255 else 5123, ARRAY, normalized=True
    )
    a_joints = buf.add([v[2] for v in out_vertices], "VEC4", 5121 if len(rig.names) <= 256 else 5123, ARRAY)
    a_weights = buf.add([v[3] for v in out_vertices], "VEC4", 5123, ARRAY, normalized=True)
    a_indices = buf.add([(i,) for i in indices], "SCALAR", 5123, ELEMENT)
    a_ibm = buf.add([m_to_gltf(m) for m in ibm_new], "MAT4", 5126)

    material = json.loads(json.dumps(src["material_look"]))
    material["name"] = "player"
    material.setdefault("pbrMetallicRoughness", {})["baseColorFactor"] = [1.0, 1.0, 1.0, 1.0]
    material = dict(sorted(material.items()))

    # ---- nodes ---------------------------------------------------------------
    ROOT, MESH, FIRST_BONE = 0, 1, 2
    nodes = [
        {"name": "PlayerRoot", "children": [MESH]},
        {"name": "PlayerMesh", "mesh": 0, "skin": 0},
    ]
    for i, name in enumerate(rig.names):
        parent = rig.parents[i]
        if parent < 0:
            t, q = model_point(rig.rest_wp[i]), rig.rest_wq[i]
            nodes[ROOT]["children"].append(FIRST_BONE + i)
        else:
            t, q = v_scale(rig.rest_lt[i], scale), rig.rest_lq[i]
        node = {"name": name, "translation": [f32(c) for c in t], "rotation": [f32(c) for c in q]}
        children = [FIRST_BONE + c for c, cp in enumerate(rig.parents) if cp == i]
        if children:
            node["children"] = children
        nodes.append(node)

    # ---- animations ------------------------------------------------------------
    # One entry per clip: this list is the only place a clip is declared. The
    # file's contract (below) is built from it.
    clips = [
        {"name": "Idle", "duration": IDLE_DURATION, "rate": IDLE_KEY_RATE, "pose": character.idle_pose, "loop": True},
        {
            "name": "Walk",
            "duration": WALK_DURATION,
            "rate": WALK_KEY_RATE,
            "pose": lambda t: character.walk_pose(t / WALK_DURATION),
            "loop": True,
            "contract": {"stride": WALK_STRIDE, "speed": WALK_SPEED},
        },
    ]
    hips_bone = rig.bone("hips")
    animations = []
    for spec in clips:
        clip = sample_clip(character, spec["pose"], spec["duration"], spec["rate"])
        times = clip["times"]
        full = buf.add([(f32(t),) for t in times], "SCALAR", 5126, minmax=True)
        ends = buf.add([(f32(times[0]),), (f32(times[-1]),)], "SCALAR", 5126, minmax=True)
        samplers, channels = [], []

        def track(node, path, values, kind):
            constant = all(max(abs(a - b) for a, b in zip(v, values[0])) < 1e-7 for v in values)
            if constant:
                samplers.append({"input": ends, "interpolation": "LINEAR", "output": buf.add([values[0]] * 2, kind, 5126)})
            else:
                samplers.append({"input": full, "interpolation": "LINEAR", "output": buf.add(values, kind, 5126)})
            channels.append({"sampler": len(samplers) - 1, "target": {"node": node, "path": path}})

        track(FIRST_BONE + hips_bone, "translation", [model_point(p) for p in clip["hips"]], "VEC3")
        for b in range(len(rig.names)):
            track(FIRST_BONE + b, "rotation", clip["rotations"][b], "VEC4")
        animations.append({"name": spec["name"], "channels": channels, "samplers": samplers})

    contract = {
        "contract": 1,
        "height": TARGET_HEIGHT,
        "up": "+Y",
        "forward": "+Z",
        "units_per_tile": 1.0,
        "clips": {
            spec["name"]: {"loop": spec["loop"], "duration": spec["duration"], **spec.get("contract", {})}
            for spec in clips
        },
    }
    # The contract goes into the scene's extras (below). Bevy 0.20 exposes it as
    # a GltfSceneExtras component on the scene's root entity, which is the
    # child, named after the scene, of the entity the scene is spawned on.

    gltf = {
        "asset": {"version": "2.0", "generator": "tools/gltf_tool.py build-player"},
        "scene": 0,
        "scenes": [{"name": "Player", "nodes": [ROOT], "extras": contract}],
        "nodes": nodes,
        "meshes": [
            {
                "name": "Player",
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": a_position,
                            "NORMAL": a_normal,
                            "COLOR_0": a_colour,
                            "JOINTS_0": a_joints,
                            "WEIGHTS_0": a_weights,
                        },
                        "indices": a_indices,
                        "material": 0,
                        "mode": 4,
                    }
                ],
            }
        ],
        "materials": [material],
        "skins": [
            {
                "name": "Player",
                "joints": [FIRST_BONE + i for i in range(len(rig.names))],
                "inverseBindMatrices": a_ibm,
                "skeleton": FIRST_BONE + [i for i, p in enumerate(rig.parents) if p < 0][0],
            }
        ],
        "animations": animations,
        "accessors": buf.accessors,
        "bufferViews": buf.views,
        "buffers": [{"byteLength": len(buf.blob) + (-len(buf.blob) % 4)}],
    }
    extensions = sorted(material.get("extensions", {}).keys())
    if extensions:
        gltf["extensionsUsed"] = extensions
    size = write_glb(out_path, gltf, buf.blob)

    # ---- report ------------------------------------------------------------------
    print(f"wrote {out_path}: {size} bytes")
    print(
        f"mesh: {len(out_vertices)} vertices ({len(src['vertices'])} before merging), "
        f"{len(indices) // 3} triangles, 1 primitive, 1 material"
    )
    print(f"skin: {len(rig.names)} joints (source skin had {src['source_joint_count']})")
    print(
        f"scale: {scale:.6f} (standing height {stand_height:.3f} source units -> {TARGET_HEIGHT} world units), "
        f"offset ({offset[0]:.4f}, {offset[1]:.4f}, {offset[2]:.4f})"
    )
    print(f"rest pose: largest skinning-matrix deviation from the source {rest_error:.2e}")
    print(f"vertex colour: {'8' if colour_steps == 255 else '16'}-bit, largest rounding error {colour_error:.2e}")
    for side in ("L", "R"):
        leg = character.leg[side]
        print(
            f"leg {side}: thigh {leg['l1'] * scale:.3f} shin {leg['l2'] * scale:.3f} ankle height {leg['drop'] * scale:.3f} "
            f"heel {-leg['heel'][1] * scale:.3f} behind, ball {leg['ball_forward'] * scale:.3f} ahead, "
            f"sole levelled by {math.degrees(leg['flatten']):.1f} deg"
        )
    print(f"pelvis: constant roll of {math.degrees(character.level):+.2f} deg evens out the two leg lengths")
    idle = measure_stand(character)
    print(
        f"idle: height at t = 0 {idle['height'] * scale:.4f}, hips {idle['hips'] * scale:.3f} above the ground, "
        f"knee flexion L {idle['knee']['L'][0]:.0f} to {idle['knee']['L'][1]:.0f} deg, "
        f"R {idle['knee']['R'][0]:.0f} to {idle['knee']['R'][1]:.0f} deg over the loop"
    )
    print(
        f"walk: {WALK_DURATION} s per cycle, stride {WALK_STRIDE:.3f} world units -> "
        f"{WALK_STRIDE / WALK_DURATION:.3f} units/s at playback speed 1.0"
    )
    print_walk(walk)
    return 0


def knee_flexion(leg, wp):
    thigh = v_sub(wp[leg["shin"]], wp[leg["thigh"]])
    shin = v_sub(wp[leg["foot"]], wp[leg["shin"]])
    return math.degrees(math.acos(max(-1.0, min(1.0, v_dot(v_norm(thigh), v_norm(shin))))))


def measure_stand(character):
    """Idle: overall height at t = 0 and the knee range over the loop (source units, degrees)."""
    rig, src = character.rig, character.src
    hips, deltas = character.idle_pose(0.0)
    wq, wp, _ = rig.solve(hips, deltas)
    ys = [p[1] for p in skin_positions(src, pose_skin_matrices(src, wq, wp))]
    knees = {"L": [180.0, 0.0], "R": [180.0, 0.0]}
    for k in range(32):
        hips_k, deltas_k = character.idle_pose(IDLE_DURATION * k / 32)
        _, wp_k, _ = rig.solve(hips_k, deltas_k)
        for side in ("L", "R"):
            flex = knee_flexion(character.leg[side], wp_k)
            knees[side] = [min(knees[side][0], flex), max(knees[side][1], flex)]
    return {"height": max(ys) - min(ys), "hips": hips[1] - min(ys), "knee": knees}


def measure_walk(character):
    """Measures the authored cycle.

    Knee angles come from the joints, on a fine grid of phases. Everything
    about ground contact is measured on the keys that are written to the file
    and on the skinned foot vertices, not on the points the generator steers,
    so a mistake in the generator cannot hide here. Lengths are in world units.
    """
    rig, src = character.rig, character.src
    scale = 1.0 / character.unit
    keys = max(2, int(round(WALK_DURATION * WALK_KEY_RATE)))
    step = WALK_STRIDE / keys  # how far the ground passes under the hips per key
    poses = []
    for k in range(keys):
        hips, deltas = character.walk_pose(k / keys)
        wq, wp, _ = rig.solve(hips, deltas)
        poses.append((hips, wq, wp, pose_skin_matrices(src, wq, wp)))
    hips_y = [(p[0][1] - character.ground) * scale for p in poses]
    result = {
        "keys": keys,
        "hips": (min(hips_y), max(hips_y)),
        "stand": (character.stand_pose()[0][1] - character.ground) * scale,
        "legs": {},
    }
    contact_height = 0.003  # a vertex this close to the ground counts as planted
    for side in ("L", "R"):
        leg = character.leg[side]
        # Keys in the order this foot goes through them, starting at its heel
        # strike; `phase` is the time since that strike as a fraction of the cycle.
        offset = 0.0 if side == "R" else 0.5
        order = sorted(range(keys), key=lambda k: (k / keys - offset) % 1.0)
        phase = [(k / keys - offset) % 1.0 for k in order]
        knees, low, feet = [], [], []
        for k in order:
            _, _, wp, mats = poses[k]
            knees.append(knee_flexion(leg, wp))
            points = []
            for _, _, _, number, pairs in leg["parts"]:
                p = src["vertices"][number][0]
                x = y = z = 0.0
                for j, w in pairs:
                    q = m_point(mats[j], p)
                    x, y, z = x + q[0] * w, y + q[1] * w, z + q[2] * w
                total = sum(w for _, w in pairs)
                points.append(((y / total - character.ground) * scale, z / total * scale))
            feet.append(points)
            low.append(min(y for y, _ in points))
        stance_keys = [k for k in range(keys) if phase[k] <= WALK_STANCE]
        last = stance_keys[-1]
        # Knee flexion against the time since this foot's heel strike.
        fine = 96
        bend = []
        for i in range(fine):
            hips, deltas = character.walk_pose((i / fine + offset) % 1.0)
            bend.append(knee_flexion(leg, rig.solve(hips, deltas)[1]))
        toe_off = int(round(WALK_STANCE * fine))
        during = lambda a, b: [bend[i] for i in range(fine) if a <= i / fine <= b]
        slide = total_slide = 0.0
        for k in stance_keys[:-1]:
            worst = 0.0
            for (y0, z0), (y1, z1) in zip(feet[k], feet[k + 1]):
                if y0 <= contact_height and y1 <= contact_height:
                    worst = max(worst, abs((z1 - z0) + step))
            slide, total_slide = max(slide, worst), total_slide + worst
        # Just after toe-off: how far the foot moves forwards over the ground
        # while part of it is still touching.
        drag = 0.0
        for k in range(last + 1, keys - 1):
            for (y0, z0), (y1, z1) in zip(feet[k], feet[k + 1]):
                if y0 <= contact_height and y1 <= contact_height:
                    drag = max(drag, abs((z1 - z0) + step))
        result["legs"][side] = {
            "knee_strike": bend[0],
            "knee_load": max(during(0.0, WALK_STANCE / 3.0)),  # weight coming onto the leg
            "knee_mid": max(during(WALK_STANCE / 3.0, WALK_STANCE * 2.0 / 3.0)),  # middle third of the stance
            "knee_off": bend[toe_off],
            "knee_swing": max(bend[toe_off:]),
            "knee_step": max(abs(knees[(k + 1) % keys] - knees[k]) for k in range(keys)),
            "float": max(low[k] for k in stance_keys),
            "sink": -min(low),
            "slide": slide,
            "slide_total": total_slide,
            "drag": drag,
            "clearance": max(low),
            "grounded": sum(1 for v in low if v <= contact_height) / keys,
        }
    return result


def walk_problems(walk):
    problems = []
    for side, m in walk["legs"].items():
        if m["knee_mid"] > WALK_MAX_MIDSTANCE_KNEE:
            problems.append(
                f"{side} knee is bent up to {m['knee_mid']:.0f} deg in mid-stance (limit {WALK_MAX_MIDSTANCE_KNEE:.0f}): "
                "the walk is crouched. Shorten WALK_DURATION (the stride), raise WALK_MAX_BOB or raise TARGET_HEIGHT"
            )
        for what in ("float", "sink", "slide", "drag"):
            if m[what] > WALK_MAX_CONTACT_ERROR:
                problems.append(
                    f"{side} foot: {what} of {m[what]:.4f} world units per key (limit {WALK_MAX_CONTACT_ERROR})"
                )
    return problems


def print_walk(walk):
    print(
        f"walk: {walk['keys']} keys per cycle, hip height {walk['hips'][0]:.3f} to {walk['hips'][1]:.3f} "
        f"(standing {walk['stand']:.3f})"
    )
    for side in ("L", "R"):
        m = walk["legs"][side]
        print(
            f"walk {side} knee flexion (deg): heel strike {m['knee_strike']:.0f}, loading {m['knee_load']:.0f} at most, "
            f"mid-stance {m['knee_mid']:.0f} at most, toe-off {m['knee_off']:.0f}, swing {m['knee_swing']:.0f} at most; "
            f"largest change between keys {m['knee_step']:.0f}"
        )
        print(
            f"walk {side} foot, on skinned vertices (world units): planted vertices slide at most {m['slide']:.4f} per key "
            f"({m['slide_total']:.4f} over the stance), float {m['float']:.4f}, sink {m['sink']:.4f}, "
            f"drag after toe-off {m['drag']:.4f}, swing clearance {m['clearance']:.3f}, "
            f"on the ground for {m['grounded'] * 100:.0f} % of the keys"
        )


def main(argv):
    try:
        if len(argv) == 3 and argv[1] == "inspect":
            return inspect(argv[2])
        if len(argv) == 4 and argv[1] == "build-player":
            return build_player(argv[2], argv[3])
    except (OSError, ValueError, struct.error) as e:
        print(f"gltf_tool: {e}", file=sys.stderr)
        return 1
    except (KeyError, IndexError, TypeError) as e:
        print(f"gltf_tool: {argv[2]} is not a well-formed glTF file ({type(e).__name__}: {e})", file=sys.stderr)
        return 1
    print(__doc__.strip().split("\n\n")[1], file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))

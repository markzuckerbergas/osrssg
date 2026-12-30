"""Small vector, quaternion and matrix helpers (plain tuples, standard library only).

Conventions
- Vectors are (x, y, z) tuples of floats.
- Quaternions are (x, y, z, w), the glTF order. They rotate with q * v * q^-1.
- Matrices are 4x4, row-major nested lists: m[row][col]. A point is transformed
  as m * (x, y, z, 1). `m_to_gltf` flattens to the column-major order glTF wants.
- Angles are DEGREES in every public helper whose name does not say otherwise.
- Right-handed, +Y up, the model faces +Z, so the model's LEFT is +X.
"""

import math
import struct

Q_ID = (0.0, 0.0, 0.0, 1.0)
X = (1.0, 0.0, 0.0)
Y = (0.0, 1.0, 0.0)
Z = (0.0, 0.0, 1.0)
AXES = {"x": X, "y": Y, "z": Z}


def f32(x):
    """The value a float has once stored as a 32-bit float."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


def axis_vector(axis):
    """'x' | 'y' | 'z' | '-x' ... or a vector -> unit vector."""
    if isinstance(axis, str):
        sign = -1.0 if axis.startswith("-") else 1.0
        v = AXES[axis.lstrip("+-").lower()]
        return (v[0] * sign, v[1] * sign, v[2] * sign)
    return v_norm(axis)


# ---------------------------------------------------------------- vectors


def v_add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def v_sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def v_scale(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def v_mul(a, b):
    return (a[0] * b[0], a[1] * b[1], a[2] * b[2])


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


def v_norm(a, fallback=(0.0, 1.0, 0.0)):
    n = v_len(a)
    if n < 1e-12:
        return fallback
    return (a[0] / n, a[1] / n, a[2] / n)


def v_lerp(a, b, t):
    return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t)


def v_centroid(points):
    n = float(len(points))
    return (
        sum(p[0] for p in points) / n,
        sum(p[1] for p in points) / n,
        sum(p[2] for p in points) / n,
    )


def polygon_normal(points):
    """Newell's method: the unit normal of a (near) planar polygon, counter-clockwise
    seen from the side the normal points to. Returns None for a degenerate polygon."""
    nx = ny = nz = 0.0
    n = len(points)
    for i in range(n):
        a, b = points[i], points[(i + 1) % n]
        nx += (a[1] - b[1]) * (a[2] + b[2])
        ny += (a[2] - b[2]) * (a[0] + b[0])
        nz += (a[0] - b[0]) * (a[1] + b[1])
    length = math.sqrt(nx * nx + ny * ny + nz * nz)
    if length < 1e-12:
        return None
    return (nx / length, ny / length, nz / length)


def polygon_area(points):
    nx = ny = nz = 0.0
    n = len(points)
    for i in range(n):
        a, b = points[i], points[(i + 1) % n]
        nx += (a[1] - b[1]) * (a[2] + b[2])
        ny += (a[2] - b[2]) * (a[0] + b[0])
        nz += (a[0] - b[0]) * (a[1] + b[1])
    return 0.5 * math.sqrt(nx * nx + ny * ny + nz * nz)


# ------------------------------------------------------------- quaternions


def q_mul(a, b):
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


def q_dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]


def q_norm(q):
    n = math.sqrt(q_dot(q, q))
    if n < 1e-12:
        return Q_ID
    return (q[0] / n, q[1] / n, q[2] / n, q[3] / n)


def q_neg(q):
    return (-q[0], -q[1], -q[2], -q[3])


def q_rot(q, v):
    """Rotate vector v by quaternion q."""
    qv = (q[0], q[1], q[2])
    t = v_scale(v_cross(qv, v), 2.0)
    return v_add(v_add(v, v_scale(t, q[3])), v_cross(qv, t))


def q_axis(axis, degrees):
    """Rotation of `degrees` about `axis` ('x', 'y', 'z', '-x', ... or a vector).
    Right-hand rule: about +X a positive angle tips +Y towards +Z (a head nods DOWN
    for a model facing +Z); about +Y it turns +Z towards +X (the model turns to
    its LEFT); about +Z it tips +X towards +Y (the model leans to its RIGHT)."""
    a = axis_vector(axis)
    half = math.radians(degrees) * 0.5
    s = math.sin(half)
    return (a[0] * s, a[1] * s, a[2] * s, math.cos(half))


def q_euler(x=0.0, y=0.0, z=0.0, order="yxz"):
    """Euler angles in degrees. `order` lists the axes from the OUTERMOST rotation
    to the innermost: the default "yxz" is yaw (turn), then pitch (nod), then roll
    (lean), which is the natural way to pose a limb: q = Qy * Qx * Qz."""
    angles = {"x": x, "y": y, "z": z}
    q = Q_ID
    for axis in order:
        if angles[axis]:
            q = q_mul(q, q_axis(axis, angles[axis]))
    return q


def q_slerp(a, b, t):
    """Shortest-path spherical interpolation."""
    d = q_dot(a, b)
    if d < 0.0:
        b, d = q_neg(b), -d
    if d > 0.9995:
        return q_norm(tuple(a[i] + (b[i] - a[i]) * t for i in range(4)))
    theta = math.acos(max(-1.0, min(1.0, d)))
    s = math.sin(theta)
    wa = math.sin((1.0 - t) * theta) / s
    wb = math.sin(t * theta) / s
    return q_norm(tuple(a[i] * wa + b[i] * wb for i in range(4)))


def q_between(a, b):
    """The shortest rotation that takes direction a to direction b."""
    a, b = v_norm(a), v_norm(b)
    d = v_dot(a, b)
    if d > 1.0 - 1e-9:
        return Q_ID
    if d < -1.0 + 1e-9:
        side = v_cross(a, X)
        if v_len(side) < 1e-6:
            side = v_cross(a, Y)
        side = v_norm(side)
        return (side[0], side[1], side[2], 0.0)
    c = v_cross(a, b)
    return q_norm((c[0], c[1], c[2], 1.0 + d))


def q_mirror_x(q):
    """The same rotation seen in a mirror across the YZ plane (left <-> right)."""
    return (q[0], -q[1], -q[2], q[3])


def q_angle(a, b):
    """Angle in degrees between two orientations."""
    d = abs(q_dot(q_norm(a), q_norm(b)))
    return math.degrees(2.0 * math.acos(max(-1.0, min(1.0, d))))


# ---------------------------------------------------------------- matrices


def m_identity():
    return [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]


def m_mul(a, b):
    return [[sum(a[r][k] * b[k][c] for k in range(4)) for c in range(4)] for r in range(4)]


def m_point(m, p):
    return (
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    )


def m_dir(m, v):
    return (
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    )


def m_trs(t=(0.0, 0.0, 0.0), q=Q_ID, s=(1.0, 1.0, 1.0)):
    x, y, z, w = q
    r = [
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ]
    return [
        [r[0][0] * s[0], r[0][1] * s[1], r[0][2] * s[2], t[0]],
        [r[1][0] * s[0], r[1][1] * s[1], r[1][2] * s[2], t[1]],
        [r[2][0] * s[0], r[2][1] * s[1], r[2][2] * s[2], t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]


def m_det3(m):
    return (
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    )


def m_inverse(m):
    """Inverse of an affine matrix (last row 0 0 0 1)."""
    a = [row[:3] for row in m[:3]]
    det = m_det3(m)
    if abs(det) < 1e-18:
        raise ValueError("matrix is not invertible")
    inv = [
        [
            (a[(c + 1) % 3][(r + 1) % 3] * a[(c + 2) % 3][(r + 2) % 3] - a[(c + 1) % 3][(r + 2) % 3] * a[(c + 2) % 3][(r + 1) % 3]) / det
            for c in range(3)
        ]
        for r in range(3)
    ]
    t = (m[0][3], m[1][3], m[2][3])
    out = []
    for r in range(3):
        out.append(inv[r] + [-(inv[r][0] * t[0] + inv[r][1] * t[1] + inv[r][2] * t[2])])
    out.append([0.0, 0.0, 0.0, 1.0])
    return out


def m_to_gltf(m):
    """Column-major list of 16 floats."""
    return [m[r][c] for c in range(4) for r in range(4)]


def m_from_gltf(values):
    return [[values[c * 4 + r] for c in range(4)] for r in range(4)]

"""The cow: a chunky patched cow, 1.3 at the shoulder, with its own 16-joint rig.

Built from a lofted body (so the hide can carry patches), a blocky head with a
pink muzzle, short horns, ears, four two-part legs, an udder and a tail.

Rig: root -> body -> neck -> head -> ear_l / ear_r
                  -> fore_upper_l/r -> fore_lower_l/r
                  -> hind_upper_l/r -> hind_lower_l/r
                  -> tail -> tail_tip
Every part is bound rigidly to one joint.

Clips: Idle, Walk, Attack, Hurt, Die. The legs are posed by a small two-bone
solver so the hooves stay planted while the body moves (see _plant).
"""

import math

from modelgen import EASINGS, Clip, MeshBuilder, Model, Rig, palette, register, shapes, skinned_points
from modelgen.vec import m_inverse, m_point

# Everything below is written with the trunk roughly centred on z = 0 and then
# shifted this far along Z. The origin ends up 0.18 in front of the middle of
# the four hooves, between the trunk's centre and the centre of the whole
# outline, so the head overhangs the tile in front about as far as the rump and
# tail do behind (bounds z -0.86 .. +1.02).
ZS = -0.10

WHITE = "hide_white"
CREAM = "hide_cream"
BROWN = "hide_brown"
BROWN_DARK = palette.shade("hide_brown", 0.72)
PINK = "nose_pink"
PINK_DARK = palette.shade("nose_pink", 0.78)

# ---- body loft: (z, half width, y bottom, y top) -----------------------------
STATIONS = [
    (-0.66, 0.29, 0.74, 1.27),
    (-0.56, 0.34, 0.66, 1.31),
    (-0.34, 0.36, 0.60, 1.30),
    (-0.10, 0.37, 0.57, 1.28),
    (0.14, 0.36, 0.59, 1.30),
    (0.36, 0.33, 0.66, 1.33),
    (0.50, 0.26, 0.76, 1.27),
]
CHAMFER_TOP = 0.10
CHAMFER_BOTTOM = 0.12

# ---- hide patches ------------------------------------------------------------
# Painted by hand on the unwrapped trunk. Each string is one strip of quads from
# the rump (first character) to the chest; the strips run from the spine down:
# T half of the back, C top chamfer, U upper flank, L lower flank, B lower
# chamfer. '.' white, '#' brown. A letter cuts the quad along a diagonal:
#   q rear-upper corner brown   p front-upper   z rear-lower   m front-lower
# and the capital is the reverse (that corner white, the rest brown).
PATCH_LEFT = {  # the model's left (+X): the flank the game camera sees by default
    "T": "...Q#.",
    "C": "..m##.",
    "U": "#zp##.",
    "L": "##.pM.",
    "B": "#q....",
}
PATCH_RIGHT = {
    "T": ".m#z..",
    "C": ".##z..",
    "U": ".##qm.",
    "L": ".p#.##",
    "B": "....#.",
}

# ---- joints (model space, rest pose, before the Z shift) ---------------------
ROOT = (0.0, 0.96, -0.08)
NECK = (0.0, 1.10, 0.42)
HEAD = (0.0, 1.21, 0.60)
TAIL = (0.0, 1.24, -0.66)
TAIL_TIP = (0.0, 0.92, -0.69)
FORE = {"hip": (0.22, 0.80, 0.32), "knee": (0.22, 0.41, 0.35), "foot": (0.22, 0.0, 0.33)}
HIND = {"hip": (0.23, 0.82, -0.44), "knee": (0.23, 0.42, -0.54), "foot": (0.23, 0.0, -0.49)}

HEAD_NOD = 18.0  # the head is carried tipped down this far in the rest pose
HEAD_SCALE = 1.08
HOOF = (0.18, 0.11, 0.21)  # width, height, length
HOOF_SHIFT = 0.012  # the hoof sits this far in front of the leg's ground point
# How far a slanted leg's ground point is raised, per unit of sin(slant). Half
# the hoof's length (0.105) would put the hoof's lowest corner exactly on the
# ground; a little more also cancels the arc a straight leg would make the hip
# describe, so the front knees stay straight through the whole stance. The cost
# is a hoof that hovers up to 3 cm at the two ends of its stance.
ROCKER = 0.18


def _head_point(p):
    """A point of the head's own frame, in model space (rest pose)."""
    a = math.radians(HEAD_NOD)
    x, y, z = (c * HEAD_SCALE for c in p)
    return (HEAD[0] + x, HEAD[1] + y * math.cos(a) - z * math.sin(a), HEAD[2] + y * math.sin(a) + z * math.cos(a))


EAR = _head_point((0.19, 0.09, 0.05))


def _sh(p):
    return (p[0], p[1], p[2] + ZS)


def _centroid(pts):
    n = float(len(pts))
    return (sum(p[0] for p in pts) / n, sum(p[1] for p in pts) / n, sum(p[2] for p in pts) / n)


def _ring(z, hw, y0, y1):
    ct, cb = CHAMFER_TOP, CHAMFER_BOTTOM
    ym = y0 + (y1 - y0) * 0.52
    return [
        (0.0, y1, z),
        (hw - ct, y1, z),
        (hw, y1 - ct, z),
        (hw, ym, z),
        (hw, y0 + cb, z),
        (hw - cb, y0, z),
        (-(hw - cb), y0, z),
        (-hw, y0 + cb, z),
        (-hw, ym, z),
        (-hw, y1 - ct, z),
        (-(hw - ct), y1, z),
    ]


# strip index around the ring -> (patch map, strip name); strip 5 is the belly
_STRIPS = {0: (PATCH_LEFT, "T"), 1: (PATCH_LEFT, "C"), 2: (PATCH_LEFT, "U"), 3: (PATCH_LEFT, "L"), 4: (PATCH_LEFT, "B"),
           10: (PATCH_RIGHT, "T"), 9: (PATCH_RIGHT, "C"), 8: (PATCH_RIGHT, "U"), 7: (PATCH_RIGHT, "L"), 6: (PATCH_RIGHT, "B")}
# which corner of the quad [rear i, rear i+1, front i+1, front i] a letter means
_CORNER_LEFT = {"q": 0, "z": 1, "m": 2, "p": 3}
_CORNER_RIGHT = {"z": 0, "q": 1, "p": 2, "m": 3}


def _body():
    """The trunk: an eleven-sided loft whose quads are painted from the patch maps."""
    m = MeshBuilder(WHITE)
    rings = [_ring(*s) for s in STATIONS]
    n = len(rings[0])
    for s in range(len(rings) - 1):
        a, b = rings[s], rings[s + 1]
        for i in range(n):
            j = (i + 1) % n
            quad = [a[i], a[j], b[j], b[i]]
            c_quad = _centroid(quad)
            outward = (c_quad[0], c_quad[1] - 0.95, 0.0)
            if i in (0, 10):
                outward = (0.0, 1.0, 0.0)
            base = CREAM if i in (4, 5, 6) else WHITE  # the underside is a step darker
            code = "."
            if i in _STRIPS:
                table, strip = _STRIPS[i]
                code = table[strip][s]
            if code == ".":
                m.face(quad, base, outward=outward)
            elif code == "#":
                m.face(quad, BROWN, outward=outward)
            else:
                corners = _CORNER_LEFT if i <= 4 else _CORNER_RIGHT
                k = corners[code.lower()]
                cut, rest = (BROWN, base) if code.islower() else (base, BROWN)
                m.face([quad[(k - 1) % 4], quad[k], quad[(k + 1) % 4]], cut, outward=outward)
                m.face([quad[(k + 1) % 4], quad[(k + 2) % 4], quad[(k - 1) % 4]], rest, outward=outward)
    # rump and chest caps
    m.face(rings[0], WHITE, outward=(0.0, 0.0, -1.0))
    m.face(rings[-1], WHITE, outward=(0.0, 0.0, 1.0))
    return m.assign("body")


def _head_parts():
    """Head in its own frame: origin where the neck meets the back of the
    skull, +Z out along the face. Returns (head, ear) builders."""
    h = MeshBuilder(BROWN)
    # skull: brown, with a white blaze down the forehead
    h.add(shapes.box(0.40, 0.34, 0.27, BROWN, anchor="center", taper=(0.92, 0.94)).translate(0.0, 0.03, 0.115))
    blaze = shapes.box(0.15, 0.345, 0.275, WHITE, anchor="center", skip=("back", "bottom")).translate(0.0, 0.034, 0.118)
    h.add(blaze)
    # snout: white, lower half of the face
    h.add(shapes.box(0.28, 0.21, 0.16, WHITE, anchor="center", skip=("back",)).translate(0.0, -0.045, 0.31))
    # muzzle: a fat pink block, wider than the snout
    h.add(shapes.box(0.31, 0.22, 0.12, PINK, anchor="center", skip=("back",)).translate(0.0, -0.05, 0.43))
    for sx in (1, -1):
        h.face(
            [(sx * 0.045, -0.03, 0.4915), (sx * 0.105, -0.03, 0.4915), (sx * 0.105, 0.02, 0.4915), (sx * 0.045, 0.02, 0.4915)],
            PINK_DARK,
            outward=(0.0, 0.0, 1.0),
            vary=0.0,
        )
    # eyes: dark blocks on the sides of the skull
    eye = shapes.box(0.03, 0.085, 0.085, "eye", anchor="center", skip=("right",)).translate(0.198, 0.07, 0.165).set_vary(0.0)
    h.add(eye, eye.mirrored())
    # horns: out, then up
    h1 = shapes.beam((0.13, 0.16, 0.08), (0.29, 0.22, 0.08), across=0.105, across_end=0.08, colour="horn", n=4)
    h2 = shapes.beam((0.275, 0.19, 0.08), (0.33, 0.40, 0.10), across=0.08, across_end=0.03, colour="horn", n=4)
    horn = MeshBuilder().add(h1, h2)
    h.add(horn, horn.mirrored())

    # ear: a flat leaf pointing out and a little down, pink inside
    ear = shapes.prism(4, 0.23, radius=(0.085, 0.04), radius_top=(0.04, 0.022), colour=BROWN, flat_front=True)
    ear.paint_facing("z", PINK, min_dot=0.6)
    ear.rotate_z(-90).rotate_z(-12).rotate_y(18)
    return h, ear


def _leg(spec, upper_across):
    """One LEFT leg from its hip / knee / foot points: (upper, lower) builders.
    The two parts overlap at the knee so no gap opens when it bends."""
    hip, knee, foot = spec["hip"], spec["knee"], spec["foot"]
    top = (hip[0], hip[1] + 0.06, hip[2])
    upper = shapes.beam(top, (knee[0], knee[1] - 0.03, knee[2]), across=upper_across, across_end=0.165, colour=WHITE, n=4)
    upper.remove(lambda f: math.dist(f.centroid(), top) < 0.01)  # the top cap is inside the trunk
    ankle = (foot[0], 0.09, foot[2])
    shank = shapes.beam((knee[0], knee[1] + 0.03, knee[2]), ankle, across=0.15, across_end=0.14, colour=CREAM, n=4)
    shank.remove(lambda f: math.dist(f.centroid(), ankle) < 0.01)  # the bottom cap is inside the hoof
    lower = MeshBuilder(CREAM).add(shank)
    lower.add(shapes.box(HOOF[0], HOOF[1], HOOF[2], "hoof", anchor="bottom", taper=0.86).translate(foot[0], 0.0, foot[2] + HOOF_SHIFT))
    return upper, lower


# ------------------------------------------------------------------- posing

LEGS = {
    "fore_l": ("fore_upper_l", "fore_lower_l", FORE, 1.0, 1.0),
    "fore_r": ("fore_upper_r", "fore_lower_r", FORE, -1.0, 1.0),
    "hind_l": ("hind_upper_l", "hind_lower_l", HIND, 1.0, -1.0),
    "hind_r": ("hind_upper_r", "hind_lower_r", HIND, -1.0, -1.0),
}


def _phi(y, z):
    return math.atan2(z, y)


def _wrap(a):
    while a > math.pi:
        a -= math.tau
    while a < -math.pi:
        a += math.tau
    return a


def _leg_targets(rig, pose, feet):
    """For each leg: where its hip is in the posed model and where the hoof's
    ground point has to go (rest position plus feet[leg] = (dy, dz)).

    The hoof is a block that turns with the lower leg, so its toe or heel would
    dig in when the leg slants. The target is therefore raised by about that
    much (from the slant of the hip-to-hoof line, measured against the rest
    pose): the leg rolls over the hoof."""
    mats = rig.world_matrices(pose)
    out = []
    for leg, (upper, lower, spec, side, bend) in LEGS.items():
        dy, dz = feet.get(leg, (0.0, 0.0))
        hip, knee, foot = (_sh((p[0] * side, p[1], p[2])) for p in (spec["hip"], spec["knee"], spec["foot"]))
        parent = rig.get(upper).parent
        world = mats[rig.index(parent)]
        pp = rig.get(parent).position
        hip_local = (hip[0] - pp[0], hip[1] - pp[1], hip[2] - pp[2])
        hw = m_point(world, hip_local)
        gy, gz = foot[1] + dy, foot[2] + dz
        slant = abs(math.sin(math.atan2(gz - hw[2], hw[1] - gy)))
        slant0 = abs(math.sin(math.atan2(foot[2] - hip[2], hip[1] - foot[1])))
        gy += max(ROCKER * (slant - slant0), 0.0)
        out.append((leg, upper, lower, bend, hip, knee, foot, world, hip_local, hw, gy, gz))
    return out


def _settle(rig, pose, feet, free_pitch=False):
    """Moves the root up or down until the tightest leg is exactly as extended
    as it is in the rest pose. A leg that is nearly straight folds a long way
    for a few millimetres of slack, so without this the knees would pump with
    every small move of the body. The hind legs, which stand with a bent hock,
    are allowed to stretch a little further than at rest.

    free_pitch: also tip the body, so the tightest FRONT leg and the tightest
    HIND leg are both satisfied. That is what makes the shoulders and the hips
    rise and fall on their own beat in the walk."""
    span = FORE["hip"][2] - HIND["hip"][2]
    front_arm = FORE["hip"][2] - ROOT[2]
    for _ in range(4):
        need = {"fore": 1.0, "hind": 1.0}
        for leg, _u, _l, _b, hip, _k, foot, _w, _hl, hw, gy, gz in _leg_targets(rig, pose, feet):
            end = leg[:4]
            allowed = math.hypot(foot[1] - hip[1], foot[2] - hip[2]) + (0.010 if end == "hind" else 0.0)
            run = gz - hw[2]
            top = gy + math.sqrt(max(allowed * allowed - run * run, 0.0))  # highest the hip may be
            need[end] = min(need[end], top - hw[1])
        ox, oy, oz = pose.root_offset
        if free_pitch:
            tip = (need["hind"] - need["fore"]) / span  # radians, positive lowers the front
            tip = min(max(tip, -0.08), 0.08)
            pose.add("body", x=math.degrees(tip))
            pose.move(ox, oy + max(need["fore"] + front_arm * tip, -0.2), oz)
        else:
            pose.move(ox, oy + max(min(need["fore"], need["hind"]), -0.2), oz)
    return pose


def _plant(rig, pose, feet=None, crouch=0.0, free_pitch=False):
    """Stands the posed body on its legs. First the root's height is settled
    (see _settle) and lowered by `crouch`; then a two-bone solver turns each
    upper and lower leg joint about X so the hoof's ground point lands on its
    target, whatever the root and body are doing. The front knee bends
    forward, the hind hock backward. A target that is out of reach leaves the
    leg straight and pointing at it."""
    feet = feet or {}
    _settle(rig, pose, feet, free_pitch)
    ox, oy, oz = pose.root_offset
    pose.move(ox, oy - crouch, oz)
    for leg, upper, lower, bend, hip, knee, foot, world, hip_local, _hw, gy, gz in _leg_targets(rig, pose, feet):
        inv = m_inverse(world)
        r1 = (knee[1] - hip[1], knee[2] - hip[2])
        r2 = (foot[1] - knee[1], foot[2] - knee[2])
        l1, l2 = math.hypot(*r1), math.hypot(*r2)
        ground = foot[1] + feet.get(leg, (0.0, 0.0))[0]
        raise_by = 0.0
        for attempt in range(3):
            local = m_point(inv, (foot[0], gy + raise_by, gz))
            ty, tz = local[1] - hip_local[1], local[2] - hip_local[2]
            dist = math.hypot(ty, tz)
            uy, uz = (ty / dist, tz / dist) if dist > 1e-9 else (-1.0, 0.0)
            d = min(max(dist, abs(l1 - l2) + 1e-4), l1 + l2 - 1e-6)
            a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d)
            h = math.sqrt(max(l1 * l1 - a * a, 0.0))
            py, pz = -uz, uy
            if pz * bend < 0.0:
                py, pz = -py, -pz
            ky, kz = a * uy + h * py, a * uz + h * pz
            au = _wrap(_phi(ky, kz) - _phi(*r1))
            al = _wrap(_phi(d * uy - ky, d * uz - kz) - _phi(*r2) - au)
            pose.rot(upper, x=math.degrees(au))
            pose.rot(lower, x=math.degrees(al))
            if attempt == 2:
                break
            # A deeply folded leg (a crouch) tilts the hoof further than the
            # rocker allowed for. If a corner of the sole is still well under
            # the ground, raise this hoof by most of the difference and solve again.
            lw = rig.world_matrices(pose)[rig.index(lower)]
            jp = rig.get(lower).position
            low = min(m_point(lw, (0.0, foot[1] - jp[1], foot[2] + HOOF_SHIFT + e * HOOF[2] * 0.5 - jp[2]))[1] for e in (1.0, -1.0))
            if low > ground - 0.012:
                break
            raise_by += 0.7 * (ground - 0.012 - low)
    return pose


def _clamp01(x):
    return min(max(x, 0.0), 1.0)


def _smooth(x):
    x = _clamp01(x)
    return x * x * (3.0 - 2.0 * x)


def _bump(x, a, b, c, d):
    """0 before a, eases up to 1 at b, stays until c, eases down to 0 at d."""
    if x <= a or x >= d:
        return 0.0
    if x < b:
        return _smooth((x - a) / (b - a))
    if x <= c:
        return 1.0
    return 1.0 - _smooth((x - c) / (d - c))


def _keyed(keys):
    """keys: [(time, {name: value}, easing)] -> f(t) -> {name: value}. A name a
    key does not mention is 0 there."""
    names = sorted({n for _, vals, _ in keys for n in vals})

    def sample(t):
        if t <= keys[0][0]:
            return {n: keys[0][1].get(n, 0.0) for n in names}
        for i in range(len(keys) - 1):
            t0, v0, _ = keys[i]
            t1, v1, ease = keys[i + 1]
            if t <= t1:
                u = EASINGS[ease](_clamp01((t - t0) / (t1 - t0)))
                return {n: v0.get(n, 0.0) + (v1.get(n, 0.0) - v0.get(n, 0.0)) * u for n in names}
        return {n: keys[-1][1].get(n, 0.0) for n in names}

    return sample


def _pose_from(rig, v, feet=None, free_pitch=False):
    """A pose from a flat dict of named values (degrees and units), hooves
    planted. "crouch" lowers the body from where it would stand with straight
    legs; the root's height itself is worked out by _settle."""
    g = v.get
    p = rig.pose()
    p.move(g("root_x", 0.0), 0.0, g("root_z", 0.0))
    p.rot("body", x=g("body_x", 0.0), y=g("body_y", 0.0), z=g("body_z", 0.0))
    p.rot("neck", x=g("neck_x", 0.0), y=g("neck_y", 0.0), z=g("neck_z", 0.0))
    p.rot("head", x=g("head_x", 0.0), y=g("head_y", 0.0), z=g("head_z", 0.0))
    p.rot("ear_l", y=g("ear_l_y", 0.0), z=g("ear_l_z", 0.0))
    p.rot("ear_r", y=g("ear_r_y", 0.0), z=g("ear_r_z", 0.0))
    p.rot("tail", x=g("tail_x", 0.0), z=g("tail_z", 0.0))
    p.rot("tail_tip", x=g("tip_x", 0.0), z=g("tip_z", 0.0))
    return _plant(rig, p, feet, g("crouch", 0.0), free_pitch)


# -------------------------------------------------------------------- model


@register("cow", kind="animal")
def build():
    rig = Rig()
    rig.joint("root", None, _sh(ROOT))
    rig.joint("body", "root", _sh(ROOT))
    rig.joint("neck", "body", _sh(NECK))
    rig.joint("head", "neck", _sh(HEAD))
    rig.joint("ear_l", "head", _sh(EAR))
    rig.joint("ear_r", "head", _sh((-EAR[0], EAR[1], EAR[2])))
    for name, spec in (("fore", FORE), ("hind", HIND)):
        for suffix, side in (("l", 1.0), ("r", -1.0)):
            hip, knee = spec["hip"], spec["knee"]
            rig.joint(f"{name}_upper_{suffix}", "body", _sh((hip[0] * side, hip[1], hip[2])))
            rig.joint(f"{name}_lower_{suffix}", f"{name}_upper_{suffix}", _sh((knee[0] * side, knee[1], knee[2])))
    rig.joint("tail", "body", _sh(TAIL))
    rig.joint("tail_tip", "tail", _sh(TAIL_TIP))

    m = MeshBuilder(WHITE)
    m.add(_body())

    # udder
    m.add(shapes.box(0.20, 0.15, 0.22, PINK, anchor="bottom", taper=1.25, skip=("top",)).translate(0.0, 0.45, -0.29).assign("body"))

    # neck: a block from the chest up to the back of the skull
    dy, dz = HEAD[1] - 1.03, HEAD[2] - 0.38
    neck = shapes.box(0.27, math.hypot(dy, dz) + 0.04, 0.33, WHITE, anchor="bottom", taper=0.9, skip=("bottom", "top"))
    neck.rotate_x(math.degrees(math.atan2(dz, dy))).translate(0.0, 1.03, 0.38)
    m.add(neck.assign("neck"))

    # head and ears
    head, ear = _head_parts()
    head.scale(HEAD_SCALE).rotate_x(HEAD_NOD).translate(HEAD)
    m.add(head.assign("head"))
    ear.scale(HEAD_SCALE).translate(EAR).assign("ear_l")
    m.add(ear, ear.mirrored())

    # legs: left ones built, right ones mirrored; hide colours differ per leg
    fore_u, fore_lo = _leg(FORE, 0.21)
    hind_u, hind_lo = _leg(HIND, 0.25)
    for upper, lower, name, col_l, col_r in ((fore_u, fore_lo, "fore", WHITE, BROWN), (hind_u, hind_lo, "hind", BROWN, WHITE)):
        ul = upper.copy().paint(col_l).assign(f"{name}_upper_l")
        ur = upper.mirrored().paint(col_r).assign(f"{name}_upper_r")
        ll = lower.copy().assign(f"{name}_lower_l")
        lr = lower.mirrored().assign(f"{name}_lower_r")
        m.add(ul, ur, ll, lr)

    # tail: two segments and a dark tuft
    m.add(shapes.beam((TAIL[0], TAIL[1] + 0.01, TAIL[2] + 0.03), (0.0, TAIL_TIP[1] - 0.02, TAIL_TIP[2]), across=0.085, across_end=0.07, colour=CREAM, n=4).assign("tail"))
    tip = MeshBuilder(CREAM)
    tip.add(shapes.beam((0.0, TAIL_TIP[1] + 0.02, TAIL_TIP[2]), (0.0, 0.66, TAIL_TIP[2] - 0.01), across=0.07, across_end=0.065, colour=CREAM, n=4))
    tip.add(shapes.prism(4, 0.22, across=0.125, across_top=0.09, colour=BROWN_DARK, flat_front=True).translate(0.0, 0.47, TAIL_TIP[2] - 0.01))
    m.add(tip.assign("tail_tip"))

    m.translate(0.0, 0.0, ZS)
    arrays = m.build_arrays(rig.joint_index())

    # ---------------------------------------------------------------- Idle
    def idle(_t, ph):
        breath = 0.5 - 0.5 * math.cos(ph * math.tau * 2.0)  # two breaths per loop
        graze = _bump(ph, 0.42, 0.56, 0.74, 0.90)
        chew = graze * math.sin(ph * math.tau * 9.0)
        swish = _bump(ph, 0.04, 0.10, 0.24, 0.34)
        sw = math.sin((ph - 0.04) / 0.15 * math.tau)
        sw_late = math.sin((ph - 0.04) / 0.15 * math.tau - 1.1)
        flick_l = _bump(ph, 0.30, 0.325, 0.33, 0.39) + 0.7 * _bump(ph, 0.39, 0.41, 0.415, 0.46)
        flick_r = _bump(ph, 0.80, 0.825, 0.83, 0.89)
        look = math.sin(ph * math.tau)
        v = {
            "body_x": -1.2 * breath,
            "neck_x": 58.0 * graze - 1.5 * breath,
            "neck_y": 4.0 * look * (1.0 - graze),
            "head_x": 2.0 * graze + 4.0 * chew,
            "head_y": 5.0 * look * (1.0 - graze),
            "tail_z": 26.0 * swish * sw + 2.0 * look,
            "tail_x": 6.0 * swish,
            "tip_z": 36.0 * swish * sw_late + 3.0 * look,
            "ear_l_y": -38.0 * flick_l,
            "ear_l_z": 14.0 * flick_l,
            "ear_r_y": 38.0 * flick_r,
            "ear_r_z": -14.0 * flick_r,
        }
        return _pose_from(rig, v)

    # ---------------------------------------------------------------- Walk
    WALK_SECONDS = 0.8
    STRIDE = 0.8  # ground covered per cycle: 1.0 unit per second at speed 1
    DUTY = 0.64  # share of the cycle each hoof spends on the ground
    REACH = STRIDE * DUTY  # how far a planted hoof travels back under the body
    # lateral sequence: left hind, left fore, right hind, right fore
    OFFSETS = {"hind_l": 0.0, "fore_l": 0.25, "hind_r": 0.5, "fore_r": 0.75}

    def walk(_t, ph):
        feet = {}
        for leg, off in OFFSETS.items():
            u = (ph - off) % 1.0
            if u < DUTY:
                feet[leg] = (0.0, REACH * (0.5 - u / DUTY))
            else:
                s = (u - DUTY) / (1.0 - DUTY)
                lift = 0.12 if leg.startswith("fore") else 0.09
                feet[leg] = (lift * math.sin(math.pi * s) ** 1.2, REACH * (-0.5 + (0.5 - 0.5 * math.cos(math.pi * s))))
        two = ph * math.tau * 2.0
        one = ph * math.tau
        v = {
            "body_z": 1.6 * math.sin(one + 0.4),
            "body_y": 1.8 * math.sin(one + 2.0),
            "neck_x": 6.0 + 6.0 * math.sin(two + 0.9),
            "head_x": -2.0 - 4.0 * math.sin(two + 0.9),
            "neck_y": -1.8 * math.sin(one + 2.0),
            "tail_z": 9.0 * math.sin(one),
            "tip_z": 14.0 * math.sin(one - 0.9),
            "tail_x": 3.0,
            "ear_l_z": -5.0 * math.sin(two),
            "ear_r_z": 5.0 * math.sin(two),
        }
        return _pose_from(rig, v, feet, free_pitch=True)

    # -------------------------------------------------------------- Attack
    ATTACK_HIT = 0.32
    attack_keys = _keyed(
        [
            (0.00, {}, "smooth"),
            # wind-up: rock back on the haunches, head down, chin tucked
            (0.20, {"root_z": -0.10, "crouch": 0.06, "body_x": -4.0, "neck_x": 34.0, "head_x": 30.0, "tail_x": 35.0, "tip_x": 25.0, "ear_l_y": -30.0, "ear_r_y": 30.0}, "smooth"),
            # strike: the whole body drives forward, forehead and horns leading
            (ATTACK_HIT, {"root_z": 0.145, "body_x": 2.5, "neck_x": 4.0, "head_x": 36.0, "tail_x": 55.0, "tip_x": 20.0, "ear_l_y": -30.0, "ear_r_y": 30.0}, "in"),
            (0.42, {"root_z": 0.10, "body_x": 1.5, "neck_x": -8.0, "head_x": 12.0, "tail_x": 25.0}, "out"),
            (0.70, {}, "smooth"),
        ]
    )

    def attack(t, _ph):
        return _pose_from(rig, attack_keys(t))

    # ---------------------------------------------------------------- Hurt
    hurt_keys = _keyed(
        [
            (0.00, {}, "smooth"),
            (0.07, {"root_z": -0.07, "crouch": 0.035, "body_x": -4.0, "body_z": 5.0, "neck_x": -24.0, "neck_y": 10.0, "head_x": -10.0, "head_y": 14.0, "tail_x": 44.0, "tip_x": 22.0, "ear_l_y": -45.0, "ear_r_y": 45.0}, "out"),
            (0.15, {"root_z": -0.05, "crouch": 0.02, "body_x": -2.5, "body_z": 3.0, "neck_x": -14.0, "neck_y": 6.0, "head_x": -6.0, "head_y": 8.0, "tail_x": 30.0, "tip_x": 28.0, "ear_l_y": -30.0, "ear_r_y": 30.0}, "smooth"),
            (0.30, {}, "smooth"),
        ]
    )

    def hurt(t, _ph):
        return _pose_from(rig, hurt_keys(t))

    # ----------------------------------------------------------------- Die
    def lying(extra_roll, flop):
        """On its right side: the left flank up, the legs towards +X."""
        p = rig.pose()
        p.rot("root", z=90.0 + extra_roll)
        p.move(-0.14, -0.62, 0.0)
        p.rot("neck", y=-5.0 + 0.5 * flop, x=14.0)
        p.rot("head", x=-18.0, y=-4.0, z=-20.0)
        p.rot("ear_l", z=-25.0)
        p.rot("ear_r", y=-70.0)
        # upper (left) legs droop over the lower ones, knees slack
        p.rot("fore_upper_l", x=-16.0, z=-24.0 + flop)
        p.rot("fore_lower_l", x=38.0)
        p.rot("hind_upper_l", x=14.0, z=-22.0 + flop)
        p.rot("hind_lower_l", x=-30.0)
        # lower (right) legs lie on the ground
        p.rot("fore_upper_r", x=-30.0, z=-4.0)
        p.rot("fore_lower_r", x=52.0)
        p.rot("hind_upper_r", x=-10.0, z=-4.0)
        p.rot("hind_lower_r", x=-18.0)
        p.rot("tail", x=24.0, z=-24.0 + 0.5 * flop)
        p.rot("tail_tip", x=14.0, z=6.0)
        return p

    def ground(p):
        """Moves the root up or down so the lowest point of the posed mesh is on the ground."""
        lo = min(q[1] for q in skinned_points(rig, arrays, p))
        ox, oy, oz = p.root_offset
        return p.move(ox, oy - lo, oz)

    def die(t, _ph):
        # 0.00 .. 0.28: the legs give way, the head jerks up
        e = _smooth(t / 0.28)
        stagger = {
            "crouch": 0.17 * e,
            "root_x": -0.03 * e,
            "body_z": 7.0 * e,
            "body_x": -3.0 * e,
            "neck_x": -26.0 * e,
            "head_x": -12.0 * e,
            "head_y": 10.0 * e,
            "tail_x": 40.0 * e,
            "ear_l_y": -30.0 * e,
            "ear_r_y": 30.0 * e,
        }
        a = _pose_from(rig, stagger)
        # 0.22 .. 0.68: topples onto its right side, speeding up
        w = _clamp01((t - 0.22) / 0.46) ** 2
        # 0.68 .. 0.90: one small bounce, the upper legs flop, then stillness
        k = _clamp01((t - 0.68) / 0.22)
        bounce = math.sin(math.pi * k) * (1.0 - k)
        p = a.blend(lying(-9.0 * bounce, 16.0 * bounce), w) if w > 0.0 else a
        return ground(p)

    clips = [
        Clip.from_function("Idle", 4.0, idle, loop=True, notes="breathing; tail swish at 0.2-1.3 s, left ear flick at 1.2-1.8 s, head dips to graze at 1.7-3.6 s, right ear flick at 3.2 s"),
        Clip.from_function(
            "Walk",
            WALK_SECONDS,
            walk,
            loop=True,
            stride=STRIDE,
            notes="four-beat lateral walk in place (left hind, left fore, right hind, right fore, a quarter cycle apart); covers 0.8 units per 0.8 s cycle, so speed 1.0 matches 1.0 unit per second; playback speed = ground speed / 1.0",
            events={"step_hind_l": 0.0, "step_fore_l": 0.2, "step_hind_r": 0.4, "step_fore_r": 0.6},
        ),
        Clip.from_function("Attack", 0.7, attack, loop=False, notes="head butt: rocks back, drives the lowered head forward, returns to the rest pose", events={"hit": ATTACK_HIT}),
        Clip.from_function("Hurt", 0.3, hurt, loop=False, notes="flinch: recoils, head thrown up and aside, tail up; returns to the rest pose"),
        Clip.from_function("Die", 1.2, die, loop=False, notes="legs give way, topples onto its right side (the model's -X), one bounce, then still from 0.9 s; hold the last frame", events={"thud": 0.68}),
    ]
    return Model(
        m,
        rig,
        clips,
        notes="patched cow; 1.33 at the withers (the contract height is the horn tips); origin 0.18 in front of the middle of the four hooves; the head butt reaches z = +1.10 at its hit event; dead, it lies within x -0.85..+0.81, z -1.24..+1.07",
        extra={"shoulder_height": 1.33, "attack_reach": 1.10},
    )

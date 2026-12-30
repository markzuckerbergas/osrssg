"""The character the player controls: a chunky worker/adventurer, 1.70 tall.

One function builds every colour variant (character, character_a, character_b).
The body is 16 rigid segments, each bound to one joint. The clips are written
with a small control rig that lives in this file:

- the BODY (hips, spine, chest, head) is posed with plain angles,
- FEET are planted on the ground by two-bone IK, so the hips can sway, crouch
  and twist without the feet sliding,
- HANDS are placed by two-bone IK at a point in model space, and a held tool is
  aimed by giving the direction of its shaft and the direction it strikes in.
  A second hand can be put on the same shaft (two-handed swings).

The hand joints (fist_l, fist_r) sit at the CENTRE of the fist, so turning a fist to aim a tool
never pulls it off the forearm, and the grip point does not depend on the
fist's rotation.

Attachment nodes hand_r / hand_l: origin at the centre of the fist, +Y is where
a held shaft points (towards the axe head, the sword tip), +Z is where it
strikes (the cutting edge). With the arm hanging at rest a held tool points
forward (+Z of the model) with its edge down.
"""

import math

from modelgen import Clip, MeshBuilder, Model, Rig, palette, register, shapes, skinned_points
from modelgen.rig import EASINGS
from modelgen.vec import Q_ID, q_axis, q_conj, q_euler, q_mul, q_norm, q_rot, q_slerp, v_add, v_cross, v_dot, v_len, v_norm, v_scale, v_sub

TAU = math.tau

# ------------------------------------------------------------- proportions
HEIGHT = 1.70
ROOT_Y = 0.82  # hips: the root joint
SPINE_Y = 0.90
CHEST_Y = 1.07
NECK_Y = 1.31
SHOULDER_X, SHOULDER_Y = 0.305, 1.235
ELBOW_Y = 0.965
FIST_Y = 0.645  # the hand joint is the centre of the fist
HIP_X, HIP_Y = 0.115, 0.77
KNEE_Y = 0.43
ANKLE_Y = 0.10
FOOT_BACK, FOOT_FRONT = -0.10, 0.21  # the sole, relative to the ankle

#: Rest orientation of the hand attachment nodes relative to the hand joint:
#: +Y of the node (the shaft) points forward, +Z (the edge) points down.
ATTACH_Q = q_axis("x", 90)

VARIANTS = {
    # name: (tunic, hair)
    "character": ("cloth_yellow", "hair_black"),
    "character_a": ("cloth_blue", "hair_brown"),
    "character_b": ("cloth_red", "hair_blond"),
}


def _octagon(profile, colours, depth, **kw):
    """An eight-sided column with a flat front. profile: [(half width, y)],
    depth: front-to-back size as a fraction of the width."""
    k = math.cos(math.pi / 8.0)
    return shapes.lathe([(w / k, y) for w, y in profile], 8, colours=colours, flat_front=True, squash=(1.0, depth), **kw)


def make_rig():
    rig = Rig()
    rig.joint("root", None, (0.0, ROOT_Y, 0.0))
    rig.joint("spine", "root", (0.0, SPINE_Y, 0.0))
    rig.joint("chest", "spine", (0.0, CHEST_Y, 0.0))
    rig.joint("head", "chest", (0.0, NECK_Y, 0.0))
    for side, s in (("l", 1.0), ("r", -1.0)):
        rig.joint(f"upper_arm_{side}", "chest", (s * SHOULDER_X, SHOULDER_Y, 0.0))
        rig.joint(f"forearm_{side}", f"upper_arm_{side}", (s * SHOULDER_X, ELBOW_Y, 0.0))
        rig.joint(f"fist_{side}", f"forearm_{side}", (s * SHOULDER_X, FIST_Y, 0.0))
        rig.joint(f"thigh_{side}", "root", (s * HIP_X, HIP_Y, 0.0))
        rig.joint(f"shin_{side}", f"thigh_{side}", (s * HIP_X, KNEE_Y, 0.0))
        rig.joint(f"foot_{side}", f"shin_{side}", (s * HIP_X, ANKLE_Y, 0.0))
    note = "centre of the fist; +Y is where a held shaft points (tool head, sword tip), +Z where it strikes (the edge)"
    rig.attach("hand_r", "fist_r", at=(-SHOULDER_X, FIST_Y, 0.0), rotation=ATTACH_Q, notes=note)
    rig.attach("hand_l", "fist_l", at=(SHOULDER_X, FIST_Y, 0.0), rotation=ATTACH_Q, notes=note)
    return rig


def make_mesh(tunic, hair):
    skin = "skin"
    tunic_light = palette.shade(tunic, 1.22)
    tunic_dark = palette.shade(tunic, 0.80)
    trim = "cloth_cream"
    trousers = "cloth_dark"
    boot = "leather"
    boot_dark = "leather_dark"
    m = MeshBuilder()

    # ---- hips: the skirt of the tunic, with a pale hem, and the belt ------
    skirt = _octagon([(0.268, 0.645), (0.262, 0.71), (0.218, 0.89)], [trim, tunic], 0.66, cap_top=False)
    skirt.paint(trousers, lambda f: f.normal()[1] < -0.9)  # the underside, between the legs
    belt = _octagon([(0.236, 0.855), (0.236, 0.935)], ["leather_dark"], 0.66, cap_bottom=False)
    buckle = shapes.box(0.09, 0.09, 0.03, "gold", skip=("back",)).translate(0.0, 0.895, 0.236 * 0.66 + 0.012).set_vary(0.0)
    m.add(skirt.assign("root"), belt.assign("root"), buckle.assign("root"))

    # ---- belly (spine) and chest ------------------------------------------
    belly = _octagon([(0.208, 0.86), (0.202, 1.13)], [tunic], 0.64, cap_bottom=False, cap_top=False)
    m.add(belly.assign("spine"))
    chest = _octagon(
        [(0.214, 0.99), (0.262, 1.185), (0.256, 1.275), (0.15, 1.345)],
        [tunic, tunic_light, trim],
        0.62,
    )
    m.add(chest.assign("chest"))
    # a small pack with a bedroll: tells the back from the front at a glance
    pack = shapes.box(0.28, 0.26, 0.13, "leather", taper=0.9, skip=("front",)).translate(0.0, 1.14, -0.222)
    pack.paint("leather_dark", lambda f: f.normal()[1] > 0.9)
    roll = shapes.prism(6, 0.36, radius=0.062, colour="cloth_cream", cap_colour="cloth_brown").rotate_z(90).translate(0.18, 1.32, -0.212)
    m.add(pack.assign("chest"), roll.assign("chest"))

    # ---- head: big, with a cap of hair and a fringe -----------------------
    head = _octagon([(0.125, 1.295), (0.196, 1.375), (0.208, 1.585), (0.165, 1.675)], [skin, skin, skin], 0.92, cap_top=False)
    hair_shell = _octagon([(0.217, 1.395), (0.229, 1.60), (0.176, HEIGHT)], [hair, hair], 0.94, cap_bottom=False)
    # open the front of the lower band: the face
    hair_shell.remove(lambda f: f.centroid()[1] < 1.585 and f.centroid()[2] > 0.06)
    hair_shell.paint(palette.shade(hair, 1.18), lambda f: f.normal()[1] > 0.5)
    brow = shapes.box(0.37, 0.06, 0.05, hair).translate(0.0, 1.60, 0.186)  # the fringe
    eye = shapes.box(0.06, 0.08, 0.03, "eye", skip=("back",)).translate(0.092, 1.50, 0.181).set_vary(0.0)
    nose = shapes.box(0.055, 0.065, 0.05, palette.shade(skin, 0.86), skip=("back",)).translate(0.0, 1.44, 0.19)
    for part in (head, hair_shell, brow, eye, eye.mirrored(rename=None), nose):
        m.add(part.assign("head"))

    # ---- arms: sleeve, bare forearm, big fist -----------------------------
    sx = SHOULDER_X
    sleeve = shapes.box(0.15, 0.375, 0.15, tunic_dark, anchor="top", taper=1.13).translate(sx, SHOULDER_Y + 0.065, 0.0)
    sleeve.paint(tunic, lambda f: f.normal()[1] > 0.9)
    forearm = shapes.box(0.115, 0.33, 0.115, skin, anchor="top", taper=1.12, skip=("top",)).translate(sx, ELBOW_Y + 0.05, 0.0)
    fist = shapes.box(0.155, 0.17, 0.18, palette.shade(skin, 0.94)).translate(sx, FIST_Y, 0.0)
    for part, joint in ((sleeve, "upper_arm_l"), (forearm, "forearm_l"), (fist, "fist_l")):
        part.assign(joint)
        m.add(part, part.mirrored())

    # ---- legs: trousers, boots --------------------------------------------
    hx = HIP_X
    thigh = shapes.box(0.168, 0.44, 0.172, trousers, anchor="top", taper=1.14, skip=("top",)).translate(hx, HIP_Y + 0.05, 0.0)
    shin = shapes.box(0.155, 0.21, 0.158, trousers, anchor="top", taper=1.05, skip=("top", "bottom")).translate(hx, KNEE_Y + 0.055, 0.0)
    boot_leg = shapes.box(0.176, 0.24, 0.18, boot, anchor="top", taper=1.06, skip=("bottom",)).translate(hx, 0.325, 0.0)
    boot_leg.paint(boot_dark, lambda f: f.normal()[1] > 0.9)
    foot = shapes.box(0.19, 0.115, FOOT_FRONT - FOOT_BACK, boot, anchor="bottom", taper=(0.9, 0.86)).translate(hx, 0.0, (FOOT_FRONT + FOOT_BACK) * 0.5)
    foot.paint(boot_dark, lambda f: f.normal()[1] < -0.9)
    for part, joint in ((thigh, "thigh_l"), (shin, "shin_l"), (boot_leg, "shin_l"), (foot, "foot_l")):
        part.assign(joint)
        m.add(part, part.mirrored())
    return m


# ------------------------------------------------------------ control rig


def q_basis(x, y, z):
    """Quaternion of the rotation whose columns are the unit vectors x, y, z."""
    m00, m01, m02 = x[0], y[0], z[0]
    m10, m11, m12 = x[1], y[1], z[1]
    m20, m21, m22 = x[2], y[2], z[2]
    tr = m00 + m11 + m22
    if tr > 0.0:
        s = math.sqrt(tr + 1.0) * 2.0
        q = ((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s)
    elif m00 > m11 and m00 > m22:
        s = math.sqrt(1.0 + m00 - m11 - m22) * 2.0
        q = (0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
    elif m11 > m22:
        s = math.sqrt(1.0 + m11 - m00 - m22) * 2.0
        q = ((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s)
    else:
        s = math.sqrt(1.0 + m22 - m00 - m11) * 2.0
        q = ((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s)
    return q_norm(q)


def tool_frame(shaft, strike):
    """World orientation of a held tool: +Y along `shaft`, +Z as close to
    `strike` as a right angle to the shaft allows."""
    y = v_norm(shaft)
    x = v_norm(v_cross(y, strike), fallback=(1.0, 0.0, 0.0))
    return QKey(q_basis(x, y, v_cross(x, y)))


class QKey(tuple):
    """A quaternion in a key: interpolated on the sphere, not component by component."""


def _mix(a, b, u):
    if a is None or b is None:
        return b if u >= 1.0 else a
    if isinstance(a, QKey):
        return QKey(q_slerp(a, b, u))
    if isinstance(a, (int, float)):
        return a + (b - a) * u
    return tuple(p + (q - p) * u for p, q in zip(a, b))


class Controls:
    """Keyed controls: [(time, {name: value}, ease)]. A control missing from a
    key keeps the value of the key before. The ease shapes the move INTO a key."""

    def __init__(self, seconds, keys, loop):
        self.seconds = seconds
        filled, last = [], {}
        for key in keys:
            t, values = key[0], key[1]
            ease = key[2] if len(key) > 2 else "smooth"
            last = {**last, **values}
            filled.append((float(t), dict(last), ease))
        if loop and filled[-1][0] < seconds - 1e-9:
            filled.append((seconds, dict(filled[0][1]), "smooth"))
        self.keys = filled

    def at(self, t):
        keys = self.keys
        if t <= keys[0][0]:
            return dict(keys[0][1])
        for (t0, a, _), (t1, b, ease) in zip(keys, keys[1:]):
            if t <= t1 + 1e-12:
                u = EASINGS[ease](min(max((t - t0) / (t1 - t0), 0.0), 1.0))
                return {name: _mix(a.get(name), b[name], u) for name in b}
        return dict(keys[-1][1])


class Figure:
    """The rig plus the helpers that pose it."""

    ELBOW_POLE = {"l": (0.55, -0.55, -0.65), "r": (-0.55, -0.55, -0.65)}

    def __init__(self, rig, mesh):
        self.rig = rig
        self.arrays = mesh.build_arrays(rig.joint_index())
        self._len = {}

    # ---- queries
    def world_q(self, pose, joint):
        chain = []
        while joint is not None:
            chain.append(joint)
            joint = self.rig.get(joint).parent
        q = Q_ID
        for name in reversed(chain):
            q = q_mul(q, pose.get(name))
        return q_norm(q)

    def position(self, pose, joint):
        m = self.rig.world_matrices(pose)[self.rig.index(joint)]
        return (m[0][3], m[1][3], m[2][3])

    def lowest(self, pose):
        return min(p[1] for p in skinned_points(self.rig, self.arrays, pose))

    def _length(self, a, b):
        if (a, b) not in self._len:
            self._len[(a, b)] = v_len(v_sub(self.rig.get(a).position, self.rig.get(b).position))
        return self._len[(a, b)]

    # ---- two-bone IK
    def solve(self, pose, upper, lower, end, target, pole, knee=False):
        """Turns `upper` and `lower` so that joint `end` lands on `target`
        (clamped to the limb's reach). The middle joint bends towards `pole`.
        Returns the world orientation of `lower`."""
        parent_q = self.world_q(pose, self.rig.get(upper).parent)
        origin = self.position(pose, upper)
        l1, l2 = self._length(upper, lower), self._length(lower, end)
        v = v_sub(target, origin)
        n = v_norm(v, fallback=(0.0, -1.0, 0.0))
        d = min(max(v_len(v), abs(l1 - l2) + 1e-4), (l1 + l2) * 0.9995)
        along = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d)
        out = math.sqrt(max(l1 * l1 - along * along, 0.0))
        e = v_sub(pole, v_scale(n, v_dot(pole, n)))
        if v_len(e) < 1e-6:
            e = v_cross(n, (1.0, 0.0, 0.0))
        e = v_norm(e)
        mid = v_add(v_scale(n, along), v_scale(e, out))
        d1 = v_norm(mid)
        d2 = v_norm(v_sub(v_scale(n, d), mid))
        hinge = v_cross(n, e)
        if knee:
            hinge = v_scale(hinge, -1.0)
        upper_q = q_basis(hinge, v_scale(d1, -1.0), v_cross(hinge, v_scale(d1, -1.0)))
        lower_q = q_basis(hinge, v_scale(d2, -1.0), v_cross(hinge, v_scale(d2, -1.0)))
        pose.set(upper, q_mul(q_conj(parent_q), upper_q))
        pose.set(lower, q_mul(q_conj(upper_q), lower_q))
        return lower_q

    def foot(self, pose, side, x, z, yaw=0.0, lift=0.0, pitch=0.0):
        """Plants a foot: the ankle over ground point (x, z), toes turned by
        `yaw`, the sole pitched by `pitch` (positive: heel up) and never below
        the ground."""
        y = max(ANKLE_Y + lift, sole_clearance(pitch))
        s = 1.0 if side == "l" else -1.0
        a = math.radians(yaw)
        pole = (math.sin(a) + 0.12 * s, 0.0, math.cos(a))
        shin_q = self.solve(pose, f"thigh_{side}", f"shin_{side}", f"foot_{side}", (x, y, z), pole, knee=True)
        pose.set(f"foot_{side}", q_mul(q_conj(shin_q), q_euler(x=pitch, y=yaw)))

    def hand(self, pose, side, grip, tool=None, pole=None):
        """Puts a fist at model-space point `grip`. `tool` (from tool_frame)
        aims what the fist holds; without it the fist follows the forearm."""
        pole = pole or self.ELBOW_POLE[side]
        fore_q = self.solve(pose, f"upper_arm_{side}", f"forearm_{side}", f"fist_{side}", grip, pole)
        if tool is None:
            pose.set(f"fist_{side}", Q_ID)
        else:
            pose.set(f"fist_{side}", q_mul(q_conj(fore_q), q_mul(tool, q_conj(ATTACH_Q))))

    def ground(self, pose):
        """Moves the root up or down so that the lowest point of the mesh touches the ground."""
        x, y, z = pose.root_offset
        pose.move(x, y - self.lowest(pose), z)
        return pose

    # ---- assembling a pose from controls
    def assemble(self, c):
        p = self.rig.pose()
        p.move(*c.get("root", (0.0, 0.0, 0.0)))
        for joint in ("root", "spine", "chest", "head"):
            x, y, z = c.get(joint + "_r", (0.0, 0.0, 0.0))
            p.rot(joint, x=x, y=y, z=z)
        for side in ("l", "r"):
            f = c.get("foot_" + side)
            if f is not None:
                self.foot(p, side, *f)
            else:
                leg = c.get("leg_" + side, (0.0, 0.0, 0.0, 0.0))  # thigh x, thigh z, shin x, foot x
                p.rot(f"thigh_{side}", x=leg[0], z=leg[1]).rot(f"shin_{side}", x=leg[2]).rot(f"foot_{side}", x=leg[3])
        tool = c.get("tool")
        rh = c.get("hand_r")
        if rh is not None:
            self.hand(p, "r", rh, tool, c.get("pole_r"))
        else:
            self._fk_arm(p, "r", c.get("arm_r"))
        lh = c.get("hand_l")
        if isinstance(lh, (int, float)):
            # the other hand on the same shaft, `lh` along it from the right grip
            shaft = q_rot(tool, (0.0, 1.0, 0.0))
            self.hand(p, "l", v_add(rh, v_scale(shaft, lh)), tool, c.get("pole_l"))
        elif lh is not None:
            self.hand(p, "l", lh, c.get("tool_l"), c.get("pole_l"))
        else:
            self._fk_arm(p, "l", c.get("arm_l"))
        return p

    @staticmethod
    def _fk_arm(p, side, arm):
        # arm: (upper x, upper z as seen on the LEFT arm, forearm x, upper y)
        x, z, bend, turn = arm or (0.0, 4.0, -8.0, 0.0)
        s = 1.0 if side == "l" else -1.0
        p.rot(f"upper_arm_{side}", x=x, y=s * turn, z=s * z).rot(f"forearm_{side}", x=bend)


def sole_clearance(pitch):
    """Lowest height the ankle may have with the sole pitched by `pitch` degrees."""
    a = math.radians(pitch)
    return max(ANKLE_Y * math.cos(a) + z * math.sin(a) for z in (FOOT_BACK, FOOT_FRONT))


# -------------------------------------------------------------------- clips
# Key times are multiples of 0.05 s so that every key is also a baked sample.

STAND = {"foot_l": (HIP_X + 0.01, 0.0, 4.0), "foot_r": (-HIP_X - 0.01, 0.0, -4.0)}
NEUTRAL = {
    **STAND,
    "root": (0.0, -0.016, 0.0),
    "root_r": (0.0, 0.0, 0.0),
    "spine_r": (1.0, 0.0, 0.0),
    "chest_r": (0.0, 0.0, 0.0),
    "head_r": (0.0, 0.0, 0.0),
    "arm_l": (0.0, 5.0, -10.0, 0.0),
    "arm_r": (0.0, 5.0, -10.0, 0.0),
}


def make_clips(fig):
    clips = []

    def keyed(name, seconds, keys, loop, notes, fps=20, events=None, grounded=False):
        controls = Controls(seconds, keys, loop)

        def fn(t, _phase):
            pose = fig.assemble(controls.at(t))
            return fig.ground(pose) if grounded else pose

        clips.append(Clip.from_function(name, seconds, fn, loop=loop, fps=fps, notes=notes, events=events))
        return controls

    # ---- Idle: breathing (two breaths) and one slow shift of weight -------
    def idle(_t, ph):
        a = TAU * ph
        breath = math.sin(2.0 * a)
        sway = math.sin(a)
        c = dict(STAND)
        c["root"] = (0.022 * sway, -0.016 + 0.005 * breath, 0.0)
        c["root_r"] = (0.0, 1.5 * math.sin(a + 0.8), -1.6 * sway)
        c["spine_r"] = (1.0 - 0.9 * breath, 0.0, 2.0 * sway)
        c["chest_r"] = (-1.6 * breath, 0.0, 0.8 * sway)
        c["head_r"] = (1.4 * breath, 7.0 * math.sin(a + 1.3), -1.0 * sway)
        c["arm_l"] = (2.0 * sway, 5.0 + 1.8 * breath, -10.0 - 3.0 * breath, 0.0)
        c["arm_r"] = (-2.0 * sway, 5.0 + 1.8 * breath, -10.0 - 3.0 * breath, 0.0)
        return fig.assemble(c)

    clips.append(Clip.from_function("Idle", 3.6, idle, loop=True, fps=10, notes="standing: two breaths and one slow shift of weight per loop"))

    # ---- Walk: feet travel 2 * STEP back on the ground, then swing forward
    walk_seconds, step = 0.6, 0.30
    stride = 4.0 * step  # two steps of 2 * STEP

    def walk_foot(p):
        if p < 0.5:  # on the ground, moving back at the walking speed
            u = p / 0.5
            z = step - 2.0 * step * u
            late = max(0.0, (u - 0.72) / 0.28)
            pitch = 24.0 * late * late - 9.0 * max(0.0, 1.0 - u / 0.14)
            return z, 0.0, pitch
        u = (p - 0.5) / 0.5  # in the air
        z = -step + 2.0 * step * EASINGS["smooth"](u)
        lift = 0.10 * math.sin(math.pi * u) ** 0.8
        if u < 0.3:
            pitch = 24.0 + 10.0 * (u / 0.3)
        else:
            pitch = 34.0 - 43.0 * EASINGS["smooth"]((u - 0.3) / 0.7)
        return z, lift, pitch

    def walk(_t, ph):
        a = TAU * ph
        co = math.cos(a)  # +1 when the left foot is furthest forward
        c = {}
        c["root"] = (0.014 * math.sin(a), -0.057 - 0.02 * math.cos(2.0 * a), 0.0)
        c["root_r"] = (0.0, -7.0 * co, -1.5 * math.sin(a))
        c["spine_r"] = (6.0, 5.0 * co, 1.5 * math.sin(a))
        c["chest_r"] = (1.0, 9.0 * co, 0.0)
        c["head_r"] = (-4.0, -7.0 * co, 0.0)
        zl, liftl, pitchl = walk_foot(ph % 1.0)
        zr, liftr, pitchr = walk_foot((ph + 0.5) % 1.0)
        c["foot_l"] = (HIP_X, zl, 2.0, liftl, pitchl)
        c["foot_r"] = (-HIP_X, zr, -2.0, liftr, pitchr)
        # arms swing against the legs: left arm back while the left leg is forward
        c["arm_l"] = (26.0 * co, 5.0, -24.0 + 12.0 * co, 0.0)
        c["arm_r"] = (-26.0 * co, 5.0, -24.0 - 12.0 * co, 0.0)
        return fig.assemble(c)

    clips.append(
        Clip.from_function(
            "Walk",
            walk_seconds,
            walk,
            loop=True,
            fps=30,
            stride=stride,
            notes="brisk walk in place; one loop covers `stride` units, so it matches 2.0 units per second at speed 1.0; the left foot lands at t = 0, the right at half time",
            events={"step_l": 0.0, "step_r": walk_seconds * 0.5},
        )
    )

    # ---- Chop: two-handed swing from over the right shoulder into a trunk in front
    chop_feet = {"foot_l": (0.16, 0.15, 6.0), "foot_r": (-0.18, -0.12, -24.0)}
    keyed(
        "Chop",
        1.2,
        [
            (0.00, {**chop_feet, "root": (0.0, -0.05, 0.0), "root_r": (0.0, -8.0, 0.0), "spine_r": (5.0, -8.0, 0.0), "chest_r": (3.0, -8.0, 0.0), "head_r": (-4.0, 22.0, 0.0),
                    "hand_r": (-0.20, 1.00, 0.32), "tool": tool_frame((-0.35, 0.80, 0.50), (0.5, -0.3, 0.7)), "hand_l": -0.15}),
            (0.40, {"root": (-0.03, -0.03, -0.04), "root_r": (0.0, -18.0, 0.0), "spine_r": (-4.0, -18.0, 0.0), "chest_r": (-5.0, -22.0, 0.0), "head_r": (2.0, 50.0, 0.0),
                    "hand_r": (-0.37, 1.37, -0.08), "tool": tool_frame((-0.42, 0.66, -0.62), (-0.55, -0.15, 0.35))}),
            (0.50, {"root": (0.0, -0.05, 0.0), "root_r": (0.0, -10.0, 0.0), "spine_r": (4.0, -10.0, 0.0), "chest_r": (4.0, -8.0, 0.0), "head_r": (-2.0, 26.0, 0.0),
                    "hand_r": (-0.38, 1.12, 0.24), "tool": tool_frame((-0.95, 0.20, 0.28), (0.2, -0.25, 1.0))}, "in"),
            (0.60, {"root": (0.02, -0.085, 0.05), "root_r": (0.0, 0.0, 0.0), "spine_r": (14.0, 2.0, 0.0), "chest_r": (10.0, 6.0, 0.0), "head_r": (-16.0, -6.0, 0.0),
                    "hand_r": (-0.10, 0.95, 0.47), "tool": tool_frame((0.30, 0.04, 0.95), (1.0, -0.3, -0.3))}, "linear"),
            (0.75, {"root": (0.02, -0.08, 0.04), "hand_r": (-0.12, 0.97, 0.44), "tool": tool_frame((0.24, 0.10, 0.96), (1.0, -0.3, -0.3))}, "out"),
        ],
        loop=True,
        notes="two-handed side swing with a hatchet at a trunk one tile in front; the right hand carries the tool, the left holds the shaft below it",
        events={"hit": 0.60},
    )

    # ---- Mine: overhead swing with a pickaxe at a rock in front ------------
    mine_feet = {"foot_l": (0.17, 0.10, 8.0), "foot_r": (-0.17, -0.07, -12.0)}
    keyed(
        "Mine",
        1.2,
        [
            (0.00, {**mine_feet, "root": (0.0, -0.05, 0.0), "root_r": (0.0, 0.0, 0.0), "spine_r": (6.0, 0.0, 0.0), "chest_r": (3.0, 0.0, 0.0), "head_r": (2.0, 0.0, 0.0),
                    "hand_r": (-0.03, 0.96, 0.38), "tool": tool_frame((0.0, 0.80, 0.60), (0.0, -0.6, 0.8)), "hand_l": -0.15,
                    "pole_r": (-1.0, -0.25, 0.15), "pole_l": (1.0, -0.25, 0.15)}),
            (0.40, {"root": (0.0, -0.015, -0.03), "spine_r": (-9.0, 0.0, 0.0), "chest_r": (-9.0, 0.0, 0.0), "head_r": (8.0, 0.0, 0.0),
                    "hand_r": (0.0, 1.58, 0.21), "tool": tool_frame((0.0, 0.64, -0.77), (0.0, 0.77, 0.64))}),
            (0.50, {"root": (0.0, -0.04, 0.0), "spine_r": (4.0, 0.0, 0.0), "chest_r": (2.0, 0.0, 0.0), "head_r": (0.0, 0.0, 0.0),
                    "hand_r": (0.0, 1.46, 0.46), "tool": tool_frame((0.0, 0.85, 0.52), (0.0, -0.5, 0.85))}, "in"),
            (0.60, {"root": (0.0, -0.12, 0.03), "spine_r": (20.0, 0.0, 0.0), "chest_r": (12.0, 0.0, 0.0), "head_r": (-18.0, 0.0, 0.0),
                    "hand_r": (-0.03, 1.00, 0.46), "tool": tool_frame((0.0, 0.10, 1.0), (0.0, -1.0, 0.0))}, "linear"),
            (0.75, {"root": (0.0, -0.11, 0.025), "hand_r": (-0.03, 1.03, 0.44), "tool": tool_frame((0.0, 0.22, 1.0), (0.0, -1.0, 0.0))}, "out"),
        ],
        loop=True,
        notes="two-handed overhead swing with a pickaxe at a rock one tile in front",
        events={"hit": 0.60},
    )

    # ---- Punch: one jab with the right fist, from a guard and back to it ---
    guard_feet = {"foot_l": (0.14, 0.14, 4.0), "foot_r": (-0.16, -0.11, -22.0)}
    guard = {**guard_feet, "root": (0.0, -0.045, 0.0), "root_r": (0.0, -12.0, 0.0), "spine_r": (5.0, -6.0, 0.0), "chest_r": (3.0, -8.0, 0.0), "head_r": (-2.0, 24.0, 0.0),
             "hand_r": (-0.19, 1.14, 0.21), "hand_l": (0.10, 1.19, 0.35), "pole_r": (-0.5, -0.8, -0.3), "pole_l": (0.6, -0.8, -0.2)}
    keyed(
        "Punch",
        0.6,
        [
            (0.00, guard),
            (0.10, {"root": (0.0, -0.05, -0.02), "chest_r": (3.0, -16.0, 0.0), "head_r": (-2.0, 32.0, 0.0), "hand_r": (-0.25, 1.12, 0.10)}),
            (0.20, {"root": (0.01, -0.065, 0.06), "root_r": (0.0, 4.0, 0.0), "spine_r": (9.0, 8.0, 0.0), "chest_r": (5.0, 18.0, 0.0), "head_r": (-6.0, -28.0, 0.0),
                    "hand_r": (-0.03, 1.20, 0.78), "hand_l": (0.20, 1.12, 0.16)}, "in"),
            (0.30, {"hand_r": (-0.03, 1.20, 0.76)}, "linear"),
            (0.45, guard),
        ],
        loop=False,
        notes="one jab with the right fist from a guard; ends in its first pose, so it can be repeated",
        events={"hit": 0.20},
    )

    # ---- Slash: one diagonal cut with the right hand, high right to low left
    slash_guard = {**guard_feet, "root": (0.0, -0.045, 0.0), "root_r": (0.0, -10.0, 0.0), "spine_r": (4.0, -5.0, 0.0), "chest_r": (2.0, -6.0, 0.0), "head_r": (-2.0, 20.0, 0.0),
                   "hand_r": (-0.26, 0.96, 0.31), "tool": tool_frame((-0.10, 0.88, 0.46), (0.3, -0.5, 0.8)), "arm_l": (-8.0, 12.0, -62.0, 0.0), "pole_r": (-0.6, -0.6, -0.5)}
    keyed(
        "Slash",
        0.6,
        [
            (0.00, slash_guard),
            (0.15, {"root": (-0.01, -0.035, -0.02), "root_r": (0.0, -16.0, 0.0), "spine_r": (0.0, -12.0, 0.0), "chest_r": (-3.0, -16.0, 0.0), "head_r": (0.0, 42.0, 0.0),
                    "hand_r": (-0.40, 1.44, 0.00), "tool": tool_frame((-0.30, 0.66, -0.69), (0.3, 0.5, 0.6)), "arm_l": (-14.0, 16.0, -78.0, 0.0)}),
            (0.25, {"root": (0.0, -0.05, 0.02), "root_r": (0.0, -4.0, 0.0), "spine_r": (6.0, 0.0, 0.0), "chest_r": (4.0, 4.0, 0.0), "head_r": (-4.0, 0.0, 0.0),
                    "hand_r": (-0.22, 1.29, 0.50), "tool": tool_frame((0.05, 0.62, 0.78), (0.5, -0.7, 0.5)), "arm_l": (8.0, 16.0, -55.0, 0.0)}, "in"),
            (0.35, {"root": (0.02, -0.075, 0.04), "root_r": (0.0, 6.0, 0.0), "spine_r": (12.0, 10.0, 0.0), "chest_r": (6.0, 18.0, 0.0), "head_r": (-8.0, -30.0, 0.0),
                    "hand_r": (0.08, 0.86, 0.46), "tool": tool_frame((0.55, -0.30, 0.78), (0.5, -0.8, -0.6)), "arm_l": (28.0, 20.0, -35.0, 0.0)}, "linear"),
            (0.45, {"hand_r": (0.10, 0.85, 0.43), "tool": tool_frame((0.62, -0.34, 0.70), (0.5, -0.8, -0.6))}, "out"),
            (0.60, slash_guard),
        ],
        loop=False,
        notes="one diagonal cut with a sword in the right hand, from over the right shoulder down to the left; ends in its first pose",
        events={"hit": 0.30},
    )

    # ---- Work: hammering at waist height (anvil, furnace, fire) ------------
    work_feet = {"foot_l": (0.15, 0.08, 6.0), "foot_r": (-0.16, -0.05, -12.0)}
    keyed(
        "Work",
        1.0,
        [
            (0.00, {**work_feet, "root": (0.0, -0.06, 0.0), "root_r": (0.0, 0.0, 0.0), "spine_r": (10.0, 0.0, 0.0), "chest_r": (6.0, -4.0, 0.0), "head_r": (6.0, 4.0, 0.0),
                    "hand_r": (-0.22, 1.02, 0.36), "tool": tool_frame((0.0, 0.80, 0.60), (0.0, -0.6, 0.8)),
                    "hand_l": (0.15, 0.87, 0.42), "pole_l": (0.7, -0.6, -0.3), "pole_r": (-0.7, -0.5, -0.4)}),
            (0.30, {"root": (0.0, -0.045, -0.01), "spine_r": (5.0, 0.0, 0.0), "chest_r": (1.0, -10.0, 0.0), "head_r": (8.0, 10.0, 0.0),
                    "hand_r": (-0.27, 1.30, 0.22), "tool": tool_frame((0.0, 0.90, -0.42), (0.0, 0.4, 0.9))}),
            (0.40, {"root": (0.0, -0.08, 0.01), "spine_r": (15.0, 0.0, 0.0), "chest_r": (9.0, 2.0, 0.0), "head_r": (4.0, -2.0, 0.0),
                    "hand_r": (-0.18, 0.86, 0.46), "tool": tool_frame((0.05, 0.0, 1.0), (0.0, -1.0, 0.0)), "hand_l": (0.15, 0.86, 0.42)}, "in"),
            (0.55, {"hand_r": (-0.19, 0.93, 0.44), "tool": tool_frame((0.04, 0.24, 0.97), (0.0, -1.0, 0.2)), "hand_l": (0.15, 0.875, 0.42)}, "out"),
        ],
        loop=True,
        notes="hammer blows at waist height with the right hand while the left steadies the work: smithing, tending a furnace or a fire",
        events={"hit": 0.40},
    )

    # ---- Eat: the right hand goes to the mouth -----------------------------
    hang_r = fig.position(fig.assemble(NEUTRAL), "fist_r")  # where the standing pose leaves the right fist
    keyed(
        "Eat",
        1.0,
        [
            (0.00, {**NEUTRAL, "hand_r": hang_r, "pole_r": (0.0, -0.2, -1.0)}),
            (0.35, {"head_r": (9.0, -6.0, 0.0), "chest_r": (2.0, 0.0, 0.0), "hand_r": (-0.06, 1.37, 0.33), "pole_r": (-0.7, -0.4, -0.6)}),
            (0.45, {"head_r": (4.0, -6.0, 0.0), "hand_r": (-0.05, 1.40, 0.30)}),
            (0.55, {"head_r": (9.0, -5.0, 0.0), "hand_r": (-0.06, 1.37, 0.33)}),
            (0.65, {"head_r": (4.0, -4.0, 0.0), "hand_r": (-0.05, 1.40, 0.30)}),
            (1.00, {"head_r": (0.0, 0.0, 0.0), "chest_r": (0.0, 0.0, 0.0), "hand_r": hang_r, "pole_r": (0.0, -0.2, -1.0)}),
        ],
        loop=False,
        notes="the right hand brings food to the mouth, two bites, and returns; starts and ends in the standing pose",
        events={"bite": 0.45},
    )

    # ---- Hurt: a quick flinch ------------------------------------------------
    keyed(
        "Hurt",
        0.3,
        [
            (0.00, NEUTRAL),
            (0.10, {"root": (0.0, -0.06, -0.03), "root_r": (-3.0, 0.0, 0.0), "spine_r": (-12.0, 0.0, 3.0), "chest_r": (-10.0, 6.0, 0.0), "head_r": (16.0, -8.0, 0.0),
                    "arm_l": (10.0, 40.0, -45.0, 0.0), "arm_r": (16.0, 34.0, -55.0, 0.0)}, "out"),
            (0.30, NEUTRAL),
        ],
        loop=False,
        notes="flinch from a hit; starts and ends in the standing pose",
    )

    # ---- Die: knees give way, the body falls on its back and stays ----------
    keyed(
        "Die",
        1.2,
        [
            (0.00, {"root": (0.0, 0.0, 0.0), "root_r": (0.0, 0.0, 0.0), "spine_r": (1.0, 0.0, 0.0), "chest_r": (0.0, 0.0, 0.0), "head_r": (0.0, 0.0, 0.0),
                    "leg_l": (0.0, 0.0, 0.0, 0.0), "leg_r": (0.0, 0.0, 0.0, 0.0), "arm_l": (0.0, 5.0, -10.0, 0.0), "arm_r": (0.0, 5.0, -10.0, 0.0)}),
            (0.15, {"root_r": (-6.0, 0.0, 0.0), "spine_r": (-10.0, 0.0, 0.0), "chest_r": (-10.0, 0.0, 0.0), "head_r": (-14.0, 0.0, 0.0),
                    "leg_l": (-26.0, 0.0, 44.0, -12.0), "leg_r": (-18.0, 0.0, 36.0, -12.0), "arm_l": (-40.0, 50.0, -40.0, 0.0), "arm_r": (-50.0, 44.0, -50.0, 0.0)}, "out"),
            (0.40, {"root_r": (-34.0, 0.0, 4.0), "spine_r": (-4.0, 0.0, 0.0), "chest_r": (-2.0, 0.0, 0.0), "head_r": (10.0, 0.0, 0.0),
                    "leg_l": (-58.0, 4.0, 100.0, 0.0), "leg_r": (-40.0, -4.0, 84.0, 0.0), "arm_l": (-60.0, 64.0, -30.0, 0.0), "arm_r": (-70.0, 58.0, -30.0, 0.0)}, "in"),
            (0.65, {"root_r": (-84.0, 0.0, 3.0), "spine_r": (6.0, 0.0, 0.0), "chest_r": (8.0, 0.0, 0.0), "head_r": (8.0, 10.0, 0.0),
                    "leg_l": (-40.0, 8.0, 62.0, -20.0), "leg_r": (-8.0, -10.0, 14.0, -30.0), "arm_l": (0.0, 72.0, -6.0, 14.0), "arm_r": (0.0, 58.0, -10.0, 12.0)}, "in"),
            (0.80, {"root_r": (-78.0, 0.0, 3.0), "head_r": (0.0, 12.0, 0.0), "leg_l": (-46.0, 8.0, 70.0, -20.0), "arm_l": (0.0, 72.0, -14.0, 4.0), "arm_r": (0.0, 58.0, -18.0, 2.0)}, "out"),
            (0.95, {"root_r": (-85.0, 0.0, 3.0), "spine_r": (6.0, 0.0, 0.0), "chest_r": (8.0, 0.0, 0.0), "head_r": (-6.0, 16.0, 0.0),
                    "leg_l": (-34.0, 10.0, 54.0, -24.0), "leg_r": (-6.0, -12.0, 10.0, -34.0), "arm_l": (0.0, 74.0, -6.0, 16.0), "arm_r": (0.0, 56.0, -10.0, 14.0)}, "in"),
        ],
        loop=False,
        grounded=True,
        notes="the knees give way and the body falls on its back; the last pose is held (lying along the facing axis, head towards -Z)",
        events={"land": 0.65},
    )
    return clips


def build_character(name):
    tunic, hair = VARIANTS[name]
    rig = make_rig()
    mesh = make_mesh(tunic, hair)
    fig = Figure(rig, mesh)
    return Model(
        mesh,
        rig,
        make_clips(fig),
        height=HEIGHT,
        notes="player character; hand_r / hand_l hold items (see attach); Punch, Slash, Eat and Hurt end in their first pose; Die holds its last",
        extra={"variant": {"tunic": tunic, "hair": hair}, "walk_speed": 2.0},
    )


@register("character", kind="character")
def build():
    return build_character("character")


@register("character_a", kind="character")
def build_a():
    return build_character("character_a")


@register("character_b", kind="character")
def build_b():
    return build_character("character_b")

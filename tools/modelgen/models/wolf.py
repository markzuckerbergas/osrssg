"""A wolf: the animal that guards the far ore fields and attacks on sight.

Lower and longer than the cow, dark along the back and pale below, with upright
ears, a long muzzle, yellow eyes and a bushy tail carried low: the outline has
to say "not a cow" at first glance.

Clips: Idle, Walk (a trot), Attack (a lunging bite), Hurt, Die.
"""

import math

from modelgen import EASINGS, Clip, MeshBuilder, Model, Rig, register, shapes, skinned_points

FUR = "wolf"
DARK = "wolf_dark"
PALE = "wolf_light"

ROOT = (0.0, 0.62, 0.0)
NECK = (0.0, 0.74, 0.34)
HEAD = (0.0, 0.90, 0.52)
TAIL = (0.0, 0.72, -0.44)
TAIL_TIP = (0.0, 0.54, -0.64)
# hip, knee, foot of the left legs
FORE = ((0.13, 0.58, 0.28), (0.13, 0.31, 0.25), (0.13, 0.0, 0.27))
HIND = ((0.14, 0.60, -0.32), (0.14, 0.31, -0.38), (0.14, 0.0, -0.33))
LEGS = {"fore": FORE, "hind": HIND}


def _torso():
    m = MeshBuilder(FUR)
    chest = shapes.box(0.34, 0.38, 0.42, FUR, anchor="center", taper=(0.80, 0.94)).translate(0.0, 0.66, 0.20)
    loin = shapes.box(0.28, 0.29, 0.46, FUR, anchor="center", taper=(0.80, 0.96)).translate(0.0, 0.68, -0.22)
    for part in (chest, loin):
        part.paint_facing("y", DARK, min_dot=0.6)
        part.paint_facing("-y", PALE, min_dot=0.6)
        m.add(part)
    return m.assign("body")


def _head():
    h = MeshBuilder(FUR)
    skull = shapes.box(0.27, 0.23, 0.22, FUR, anchor="center", taper=(0.82, 0.90)).translate(0.0, 0.03, 0.05)
    skull.paint_facing("y", DARK, min_dot=0.6)
    muzzle = shapes.box(0.14, 0.12, 0.22, PALE, anchor="center", taper=(0.80, 0.95), skip=("back",)).translate(0.0, -0.03, 0.26)
    muzzle.paint_facing("y", FUR, min_dot=0.6)
    h.add(skull, muzzle)
    h.add(shapes.box(0.075, 0.055, 0.04, "black", anchor="center").translate(0.0, 0.015, 0.38))
    cheek = shapes.box(0.05, 0.15, 0.12, PALE, anchor="center", skip=("left",)).translate(0.135, -0.03, 0.03)
    eye = shapes.box(0.05, 0.035, 0.02, "wolf_eye", anchor="center", skip=("back",)).translate(0.075, 0.055, 0.165).set_vary(0.0)
    ear = shapes.lathe([(0.062, 0.0), (0.0, 0.17)], n=4, colour=DARK, cap_bottom=False).translate(0.085, 0.13, 0.0)
    for part in (cheek, eye, ear):
        h.add(part, part.mirrored())
    return h.translate(HEAD).assign("head")


def _smooth(x):
    x = min(max(x, 0.0), 1.0)
    return x * x * (3.0 - 2.0 * x)


def _keyed(keys):
    names = {n for _, values, _ in keys for n in values}

    def sample(t):
        for (t0, v0, _), (t1, v1, ease) in zip(keys, keys[1:]):
            if t <= t1:
                u = EASINGS[ease]((t - t0) / (t1 - t0))
                return {n: v0.get(n, 0.0) + (v1.get(n, 0.0) - v0.get(n, 0.0)) * u for n in names}
        return {n: keys[-1][1].get(n, 0.0) for n in names}

    return sample


@register("wolf", kind="animal")
def build():
    rig = Rig()
    rig.joint("root", None, ROOT)
    rig.joint("body", "root", ROOT)
    rig.joint("neck", "body", NECK)
    rig.joint("head", "neck", HEAD)
    rig.joint("tail", "body", TAIL)
    rig.joint("tail_tip", "tail", TAIL_TIP)
    for name, (hip, knee, _) in LEGS.items():
        for suffix, side in (("l", 1.0), ("r", -1.0)):
            rig.joint(f"{name}_upper_{suffix}", "body", (hip[0] * side, hip[1], hip[2]))
            rig.joint(f"{name}_lower_{suffix}", f"{name}_upper_{suffix}", (knee[0] * side, knee[1], knee[2]))

    m = MeshBuilder(FUR)
    m.add(_torso())
    neck = shapes.beam((0.0, 0.66, 0.28), (0.0, 0.91, 0.52), across=0.28, across_end=0.23, colour=FUR, n=4)
    neck.paint_facing("y", DARK, min_dot=0.5)
    neck.paint_facing("-y", PALE, min_dot=0.4)
    m.add(neck.assign("neck"))
    m.add(_head())
    for name, (hip, knee, foot) in LEGS.items():
        thick = 0.15 if name == "hind" else 0.125
        upper = shapes.beam((hip[0], hip[1] + 0.03, hip[2]), (knee[0], knee[1] - 0.02, knee[2]), across=thick, across_end=0.095, colour=FUR, n=4)
        lower = MeshBuilder(PALE)
        lower.add(shapes.beam((knee[0], knee[1] + 0.02, knee[2]), (foot[0], 0.05, foot[2]), across=0.09, across_end=0.075, colour=PALE, n=4))
        lower.add(shapes.box(0.105, 0.07, 0.15, PALE, anchor="bottom", taper=0.85).translate(foot[0], 0.0, foot[2] + 0.025))
        upper.assign(f"{name}_upper_l")
        lower.assign(f"{name}_lower_l")
        m.add(upper, upper.mirrored(), lower, lower.mirrored())
    m.add(shapes.beam(TAIL, TAIL_TIP, across=0.11, across_end=0.16, colour=FUR, n=4).assign("tail"))
    tip = shapes.beam((0.0, 0.56, -0.62), (0.0, 0.34, -0.74), across=0.155, across_end=0.05, colour=DARK, n=4)
    m.add(tip.assign("tail_tip"))

    arrays = m.build_arrays(rig.joint_index())

    def pose_of(v):
        """A pose from named degrees, dropped so that its lowest point is on the ground."""
        g = v.get
        p = rig.pose()
        p.rot("root", z=g("roll", 0.0))
        p.move(g("x", 0.0), 0.0, g("z", 0.0))
        p.rot("body", x=g("body", 0.0), z=g("body_z", 0.0))
        p.rot("neck", x=g("neck", 0.0), y=g("neck_y", 0.0))
        p.rot("head", x=g("head", 0.0), y=g("head_y", 0.0))
        p.rot("tail", x=g("tail", 0.0), z=g("tail_z", 0.0))
        p.rot("tail_tip", x=g("tail", 0.0) * 0.5, z=g("tail_z", 0.0))
        for leg in ("fore", "hind"):
            for side in ("l", "r"):
                both = f"{leg}_{side}"
                p.rot(f"{leg}_upper_{side}", x=g(leg, 0.0) + g(both, 0.0))
                p.rot(f"{leg}_lower_{side}", x=g(f"{leg}_k", 0.0) + g(f"{both}_k", 0.0))
        low = min(q[1] for q in skinned_points(rig, arrays, p))
        ox, oy, oz = p.root_offset
        return p.move(ox, oy - low, oz)

    def idle(_t, ph):
        a = ph * math.tau
        sniff = _smooth((ph - 0.45) / 0.1) * (1.0 - _smooth((ph - 0.75) / 0.12))
        return pose_of(
            {
                "neck": 1.5 * math.sin(2.0 * a) + 22.0 * sniff,
                "head": 8.0 * sniff + 2.0 * sniff * math.sin(12.0 * a),
                "head_y": 14.0 * math.sin(a) * (1.0 - sniff),
                "tail_z": 7.0 * math.sin(2.0 * a),
            }
        )

    TROT_SECONDS, STRIDE = 0.5, 1.0

    def trot(_t, ph):
        v = {"neck": 14.0 + 3.0 * math.sin(2.0 * ph * math.tau), "head": -8.0, "tail": 18.0, "tail_z": 6.0 * math.sin(ph * math.tau)}
        # diagonal pairs move together
        for leg, off in {"fore_l": 0.0, "hind_r": 0.0, "fore_r": 0.5, "hind_l": 0.5}.items():
            a = (ph + off) * math.tau
            swing = max(math.cos(a), 0.0)  # the leg is coming forward: fold it
            v[leg] = -27.0 * math.sin(a) + (-8.0 if leg.startswith("fore") else 0.0) * swing
            v[f"{leg}_k"] = (48.0 if leg.startswith("fore") else 34.0) * swing
        return pose_of(v)

    bite_keys = _keyed(
        [
            (0.00, {}, "smooth"),
            (0.18, {"z": -0.12, "body": -3.0, "neck": 20.0, "head": -14.0, "fore": -22.0, "hind": 20.0, "hind_k": -22.0, "tail": 25.0}, "smooth"),
            (0.32, {"z": 0.22, "body": -7.0, "neck": 6.0, "head": 16.0, "fore": -34.0, "fore_k": 14.0, "hind": 26.0, "tail": 40.0}, "in"),
            (0.44, {"z": 0.14, "body": -2.0, "neck": 18.0, "head": 4.0, "head_y": 14.0, "fore": -12.0, "hind": 12.0, "tail": 25.0}, "out"),
            (0.70, {}, "smooth"),
        ]
    )
    hurt_keys = _keyed(
        [
            (0.00, {}, "smooth"),
            (0.08, {"z": -0.08, "body_z": 6.0, "neck": -18.0, "neck_y": 14.0, "head_y": 16.0, "fore": 8.0, "hind": -6.0, "tail": -14.0}, "out"),
            (0.30, {}, "smooth"),
        ]
    )

    def die(t, _ph):
        w = _smooth(t / 0.6)
        sag = math.sin(math.pi * min(t / 0.5, 1.0))
        return pose_of(
            {
                "roll": 88.0 * w,
                "x": -0.10 * w,
                "neck": 12.0 * w - 14.0 * sag,
                "head": 10.0 * w,
                "fore": -20.0 * w,
                "fore_k": 34.0 * w,
                "hind": 16.0 * w,
                "hind_k": -26.0 * w,
                "tail": 20.0 * w,
            }
        )

    clips = [
        Clip.from_function("Idle", 3.0, idle, loop=True, notes="looks about, sniffs the ground"),
        Clip.from_function("Walk", TROT_SECONDS, trot, loop=True, stride=STRIDE, notes="a trot; at speed 1 it matches 2.0 units per second"),
        Clip.from_function("Attack", 0.7, lambda t, _: pose_of(bite_keys(t)), loop=False, notes="crouches, lunges and bites", events={"hit": 0.32}),
        Clip.from_function("Hurt", 0.3, lambda t, _: pose_of(hurt_keys(t)), loop=False, notes="flinch"),
        Clip.from_function("Die", 1.2, die, loop=False, notes="falls onto its side and lies still from 0.6 s; hold the last frame"),
    ]
    return Model(m, rig, clips, notes="grey wolf; lunges to about z = +1.1 when it bites")

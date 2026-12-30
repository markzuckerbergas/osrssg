"""Rig (joints, skin), Pose and Clip.

How posing works here
- Every joint's REST orientation is the model's own axes (identity) unless you
  say otherwise. So a joint's local frame at rest is simply: X = the model's
  left, Y = up, Z = forward. That makes clips easy to write and to mirror:

      pose.rot("upper_arm_l", x=-40)     # swing the left arm FORWARD
      pose.rot("head", y=20)             # look to the model's LEFT
      pose.rot("spine", z=5)             # lean to the model's RIGHT

  Sign guide (right-hand rule, model faces +Z, its left is +X):
      x > 0  tips the top of a part FORWARD: a head nods down, the spine bows.
             A limb that hangs down swings BACK. x < 0 swings it FORWARD.
      y > 0  turns the part to the model's LEFT.
      z > 0  leans an upright part to the model's RIGHT. A hanging LEFT arm
             lifts outward, away from the body, with z > 0; the RIGHT arm
             lifts outward with z < 0 (which is what Pose.mirrored() produces).
- A pose rotation is applied in the joint's own frame, after its rest rotation
  (node.rotation = rest_local * pose_rotation). Children follow their parent.
- Only the ROOT joint is translated by clips (bobbing, crouching, falling).
  Its offset is relative to the rest position; keep X and Z near 0: the game
  moves the unit, the clip must not.
- A Clip always keys every joint, so switching clips never leaves a stale bone.
"""

import math

from .mesh import swap_side
from .vec import (
    Q_ID,
    m_inverse,
    m_mul,
    m_point,
    m_trs,
    q_axis,
    q_conj,
    q_dot,
    q_euler,
    q_mirror_x,
    q_mul,
    q_neg,
    q_norm,
    q_rot,
    q_slerp,
    v_add,
    v_lerp,
    v_sub,
)

MAX_JOINTS = 24


class RigError(Exception):
    pass


class Joint:
    __slots__ = ("name", "parent", "position", "rotation")

    def __init__(self, name, parent, position, rotation):
        self.name = name
        self.parent = parent  # name or None
        self.position = tuple(float(c) for c in position)  # model space, rest pose
        self.rotation = q_norm(rotation)  # model-space rest orientation


class Attach:
    __slots__ = ("name", "joint", "position", "rotation", "notes")

    def __init__(self, name, joint, position, rotation, notes):
        self.name = name
        self.joint = joint
        self.position = tuple(float(c) for c in position)  # model space, rest pose
        self.rotation = q_norm(rotation)  # model-space orientation at rest
        self.notes = notes


class Rig:
    """A joint hierarchy. Add the root first, then children after their parents."""

    def __init__(self):
        self.joints = []
        self.attachments = []
        self._index = {}

    def joint(self, name, parent=None, at=(0.0, 0.0, 0.0), rotation=Q_ID):
        """Adds a joint whose pivot is at model-space point `at` in the rest
        pose. Returns the name. The first joint is the root and has no parent."""
        if name in self._index:
            raise RigError(f"joint {name!r} defined twice")
        if not self.joints:
            if parent is not None:
                raise RigError("the first joint is the root and has no parent")
        else:
            if parent is None:
                raise RigError(f"joint {name!r}: only the first joint may be the root; give a parent")
            if parent not in self._index:
                raise RigError(f"joint {name!r}: parent {parent!r} is not defined yet")
        if len(self.joints) >= MAX_JOINTS:
            raise RigError(f"more than {MAX_JOINTS} joints")
        self._index[name] = len(self.joints)
        self.joints.append(Joint(name, parent, at, rotation))
        return name

    def attach(self, name, joint, at, rotation=Q_ID, notes=""):
        """Adds an attachment point: an empty node parented to `joint`, at
        model-space point `at` in the rest pose, that follows the animation.
        The game parents held items to it. Convention for hands: +Y runs along
        the held shaft towards the tool's head, +Z is the direction the tool
        strikes in (see STYLE.md)."""
        if joint not in self._index:
            raise RigError(f"attach {name!r}: joint {joint!r} is not defined")
        if any(a.name == name for a in self.attachments) or name in self._index:
            raise RigError(f"attach name {name!r} is already used")
        self.attachments.append(Attach(name, joint, at, rotation, notes))
        return name

    # ------------------------------------------------------------ queries

    @property
    def names(self):
        return [j.name for j in self.joints]

    @property
    def root(self):
        return self.joints[0].name

    def index(self, name):
        if name not in self._index:
            raise RigError(f"no joint named {name!r}; the rig has {', '.join(self.names)}")
        return self._index[name]

    def joint_index(self):
        return dict(self._index)

    def get(self, name):
        return self.joints[self.index(name)]

    def children(self, name):
        return [j.name for j in self.joints if j.parent == name]

    def rest_world(self, name):
        j = self.get(name)
        return m_trs(j.position, j.rotation)

    def rest_local(self, name):
        """(translation, rotation) of the joint relative to its parent, rest pose."""
        j = self.get(name)
        if j.parent is None:
            return j.position, j.rotation
        p = self.get(j.parent)
        inv = q_conj(p.rotation)
        return q_rot(inv, v_sub(j.position, p.position)), q_norm(q_mul(inv, j.rotation))

    def attach_local(self, attach):
        p = self.get(attach.joint)
        inv = q_conj(p.rotation)
        return q_rot(inv, v_sub(attach.position, p.position)), q_norm(q_mul(inv, attach.rotation))

    def inverse_bind_matrices(self):
        return [m_inverse(self.rest_world(j.name)) for j in self.joints]

    def world_matrices(self, pose=None):
        """Model-space matrix of every joint for a pose (rest when None)."""
        out = []
        for j in self.joints:
            t, r = self.rest_local(j.name)
            if pose is not None:
                r = q_norm(q_mul(r, pose.get(j.name)))
                if j.parent is None:
                    t = v_add(t, pose.root_offset)
            local = m_trs(t, r)
            out.append(local if j.parent is None else m_mul(out[self._index[j.parent]], local))
        return out

    def skin_matrices(self, pose=None):
        """world * inverse_bind for every joint: maps a rest-pose vertex to its posed place."""
        ibm = self.inverse_bind_matrices()
        return [m_mul(w, b) for w, b in zip(self.world_matrices(pose), ibm)]

    def attach_world(self, name, pose=None):
        """Model-space matrix of an attachment point for a pose."""
        a = next((x for x in self.attachments if x.name == name), None)
        if a is None:
            raise RigError(f"no attachment named {name!r}")
        t, r = self.attach_local(a)
        return m_mul(self.world_matrices(pose)[self.index(a.joint)], m_trs(t, r))

    def pose(self):
        return Pose(self)

    def is_symmetric_rest(self):
        return all(abs(abs(q_dot(j.rotation, Q_ID)) - 1.0) < 1e-9 for j in self.joints)


class Pose:
    """Rotations for (some of) the joints plus the root's offset. Joints you do
    not mention stay at rest."""

    def __init__(self, rig):
        self.rig = rig
        self.rotations = {}
        self.root_offset = (0.0, 0.0, 0.0)

    def copy(self):
        p = Pose(self.rig)
        p.rotations = dict(self.rotations)
        p.root_offset = self.root_offset
        return p

    def get(self, joint):
        return self.rotations.get(joint, Q_ID)

    def set(self, joint, q):
        """Sets a joint's rotation (a quaternion x, y, z, w) outright."""
        self.rig.index(joint)
        self.rotations[joint] = q_norm(q)
        return self

    def rot(self, joint, x=0.0, y=0.0, z=0.0, order="yxz"):
        """Sets a joint's rotation from euler angles in DEGREES, in the joint's
        own frame (X left, Y up, Z forward at rest). Default order: turn (y),
        then pitch (x), then roll (z)."""
        return self.set(joint, q_euler(x, y, z, order))

    def axis(self, joint, axis, degrees):
        """Sets a joint's rotation to `degrees` about `axis` ('x', 'y', 'z' or a vector)."""
        return self.set(joint, q_axis(axis, degrees))

    def add(self, joint, x=0.0, y=0.0, z=0.0, order="yxz"):
        """Rotates a joint further, on top of what it already has (in its own, already rotated frame)."""
        return self.set(joint, q_mul(self.get(joint), q_euler(x, y, z, order)))

    def move(self, x=0.0, y=0.0, z=0.0):
        """Offsets the root joint from its rest position (y < 0 crouches)."""
        self.root_offset = (float(x), float(y), float(z))
        return self

    def mirrored(self):
        """The left/right mirror image of this pose: sides swap ('hand_l' <->
        'hand_r') and every rotation is reflected. Needs a rig whose rest
        rotations are all identity (the default)."""
        if not self.rig.is_symmetric_rest():
            raise RigError("Pose.mirrored() needs identity rest rotations on every joint")
        p = Pose(self.rig)
        for name, q in self.rotations.items():
            other = swap_side(name)
            self.rig.index(other)
            p.rotations[other] = q_mirror_x(q)
        p.root_offset = (-self.root_offset[0], self.root_offset[1], self.root_offset[2])
        return p

    def blend(self, other, t):
        """This pose (t = 0) blended towards another (t = 1)."""
        p = Pose(self.rig)
        for name in set(self.rotations) | set(other.rotations):
            p.rotations[name] = q_slerp(self.get(name), other.get(name), t)
        p.root_offset = v_lerp(self.root_offset, other.root_offset, t)
        return p


# ------------------------------------------------------------------ easing


def ease_linear(t):
    return t


def ease_smooth(t):
    """Slow in, slow out (smoothstep)."""
    return t * t * (3.0 - 2.0 * t)


def ease_in(t):
    """Starts slow, ends fast: anticipation, falling."""
    return t * t


def ease_out(t):
    """Starts fast, ends slow: impacts, settling."""
    return 1.0 - (1.0 - t) * (1.0 - t)


def ease_hold(t):
    """Keeps the previous key until the next one (a snap)."""
    return 0.0 if t < 1.0 else 1.0


def ease_overshoot(t):
    """Goes about 10% past the target and comes back: snappy hits."""
    s = 1.70158
    u = t - 1.0
    return u * u * ((s + 1.0) * u + s) + 1.0


EASINGS = {
    "linear": ease_linear,
    "smooth": ease_smooth,
    "in": ease_in,
    "out": ease_out,
    "hold": ease_hold,
    "overshoot": ease_overshoot,
}


class Clip:
    """A named animation: keyframed poses, or a function of time.

        walk = Clip("Walk", seconds=0.8, loop=True, notes="in place")
        walk.key(0.0, contact_l)
        walk.key(0.2, passing_l)
        walk.key(0.4, contact_l.mirrored())
        walk.key(0.6, passing_l.mirrored())
        # loop=True closes the cycle: the last frame equals the first

    or, for anything periodic, a function:

        def idle(t, phase):            # phase runs 0..1 over the clip
            p = rig.pose()
            p.rot("spine", x=1.5 * math.sin(phase * math.tau))
            return p
        Clip.from_function("Idle", 3.0, idle, loop=True)

    Baking samples the clip at `fps` (default 20) with linear interpolation
    between samples; easing between your keys is baked into the samples.
    """

    def __init__(self, name, seconds, loop=True, fps=20, notes="", events=None, stride=None):
        if seconds <= 0.0:
            raise RigError(f"clip {name!r}: seconds must be positive")
        self.name = name
        self.seconds = float(seconds)
        self.loop = bool(loop)
        self.fps = fps
        self.notes = notes
        self.events = dict(events or {})  # {"hit": 0.35}: moments the game may react to
        self.stride = stride  # walks: ground distance covered per cycle
        self.keys = []  # (time, pose, easing name)
        self.function = None

    @classmethod
    def from_function(cls, name, seconds, fn, loop=True, fps=20, notes="", events=None, stride=None):
        """fn(t, phase) -> Pose, with t in seconds and phase = t / seconds."""
        clip = cls(name, seconds, loop, fps, notes, events, stride)
        clip.function = fn
        return clip

    def key(self, time, pose, ease="smooth"):
        """Adds a key. `ease` shapes the move INTO this key from the one before:
        linear, smooth, in, out, hold, overshoot."""
        if ease not in EASINGS:
            raise RigError(f"unknown easing {ease!r}; use one of {', '.join(EASINGS)}")
        if not (0.0 <= time <= self.seconds + 1e-9):
            raise RigError(f"clip {self.name!r}: key at {time} s is outside 0..{self.seconds}")
        self.keys.append((float(time), pose.copy(), ease))
        self.keys.sort(key=lambda k: k[0])
        return self

    def event(self, name, time):
        self.events[name] = float(time)
        return self

    def _closed_keys(self):
        keys = list(self.keys)
        if not keys:
            raise RigError(f"clip {self.name!r} has no keys")
        if keys[0][0] > 1e-9:
            keys.insert(0, (0.0, keys[0][1], "smooth"))
        if self.loop:
            if keys[-1][0] < self.seconds - 1e-9:
                keys.append((self.seconds, keys[0][1], "smooth"))
        elif keys[-1][0] < self.seconds - 1e-9:
            keys.append((self.seconds, keys[-1][1], "hold"))
        return keys

    def sample(self, t):
        """The pose at time t (seconds)."""
        if self.function is not None:
            if self.loop:
                t = t % self.seconds
            else:
                t = min(max(t, 0.0), self.seconds)
            return self.function(t, t / self.seconds)
        keys = self._closed_keys()
        t = min(max(t, 0.0), self.seconds)
        for i in range(len(keys) - 1):
            t0, p0, _ = keys[i]
            t1, p1, ease = keys[i + 1]
            if t <= t1 + 1e-12:
                span = t1 - t0
                u = 1.0 if span < 1e-12 else (t - t0) / span
                return p0.blend(p1, EASINGS[ease](min(max(u, 0.0), 1.0)))
        return keys[-1][1].copy()

    def sample_times(self):
        n = max(int(round(self.seconds * self.fps)), 1)
        return [self.seconds * i / n for i in range(n + 1)]

    def bake(self, rig):
        """-> (times, {joint: [quat per time]}, [root translation per time]).

        Rotations are the values written to the file (rest_local * pose). Each
        joint's track is kept on one side of the quaternion sphere so
        interpolation takes the short way, and a looping clip's last sample is
        made identical to its first."""
        times = self.sample_times()
        poses = [self.sample(t) for t in times]
        tracks = {}
        for j in rig.joints:
            _, rest_r = rig.rest_local(j.name)
            track = []
            for p in poses:
                q = q_norm(q_mul(rest_r, p.get(j.name)))
                if track and q_dot(track[-1], q) < 0.0:
                    q = q_neg(q)
                track.append(q)
            if self.loop:
                if q_dot(track[0], track[-1]) < 0.0:
                    raise RigError(f"clip {self.name!r}: joint {j.name!r} turns a full circle over the loop; a looping clip cannot do that")
                track[-1] = track[0]
            tracks[j.name] = track
        rest_t, _ = rig.rest_local(rig.root)
        root = [v_add(rest_t, p.root_offset) for p in poses]
        if self.loop:
            root[-1] = root[0]
        return times, tracks, root

    def contract(self):
        c = {"name": self.name, "seconds": round(self.seconds, 6), "loop": self.loop, "notes": self.notes}
        if self.events:
            c["events"] = {k: round(v, 6) for k, v in sorted(self.events.items())}
        if self.stride is not None:
            c["stride"] = round(self.stride, 6)
        return c


def skinned_points(rig, arrays, pose=None):
    """Positions of the mesh vertices for a pose: what the GPU will draw."""
    mats = rig.skin_matrices(pose)
    out = []
    for p, js, ws in zip(arrays["positions"], arrays["joints"], arrays["weights"]):
        x = y = z = 0.0
        for j, w in zip(js, ws):
            if w:
                q = m_point(mats[j], p)
                x += q[0] * w / 255.0
                y += q[1] * w / 255.0
                z += q[2] * w / 255.0
        out.append((x, y, z))
    return out


_ = math  # kept for model authors who `from modelgen.rig import *`

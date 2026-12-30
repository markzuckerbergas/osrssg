"""Helpers shared by the item models (tools, weapons, resources, food).

Hand-held items are authored ONCE, upright, in the frame a hand holds them in:

    origin at the butt, the shaft along +Y towards the working end,
    +Z the direction it strikes in (axe edge, pick point, sword edge),
    so the flat sides face +X and -X.

From that one mesh two models are made:

    ground(...)  <name>.glb       lying on the ground, origin at the centre of
                                  its base, with attach.grip telling where the
                                  hand frame went and held_scale saying how big
                                  it is drawn in a hand.
    held(...)    <name>_held.glb  the upright mesh moved so the ORIGIN IS THE
                                  GRIP, already scaled by held_scale. Parent it
                                  to a character's hand node with an identity
                                  transform.

Items lie turned about the vertical (GROUND_YAW unless the model asks for its
own), so they do not line up with the tile grid and show their best side to the
game camera: the hatchet 25 degrees, the sword 35 (it is longer, and must stay
inside 0.8), the pickaxe 115 (its head across the screen, both points showing).
The yaw is baked into the ground file and into attach.grip; spawn with identity.

Contract keys of a held file: "held": true, "ground_model", "baked_scale" (the
ground model's held_scale, already applied), "length" (butt to tip along +Y;
"height" is only the part ABOVE the grip, because the origin is the grip).
"""

from modelgen import palette, MeshBuilder, Model
from modelgen.vec import q_axis, q_mul, q_rot, v_centroid, v_sub

#: How far an item is turned on the ground, degrees about +Y. Positive turns
#: the item's +X end towards -Z, which is towards screen-right for the game
#: camera at (5, 5, 5).
GROUND_YAW = 25.0

#: The icon camera's yaw for an item whose long axis ran along +X before the
#: ground yaw: the working end ends up top-right, the handle bottom-left.
ICON_YAW = -45.0


def loft(sections, colour=None, colours=None, cap_start=True, cap_end=True, cap_colour=None):
    """Skins a row of cross-sections.

    sections: rings of 3D points, the same number in each and listed in the
              same order (each ring convex). A ring whose points all coincide
              closes the shape in a point.
    colours:  one colour per segment (len(sections) - 1); `colour` otherwise.
    """
    m = MeshBuilder() if colour is None else MeshBuilder(colour)
    n = len(sections[0])
    for s in range(len(sections) - 1):
        a, b = sections[s], sections[s + 1]
        inside = v_centroid(list(a) + list(b))
        col = None if colours is None else colours[s]
        for i in range(n):
            j = (i + 1) % n
            pts = [a[i], a[j], b[j], b[i]]
            # a quad with a collapsed side is a triangle; one with two is nothing
            unique = []
            for p in pts:
                if all(max(abs(p[k] - q[k]) for k in range(3)) > 1e-7 for q in unique):
                    unique.append(p)
            if len(unique) >= 3:
                m.face(unique, col, interior=inside)
    for ring, other, wanted in ((sections[0], sections[1], cap_start), (sections[-1], sections[-2], cap_end)):
        spread = max(max(abs(p[k] - ring[0][k]) for k in range(3)) for p in ring)
        if wanted and spread > 1e-7:
            m.face(ring, cap_colour, outward=v_sub(v_centroid(ring), v_centroid(other)))
    return m


def rect_ring(z, yc, height, thick):
    """A rectangle in the XY plane at depth z: `thick` along X, `height` along Y, centred on (0, yc)."""
    hx, hy = thick * 0.5, height * 0.5
    return [(hx, yc - hy, z), (hx, yc + hy, z), (-hx, yc + hy, z), (-hx, yc - hy, z)]


def diamond_ring(y, half_width, half_thick):
    """A diamond in the XZ plane at height y: the sharp corners at +Z and -Z."""
    return [(half_thick, y, 0.0), (0.0, y, half_width), (-half_thick, y, 0.0), (0.0, y, -half_width)]


def lay(mesh, yaw=GROUND_YAW, roll=-90.0):
    """Lays an upright mesh on the ground (+Y goes to +X, +Z stays +Z), turns
    it `yaw` about the vertical and centres it on the origin, resting on y = 0.

    -> (mesh, q, offset): a point p of the upright mesh is now at q * p + offset.
    """
    q = q_mul(q_axis("y", yaw), q_axis("z", roll))
    m = mesh.copy().rotate_q(q)
    lo, hi = m.bounds()
    offset = (-(lo[0] + hi[0]) * 0.5, -lo[1], -(lo[2] + hi[2]) * 0.5)
    m.translate(offset)
    return m, q, offset


def ground(upright, grip_y, held_scale, notes, strikes, icon_pitch=58.0, yaw=GROUND_YAW):
    """The ground model of a hand-held item."""
    m, q, offset = lay(upright, yaw)
    g = q_rot(q, (0.0, grip_y, 0.0))
    return Model(
        m,
        attach={
            "grip": {
                "translation": (g[0] + offset[0], g[1] + offset[1], g[2] + offset[2]),
                "rotation": q,
                "notes": "where the hand closes; +Y runs along the shaft to the working end, +Z is " + strikes,
            }
        },
        icon_view=(ICON_YAW + yaw, icon_pitch),
        held_scale=held_scale,
        notes=notes,
    )


def held(upright, grip_y, held_scale, notes, strikes, ground_name):
    """The in-hand model: origin at the grip, +Y along the shaft, +Z strikes, at its in-hand size."""
    m = upright.copy().translate(0.0, -grip_y, 0.0).scale(held_scale)
    lo, hi = m.bounds()
    return Model(
        m,
        attach={
            "grip": {
                "translation": (0.0, 0.0, 0.0),
                "rotation": (0.0, 0.0, 0.0, 1.0),
                "notes": "the origin IS the grip; +Y runs along the shaft to the working end, +Z is " + strikes,
            }
        },
        notes=notes,
        extra={"held": True, "ground_model": ground_name, "baked_scale": float(held_scale), "length": round(hi[1] - lo[1], 4)},
    )


def resting(mesh, notes, icon_view, yaw=GROUND_YAW):
    """A plain item: turned on the ground, centred, resting on y = 0."""
    m = mesh.copy().rotate_y(yaw)
    lo, hi = m.bounds()
    m.translate(-(lo[0] + hi[0]) * 0.5, -lo[1], -(lo[2] + hi[2]) * 0.5)
    return Model(m, icon_view=(icon_view[0] + yaw, icon_view[1]), notes=notes)


#: The same tool in another metal: old colour -> new colour.
BRONZE = {"iron_dark": "bronze_dark", "iron": "bronze_dark", "iron_light": "bronze", "steel_edge": "bronze_light"}
IRON = {"bronze_dark": "iron", "bronze": "iron_light", "bronze_light": "steel_edge"}


def recast(m, metal):
    """Swaps the metal's colours of a mesh and leaves wood and leather alone."""
    table = {palette.srgb(old): palette.srgb(new) for old, new in metal.items()}
    for f in m.faces:
        f.colour = table.get(palette.srgb(f.colour), f.colour)
    return m

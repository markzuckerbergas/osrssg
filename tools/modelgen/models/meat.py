"""Meat on the bone, three ways: raw_meat, cooked_meat, burnt_meat.

One shape (a fat joint with a bone sticking out of the narrow end, ending in
two knuckles) so the three are plainly the same thing in three states:

    raw_meat     light red, with a broad band of pale fat at the bone end and a white bone
    cooked_meat  dark roast brown with darker sear bands, a cream bone
    burnt_meat   charred black with one glowing ember crack, shrunken and ragged, a grey bone

The three differ in VALUE as well as hue (light, mid-dark, near-black), so
they stay apart at game size and for colour-blind players.
"""

from modelgen import MeshBuilder, palette, register, shapes

from . import _itemkit as kit

# The joint, standing on its fat end: (radius, height).
JOINT = [(0.0, 0.0), (0.135, 0.035), (0.205, 0.15), (0.195, 0.27), (0.125, 0.38), (0.070, 0.445)]
# The burnt one has a narrow glowing crack round its middle (one more band),
# sunk a little so the ragged jitter cannot lift it out of the outline.
JOINT_CRACKED = JOINT[:3] + [(0.184, 0.198), (0.182, 0.226)] + JOINT[3:]
BONE_END = 0.66

SEAR = palette.shade("meat_cooked", 0.60)
ROAST = palette.mix("meat_cooked", "fire", 0.12)
GOLD = palette.mix("meat_cooked", "bronze_light", 0.40)
RAW_LIGHT = palette.shade("meat_raw", 1.14)

STATES = {
    # joint: colours of the bands from the fat end to the bone end
    # top:   the colour of each band's upward face once it lies down (None = the band's own)
    # The three are kept apart in VALUE: raw is the lightest (a broad pale fat
    # band), cooked a dark roast brown, burnt black with one ember crack.
    "raw": {
        "joint": [palette.shade("meat_raw", 0.90), "meat_raw", RAW_LIGHT, "meat_fat", "meat_fat"],
        "top": [None, RAW_LIGHT, palette.shade("meat_raw", 1.22), None, "white"],
        "bone": "bone",
        "knuckle": "white",
    },
    "cooked": {
        "joint": [SEAR, "meat_cooked", SEAR, "meat_cooked", GOLD],
        "top": [None, ROAST, None, ROAST, None],
        "bone": "hide_cream",
        "knuckle": "hide_cream",
    },
    "burnt": {
        "profile": JOINT_CRACKED,
        "joint": ["black", "coal", "black", "ember", "black", "coal", "black"],
        "top": [None, None, None, None, None, None, None],
        "bone": palette.mix("ash", "stone_dark", 0.35),
        "knuckle": "stone_dark",
    },
}


def joint(state):
    """The meat standing on its fat end, bone pointing up (+Y)."""
    c = STATES[state]
    profile = c.get("profile", JOINT)
    m = MeshBuilder()
    # flats face +X and -X: they become the top and the underside when it lies down
    body = shapes.lathe(profile, n=6, colours=c["joint"], squash=(0.84, 1.0))
    for f in body.faces:
        band = max(i for i in range(len(profile) - 1) if f.centroid()[1] >= profile[i][1])
        n = f.normal()
        if c["joint"][band] == "ember":
            # the crack glows on the upper half only (three facets); underneath it is dead soot
            f.vary = 0.0
            if n is None or n[0] > 0.1:
                f.colour = palette.srgb("soot")
        if c["top"][band] is not None and n is not None and n[0] < -0.9:
            f.colour = palette.srgb(c["top"][band])
    m.add(body)
    # the bone is capped: its end shows between the two knuckles from behind and below
    bone = shapes.prism(5, BONE_END - profile[-1][1] + 0.03, radius=0.045, colour=c["bone"], cap_bottom=False, cap_top=True)
    m.add(bone.translate(0.0, profile[-1][1] - 0.03, 0.0).set_vary(0.03))
    for side, seed in ((1.0, 3), (-1.0, 9)):
        k = shapes.blob(0.068, c["knuckle"], seed=seed, lumpiness=0.12)
        m.add(k.translate(0.0, BONE_END + 0.015, side * 0.052).set_vary(0.03))
    return m


def lying(state):
    """Laid on its side: the bone points along +X."""
    m = joint(state)
    if state == "burnt":
        # shrivelled: smaller and ragged
        m.scale(0.9, 0.93, 0.9).jitter(0.018, seed=17)
    m.rotate_z(-90)
    m.snap_to_ground().translate(0.0, -0.015, 0.0).flatten_below(0.0)
    return m


def _model(state, notes):
    return kit.resting(lying(state), notes, icon_view=(-52.0, 44.0), yaw=30.0)


@register("raw_meat", kind="item")
def raw_meat():
    return _model("raw", "raw meat on the bone, from a cow; cook it on a fire")


@register("cooked_meat", kind="item")
def cooked_meat():
    return _model("cooked", "cooked meat on the bone; food")


@register("burnt_meat", kind="item")
def burnt_meat():
    return _model("burnt", "burnt meat: charred, shrunken, useless")

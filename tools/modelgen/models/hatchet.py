"""A hatchet: the tool a character needs to chop a tree.

Authored upright, in the frame a hand holds it in (shaft along +Y, the cutting
edge towards +Z), then turned into two models by _itemkit:

    hatchet       lying on its side on the ground
    hatchet_held  origin at the grip, for a character's hand node

It is told apart from the pickaxe by its outline (ONE broad wedge on one side
of the shaft, against the pickaxe's thin crescent across it) and by its colours
(a big pale steel bit with a bright edge, and a dark leather grip).
"""

from modelgen import MeshBuilder, register, shapes

from . import _itemkit as kit

LENGTH = 0.72  # butt to the top of the shaft
HEAD_Y = 0.575  # where the head sits on the shaft
EYE = 0.085  # half the height of the head where the shaft goes through
GRIP_Y = 0.17  # where a hand closes around it
SPLIT = 0.20  # where the dark body of the head ends and the pale bit begins
HONE = 0.262  # where the bit turns into the bright ground edge
EDGE = 0.325  # from here on the head has no thickness: the cutting edge
THICK = 0.11  # the head at the eye
HELD_SCALE = 0.97  # 0.70 long in a hand, the head almost its ground size

STRIKES = "the cutting edge"


def upright():
    """The hatchet standing on its butt: shaft along +Y, edge towards +Z."""
    m = MeshBuilder()

    # Handle: an oval six-sided shaft with a swollen butt and a dark grip wrap.
    # It stops under the head and starts again above it, so nothing is buried.
    m.add(
        shapes.lathe(
            [(0.050, 0.0), (0.061, 0.035), (0.049, 0.085), (0.049, 0.30), (0.044, 0.33), (0.044, HEAD_Y - EYE)],
            n=6,
            colours=["wood_dark", "leather_dark", "leather_dark", "wood", "wood_light"],
            squash=(0.9, 1.1),
            cap_top=False,
        )
    )
    m.add(
        shapes.lathe(
            [(0.044, HEAD_Y + EYE), (0.040, LENGTH)],
            n=6,
            colour="wood_light",
            squash=(0.9, 1.1),
            cap_bottom=False,
        )
    )

    # Head, drawn from the side: u runs from the poll (back) to the edge, v
    # along the shaft. Thick at the eye, thinning to nothing at the edge; the
    # bit flares into a beard below the eye.
    def thickness(u, _v):
        if u <= 0.05:
            return THICK
        if u >= EDGE:
            return 0.0
        if u <= SPLIT:
            return THICK - (u - 0.05) / (SPLIT - 0.05) * 0.05
        return (THICK - 0.05) * (EDGE - u) / (EDGE - SPLIT)

    body = shapes.extrude(
        [(-0.080, -EYE), (0.050, -EYE), (0.150, -0.215), (SPLIT, -0.235), (SPLIT, 0.140), (0.050, EYE), (-0.080, EYE)],
        THICK,
        "iron",
        depth_at=thickness,
    )
    # The bit in two steps, so it is not one white patch: a pale cheek, then
    # the bright ground edge.
    top = lambda u: 0.140 - (u - SPLIT) / (EDGE - SPLIT) * 0.015  # noqa: E731
    bottom = lambda u: -0.235 + (u - SPLIT) / (EDGE - SPLIT) * 0.030  # noqa: E731
    cheek = shapes.extrude(
        [(SPLIT, -0.235), (HONE, bottom(HONE)), (HONE, top(HONE)), (SPLIT, 0.140)],
        THICK - 0.05,
        "iron_light",
        depth_at=thickness,
    )
    bit = shapes.extrude(
        [(HONE, bottom(HONE)), (EDGE, -0.205), (0.365, -0.040), (EDGE, 0.125), (HONE, top(HONE))],
        THICK - 0.05,
        "steel_edge",
        depth_at=thickness,
    )
    # the pieces meet on the planes u = SPLIT and u = HONE: those faces are never seen
    body.remove_facing("x", at=SPLIT)
    cheek.remove_facing("-x", at=SPLIT).remove_facing("x", at=HONE)
    bit.remove_facing("-x", at=HONE)
    head = MeshBuilder().add(body, cheek, bit)
    head.paint("iron_dark", lambda f: f.centroid()[0] < -0.03)  # the poll
    # extrude draws in XY and thickens along Z; turn it so u -> +Z, v -> +Y, thickness -> X
    head.rotate_y(-90).translate(0.0, HEAD_Y, 0.0)
    m.add(head)
    return m


# The first tool is bronze, the better one iron: same shape, other metal.


@register("hatchet", kind="item")
def build():
    return kit.ground(
        kit.recast(upright(), kit.BRONZE),
        GRIP_Y,
        HELD_SCALE,
        notes="lying on its side; the chop tool. In a hand use hatchet_held.glb, or this file with attach.grip and held_scale.",
        strikes=STRIKES,
        icon_pitch=60.0,
    )


@register("hatchet_held", kind="item")
def build_held():
    return kit.held(
        kit.recast(upright(), kit.BRONZE),
        GRIP_Y,
        HELD_SCALE,
        notes="in-hand hatchet: origin at the grip, shaft along +Y with the head at the top, the cutting edge faces +Z, the flat cheeks face +X and -X",
        strikes=STRIKES,
        ground_name="hatchet",
    )


@register("iron_hatchet", kind="item")
def build_iron():
    return kit.ground(
        upright(),
        GRIP_Y,
        HELD_SCALE,
        notes="lying on its side; the chop tool. In a hand use iron_hatchet_held.glb, or this file with attach.grip and held_scale.",
        strikes=STRIKES,
        icon_pitch=60.0,
    )


@register("iron_hatchet_held", kind="item")
def build_iron_held():
    return kit.held(
        upright(),
        GRIP_Y,
        HELD_SCALE,
        notes="in-hand hatchet: origin at the grip, shaft along +Y with the head at the top, the cutting edge faces +Z, the flat cheeks face +X and -X",
        strikes=STRIKES,
        ground_name="iron_hatchet",
    )

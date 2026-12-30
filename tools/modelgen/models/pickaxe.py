"""A pickaxe: the tool a character needs to mine ore.

Authored upright (shaft along +Y, the head across it along Z, one point
towards +Z and one towards -Z), then turned into two models by _itemkit:

    pickaxe       lying flat on the ground, a T turned so the head faces the game camera
    pickaxe_held  origin at the grip, for a character's hand node

Told apart from the hatchet by its outline: a long, thin, drooping crescent
ACROSS the end of the shaft with a point at each end, dark in the middle and
bright at the points, on a plain pale handle with no leather grip.
"""

from modelgen import MeshBuilder, register, shapes

from . import _itemkit as kit

LENGTH = 0.80  # butt to the top of the shaft
HEAD_Y = 0.665  # where the head sits on the shaft
EYE_LO, EYE_HI = HEAD_Y - 0.07, HEAD_Y + 0.105  # the block the shaft goes through
GRIP_Y = 0.18
HELD_SCALE = 0.92

STRIKES = "the front point of the pick"

#: On the ground the pickaxe is turned further than the other tools, so that
#: from the game camera at (5, 5, 5) the HEAD lies across the screen with both
#: points showing and the handle runs back towards the viewer, foreshortened:
#: a leaning T. At the shared 25 degrees the arms ran towards and away from the
#: camera and it read as "a stick with a grey thing on the end", like the hatchet.
GROUND_YAW = 115.0

# The arm of the head from the eye outwards: (distance from the shaft, centre
# height relative to HEAD_Y, height, thickness). It droops and thins to a point.
ARM = [
    (0.070, 0.030, 0.135, 0.100),
    (0.190, 0.012, 0.115, 0.085),
    (0.300, -0.050, 0.085, 0.062),
    (0.395, -0.150, 0.0, 0.0),
]
ARM_COLOURS = ["iron", "iron_light", "steel_edge"]


def upright():
    m = MeshBuilder()

    # Handle: straight, slightly swollen at both ends, plain wood in two tones.
    m.add(
        shapes.lathe(
            [(0.046, 0.0), (0.058, 0.04), (0.047, 0.10), (0.047, 0.40), (0.052, EYE_LO)],
            n=6,
            colours=["wood_dark", "wood_dark", "wood_light", "wood_light"],
            squash=(0.92, 1.08),
            cap_top=False,
        )
    )
    m.add(
        shapes.lathe(
            [(0.052, EYE_HI), (0.046, LENGTH)],
            n=6,
            colour="wood_light",
            squash=(0.92, 1.08),
            cap_bottom=False,
        )
    )

    # The eye: a dark block the shaft goes through.
    eye = shapes.box(0.125, EYE_HI - EYE_LO, 0.15, "iron_dark").translate(0.0, (EYE_LO + EYE_HI) * 0.5, 0.0)
    eye.remove_facing("z").remove_facing("-z")  # the arms cover these
    m.add(eye)

    # The two arms, mirror images front and back.
    for sign in (1.0, -1.0):
        rings = [kit.rect_ring(sign * z, HEAD_Y + yc, h, t) for z, yc, h, t in ARM]
        rings[0] = kit.rect_ring(sign * 0.075, (EYE_LO + EYE_HI) * 0.5, EYE_HI - EYE_LO, 0.125)  # flush with the eye
        m.add(kit.loft(rings, colours=ARM_COLOURS, cap_start=False))
    return m


# The first tool is bronze, the better one iron: same shape, other metal.


@register("pickaxe", kind="item")
def build():
    return kit.ground(
        kit.recast(upright(), kit.BRONZE),
        GRIP_Y,
        HELD_SCALE,
        notes="lying flat; the mining tool. In a hand use pickaxe_held.glb, or this file with attach.grip and held_scale.",
        strikes=STRIKES,
        icon_pitch=62.0,
        yaw=GROUND_YAW,
    )


@register("pickaxe_held", kind="item")
def build_held():
    return kit.held(
        kit.recast(upright(), kit.BRONZE),
        GRIP_Y,
        HELD_SCALE,
        notes="in-hand pickaxe: origin at the grip, shaft along +Y with the head at the top; the head runs along Z with one point at +Z (the striking one) and one at -Z, both curving down towards the hand",
        strikes=STRIKES,
        ground_name="pickaxe",
    )


@register("iron_pickaxe", kind="item")
def build_iron():
    return kit.ground(
        upright(),
        GRIP_Y,
        HELD_SCALE,
        notes="lying flat; the mining tool. In a hand use iron_pickaxe_held.glb, or this file with attach.grip and held_scale.",
        strikes=STRIKES,
        icon_pitch=62.0,
        yaw=GROUND_YAW,
    )


@register("iron_pickaxe_held", kind="item")
def build_iron_held():
    return kit.held(
        upright(),
        GRIP_Y,
        HELD_SCALE,
        notes="in-hand pickaxe: origin at the grip, shaft along +Y with the head at the top; the head runs along Z with one point at +Z (the striking one) and one at -Z, both curving down towards the hand",
        strikes=STRIKES,
        ground_name="iron_pickaxe",
    )

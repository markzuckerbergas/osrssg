"""A bronze sword: the reward at the end of the smithing loop.

A short leaf-shaped blade (narrow above the guard, swelling, then a point), a
dark cross-guard, a leather grip and a round pommel. Authored upright (tip at
+Y, the two edges towards +Z and -Z, the flats facing +X and -X), then turned
into two models by _itemkit:

    bronze_sword       lying flat on the ground
    bronze_sword_held  origin at the grip, for a character's hand node
"""

from modelgen import MeshBuilder, palette, register, shapes

from . import _itemkit as kit

POMMEL = 0.085  # top of the pommel
GUARD_Y = 0.26  # underside of the cross-guard
BLADE_Y = 0.32  # where the blade starts
TIP_Y = 0.94
GRIP_Y = 0.171  # the middle of the leather grip: 0.172 of grip between pommel and guard
GUARD_HALF = 0.17  # the cross-guard reaches this far to each side of the blade
HELD_SCALE = 1.05  # 0.99 long in a hand; the grip is then 0.18, one fist
GROUND_YAW = 35.0  # a little more than the other tools, to keep the longer sword inside 0.8

STRIKES = "the leading edge of the blade"

# The blade from the guard to the tip: (height, half width, half thickness).
BLADE = [
    (BLADE_Y - 0.02, 0.078, 0.034),
    (0.45, 0.070, 0.034),
    (0.68, 0.124, 0.032),
    (0.835, 0.088, 0.026),
    (TIP_Y, 0.0, 0.0),
]


def upright():
    m = MeshBuilder()

    # Pommel: a squat six-sided bead.
    m.add(shapes.lathe([(0.034, 0.0), (0.062, 0.042), (0.034, POMMEL)], n=6, colours=["bronze_dark", "bronze"], squash=(0.85, 1.0), cap_top=False))

    # Grip: leather, a light band between two dark ones.
    m.add(
        shapes.lathe(
            [(0.036, POMMEL - 0.01), (0.040, 0.137), (0.040, 0.207), (0.036, GUARD_Y + 0.01)],
            n=6,
            colours=["leather_dark", "leather", "leather_dark"],
            squash=(0.85, 1.05),
            cap_bottom=False,
            cap_top=False,
        )
    )

    # Cross-guard: a dark bar whose ends sweep a little towards the blade.
    guard = [
        kit.rect_ring(-GUARD_HALF, GUARD_Y + 0.048, 0.052, 0.066),
        kit.rect_ring(-0.085, GUARD_Y + 0.030, 0.066, 0.092),
        kit.rect_ring(0.085, GUARD_Y + 0.030, 0.066, 0.092),
        kit.rect_ring(GUARD_HALF, GUARD_Y + 0.048, 0.052, 0.066),
    ]
    m.add(kit.loft(guard, colour="bronze_dark"))

    # Blade: a diamond cross-section, so each flat is two facets that meet in a
    # ridge. The facets that look towards +Z are bright, the ones that look
    # towards -Z plain dark bronze: the ridge shows whatever the light does, and
    # lying on pale ground (sand, dirt) the blade carries its own dark edge.
    blade = kit.loft([kit.diamond_ring(y, w, t) for y, w, t in BLADE], colour="bronze_dark", cap_start=False)
    blade.paint_facing("z", "bronze_light", min_dot=0.05)
    m.add(blade)
    return m


@register("bronze_sword", kind="item")
def build():
    return kit.ground(
        upright(),
        GRIP_Y,
        HELD_SCALE,
        notes="lying flat; the weapon made at the anvil. In a hand use bronze_sword_held.glb, or this file with attach.grip and held_scale.",
        strikes=STRIKES,
        icon_pitch=62.0,
        yaw=GROUND_YAW,
    )


@register("bronze_sword_held", kind="item")
def build_held():
    return kit.held(
        upright(),
        GRIP_Y,
        HELD_SCALE,
        notes="in-hand sword: origin at the middle of the grip, blade along +Y with the tip at the top; double-edged, the edges face +Z (the leading edge) and -Z, the flats face +X and -X, the cross-guard runs along Z",
        strikes=STRIKES,
        ground_name="bronze_sword",
    )


@register("iron_sword", kind="item")
def build_iron():
    return kit.ground(
        kit.recast(upright(), kit.IRON),
        GRIP_Y,
        HELD_SCALE,
        notes="lying flat; the weapon made at the anvil. In a hand use iron_sword_held.glb, or this file with attach.grip and held_scale.",
        strikes=STRIKES,
        icon_pitch=62.0,
        yaw=GROUND_YAW,
    )


@register("iron_sword_held", kind="item")
def build_iron_held():
    return kit.held(
        kit.recast(upright(), kit.IRON),
        GRIP_Y,
        HELD_SCALE,
        notes="in-hand sword: origin at the middle of the grip, blade along +Y with the tip at the top; double-edged, the edges face +Z (the leading edge) and -Z, the flats face +X and -X, the cross-guard runs along Z",
        strikes=STRIKES,
        ground_name="iron_sword",
    )

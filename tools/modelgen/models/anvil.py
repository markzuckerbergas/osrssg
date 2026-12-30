"""An anvil on a squared log. One tile.

The anvil is turned 45 degrees on its block (TURN): the horn points to +X -Z,
which is straight to screen-right for the game camera, so the horn-and-heel
profile lies across the screen instead of being foreshortened. The long sides
face the camera (+X +Z) and away from it.

The block's cut top is plain mid wood, a clear step darker than the anvil's
worn face, so the iron face is the lightest thing on the model. There is no
hammer lying on it: the smith brings one.
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

BLOCK_H = 0.40
BODY_D = 0.30  # thickness of the anvil's body
TURN = 45.0  # degrees about Y: horn towards +X -Z (screen-right in the game view)
HAMMER = False  # a hammer left lying on the face; off, the smithing animation shows its own


def anvil_profile():
    """Side view (x along the anvil, y up from its foot)."""
    return [
        (-0.24, 0.00), (0.24, 0.00), (0.24, 0.08), (0.13, 0.15), (0.13, 0.25), (0.22, 0.31),
        (0.50, 0.39), (0.50, 0.43),  # the horn's tip
        (0.20, 0.44), (-0.33, 0.44), (-0.33, 0.31),  # the face and the heel
        (-0.13, 0.25), (-0.13, 0.15), (-0.24, 0.08),
    ]  # fmt: skip


def thickness(x, y):
    if x > 0.21:  # the horn narrows to a blunt point
        return BODY_D - (x - 0.21) / (0.50 - 0.21) * (BODY_D - 0.07)
    if y <= 0.09:
        return BODY_D + 0.10  # the foot spreads
    if y <= 0.26:
        return BODY_D - 0.08  # the waist
    return BODY_D


@register("anvil", kind="object")
def build():
    m = MeshBuilder()

    # The block: a squared log, bark left on the sides. Its cut top is mid wood,
    # not the pale wood_cut: that was the same value as the anvil's face.
    block = shapes.prism(8, BLOCK_H, across=0.66, colour="bark", flat_front=True, cap_bottom=False, cap_colour="wood")
    block.paint("bark_dark", lambda f: abs(f.normal()[1]) < 0.5 and abs(f.normal()[0]) > 0.3 and abs(f.normal()[2]) > 0.3)
    block.set_vary(0.06)
    m.add(block)
    # An iron hoop round it. It has a top (the 2 cm shoulder the camera looks
    # down on); without one the camera sees between hoop and block.
    hoop = shapes.prism(8, 0.07, across=0.70, colour="iron_dark", flat_front=True, cap_bottom=False, cap_top=True)
    m.add(hoop.set_vary(0.03).translate(0.0, 0.24, 0.0))

    # The anvil.
    iron = MeshBuilder()
    anvil = shapes.extrude(anvil_profile(), BODY_D, "iron_dark", depth_at=thickness)
    anvil.paint("iron", lambda f: f.centroid()[1] > 0.27)
    anvil.paint_facing("y", "iron_light", min_dot=0.9)  # the worn working face
    anvil.remove_facing("-y", at=0.0)
    anvil.set_vary(0.04)
    iron.add(anvil.translate(-0.05, BLOCK_H, 0.0))

    if HAMMER:
        # A smith's hammer lying across the face.
        top = BLOCK_H + 0.44
        hammer = MeshBuilder()
        hammer.add(shapes.beam((0.0, 0.035, -0.02), (0.0, 0.035, 0.40), across=0.055, colour="wood_light", n=4))
        hammer.add(shapes.box(0.20, 0.11, 0.11, palette.shade("iron_dark", 0.8), anchor="bottom").translate(0.0, 0.0, -0.03))
        iron.add(hammer.rotate_y(35).translate(-0.20, top, -0.03))
    m.add(iron.rotate_y(TURN))

    m.scale(1.12)  # chunkier: it has to read at 45 pixels per tile
    return Model(
        m,
        notes="smithing anvil on a log block; the anvil is turned 45 degrees so the horn points to +X -Z (screen-right); "
        "working face at y 0.94; work from the +Z or the +X tile; do not rotate it unless the camera changes",
    )

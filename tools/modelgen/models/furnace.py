"""A stone smelting furnace on one tile.

A squat block with sloped shoulders and a short chimney. The arched mouth on
the +Z side glows: three nested arches of ember, fire and yellow core, kept at
their exact colours (no shade variation). The chimney top glows too, so the
furnace reads as lit even when the camera does not see the mouth well.
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

W = 0.90  # width and depth of the body at the ground
BODY_H = 0.62
SHOULDER_H = 0.28
STACK_H = 0.40


def arch(width, height, spring):
    """A five-point arch outline: straight to `spring`, then a blunt point."""
    h = width / 2
    return [(-h, 0.0), (h, 0.0), (h, spring), (h * 0.55, height * 0.92), (0.0, height), (-h * 0.55, height * 0.92), (-h, spring)]


@register("furnace", kind="object")
def build():
    m = MeshBuilder()

    # Body: dark footing course, then the main block.
    foot = shapes.box(W + 0.06, 0.14, W + 0.06, "stone_dark", anchor="bottom", skip=("bottom",))
    m.add(foot.set_vary(0.05))
    body = shapes.box(W, BODY_H, W, "stone", anchor="bottom", taper=0.93, skip=("bottom", "top"))
    body.tint_by_height(0.92, 1.04).set_vary(0.05)
    m.add(body)
    top_w = W * 0.93
    # a belt of lighter stone where the shoulders start
    belt = shapes.box(top_w + 0.08, 0.10, top_w + 0.08, "stone_light", anchor="bottom")
    m.add(belt.shade_group("belt").translate(0.0, BODY_H - 0.03, 0.0))
    # shoulders: slope in towards the chimney, which sits a little to the back
    sh = shapes.box(top_w, SHOULDER_H, top_w, "stone", anchor="bottom", taper=0.58, skip=("bottom", "top"))
    sh.paint_facing("y", palette.shade("stone", 1.08), min_dot=0.3)
    y_sh = BODY_H + 0.07
    m.add(sh.set_vary(0.05).translate(0.0, y_sh, 0.0))
    y_st = y_sh + SHOULDER_H
    stack_w = top_w * 0.58
    stack = shapes.box(stack_w, STACK_H, stack_w, "stone", anchor="bottom", taper=0.86, skip=("bottom", "top"))
    stack.tint_by_height(1.0, 0.86)  # sooty towards the top
    m.add(stack.set_vary(0.05).translate(0.0, y_st, 0.0))
    rim_w = stack_w * 0.86 + 0.10
    rim = shapes.box(rim_w, 0.09, rim_w, "stone_dark", anchor="bottom")
    y_rim = y_st + STACK_H
    m.add(rim.shade_group("rim").translate(0.0, y_rim, 0.0))
    # the hot throat of the chimney
    g = rim_w / 2 - 0.07
    y_top = y_rim + 0.093
    m.face([(-g, y_top, -g), (-g, y_top, g), (g, y_top, g), (g, y_top, -g)], "ember", outward=(0, 1, 0), vary=0.0)
    g2 = g * 0.5
    m.face([(-g2, y_top + 0.008, -g2), (-g2, y_top + 0.008, g2), (g2, y_top + 0.008, g2), (g2, y_top + 0.008, -g2)], "fire", outward=(0, 1, 0), vary=0.0)

    # The mouth, on +Z: a surround of pale stone standing proud of the body...
    zf = W / 2
    surround = shapes.extrude(arch(0.62, 0.58, 0.34), 0.16, "stone_light")
    surround.remove_facing("-z").remove_facing("-y")
    surround.shade_group("surround")
    m.add(surround.translate(0.0, 0.0, zf + 0.02))
    z0 = zf + 0.10
    # ...and the fire inside it, as three nested arches
    for k, (col, wdt, hgt, spring) in enumerate((("soot", 0.48, 0.48, 0.28), ("ember", 0.42, 0.43, 0.24), ("fire", 0.32, 0.33, 0.17), ("fire_core", 0.19, 0.19, 0.09))):
        glow = shapes.extrude(arch(wdt, hgt, spring), 0.01, col, cap_back=False)
        glow.remove(lambda f: abs(f.normal()[2]) < 0.5)
        glow.set_vary(0.0)
        m.add(glow.translate(0.0, 0.03 if k else 0.0, z0 + 0.008 * k))
    # a hearth slab under the mouth, with the light of the fire on it
    hearth = shapes.box(0.70, 0.07, 0.16, "stone_dark", anchor="bottom", skip=("bottom", "back"))
    m.add(hearth.shade_group("hearth").translate(0.0, 0.0, zf + 0.13))

    return Model(m, notes="smelting furnace; the mouth faces +Z; fire colours are plain vertex colour, add a light in the game if wanted")

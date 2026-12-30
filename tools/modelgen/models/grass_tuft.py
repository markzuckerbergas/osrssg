"""A tuft of grass: ground clutter for scattering. 21 triangles.

Seven three-sided blades fanning out from one spot. Darker at the foot and a
step lighter than the ground at the tips, so it shows on grass.
"""

import math

from modelgen import MeshBuilder, Model, register, shapes


@register("grass_tuft", kind="object")
def build():
    m = MeshBuilder()
    blades = [
        # compass angle, lean from upright (degrees), height, colour
        (0, 4, 0.40, "leaf_light"),
        (50, 30, 0.32, "leaf"),
        (115, 38, 0.26, "leaf_sun"),
        (170, 26, 0.34, "leaf"),
        (230, 40, 0.25, "leaf_light"),
        (285, 28, 0.31, "leaf_sun"),
        (335, 44, 0.23, "leaf"),
    ]
    for angle, lean, height, colour in blades:
        a = math.radians(angle)
        blade = shapes.cone(3, height, radius=0.068, colour=colour, cap_bottom=False, phase=angle)
        blade.rotate_x(lean).rotate_y(angle)
        blade.translate(0.06 * math.sin(a), -0.01, 0.06 * math.cos(a))
        blade.flatten_below(0.0)
        m.add(blade)
    m.set_vary(0.06)
    return Model(m, notes="decorative grass tuft; no gameplay; scatter with a random turn about Y")

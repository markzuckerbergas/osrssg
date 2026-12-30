"""A wooden supply crate: a generic obstacle.

A box of pale planks inside a darker frame, with one diagonal brace per side.
The frame is what makes it read as a crate and not as a block of wood.
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

SIZE = 0.78  # outer width and depth
HEIGHT = 0.74
BAR = 0.11  # width of the frame bars
OUT = 0.035  # how far the frame stands proud of the planks
FRAME = palette.srgb("bark")  # two steps darker than the planks: the sun lifts everything
PLANK = palette.mix("wood", "wood_light", 0.45)


@register("crate", kind="object")
def build():
    m = MeshBuilder()
    inner = SIZE - 2 * OUT

    # Planks: the inner box. The top is drawn separately, as boards.
    body = shapes.box(inner, HEIGHT - OUT, inner, PLANK, anchor="bottom", skip=("bottom", "top"))
    m.add(body)

    # Lid: four boards with alternating shades, running along X.
    boards = 4
    w = inner / boards
    for i in range(boards):
        z0 = -inner / 2 + i * w
        y = HEIGHT - OUT
        col = "wood_cut" if i % 2 == 0 else "wood_light"
        m.face([(-inner / 2, y, z0), (-inner / 2, y, z0 + w), (inner / 2, y, z0 + w), (inner / 2, y, z0)], col, outward=(0, 1, 0), key=f"board{i}")

    # Frame: four corner posts and two square rings of bars (bottom and top).
    half = SIZE / 2 - BAR / 2
    for sx in (1, -1):
        for sz in (1, -1):
            post = shapes.box(BAR, HEIGHT, BAR, FRAME, anchor="bottom", skip=("bottom",))
            post.shade_group(f"post{sx}{sz}")
            m.add(post.translate(sx * half, 0.0, sz * half))
    span = SIZE - 2 * BAR
    for y, skip in ((0.0, ("bottom", "left", "right")), (HEIGHT - BAR, ("left", "right"))):
        for sz in (1, -1):
            bar = shapes.box(span, BAR, BAR, FRAME, anchor="bottom", skip=skip)
            m.add(bar.translate(0.0, y, sz * half))
        for sx in (1, -1):
            skip_z = tuple("front" if s == "left" else "back" if s == "right" else s for s in skip)
            bar = shapes.box(BAR, BAR, span, FRAME, anchor="bottom", skip=skip_z)
            m.add(bar.translate(sx * half, y, 0.0))

    # One diagonal brace on each side, alternating direction round the crate.
    y0, y1 = BAR, HEIGHT - BAR
    a = span / 2
    t = 0.085  # brace width
    for k in range(4):
        # the brace on the +Z side, then turned to the others
        d = 1 if k % 2 == 0 else -1
        z = SIZE / 2 - 0.012
        zi = inner / 2
        pts = [(-a * d, y0, z), (-a * d + t * 1.5 * d, y0, z), (a * d, y1, z), (a * d - t * 1.5 * d, y1, z)]
        brace = MeshBuilder()
        brace.face(pts, FRAME, outward=(0, 0, 1), key=f"brace{k}")
        # its two long edges, so it has thickness
        p0, p1, p2, p3 = pts
        back = [(p[0], p[1], zi) for p in pts]
        brace.face([p1, p2, back[2], back[1]], palette.shade(FRAME, 0.85), interior=(0, (y0 + y1) / 2, zi), key=f"brace_e{k}")
        brace.face([p3, p0, back[0], back[3]], palette.shade(FRAME, 0.85), interior=(0, (y0 + y1) / 2, zi), key=f"brace_f{k}")
        m.add(brace.rotate_y(90 * k))

    return Model(m, notes="supply crate; blocks its tile")

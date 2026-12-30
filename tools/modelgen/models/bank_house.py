"""The bank: the house in the middle of the map where everything is stored.

A timber-and-plaster cottage on a stone base, 4 x 4 tiles. The ridge runs front
to back, so the game camera (which looks at the +X and +Z sides) sees the
plaster gable with the door under it and the whole sunlit +X slope of the roof.
The front 0.45 of the footprint is a porch strip: the step, a strongbox and the
hanging coin sign live there, inside the footprint, so nothing pokes into the
tiles characters walk on.

Everything decorative is on the +Z and +X sides. The -X and back walls are
plain (posts and a rail): the game camera never sees them.
"""

from modelgen import MeshBuilder, Model, palette, register, shapes

# --- the body -----------------------------------------------------------------
WX = 1.72  # half width of the walls
ZF = 1.50  # front wall (the door side)
ZB = -1.72  # back wall
BASE_H = 0.32  # stone base
BASE_OUT = 0.10  # how far the base stands out from the walls
EAVE_Y = 2.00  # top of the side walls
RIDGE_Y = 3.11  # underside of the roof at the ridge
SLOPE = (RIDGE_Y - EAVE_Y) / WX  # fall per unit of x
# --- the roof -----------------------------------------------------------------
ROOF_T = 0.15  # thickness of the roof slab (vertical)
EAVE_X = 1.93  # how far the eaves reach
ROOF_ZF = 1.95
ROOF_ZB = -1.92
PROUD = 0.035  # flat timbers and panes sit this far off the plaster
CROSS = 0.022  # a flat timber that crosses another sits this much further out, so they are never coplanar
GAP = 0.02  # the least any flat overlay (door, pane, soot, coin) stands off the face behind it


def under(x):
    """Height of the roof's underside above a point x from the centre line."""
    return RIDGE_Y - SLOPE * abs(x)


class Wall:
    """Draws flat things on one wall. `a` is the coordinate along the wall."""

    def __init__(self, mesh, axis, at, sign):
        self.m, self.axis, self.at, self.sign = mesh, axis, at, sign

    def point(self, a, y, out=PROUD):
        d = self.at + self.sign * out
        return (a, y, d) if self.axis == "z" else (d, y, a)

    def outward(self):
        return (0.0, 0.0, float(self.sign)) if self.axis == "z" else (float(self.sign), 0.0, 0.0)

    def rect(self, a0, y0, a1, y1, colour, out=PROUD, key=None, vary=None):
        pts = [self.point(a0, y0, out), self.point(a1, y0, out), self.point(a1, y1, out), self.point(a0, y1, out)]
        return self.m.face(pts, colour, outward=self.outward(), key=key, vary=vary)

    def poly(self, pts2, colour, out=PROUD, key=None, vary=None):
        return self.m.face([self.point(a, y, out) for a, y in pts2], colour, outward=self.outward(), key=key, vary=vary)

    def strip(self, p0, p1, width, colour, out=PROUD, key=None):
        """A timber from p0 to p1 (2D points on the wall), `width` across."""
        (a0, y0), (a1, y1) = p0, p1
        length = ((a1 - a0) ** 2 + (y1 - y0) ** 2) ** 0.5
        na, ny = -(y1 - y0) / length * width / 2, (a1 - a0) / length * width / 2
        return self.poly([(a0 - na, y0 - ny), (a1 - na, y1 - ny), (a1 + na, y1 + ny), (a0 + na, y0 + ny)], colour, out, key)

    def end(self, a, y0, y1, out0, out1, colour, side, vary=None):
        """A face standing square to the wall at `a`, looking along the wall
        towards +a (side = 1) or -a (side = -1): the end of a box."""
        pts = [self.point(a, y0, out0), self.point(a, y0, out1), self.point(a, y1, out1), self.point(a, y1, out0)]
        along = (float(side), 0.0, 0.0) if self.axis == "z" else (0.0, 0.0, float(side))
        return self.m.face(pts, colour, outward=along, vary=vary)

    def window(self, a0, y0, a1, y1, frame=0.07, box=True):
        """A framed window with one mullion, and a flower box under it."""
        fr = shapes.box(a1 - a0 + 2 * frame, y1 - y0 + 2 * frame, 0.07, "timber", skip=("back",))
        fr.shade_group(f"frame{a0}{y0}")
        ca, cy = (a0 + a1) / 2, (y0 + y1) / 2
        self.place(fr, ca, cy, 0.035)  # its face is 0.07 off the wall
        self.rect(a0, y0, a1, y1, "window", out=0.07 + GAP, key=f"pane{a0}", vary=0.0)
        self.rect(ca - 0.03, y0, ca + 0.03, y1, "timber", out=0.07 + 2 * GAP, key=f"mull{a0}")
        if box:
            # The trough is a closed box (it has a top): its lip stands out
            # beyond the flowers, and an open top showed the culled inside.
            trough = shapes.box(a1 - a0 + 0.16, 0.13, 0.17, "wood_dark", taper=(1.0, 1.25), skip=("back",))
            self.place(trough, ca, y0 - frame - 0.085, 0.085)
            # flowers: a low closed slab standing on the trough, green on the
            # front and the ends, three colours on top
            w = a1 - a0 + 0.10
            yb = y0 - frame - 0.02  # the top of the trough
            y = y0 - frame + 0.07
            for i, col in enumerate(("cloth_red", "cloth_yellow", "cloth_red")):
                self.m.face(
                    [self.point(ca + (i - 1.5) * w / 3, y, 0.02), self.point(ca + (i - 0.5) * w / 3, y, 0.02), self.point(ca + (i - 0.5) * w / 3, y, 0.16), self.point(ca + (i - 1.5) * w / 3, y, 0.16)],
                    col,
                    outward=(0.0, 1.0, 0.0),
                    vary=0.03,
                )
            self.rect(ca - w / 2, yb, ca + w / 2, y, "leaf_light", out=0.16, key=f"leaves{a0}")
            self.end(ca + w / 2, yb, y, 0.02, 0.16, "leaf", 1)
            self.end(ca - w / 2, yb, y, 0.02, 0.16, "leaf", -1)

    def place(self, part, a, y, out):
        """Puts a part built facing +Z onto this wall at (a, y), `out` from it."""
        if self.axis == "z":
            if self.sign < 0:
                part.rotate_y(180)
            part.translate(a, y, self.at + self.sign * out)
        else:
            part.rotate_y(90 if self.sign > 0 else -90)
            part.translate(self.at + self.sign * out, y, a)
        self.m.add(part)


def strongbox():
    """A chest with a rounded lid, bound in gold: the thing that says storage."""
    m = MeshBuilder()
    w, h, d = 0.66, 0.27, 0.36
    m.add(shapes.box(w, h, d, "wood_dark", anchor="bottom", skip=("bottom", "top")).shade_group("chest"))
    # lid: a half-barrel drawn as an extruded arch along X
    arch = [(-d / 2, 0.0), (d / 2, 0.0), (d / 2, 0.08), (d * 0.28, 0.17), (-d * 0.28, 0.17), (-d / 2, 0.08)]
    lid = shapes.extrude(arch, w, "wood").rotate_y(90).translate(0.0, h, 0.0)
    lid.remove_facing("-y")
    lid.paint_facing("y", "wood_light", min_dot=0.9)
    m.add(lid)
    gold = palette.srgb("gold")
    # two bands over the lid and down the front, and a lock plate
    for x in (-0.20, 0.20):
        band = shapes.extrude([(a * 1.12, b * 1.12 + (0.0 if b > 0 else -h)) for a, b in arch], 0.085, gold).rotate_y(90).translate(x, h, 0.0)
        band.remove_facing("-y")
        band.remove(lambda f: abs(f.normal()[0]) > 0.9)  # their flat ends are inside the wood
        band.set_vary(0.02)
        m.add(band)
    lock = shapes.box(0.13, 0.14, 0.05, gold, skip=("back",)).translate(0.0, h - 0.02, d / 2 + 0.02)
    m.add(lock.set_vary(0.0))
    m.remove(lambda f: f.normal()[2] < -0.5)  # the back stands against the house
    return m


@register("bank_house", kind="object")
def build():
    m = MeshBuilder()

    # --- stone base ---------------------------------------------------------
    base = shapes.box(2 * (WX + BASE_OUT), BASE_H, ZF - ZB + 2 * BASE_OUT, "stone", anchor="bottom", taper=0.985, skip=("bottom",), colours={"top": "stone_light"})
    base.set_vary(0.04)
    m.add(base.translate(0.0, 0.0, (ZF + ZB) / 2))

    # --- plaster walls with the two gables -----------------------------------
    outline = [(-WX, BASE_H), (WX, BASE_H), (WX, EAVE_Y), (0.0, RIDGE_Y), (-WX, EAVE_Y)]
    walls = shapes.extrude(outline, ZF - ZB, "plaster").translate(0.0, 0.0, (ZF + ZB) / 2)
    walls.remove(lambda f: abs(f.normal()[1]) > 0.3)  # the floor, and the slopes under the roof
    walls.paint_facing("-x", "plaster_shadow")
    walls.paint_facing("-z", "plaster_shadow")
    walls.set_vary(0.02)
    m.add(walls)

    front = Wall(m, "z", ZF, 1)
    back = Wall(m, "z", ZB, -1)
    left = Wall(m, "x", WX, 1)  # the model's left: the side the game camera sees
    right = Wall(m, "x", -WX, -1)

    # --- timber frame -------------------------------------------------------
    post = 0.20
    for sx in (1, -1):
        for z in (ZF, ZB):
            sz = 1 if z > 0 else -1
            inner = ("right" if sx > 0 else "left", "back" if sz > 0 else "front")
            p = shapes.box(post, EAVE_Y - BASE_H, post, "timber", anchor="bottom", skip=("bottom", "top") + inner)
            p.shade_group(f"corner{sx}{z}")
            m.add(p.translate(sx * (WX - post / 2 + 0.05), BASE_H, z - sz * (post / 2 - 0.05)))
    # tie beam across the front gable, standing proud
    # (0.02 longer each side than the corner posts' outer faces: never flush)
    tie = shapes.box(2 * WX + 0.14, 0.17, 0.10, "timber", skip=("back",))
    m.add(tie.translate(0.0, EAVE_Y - 0.02, ZF + 0.05))
    # gable: two studs and a small window between them
    for sx in (1, -1):
        front.rect(sx * 0.62 - 0.07, EAVE_Y + 0.06, sx * 0.62 + 0.07, under(0.62) - 0.12, "timber", key=f"stud{sx}")
        front.strip((sx * 1.50, EAVE_Y + 0.06), (sx * 0.74, under(0.74) - 0.22), 0.12, "timber", key=f"strut{sx}")
    front.window(-0.24, EAVE_Y + 0.26, 0.24, EAVE_Y + 0.64, frame=0.06, box=False)

    # front wall: door in the middle, a window on the far side of it
    front.strip((-1.56, BASE_H + 0.05), (-0.72, 0.86), 0.12, "timber", key="brace_f")
    front.window(-1.38, 1.12, -0.82, 1.66)
    front.rect(0.66, BASE_H, 0.80, EAVE_Y - 0.1, "timber", key="post_f1")

    # side wall the camera sees: a mid post, a rail, two windows with flowers
    left.rect(-0.18, BASE_H, 0.02, EAVE_Y, "timber", key="post_l")
    left.rect(ZB + 0.15, 0.72, ZF - 0.15, 0.84, "timber", out=PROUD + CROSS, key="rail_l")  # crosses the mid post
    left.window(0.40, 1.06, 1.02, 1.58)
    left.window(-1.28, 1.06, -0.60, 1.58)
    # the unseen walls: posts and a rail only
    right.rect(-0.18, BASE_H, 0.02, EAVE_Y, "timber", key="post_r")
    right.rect(ZB + 0.15, 0.95, ZF - 0.15, 1.07, "timber", out=PROUD + CROSS, key="rail_r")
    back.rect(-WX + 0.15, EAVE_Y - 0.10, WX - 0.15, EAVE_Y + 0.04, "timber", out=PROUD + CROSS, key="tie_b")
    back.rect(-0.08, BASE_H, 0.08, RIDGE_Y - 0.25, "timber", key="post_b")

    # --- door ---------------------------------------------------------------
    dw, d0, d1 = 0.44, 0.13, 1.68  # half width, bottom, top
    frame = shapes.box(2 * dw + 0.24, d1 - d0 + 0.12, 0.16, "timber", anchor="bottom", skip=("back", "bottom"))
    m.add(frame.shade_group("doorframe").translate(0.0, d0, ZF + 0.08))
    zd = ZF + 0.16 + GAP  # the frame box ends at ZF + 0.16
    m.face([(-dw, d0, zd), (0.0, d0, zd), (0.0, d1, zd), (-dw, d1, zd)], "door", outward=(0, 0, 1), key="door_a")
    m.face([(0.0, d0, zd), (dw, d0, zd), (dw, d1, zd), (0.0, d1, zd)], palette.shade("door", 1.14), outward=(0, 0, 1), key="door_b")
    # a little window in the door and a gold handle
    m.face([(-0.15, 1.20, zd + GAP), (0.15, 1.20, zd + GAP), (0.15, 1.48, zd + GAP), (-0.15, 1.48, zd + GAP)], "window", outward=(0, 0, 1), vary=0.0)
    knob = shapes.box(0.09, 0.09, 0.06, "gold", skip=("back",)).translate(0.28, 0.84, zd + 0.03)
    m.add(knob.set_vary(0.0))
    # the step
    step = shapes.box(1.30, d0, 0.36, "stone_light", anchor="bottom", skip=("bottom", "back"))
    m.add(step.shade_group("step").translate(0.0, 0.0, ZF + BASE_OUT + 0.18))

    # --- roof ----------------------------------------------------------------
    rows = 4
    for s in (1, -1):
        for i in range(rows):
            xa, xb = EAVE_X * i / rows, EAVE_X * (i + 1) / rows
            ya, yb = under(xa) + ROOF_T, under(xb) + ROOF_T
            col = palette.shade("roof", (1.08, 0.94, 1.04, 0.88)[i])
            m.face(
                [(s * xa, ya, ROOF_ZB), (s * xa, ya, ROOF_ZF), (s * xb, yb, ROOF_ZF), (s * xb, yb, ROOF_ZB)],
                col,
                outward=(s * SLOPE, 1.0, 0.0),
                key=f"roof{s}{i}",
                vary=0.03,
            )
        ye = under(EAVE_X)
        # eave edge
        m.face([(s * EAVE_X, ye, ROOF_ZB), (s * EAVE_X, ye, ROOF_ZF), (s * EAVE_X, ye + ROOF_T, ROOF_ZF), (s * EAVE_X, ye + ROOF_T, ROOF_ZB)], "roof_dark", outward=(s, 0, 0))
        # bargeboards: the ends of the slab, front and back
        for z, oz in ((ROOF_ZF, 1), (ROOF_ZB, -1)):
            m.face([(0.0, RIDGE_Y - 0.03, z), (s * EAVE_X, ye - 0.03, z), (s * EAVE_X, ye + ROOF_T, z), (0.0, RIDGE_Y + ROOF_T, z)], "timber", outward=(0, 0, oz), key=f"barge{s}{oz}")
        # the underside, so the overhang is solid from below
        m.face([(0.0, RIDGE_Y, ROOF_ZB), (0.0, RIDGE_Y, ROOF_ZF), (s * EAVE_X, ye, ROOF_ZF), (s * EAVE_X, ye, ROOF_ZB)], "timber", outward=(-s * SLOPE, -1.0, 0.0), key=f"soffit{s}")
    # ridge cap: a dark beam along the top, longer than the roof
    ridge = shapes.gable(0.46, 0.22, ROOF_ZF - ROOF_ZB + 0.08, palette.shade("roof_dark", 0.85), skip=("bottom",))
    ridge.paint_facing("z", "timber").paint_facing("-z", "timber")
    m.add(ridge.set_vary(0.03).translate(0.0, RIDGE_Y + ROOF_T - 0.07, (ROOF_ZF + ROOF_ZB) / 2))

    # --- chimney: stone, on the slope the camera sees --------------------------
    cx, cz, cw = 0.98, -0.95, 0.50
    stack = shapes.box(cw, 3.36 - (under(cx + cw / 2) + ROOF_T - 0.02), cw, "stone", anchor="top", skip=("bottom", "top"))
    stack.tint_by_height(0.9, 1.06)
    m.add(stack.translate(cx, 3.36, cz))
    cap = shapes.box(cw + 0.14, 0.14, cw + 0.14, "stone_light", anchor="bottom", skip=())
    m.add(cap.shade_group("chimney_cap").translate(cx, 3.36, cz))
    ys = 3.50 + GAP  # the cap's top is at 3.50
    m.face([(cx - 0.15, ys, cz - 0.15), (cx - 0.15, ys, cz + 0.15), (cx + 0.15, ys, cz + 0.15), (cx + 0.15, ys, cz - 0.15)], "soot", outward=(0, 1, 0), vary=0.0)

    # --- the porch: a strongbox and the hanging coin sign ----------------------
    m.add(strongbox().rotate_y(6).translate(1.20, 0.0, ZF + BASE_OUT + 0.165))
    sx_, sy_ = 1.12, 1.82  # where the bracket leaves the wall
    m.add(shapes.beam((sx_, sy_, ZF), (sx_, sy_, ZF + 0.47), across=0.08, colour="iron_dark", n=4, cap_colour="iron_dark"))
    board = shapes.box(0.07, 0.48, 0.44, "timber", anchor="top")
    m.add(board.shade_group("sign").translate(sx_, sy_ - 0.07, ZF + 0.25))
    for z in (ZF + 0.12, ZF + 0.38):  # the two hangers: they show only in the slot between bracket and board
        for s in (1, -1):
            m.face([(sx_ + s * 0.02, sy_ - 0.07, z - 0.025), (sx_ + s * 0.02, sy_ - 0.07, z + 0.025), (sx_ + s * 0.02, sy_ - 0.04, z + 0.025), (sx_ + s * 0.02, sy_ - 0.04, z - 0.025)], "iron_dark", outward=(s, 0, 0))
    coin = shapes.regular_outline(6, 0.165)
    for s in (1, -1):  # the board's faces are at +-0.035
        m.face([(sx_ + s * (0.035 + GAP), sy_ - 0.31 + b, ZF + 0.25 + a) for a, b in coin], "gold", outward=(s, 0, 0), vary=0.0)

    return Model(
        m,
        footprint=(4, 4),
        notes="bank and storehouse; footprint 4 x 4, so the origin is a tile CORNER; door faces +Z at x = 0, which is the line between two tiles; "
        "the porch strip z 1.5..2.0 (step, strongbox, coin sign) is inside the footprint; see the extra key 'door'",
        # 'door' is not part of the base contract: it is this model's own entry.
        extra={
            "door": {
                "translation": [0.0, 0.0, 2.0],
                "width": 0.88,
                "stand": [[-0.5, 0.0, 2.5], [0.5, 0.0, 2.5]],
                "notes": "translation: ground point in front of the door, on the +Z edge of the footprint, on the line between two tiles; "
                "stand: centres of the two tiles a unit banks from, facing -Z",
            }
        },
    )

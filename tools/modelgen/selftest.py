"""python3 -m modelgen selftest: checks the maths, every primitive shape, and a
small rigged, animated model written to disk and read back by the validator.

The rigged test model is left in <art>/previews/_selftest/selftest_rig.glb so it
can be opened in the viewer: it is the smallest file that exercises the skin,
the clips and an attachment node.
"""

import math
import os
import tempfile

from . import palette, shapes
from .glb import build_gltf, encode_glb, write_model
from .mesh import MeshBuilder
from .model import Model
from .rig import Clip, Rig
from .validate import validate
from .vec import Q_ID, X, Y, Z, m_inverse, m_mul, m_point, m_trs, q_axis, q_euler, q_mirror_x, q_rot, v_len, v_sub


def _close(a, b, tol=1e-6):
    return v_len(v_sub(a, b)) <= tol


def _is_closed(mesh):
    """Every edge is used once in each direction."""
    edges = {}
    for f in mesh.faces:
        pts = [tuple(round(c, 5) for c in p) for p in f.points]
        pts = [p for i, p in enumerate(pts) if p != pts[i - 1]]
        for i in range(len(pts)):
            e = (pts[i], pts[(i + 1) % len(pts)])
            edges[e] = edges.get(e, 0) + 1
    return all(n == 1 and edges.get((b, a), 0) == 1 for (a, b), n in edges.items())


def selftest_rig_model():
    """A post with a two-part arm that waves: 3 joints, 2 clips, 1 attachment."""
    rig = Rig()
    rig.joint("root", None, (0.0, 0.0, 0.0))
    rig.joint("body", "root", (0.0, 0.2, 0.0))
    rig.joint("arm_l", "body", (0.2, 1.3, 0.0))
    rig.joint("arm_r", "body", (-0.2, 1.3, 0.0))
    rig.joint("fore_l", "arm_l", (0.2, 0.9, 0.0))
    rig.joint("fore_r", "arm_r", (-0.2, 0.9, 0.0))
    rig.attach("hand_r", "fore_r", (-0.2, 0.5, 0.0), notes="test attachment")

    m = MeshBuilder()
    m.add(shapes.box(0.5, 0.2, 0.5, "stone", anchor="bottom").assign("root"))
    m.add(shapes.box(0.3, 1.3, 0.24, "cloth_blue", anchor="bottom", taper=0.9).translate(0, 0.2, 0).assign("body"))
    m.add(shapes.box(0.26, 0.26, 0.26, "skin", anchor="bottom").translate(0, 1.5, 0).assign("body"))
    upper = shapes.box(0.12, 0.4, 0.12, "cloth_red", anchor="top").translate(0.2, 1.3, 0).assign("arm_l")
    lower = shapes.box(0.1, 0.4, 0.1, "skin", anchor="top").translate(0.2, 0.9, 0).assign("fore_l")
    m.add(upper, upper.mirrored(), lower, lower.mirrored())

    def idle(_t, phase):
        p = rig.pose()
        s = math.sin(phase * math.tau)
        p.rot("body", x=2.0 * s)
        p.move(0.0, -0.01 * (1.0 - math.cos(phase * math.tau)), 0.0)
        return p

    wave = Clip("Wave", 1.0, loop=True, notes="left arm waves; right arm reaches forward")
    a = rig.pose().rot("arm_l", z=150).rot("fore_l", z=20).rot("arm_r", x=-90)
    b = rig.pose().rot("arm_l", z=150).rot("fore_l", z=-50).rot("arm_r", x=-90).rot("fore_r", x=-45)
    wave.key(0.0, a).key(0.5, b)
    wave.event("top", 0.5)
    return Model(m, rig, [Clip.from_function("Idle", 2.0, idle, notes="breathing"), wave], notes="selftest figure", name="selftest_rig", kind="character", height=1.76)


def run():
    failures = []

    def check(ok, what):
        if not ok:
            failures.append(what)
            print(f"FAIL  {what}")

    # ---- maths -------------------------------------------------------------
    check(_close(q_rot(q_axis("x", 90), Y), Z), "+X rotation takes +Y to +Z")
    check(_close(q_rot(q_axis("y", 90), Z), X), "+Y rotation takes +Z to +X")
    check(_close(q_rot(q_axis("z", 90), X), Y), "+Z rotation takes +X to +Y")
    check(_close(q_rot(q_euler(x=-90), (0, -1, 0)), Z), "x = -90 swings a hanging limb forward")
    check(_close(q_rot(q_euler(z=90), (0, -1, 0)), X), "z = +90 lifts a hanging left arm outward (+X)")
    q = q_euler(10, 20, 30)
    v = (0.3, -0.5, 0.8)
    mirrored = q_rot(q_mirror_x(q), (-v[0], v[1], v[2]))
    direct = q_rot(q, v)
    check(_close(mirrored, (-direct[0], direct[1], direct[2])), "q_mirror_x mirrors a rotation")
    m = m_trs((1, 2, 3), q, (1, 1, 1))
    check(_close(m_point(m_mul(m_inverse(m), m), v), v), "m_inverse")
    check(abs(palette.linear((0.5, 0.5, 0.5))[0] - 0.21404) < 1e-4, "sRGB 0.5 -> linear 0.214")
    check(abs(palette.linear("#ffffff")[0] - 1.0) < 1e-9 and palette.linear("#000000")[0] == 0.0, "sRGB end points")
    check(palette.to_hex(palette.srgb("leaf")) == palette.PALETTE["leaf"], "palette hex round trip")

    # ---- shapes ------------------------------------------------------------
    solids = {
        "box": (shapes.box(1, 2, 3), 6.0),
        "box bottom": (shapes.box(1, 2, 3, anchor="bottom"), 6.0),
        "box taper": (shapes.box(1, 1, 1, taper=0.5), None),
        "box bevel": (shapes.box(1, 1, 1, bevel=0.1), None),
        "box bevel taper": (shapes.box(1, 2, 1, bevel=0.1, taper=(0.6, 0.8), anchor="bottom"), None),
        "pyramid": (shapes.pyramid(1, 1.5, 1), 0.5),
        "wedge": (shapes.wedge(1, 1, 2), 1.0),
        "gable": (shapes.gable(2, 1, 3), 3.0),
        "prism6": (shapes.prism(6, 1.0, radius=0.5), 0.5 * 6 * 0.25 * math.sin(math.tau / 6)),
        "prism4 across": (shapes.prism(4, 1.0, across=0.2, flat_front=True), 0.04),
        "frustum": (shapes.frustum(8, 1.0, 0.5, 0.3), None),
        "cone": (shapes.cone(6, 1.0, radius=0.5), None),
        "oval prism": (shapes.prism(8, 1.0, radius=(0.5, 0.2)), None),
        "sphere": (shapes.sphere(0.5), None),
        "ellipsoid": (shapes.ellipsoid(0.5, 0.3, 0.8, segments=8, rings=5), None),
        "icosphere": (shapes.icosphere(0.5), None),
        "icosphere 1": (shapes.icosphere(0.5, subdivisions=1), None),
        "blob": (shapes.blob(0.5, seed=7), None),
        "lathe": (shapes.lathe([(0.3, 0.0), (0.5, 0.2), (0.5, 0.6), (0.2, 0.8), (0.0, 1.0)], 8), None),
        "lathe lip": (shapes.lathe([(0.4, 0.0), (0.4, 0.5), (0.5, 0.5), (0.5, 0.6), (0.0, 0.6)], 6), None),
        "beam": (shapes.beam((0, 0, 0), (1, 1, 1), across=0.1), 0.01 * math.sqrt(3.0)),
        "extrude L": (shapes.extrude([(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)], 0.5), 1.5),
        "extrude cw": (shapes.extrude([(0, 0), (0, 2), (1, 2), (1, 1), (2, 1), (2, 0)], 0.5), 1.5),
        "extrude blade": (shapes.extrude([(0, 0), (1, 0), (1, 1), (0, 1)], 0.2, depth_at=[0.2, 0.0, 0.0, 0.2]), 0.1),
    }
    convex = {"box", "box bottom", "box taper", "box bevel", "box bevel taper", "pyramid", "wedge", "gable", "prism6", "prism4 across", "frustum", "cone", "oval prism", "sphere", "ellipsoid", "icosphere", "icosphere 1", "beam"}
    for name, (mesh, volume) in solids.items():
        vol = mesh.signed_volume()
        check(vol > 0.0, f"{name}: wound outward (volume {vol:.4f})")
        if volume is not None:
            check(abs(vol - volume) < 1e-6 * max(1.0, volume), f"{name}: volume {vol:.6f}, expected {volume:.6f}")
        check(_is_closed(mesh), f"{name}: closed surface")
        if name in convex:
            lo, hi = mesh.bounds()
            centre = tuple((lo[i] + hi[i]) * 0.5 for i in range(3))
            check(not mesh.check_outward(centre), f"{name}: every face points away from the centre")
        for label, variant in (
            ("mirrored", mesh.mirrored("x")),
            ("scaled -1 y", mesh.copy().scale(1, -1, 1)),
            ("rotated", mesh.copy().rotate((1, 2, 3), 77).translate(1, 2, 3)),
            ("jittered", mesh.copy().jitter(0.01, seed=3)),
        ):
            check(variant.signed_volume() > 0.0, f"{name} {label}: still wound outward")
            check(_is_closed(variant), f"{name} {label}: still closed")
    check(shapes.box(1, 1, 1).triangle_count() == 12, "box is 12 triangles")
    check(shapes.box(1, 1, 1, bevel=0.1).triangle_count() == 44, "bevelled box is 44 triangles")
    check(shapes.sphere(1).triangle_count() == 36, "default sphere is 36 triangles")
    check(shapes.blob(1).triangle_count() == 20, "blob is 20 triangles")
    check(shapes.pyramid(1, 1, 1).triangle_count() == 6, "pyramid is 6 triangles")
    flat = shapes.blob(0.5, seed=1).flatten_below(-0.2).snap_to_ground()
    check(abs(flat.bounds()[0][1]) < 1e-9 and flat.triangle_count() < 20, "flatten_below drops the faces on the ground")
    # an inward face is caught or flipped
    probe = MeshBuilder()
    probe.face([(0, 0, 0), (0, 0, 1), (1, 0, 0)], interior=(0.3, -1.0, 0.3))
    check(probe.faces[0].normal()[1] > 0.0, "face(interior=...) flips a face that points inward")

    # ---- rig, clips, writer, validator ------------------------------------
    model = selftest_rig_model()
    out_dir = tempfile.mkdtemp(prefix="modelgen-")
    path = os.path.join(out_dir, "selftest_rig.glb")
    write_model(model, path)
    rep = validate(path)
    print(rep.format())
    check(rep.ok, "the rigged test model validates")
    check(len(rep.summary.get("clips", [])) == 2, "the rigged test model has 2 clips")
    first = encode_glb(*build_gltf(selftest_rig_model())[:2])
    second = encode_glb(*build_gltf(selftest_rig_model())[:2])
    with open(path, "rb") as f:
        check(first == second == f.read(), "output is deterministic")
    pose = model.rig.pose().rot("arm_l", z=150).rot("fore_l", x=-30).move(0.1, 0.0, 0.0)
    mir = pose.mirrored()
    a = m_point(model.rig.world_matrices(pose)[model.rig.index("fore_l")], (0.0, -0.4, 0.0))
    b = m_point(model.rig.world_matrices(mir)[model.rig.index("fore_r")], (0.0, -0.4, 0.0))
    check(_close((-a[0], a[1], a[2]), b), "Pose.mirrored() mirrors the posed skeleton")
    check(model.rig.rest_local("fore_l")[1] == Q_ID, "rest rotations are identity")

    # the validator must reject broken files
    broken = selftest_rig_model()
    for f in broken.mesh.faces:
        f.points.reverse()
    bad_path = os.path.join(out_dir, "selftest_inside_out.glb")
    write_model(broken, bad_path)
    check(not validate(bad_path, hidden_check=False).ok, "the validator rejects an inside-out mesh")
    os.remove(bad_path)
    heavy = MeshBuilder()
    for i in range(14):
        heavy.add(shapes.box(0.03, 0.03, 0.03, "stone", anchor="bottom").translate(i * 0.04 - 0.28, 0, 0))
    heavy_path = os.path.join(out_dir, "selftest_heavy.glb")
    write_model(Model(heavy, name="selftest_heavy", kind="item"), heavy_path)
    check(not validate(heavy_path, hidden_check=False).ok, "the validator rejects a model over its triangle budget")
    os.remove(heavy_path)

    if failures:
        print(f"\nselftest: {len(failures)} check(s) FAILED")
        return 1
    print("\nselftest: all checks passed")
    print(f"rigged test model: {path}")
    return 0

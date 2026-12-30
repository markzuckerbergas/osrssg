"""Re-reads a written .glb and checks it against the model contract.

Errors make the build fail. Warnings are things to look at. The validator only
knows the file: it does not trust anything the generator believed.
"""

import math
import os

from .glb import FLOAT, SHORT, UBYTE, USHORT, COMPONENT_SIZE, TYPE_COUNT, read_accessor, read_glb
from .model import BUDGETS
from .vec import Q_ID, m_from_gltf, m_inverse, m_mul, m_point, m_trs, q_dot, q_norm, q_slerp, v_cross, v_dot, v_len, v_lerp, v_norm, v_sub

MAX_JOINTS = 24
#: Looping clips may sway the root this far along the ground before it counts as root motion.
ROOT_SWAY_WARN = 0.15
ROOT_SWAY_ERROR = 0.30
SIZE_WARN_BYTES = 120_000


class Report:
    def __init__(self, path):
        self.path = path
        self.errors = []
        self.warnings = []
        self.info = []
        self.summary = {}

    def error(self, text):
        self.errors.append(text)

    def warn(self, text):
        self.warnings.append(text)

    def note(self, text):
        self.info.append(text)

    @property
    def ok(self):
        return not self.errors

    def format(self, verbose=True):
        s = self.summary
        lines = [f"{os.path.basename(self.path)}: {'OK' if self.ok else 'FAILED'}"]
        if s:
            lines.append(
                "  {kind} {name!r}  {bytes} bytes  {triangles}/{budget} triangles  {vertices} vertices".format(
                    kind=s.get("kind", "?"),
                    name=s.get("name", "?"),
                    bytes=s.get("bytes", 0),
                    triangles=s.get("triangles", 0),
                    budget=s.get("budget", "?"),
                    vertices=s.get("vertices", 0),
                )
            )
            if "min" in s:
                lo, hi = s["min"], s["max"]
                lines.append(
                    "  bounds x {:.3f}..{:.3f}  y {:.3f}..{:.3f}  z {:.3f}..{:.3f}  (size {:.3f} x {:.3f} x {:.3f}, height {:.3f})".format(
                        lo[0], hi[0], lo[1], hi[1], lo[2], hi[2], hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2], hi[1]
                    )
                )
            if s.get("joints"):
                lines.append(f"  joints {s['joints']}: {', '.join(s.get('joint_names', []))}")
            for c in s.get("clips", []):
                lines.append(
                    "  clip {name!r}  {seconds:.3f} s  {keys} keys  {loop}  lowest point y {lo:+.3f}..{hi:+.3f}".format(
                        name=c["name"], seconds=c["seconds"], keys=c["keys"], loop="loop" if c["loop"] else "once", lo=c["min_y"][0], hi=c["min_y"][1]
                    )
                )
            if s.get("attach"):
                lines.append(f"  attach: {', '.join(s['attach'])}")
        if verbose:
            for t in self.info:
                lines.append(f"  note: {t}")
        for t in self.warnings:
            lines.append(f"  WARNING: {t}")
        for t in self.errors:
            lines.append(f"  ERROR: {t}")
        return "\n".join(lines)


def _ray_hits(origin, direction, tri):
    """Moeller-Trumbore: does the ray hit the triangle in front of the origin?"""
    a, b, c = tri
    e1, e2 = v_sub(b, a), v_sub(c, a)
    h = v_cross(direction, e2)
    det = v_dot(e1, h)
    if abs(det) < 1e-12:
        return False
    inv = 1.0 / det
    s = v_sub(origin, a)
    u = v_dot(s, h) * inv
    if u < 0.0 or u > 1.0:
        return False
    q = v_cross(s, e1)
    v = v_dot(direction, q) * inv
    if v < 0.0 or u + v > 1.0:
        return False
    return v_dot(e2, q) * inv > 1e-7


def _node_local(node):
    if "matrix" in node:
        return m_from_gltf(node["matrix"])
    return m_trs(tuple(node.get("translation", (0.0, 0.0, 0.0))), tuple(node.get("rotation", Q_ID)), tuple(node.get("scale", (1.0, 1.0, 1.0))))


def _sample(times, values, t, rotation):
    if t <= times[0]:
        return values[0]
    if t >= times[-1]:
        return values[-1]
    for i in range(len(times) - 1):
        if t <= times[i + 1]:
            span = times[i + 1] - times[i]
            u = 0.0 if span <= 0.0 else (t - times[i]) / span
            if rotation:
                return q_slerp(values[i], values[i + 1], u)
            return v_lerp(values[i], values[i + 1], u)
    return values[-1]


def validate(path, kind=None, hidden_check=True):
    """Checks one file. Returns a Report."""
    rep = Report(path)
    try:
        gltf, blob, problems = read_glb(path)
    except (OSError, ValueError) as e:
        rep.error(str(e))
        return rep
    for p in problems:
        rep.error(p)
    size = os.path.getsize(path)
    rep.summary["bytes"] = size
    if size > SIZE_WARN_BYTES:
        rep.warn(f"the file is {size} bytes; models should stay in the tens of kilobytes")

    # ---- container ---------------------------------------------------------
    if gltf.get("asset", {}).get("version") != "2.0":
        rep.error("asset.version is not 2.0")
    buffers = gltf.get("buffers", [])
    if len(buffers) != 1 or "uri" in buffers[0]:
        rep.error("expected exactly one buffer, embedded in the .glb")
    elif buffers[0]["byteLength"] > len(blob):
        rep.error("the buffer is longer than the binary chunk")
    views = gltf.get("bufferViews", [])
    for i, v in enumerate(views):
        if v.get("byteOffset", 0) % 4:
            rep.error(f"bufferView {i} is not aligned to 4 bytes")
        if v.get("byteOffset", 0) + v["byteLength"] > len(blob):
            rep.error(f"bufferView {i} runs past the end of the buffer")
    accessors = gltf.get("accessors", [])
    for i, a in enumerate(accessors):
        if "bufferView" not in a:
            rep.error(f"accessor {i} has no bufferView")
            continue
        v = views[a["bufferView"]]
        comp = COMPONENT_SIZE[a["componentType"]]
        elem = comp * TYPE_COUNT[a["type"]]
        stride = v.get("byteStride", elem)
        offset = a.get("byteOffset", 0)
        if offset % comp or (v.get("byteOffset", 0) + offset) % comp:
            rep.error(f"accessor {i} is not aligned to its component size")
        need = offset + (a["count"] - 1) * stride + elem if a["count"] else 0
        if need > v["byteLength"]:
            rep.error(f"accessor {i} reads past the end of its bufferView")
    if rep.errors:
        return rep

    # ---- structure ---------------------------------------------------------
    scenes = gltf.get("scenes", [])
    nodes = gltf.get("nodes", [])
    if len(scenes) != 1:
        rep.error(f"expected one scene, found {len(scenes)}")
        return rep
    scene = scenes[0]
    if len(scene.get("nodes", [])) != 1:
        rep.error(f"the scene must have exactly one root node, it has {len(scene.get('nodes', []))}")
        return rep
    extras = scene.get("extras")
    if not isinstance(extras, dict):
        rep.error("the scene has no extras (the model contract)")
        extras = {}
    for key in ("name", "height", "clips", "attach"):
        if key not in extras:
            rep.error(f"contract (scene extras) lacks {key!r}")
    kind = kind or extras.get("kind")
    rep.summary["name"] = extras.get("name", "?")
    rep.summary["kind"] = kind or "?"
    if kind not in BUDGETS:
        rep.error(f"unknown kind {kind!r}; expected one of {', '.join(BUDGETS)}")
    stem = os.path.splitext(os.path.basename(path))[0]
    if extras.get("name") not in (None, stem):
        rep.warn(f"the contract names the model {extras.get('name')!r} but the file is {stem!r}")

    meshes = gltf.get("meshes", [])
    if len(meshes) != 1 or len(meshes[0].get("primitives", [])) != 1:
        rep.error("expected exactly one mesh with exactly one primitive")
        return rep
    prim = meshes[0]["primitives"][0]
    if prim.get("mode", 4) != 4:
        rep.error("the primitive is not a triangle list")
    materials = gltf.get("materials", [])
    if len(materials) != 1 or prim.get("material") != 0:
        rep.error(f"expected exactly one material, found {len(materials)}")
    else:
        mat = materials[0]
        pbr = mat.get("pbrMetallicRoughness", {})
        if any(abs(c - 1.0) > 1e-6 for c in pbr.get("baseColorFactor", [1, 1, 1, 1])):
            rep.error("the material's base colour must be white (colour lives in COLOR_0)")
        if pbr.get("metallicFactor", 1.0) != 0.0:
            rep.error("the material's metallicFactor must be 0")
        if not 0.8 <= pbr.get("roughnessFactor", 1.0) <= 1.0:
            rep.warn(f"roughness is {pbr.get('roughnessFactor', 1.0)}, expected about 0.9")
        if "baseColorTexture" in pbr or gltf.get("textures") or gltf.get("images"):
            rep.error("textures are not part of the contract")
        if mat.get("doubleSided"):
            rep.note("the material is double-sided")
    attrs = prim.get("attributes", {})
    for need in ("POSITION", "NORMAL", "COLOR_0"):
        if need not in attrs:
            rep.error(f"the primitive has no {need}")
    if "indices" not in prim:
        rep.error("the primitive is not indexed")
    if rep.errors:
        return rep

    positions = read_accessor(gltf, blob, attrs["POSITION"])
    normals = read_accessor(gltf, blob, attrs["NORMAL"])
    colours = read_accessor(gltf, blob, attrs["COLOR_0"])
    indices = [i[0] for i in read_accessor(gltf, blob, prim["indices"])]
    count = len(positions)
    rep.summary["vertices"] = count
    if len(normals) != count or len(colours) != count:
        rep.error("vertex attributes differ in length")
        return rep
    pos_acc = accessors[attrs["POSITION"]]
    if "min" not in pos_acc or "max" not in pos_acc:
        rep.error("POSITION accessor lacks min/max")
    else:
        lo = [min(p[i] for p in positions) for i in range(3)]
        hi = [max(p[i] for p in positions) for i in range(3)]
        if any(abs(lo[i] - pos_acc["min"][i]) > 1e-6 or abs(hi[i] - pos_acc["max"][i]) > 1e-6 for i in range(3)):
            rep.error("POSITION min/max do not match the data")
    if accessors[attrs["COLOR_0"]]["type"] != "VEC4":
        rep.error("COLOR_0 must be RGBA (VEC4)")
    if any(c < 0.0 or c > 1.0 for col in colours for c in col):
        rep.error("COLOR_0 has values outside 0..1")
    if any(not math.isfinite(c) for p in positions for c in p):
        rep.error("POSITION has non-finite values")
        return rep
    if len(indices) % 3:
        rep.error("the index count is not a multiple of 3")
    if indices and (min(indices) < 0 or max(indices) >= count):
        rep.error(f"an index is out of range (max {max(indices)}, {count} vertices)")
        return rep
    used = set(indices)
    if len(used) != count:
        rep.warn(f"{count - len(used)} vertices are not used by any triangle")

    triangles = len(indices) // 3
    rep.summary["triangles"] = triangles
    budget = BUDGETS.get(kind)
    rep.summary["budget"] = budget if budget is not None else "?"
    if budget is not None and triangles > budget:
        rep.error(f"{triangles} triangles is over the {kind} budget of {budget}")
    if extras.get("triangles") not in (None, triangles):
        rep.warn("the contract's triangle count does not match the mesh")

    # ---- faces: flat shading, winding, degenerate -------------------------
    tris = []
    bad_normal = not_flat = degenerate = not_unit = 0
    volume = 0.0
    for t in range(triangles):
        ia, ib, ic = indices[t * 3 : t * 3 + 3]
        a, b, c = positions[ia], positions[ib], positions[ic]
        cr = v_cross(v_sub(b, a), v_sub(c, a))
        area2 = v_len(cr)
        if area2 < 1e-9:
            degenerate += 1
            continue
        g = (cr[0] / area2, cr[1] / area2, cr[2] / area2)
        na, nb, nc = normals[ia], normals[ib], normals[ic]
        if any(abs(v_len(n) - 1.0) > 1e-3 for n in (na, nb, nc)):
            not_unit += 1
        if v_len(v_sub(na, nb)) > 1e-4 or v_len(v_sub(na, nc)) > 1e-4:
            not_flat += 1
        elif v_dot(g, na) < 0.9:
            # a planar polygon's fan shares one normal, so allow a little slack
            bad_normal += 1
        volume += v_dot(a, v_cross(b, c)) / 6.0
        tris.append((a, b, c, g))
    if degenerate:
        rep.error(f"{degenerate} degenerate (zero-area) triangles")
    if not_unit:
        rep.error(f"{not_unit} triangles have normals that are not unit length")
    if not_flat:
        rep.error(f"{not_flat} triangles are smooth-shaded (their vertices have different normals)")
    if bad_normal:
        rep.error(f"{bad_normal} triangles are wound against their normal (clockwise seen from outside)")
    if volume < -1e-9:
        rep.error(f"the mesh encloses a negative volume ({volume:.4f}): it is inside-out")
    if hidden_check and tris:
        hidden = []
        for i, (a, b, c, g) in enumerate(tris):
            centre = ((a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0)
            origin = (centre[0] + g[0] * 1e-4, centre[1] + g[1] * 1e-4, centre[2] + g[2] * 1e-4)
            hits = 0
            for j, other in enumerate(tris):
                if j != i and _ray_hits(origin, g, other[:3]):
                    hits += 1
            if hits % 2 == 1:
                hidden.append(centre)
        if hidden:
            where = "; ".join("({:.2f}, {:.2f}, {:.2f})".format(*c) for c in hidden[:4])
            text = (
                f"{len(hidden)} of {len(tris)} triangles are buried inside another part or face into the model "
                f"(never seen: wasted, or wound the wrong way). First at {where}"
            )
            # overlapping parts always bury a few faces; a large share deserves a look
            if len(hidden) > 0.4 * len(tris):
                rep.warn(text)
            else:
                rep.note(text)

    # ---- bounds ------------------------------------------------------------
    lo = tuple(min(p[i] for p in positions) for i in range(3))
    hi = tuple(max(p[i] for p in positions) for i in range(3))
    rep.summary["min"], rep.summary["max"] = lo, hi
    # An in-hand variant of an item (contract: "held": true) has its origin at
    # the grip, not on the ground, and stands upright along +Y.
    held = kind == "item" and extras.get("held") is True
    if abs(lo[1]) > 0.02 and not held:
        rep.error(f"the lowest point is at y = {lo[1]:.3f}; the origin must be on the ground (y = 0)")
    if "height" in extras and abs(extras["height"] - hi[1]) > 0.02:
        rep.error(f"the contract says height {extras['height']}, the mesh is {hi[1]:.3f} tall")
    cx, cz = (lo[0] + hi[0]) * 0.5, (lo[2] + hi[2]) * 0.5
    span = max(hi[0] - lo[0], hi[2] - lo[2])
    if kind in ("item", "object") and not held and max(abs(cx), abs(cz)) > 0.15 * max(span, 0.2):
        rep.warn(f"the footprint is centred at ({cx:.2f}, {cz:.2f}), not on the origin")
    if kind == "character" and not 1.6 <= hi[1] <= 1.8:
        rep.error(f"a character is 1.7 tall; this one is {hi[1]:.2f}")
    if kind == "item" and not 0.3 <= span <= 0.9:
        rep.warn(f"an item should be 0.4 to 0.8 across on the ground; this one is {span:.2f}")
    if kind == "item" and not held and hi[1] > 0.6:
        rep.warn(f"an item lies on the ground; this one is {hi[1]:.2f} tall")

    # ---- skin --------------------------------------------------------------
    skins = gltf.get("skins", [])
    animations = gltf.get("animations", [])
    parent = {}
    for i, n in enumerate(nodes):
        for c in n.get("children", []):
            parent[c] = i

    def world(i, locals_):
        m = locals_[i]
        while i in parent:
            i = parent[i]
            m = m_mul(locals_[i], m)
        return m

    rest_locals = [_node_local(n) for n in nodes]
    if len(skins) > 1:
        rep.error(f"expected at most one skin, found {len(skins)}")
    if not skins:
        if animations:
            rep.error("the file has animations but no skin")
        if "JOINTS_0" in attrs:
            rep.error("the mesh has joint attributes but the file has no skin")
        if extras.get("clips"):
            rep.error("the contract lists clips but the file has no animations")
        rep.summary["clips"] = []
        rep.summary["attach"] = sorted(extras.get("attach", {}))
        return rep

    skin = skins[0]
    joints = skin["joints"]
    rep.summary["joints"] = len(joints)
    rep.summary["joint_names"] = [nodes[j].get("name", "?") for j in joints]
    if len(joints) > MAX_JOINTS:
        rep.error(f"{len(joints)} joints is over the limit of {MAX_JOINTS}")
    names = rep.summary["joint_names"]
    if len(set(names)) != len(names):
        rep.error("joint names are not unique")
    all_names = [n.get("name") for n in nodes]
    if len(set(all_names)) != len(all_names) or None in all_names:
        rep.error("every node needs a unique name (clips and attachment points are found by name)")
    if "JOINTS_0" not in attrs or "WEIGHTS_0" not in attrs:
        rep.error("a skinned mesh needs JOINTS_0 and WEIGHTS_0")
        return rep
    vj = read_accessor(gltf, blob, attrs["JOINTS_0"])
    vw = read_accessor(gltf, blob, attrs["WEIGHTS_0"])
    bad_sum = bad_index = 0
    influences = 0
    used_joints = set()
    for js, ws in zip(vj, vw):
        if abs(sum(ws) - 1.0) > 1e-3:
            bad_sum += 1
        n = 0
        for j, w in zip(js, ws):
            if w > 0.0:
                n += 1
                used_joints.add(j)
                if j >= len(joints):
                    bad_index += 1
        influences = max(influences, n)
    if bad_sum:
        rep.error(f"{bad_sum} vertices have weights that do not sum to 1")
    if bad_index:
        rep.error(f"{bad_index} weights refer to a joint that does not exist")
        return rep
    rep.note(f"skinning: at most {influences} influence(s) per vertex" + (" (rigid)" if influences == 1 else ""))
    unused = [names[i] for i in range(len(joints)) if i not in used_joints]
    if unused:
        rep.note(f"joints that carry no vertices: {', '.join(unused)}")
    if "inverseBindMatrices" not in skin:
        rep.error("the skin has no inverse bind matrices")
        return rep
    ibm = [m_from_gltf(m) for m in read_accessor(gltf, blob, skin["inverseBindMatrices"])]
    if len(ibm) != len(joints):
        rep.error("the number of inverse bind matrices differs from the number of joints")
        return rep
    for k, j in enumerate(joints):
        prod = m_mul(world(j, rest_locals), ibm[k])
        if any(abs(prod[r][c] - (1.0 if r == c else 0.0)) > 1e-4 for r in range(4) for c in range(4)):
            rep.error(f"joint {names[k]!r}: the inverse bind matrix does not match the rest pose (the rest pose would deform the mesh)")
            break
    joint_set = set(joints)
    roots = [j for j in joints if parent.get(j) not in joint_set]
    if len(roots) != 1:
        rep.error(f"the skin must have one root joint, found {len(roots)}")
        return rep
    root = roots[0]

    def posed_points(locals_):
        mats = [m_mul(world(j, locals_), ibm[k]) for k, j in enumerate(joints)]
        out = []
        for p, js, ws in zip(positions, vj, vw):
            x = y = z = 0.0
            for j, w in zip(js, ws):
                if w > 0.0:
                    q = m_point(mats[j], p)
                    x, y, z = x + q[0] * w, y + q[1] * w, z + q[2] * w
            out.append((x, y, z))
        return out

    # ---- animations --------------------------------------------------------
    contract_clips = {c.get("name"): c for c in extras.get("clips", []) if isinstance(c, dict)}
    seen = set()
    clip_rows = []
    rest_root_t = tuple(nodes[root].get("translation", (0.0, 0.0, 0.0)))
    for anim in animations:
        name = anim.get("name")
        if not name:
            rep.error("an animation has no name (clips are found by name)")
            continue
        if name in seen:
            rep.error(f"two animations are named {name!r}")
        seen.add(name)
        spec = contract_clips.get(name)
        if spec is None:
            rep.error(f"animation {name!r} is not listed in the contract's clips")
            spec = {}
        loop = bool(spec.get("loop", False))
        rot, trans = {}, {}
        duration = 0.0
        ok = True
        for ch in anim["channels"]:
            target = ch["target"]
            node, path = target.get("node"), target["path"]
            s = anim["samplers"][ch["sampler"]]
            if s.get("interpolation", "LINEAR") != "LINEAR":
                rep.error(f"{name}: only LINEAR interpolation is used by the contract")
            times = [t[0] for t in read_accessor(gltf, blob, s["input"])]
            values = read_accessor(gltf, blob, s["output"])
            if len(times) != len(values) or not times:
                rep.error(f"{name}: a channel has {len(times)} times and {len(values)} values")
                ok = False
                continue
            if abs(times[0]) > 1e-6:
                rep.error(f"{name}: a channel on {nodes[node].get('name')!r} starts at t = {times[0]}, not 0")
            if any(times[i + 1] <= times[i] for i in range(len(times) - 1)):
                rep.error(f"{name}: key times are not strictly increasing")
            in_acc = accessors[s["input"]]
            if "min" not in in_acc or "max" not in in_acc:
                rep.error(f"{name}: a time accessor lacks min/max")
            duration = max(duration, times[-1])
            if path == "rotation":
                if node in rot:
                    rep.error(f"{name}: joint {nodes[node].get('name')!r} has two rotation channels")
                out_acc = accessors[s["output"]]
                if out_acc["componentType"] not in (FLOAT, SHORT):
                    rep.error(f"{name}: rotations must be float or normalised 16-bit")
                if any(abs(math.sqrt(q_dot(q, q)) - 1.0) > 2e-3 for q in values):
                    rep.error(f"{name}: joint {nodes[node].get('name')!r} has quaternions that are not normalised")
                rot[node] = (times, [q_norm(q) for q in values], values)
            elif path == "translation":
                trans[node] = (times, values, values)
            else:
                rep.error(f"{name}: {path} channels are not part of the contract")
            if node not in joint_set:
                rep.error(f"{name}: a channel targets {nodes[node].get('name')!r}, which is not a joint")
        if not ok:
            continue
        missing = [names[k] for k, j in enumerate(joints) if j not in rot]
        if missing:
            rep.error(f"{name}: no rotation keys for {', '.join(missing)} (every clip keys every joint)")
        if root not in trans:
            rep.error(f"{name}: the root joint's translation is not keyed")
        extra_t = [nodes[n].get("name") for n in trans if n != root]
        if extra_t:
            rep.error(f"{name}: only the root joint may be translated, also found {', '.join(extra_t)}")
        if "seconds" in spec and abs(spec["seconds"] - duration) > 1e-3:
            rep.error(f"{name}: the contract says {spec['seconds']} s, the keys end at {duration:.4f} s")
        for group in (rot, trans):
            for node, (times, _, raw) in group.items():
                if abs(times[-1] - duration) > 1e-5:
                    rep.error(f"{name}: the channel on {nodes[node].get('name')!r} ends at {times[-1]}, the clip at {duration}")
                if loop and raw[0] != raw[-1]:
                    rep.error(f"{name}: looping clip, but the last key of {nodes[node].get('name')!r} differs from its first")
        if root in trans:
            _, values, _ = trans[root]
            sway = max(max(abs(v[0] - rest_root_t[0]), abs(v[2] - rest_root_t[2])) for v in values)
            if sway > ROOT_SWAY_ERROR:
                rep.error(f"{name}: the root travels {sway:.2f} along the ground; clips animate in place")
            elif sway > ROOT_SWAY_WARN:
                rep.warn(f"{name}: the root sways {sway:.2f} along the ground")
        # pose the mesh at every key and see where its lowest point goes
        all_times = sorted({round(t, 6) for g in (rot, trans) for (ts, _, _) in g.values() for t in ts})
        lows = []
        reach = 0.0
        for t in all_times:
            locals_ = list(rest_locals)
            for k, j in enumerate(joints):
                tr = tuple(nodes[j].get("translation", (0.0, 0.0, 0.0)))
                q = tuple(nodes[j].get("rotation", Q_ID))
                if j in rot:
                    q = _sample(rot[j][0], rot[j][1], t, True)
                if j in trans:
                    tr = _sample(trans[j][0], trans[j][1], t, False)
                locals_[j] = m_trs(tr, q)
            pts = posed_points(locals_)
            lows.append(min(p[1] for p in pts))
            reach = max(reach, max(math.hypot(p[0], p[2]) for p in pts))
        if lows:
            if min(lows) < -0.05:
                rep.warn(f"{name}: the mesh dips to y = {min(lows):.3f}, below the ground")
            if loop and min(lows) > 0.08:
                rep.warn(f"{name}: the mesh never comes closer than {min(lows):.3f} to the ground (it floats)")
        clip_rows.append({"name": name, "seconds": duration, "keys": len(all_times), "loop": loop, "min_y": (min(lows), max(lows)) if lows else (0.0, 0.0), "reach": reach})
    for name in contract_clips:
        if name not in seen:
            rep.error(f"the contract lists clip {name!r} but the file has no such animation")
    rep.summary["clips"] = clip_rows

    # ---- attachment points -------------------------------------------------
    attach = extras.get("attach", {})
    for name, a in attach.items():
        if "node" in a and a["node"] not in all_names:
            rep.error(f"attach {name!r} names node {a['node']!r}, which is not in the file")
    rep.summary["attach"] = sorted(attach)
    return rep


_ = (UBYTE, USHORT, m_inverse, v_norm)

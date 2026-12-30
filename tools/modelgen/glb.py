"""Reads and writes binary glTF 2.0, in exactly the shape the model contract asks for.

File layout written by `write_model`:
  scene 0 (extras = the contract)
    node 0  "<name>"                     the one root node
      static model:  node 0 carries the mesh
      rigged model:  node 1 "<name>_mesh" (mesh + skin), node 2.. the joints
                     (the root joint is node 2), then attachment nodes
  one mesh, one primitive: POSITION f32, NORMAL f32, COLOR_0 u16 normalised
  (linear RGBA), JOINTS_0 u8, WEIGHTS_0 u8 normalised, u16 indices
  one material: white, roughness 0.9, metallic 0
  animations: per clip, a rotation channel for EVERY joint and a translation
  channel for the root joint, LINEAR. Rotations are 16-bit normalised
  quaternions (half the size of floats, 0.004 degrees of error). A joint that
  does not move in a clip gets two keys (start and end) instead of all of them.

The output is deterministic: same input, same bytes (no timestamps, fixed key
order, floats rounded to 32 bits before anything is derived from them).
"""

import json
import os
import struct

from .mesh import MeshError
from .vec import f32, m_to_gltf

GLB_MAGIC = 0x46546C67
CHUNK_JSON = 0x4E4F534A
CHUNK_BIN = 0x004E4942

BYTE, UBYTE, SHORT, USHORT, UINT, FLOAT = 5120, 5121, 5122, 5123, 5125, 5126
COMPONENT_FORMAT = {BYTE: "b", UBYTE: "B", SHORT: "h", USHORT: "H", UINT: "I", FLOAT: "f"}
COMPONENT_SIZE = {BYTE: 1, UBYTE: 1, SHORT: 2, USHORT: 2, UINT: 4, FLOAT: 4}
TYPE_COUNT = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}
ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER = 34962, 34963

GENERATOR = "modelgen (project art pipeline)"


class BufferBuilder:
    """Accumulates accessors into one binary buffer, each view aligned to 4 bytes."""

    def __init__(self):
        self.blob = bytearray()
        self.views = []
        self.accessors = []

    def add(self, elements, kind, component, target=None, normalized=False, minmax=False):
        n = TYPE_COUNT[kind]
        fmt = "<" + COMPONENT_FORMAT[component] * n
        self.blob += b"\0" * (-len(self.blob) % 4)
        offset = len(self.blob)
        for e in elements:
            self.blob += struct.pack(fmt, *e)
        view = {"buffer": 0, "byteOffset": offset, "byteLength": len(self.blob) - offset}
        if target is not None:
            view["target"] = target
        self.views.append(view)
        acc = {"bufferView": len(self.views) - 1, "componentType": component, "count": len(elements), "type": kind}
        if normalized:
            acc["normalized"] = True
        if minmax:
            stored = [struct.unpack(fmt, struct.pack(fmt, *e)) for e in elements]
            acc["min"] = [min(e[i] for e in stored) for i in range(n)]
            acc["max"] = [max(e[i] for e in stored) for i in range(n)]
        self.accessors.append(acc)
        return len(self.accessors) - 1


def _quat_i16(q):
    return tuple(int(round(max(-1.0, min(1.0, c)) * 32767.0)) for c in q)


def build_gltf(model, rotation_format="i16"):
    """-> (gltf dict, binary blob, arrays). `model` must have name and kind set."""
    if not model.name or not model.kind:
        raise MeshError("the model has no name/kind (build it through the registry, or set them)")
    rig = model.rig
    joint_index = rig.joint_index() if rig is not None else None
    arrays = model.mesh.build_arrays(joint_index, model.default_joint)
    if not arrays["indices"]:
        raise MeshError(f"{model.name}: the mesh has no triangles")
    if len(arrays["positions"]) > 65535:
        raise MeshError(f"{model.name}: more than 65535 vertices")

    buf = BufferBuilder()
    attributes = {
        "POSITION": buf.add(arrays["positions"], "VEC3", FLOAT, ARRAY_BUFFER, minmax=True),
        "NORMAL": buf.add(arrays["normals"], "VEC3", FLOAT, ARRAY_BUFFER),
        "COLOR_0": buf.add(arrays["colours"], "VEC4", USHORT, ARRAY_BUFFER, normalized=True),
    }
    if rig is not None:
        attributes["JOINTS_0"] = buf.add(arrays["joints"], "VEC4", UBYTE, ARRAY_BUFFER)
        attributes["WEIGHTS_0"] = buf.add(arrays["weights"], "VEC4", UBYTE, ARRAY_BUFFER, normalized=True)
    indices = buf.add([(i,) for i in arrays["indices"]], "SCALAR", USHORT, ELEMENT_ARRAY_BUFFER)

    material = {
        "name": "flat",
        "pbrMetallicRoughness": {"baseColorFactor": [1.0, 1.0, 1.0, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.9},
    }
    if model.double_sided:
        material["doubleSided"] = True

    nodes = [{"name": model.name}]
    gltf = {
        "asset": {"version": "2.0", "generator": GENERATOR},
        "scene": 0,
        "scenes": [{"name": model.name, "nodes": [0], "extras": model.contract(arrays)}],
        "nodes": nodes,
        "meshes": [{"name": model.name, "primitives": [{"attributes": attributes, "indices": indices, "material": 0, "mode": 4}]}],
        "materials": [material],
    }

    if rig is None:
        nodes[0]["mesh"] = 0
    else:
        mesh_node = 1
        first_joint = 2
        nodes.append({"name": model.name + "_mesh", "mesh": 0, "skin": 0})
        node_of = {j.name: first_joint + i for i, j in enumerate(rig.joints)}
        for j in rig.joints:
            t, r = rig.rest_local(j.name)
            nodes.append({"name": j.name, "translation": [f32(v) for v in t], "rotation": [f32(v) for v in r]})
        for a in rig.attachments:
            t, r = rig.attach_local(a)
            node_of[a.name] = len(nodes)
            nodes.append({"name": a.name, "translation": [f32(v) for v in t], "rotation": [f32(v) for v in r]})
        for j in rig.joints:
            kids = [node_of[c] for c in rig.children(j.name)] + [node_of[a.name] for a in rig.attachments if a.joint == j.name]
            if kids:
                nodes[node_of[j.name]]["children"] = kids
        nodes[0]["children"] = [mesh_node, node_of[rig.root]]
        ibm = buf.add([tuple(f32(v) for v in m_to_gltf(m)) for m in rig.inverse_bind_matrices()], "MAT4", FLOAT)
        gltf["skins"] = [
            {
                "name": model.name + "_skin",
                "joints": [node_of[j.name] for j in rig.joints],
                "skeleton": node_of[rig.root],
                "inverseBindMatrices": ibm,
            }
        ]
        animations = []
        for clip in model.clips:
            times, tracks, root = clip.bake(rig)
            t_all = buf.add([(f32(t),) for t in times], "SCALAR", FLOAT, minmax=True)
            t_ends = None
            samplers, channels = [], []

            def add_channel(node, path, values, kind, component, normalized):
                nonlocal t_ends
                constant = all(v == values[0] for v in values)
                if constant and len(values) > 2:
                    if t_ends is None:
                        t_ends = buf.add([(f32(times[0]),), (f32(times[-1]),)], "SCALAR", FLOAT, minmax=True)
                    time_acc, vals = t_ends, [values[0], values[-1]]
                else:
                    time_acc, vals = t_all, values
                out = buf.add(vals, kind, component, normalized=normalized)
                samplers.append({"input": time_acc, "output": out, "interpolation": "LINEAR"})
                channels.append({"sampler": len(samplers) - 1, "target": {"node": node, "path": path}})

            add_channel(node_of[rig.root], "translation", [tuple(f32(v) for v in p) for p in root], "VEC3", FLOAT, False)
            for j in rig.joints:
                if rotation_format == "i16":
                    add_channel(node_of[j.name], "rotation", [_quat_i16(q) for q in tracks[j.name]], "VEC4", SHORT, True)
                else:
                    add_channel(node_of[j.name], "rotation", [tuple(f32(v) for v in q) for q in tracks[j.name]], "VEC4", FLOAT, False)
            animations.append({"name": clip.name, "samplers": samplers, "channels": channels})
        if animations:
            gltf["animations"] = animations

    blob = bytes(buf.blob) + b"\0" * (-len(buf.blob) % 4)
    gltf["accessors"] = buf.accessors
    gltf["bufferViews"] = buf.views
    gltf["buffers"] = [{"byteLength": len(blob)}]
    return gltf, blob, arrays


def encode_glb(gltf, blob):
    text = json.dumps(gltf, separators=(",", ":"), ensure_ascii=True, allow_nan=False).encode("ascii")
    text += b" " * (-len(text) % 4)
    blob = bytes(blob) + b"\0" * (-len(blob) % 4)
    total = 12 + 8 + len(text) + 8 + len(blob)
    return b"".join(
        [
            struct.pack("<III", GLB_MAGIC, 2, total),
            struct.pack("<II", len(text), CHUNK_JSON),
            text,
            struct.pack("<II", len(blob), CHUNK_BIN),
            blob,
        ]
    )


def write_model(model, path, rotation_format="i16"):
    """Builds and writes the .glb. Returns (byte count, arrays)."""
    gltf, blob, arrays = build_gltf(model, rotation_format)
    data = encode_glb(gltf, blob)
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)
    return len(data), arrays


# ------------------------------------------------------------------ reading


def read_glb(path):
    """-> (gltf dict, binary chunk, problems). `problems` lists container-level
    faults (bad padding, wrong lengths) that do not stop reading."""
    with open(path, "rb") as f:
        data = f.read()
    problems = []
    if len(data) < 20:
        raise ValueError(f"{path}: too short to be a .glb")
    magic, version, length = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC or version != 2:
        raise ValueError(f"{path}: not a glTF 2.0 binary (.glb) file")
    if length != len(data):
        problems.append(f"header says {length} bytes, the file has {len(data)}")
    if len(data) % 4:
        problems.append("file length is not a multiple of 4")
    offset, gltf, blob, order = 12, None, b"", []
    while offset + 8 <= min(length, len(data)):
        size, kind = struct.unpack_from("<II", data, offset)
        chunk = data[offset + 8 : offset + 8 + size]
        if size % 4:
            problems.append(f"chunk at byte {offset} has a length that is not a multiple of 4")
        if kind == CHUNK_JSON:
            gltf = json.loads(chunk.decode("utf-8"))
            order.append("JSON")
        elif kind == CHUNK_BIN:
            blob = chunk
            order.append("BIN")
        offset += 8 + size
    if gltf is None:
        raise ValueError(f"{path}: no JSON chunk")
    if order[:1] != ["JSON"]:
        problems.append("the JSON chunk is not first")
    return gltf, blob, problems


def read_accessor(gltf, blob, index, raw=False):
    """-> list of tuples. Normalised integers are converted to floats unless raw=True."""
    acc = gltf["accessors"][index]
    if "sparse" in acc:
        raise ValueError("sparse accessors are not supported")
    view = gltf["bufferViews"][acc["bufferView"]]
    n = TYPE_COUNT[acc["type"]]
    fmt = "<" + COMPONENT_FORMAT[acc["componentType"]] * n
    size = struct.calcsize(fmt)
    stride = view.get("byteStride", size)
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    out = [struct.unpack_from(fmt, blob, start + i * stride) for i in range(acc["count"])]
    if acc.get("normalized") and not raw:
        scale = {BYTE: 127.0, UBYTE: 255.0, SHORT: 32767.0, USHORT: 65535.0}[acc["componentType"]]
        out = [tuple(max(c / scale, -1.0) for c in e) for e in out]
    return out

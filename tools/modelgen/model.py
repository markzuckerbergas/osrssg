"""Model: what a model module returns, and the registry that finds model modules.

A model lives in its own file, modelgen/models/<something>.py, and registers
one or more build functions:

    from modelgen import Model, MeshBuilder, shapes, register

    @register("crate", kind="object")
    def build():
        m = MeshBuilder()
        m.add(shapes.box(0.8, 0.8, 0.8, "wood", anchor="bottom"))
        return Model(m, notes="a plain crate")

Nothing else needs editing: `python3 -m modelgen build crate` finds the file by
scanning the models/ directory. The registered name is the output file name.
"""

import importlib
import os
import traceback

#: Triangle budget per kind of model.
BUDGETS = {"item": 150, "object": 400, "character": 700, "animal": 600}

#: Version of the contract written into the scene extras.
CONTRACT_VERSION = 2


class ModelError(Exception):
    pass


class Model:
    """Everything that goes into one .glb.

    mesh:    a MeshBuilder (every face bound to a joint when there is a rig).
    rig:     a Rig, or None for a static model.
    clips:   list of Clip (rig required).
    attach:  for STATIC models, named frames in model space the game may use:
             {"grip": {"translation": (x, y, z), "rotation": (x, y, z, w), "notes": "..."}}.
             Rigged models declare attachment NODES on the rig instead (Rig.attach).
    height:  written to the contract; measured from the mesh when None.
    icon_view: (yaw, pitch) in degrees for the inventory icon camera; see STYLE.md.
    held_scale: for items, the scale to draw the item at when a character holds it.
    footprint: (tiles along X, tiles along Z) the object occupies; default 1 x 1.
             An even number centres the model on a tile corner (a 4 x 4 house).
    default_joint: joint for faces that were not assigned (otherwise that is an error).
    extra:   any further JSON-able entries for the contract.
    """

    def __init__(
        self,
        mesh,
        rig=None,
        clips=(),
        attach=None,
        height=None,
        notes="",
        icon_view=None,
        held_scale=None,
        footprint=None,
        default_joint=None,
        double_sided=False,
        extra=None,
        name=None,
        kind=None,
    ):
        self.mesh = mesh
        self.rig = rig
        self.clips = list(clips)
        self.attach = dict(attach or {})
        self.height = height
        self.notes = notes
        self.icon_view = icon_view
        self.held_scale = held_scale
        self.footprint = footprint
        self.default_joint = default_joint
        self.double_sided = double_sided
        self.extra = dict(extra or {})
        self.name = name
        self.kind = kind
        if self.clips and rig is None:
            raise ModelError("clips need a rig")
        names = [c.name for c in self.clips]
        if len(set(names)) != len(names):
            raise ModelError(f"duplicate clip names: {names}")

    def contract(self, arrays):
        """The JSON stored in the scene extras."""
        ys = [p[1] for p in arrays["positions"]]
        xs = [p[0] for p in arrays["positions"]]
        zs = [p[2] for p in arrays["positions"]]
        height = self.height if self.height is not None else max(ys)
        c = {
            "contract": CONTRACT_VERSION,
            "name": self.name,
            "kind": self.kind,
            "height": round(height, 4),
            "up": "+Y",
            "forward": "+Z",
            "units_per_tile": 1.0,
            "bounds": {
                "min": [round(min(xs), 4), round(min(ys), 4), round(min(zs), 4)],
                "max": [round(max(xs), 4), round(max(ys), 4), round(max(zs), 4)],
            },
            "triangles": len(arrays["indices"]) // 3,
            "clips": [clip.contract() for clip in self.clips],
            "attach": {},
        }
        if self.rig is not None:
            for a in self.rig.attachments:
                t, r = self.rig.attach_local(a)
                c["attach"][a.name] = {
                    "node": a.name,
                    "joint": a.joint,
                    "translation": [round(v, 5) for v in t],
                    "rotation": [round(v, 6) for v in r],
                    "notes": a.notes,
                }
        for name, frame in sorted(self.attach.items()):
            c["attach"][name] = {
                "translation": [round(float(v), 5) for v in frame.get("translation", (0.0, 0.0, 0.0))],
                "rotation": [round(float(v), 6) for v in frame.get("rotation", (0.0, 0.0, 0.0, 1.0))],
                "notes": frame.get("notes", ""),
            }
        strides = [clip.stride for clip in self.clips if clip.stride is not None]
        if strides:
            c["stride"] = round(strides[0], 6)
        if self.icon_view is not None:
            c["icon_view"] = [float(self.icon_view[0]), float(self.icon_view[1])]
        if self.held_scale is not None:
            c["held_scale"] = float(self.held_scale)
        if self.footprint is not None:
            c["footprint"] = [int(self.footprint[0]), int(self.footprint[1])]
        if self.notes:
            c["notes"] = self.notes
        c.update(self.extra)
        return c


# ---------------------------------------------------------------- registry

_REGISTRY = {}  # name -> (kind, function, module name)
_IMPORT_ERRORS = {}  # module name -> traceback text
_DISCOVERED = False


def register(name, kind):
    """Decorator for a function that returns a Model. `name` becomes the file
    name (<name>.glb); `kind` picks the triangle budget: item (150), object
    (400), character (700), animal (600)."""
    if kind not in BUDGETS:
        raise ModelError(f"kind must be one of {', '.join(BUDGETS)}, not {kind!r}")
    if not name or any(ch not in "abcdefghijklmnopqrstuvwxyz0123456789_" for ch in name):
        raise ModelError(f"model name {name!r}: use lower-case letters, digits and underscores")

    def decorator(fn):
        if name in _REGISTRY and _REGISTRY[name][2] != fn.__module__:
            raise ModelError(f"model {name!r} is registered by both {_REGISTRY[name][2]} and {fn.__module__}")
        _REGISTRY[name] = (kind, fn, fn.__module__)
        return fn

    return decorator


def models_dir():
    return os.path.join(os.path.dirname(os.path.abspath(__file__)), "models")


def discover():
    """Imports every module in modelgen/models/ (files not starting with '_').
    A module that fails to import is reported and does not stop the others."""
    global _DISCOVERED
    if _DISCOVERED:
        return
    _DISCOVERED = True
    for entry in sorted(os.listdir(models_dir())):
        if not entry.endswith(".py") or entry.startswith("_"):
            continue
        module = f"{__package__}.models.{entry[:-3]}"
        try:
            importlib.import_module(module)
        except Exception:  # noqa: BLE001 - report and carry on with the other models
            _IMPORT_ERRORS[module] = traceback.format_exc()


def registry():
    discover()
    return dict(sorted(_REGISTRY.items()))


def import_errors():
    discover()
    return dict(_IMPORT_ERRORS)


def build_model(name):
    """Runs the registered build function and returns the finished Model."""
    reg = registry()
    if name not in reg:
        raise ModelError(f"no model named {name!r}. Known: {', '.join(reg) or '(none)'}")
    kind, fn, _ = reg[name]
    model = fn()
    if not isinstance(model, Model):
        raise ModelError(f"{name}: the build function must return a Model, got {type(model).__name__}")
    model.name = name
    model.kind = kind
    return model

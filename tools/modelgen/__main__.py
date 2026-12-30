"""Command line: python3 -m modelgen <command>

    list                         the registered models
    build <name>... | all        build models into assets/models/<name>.glb and validate them
          [--out DIR] [--float-rotations]
    validate <file.glb>...       check files against the contract  [--kind K] [--no-hidden-check]
    contract <file.glb>          print the contract stored in a file
    palette [--png FILE]         print the palette (and write a swatch sheet)
    selftest                     check the primitive shapes and the maths
"""

import json
import os
import sys
import time

from . import palette as pal
from .glb import read_glb, write_model
from .mesh import MeshError
from .model import BUDGETS, ModelError, build_model, import_errors, registry
from .rig import RigError
from .validate import validate


def default_out():
    here = os.path.dirname(os.path.abspath(__file__))
    return os.environ.get("MODELGEN_OUT") or os.path.normpath(os.path.join(here, "..", "..", "assets", "models"))


def cmd_list(_args):
    reg = registry()
    for name, (kind, _fn, module) in reg.items():
        print(f"{name:24s} {kind:10s} budget {BUDGETS[kind]:4d}  {module}")
    if not reg:
        print("(no models registered)")
    return _report_import_errors()


def _report_import_errors():
    errs = import_errors()
    for module, text in errs.items():
        print(f"\nERROR: {module} failed to import:\n{text}", file=sys.stderr)
    return 1 if errs else 0


def cmd_build(args):
    out_dir = default_out()
    rotation_format = "i16"
    names = []
    it = iter(args)
    for a in it:
        if a == "--out":
            out_dir = next(it, None)
            if out_dir is None:
                print("--out needs a directory", file=sys.stderr)
                return 2
        elif a == "--float-rotations":
            rotation_format = "f32"
        elif a.startswith("--"):
            print(f"unknown option {a}", file=sys.stderr)
            return 2
        else:
            names.append(a)
    reg = registry()
    failed = _report_import_errors() if "all" in names else 0
    if "all" in names:
        names = list(reg)
    if not names:
        print("build what? Give model names or `all`. Known: " + (", ".join(reg) or "(none)"), file=sys.stderr)
        return 2
    for name in names:
        path = os.path.join(out_dir, name + ".glb")
        started = time.perf_counter()
        try:
            model = build_model(name)
            write_model(model, path, rotation_format)
        except (ModelError, MeshError, RigError, KeyError, ValueError) as e:
            print(f"{name}: BUILD FAILED: {e}", file=sys.stderr)
            failed = 1
            continue
        rep = validate(path)
        print(rep.format())
        for note in dict.fromkeys(model.mesh.notes):
            print(f"  note: {note}")
        print(f"  wrote {path} ({time.perf_counter() - started:.2f} s)")
        if not rep.ok:
            failed = 1
    return failed


def cmd_validate(args):
    kind = None
    hidden = True
    files = []
    it = iter(args)
    for a in it:
        if a == "--kind":
            kind = next(it, None)
        elif a == "--no-hidden-check":
            hidden = False
        elif a.startswith("--"):
            print(f"unknown option {a}", file=sys.stderr)
            return 2
        else:
            files.append(a)
    if not files:
        print("validate what? Give .glb files.", file=sys.stderr)
        return 2
    failed = 0
    for path in files:
        rep = validate(path, kind, hidden)
        print(rep.format())
        if not rep.ok:
            failed = 1
    return failed


def cmd_contract(args):
    if len(args) != 1:
        print("contract takes one .glb file", file=sys.stderr)
        return 2
    gltf, _, _ = read_glb(args[0])
    print(json.dumps(gltf["scenes"][0].get("extras", {}), indent=2))
    return 0


def cmd_palette(args):
    names = list(pal.PALETTE)
    for name in names:
        lin = pal.linear(name)
        print(f"{name:18s} {pal.PALETTE[name]}  linear ({lin[0]:.4f}, {lin[1]:.4f}, {lin[2]:.4f})")
    if "--png" in args:
        from .png import write_png

        path = args[args.index("--png") + 1]
        cols, cell, gap = 10, 48, 4
        rows = (len(names) + cols - 1) // cols
        w, h = cols * (cell + gap) + gap, rows * (cell + gap) + gap
        img = [bytearray([40, 44, 52, 255] * w) for _ in range(h)]
        for i, name in enumerate(names):
            r, g, b, _ = pal.srgb(name)
            px = bytes([int(round(r * 255)), int(round(g * 255)), int(round(b * 255)), 255])
            x0, y0 = gap + (i % cols) * (cell + gap), gap + (i // cols) * (cell + gap)
            for y in range(y0, y0 + cell):
                img[y][x0 * 4 : (x0 + cell) * 4] = px * cell
        write_png(path, w, h, img)
        print(f"wrote {path} ({cols} per row, in the order printed above)")
    return 0


def cmd_selftest(_args):
    from .selftest import run

    return run()


COMMANDS = {
    "list": cmd_list,
    "build": cmd_build,
    "validate": cmd_validate,
    "contract": cmd_contract,
    "palette": cmd_palette,
    "selftest": cmd_selftest,
}


def main(argv):
    if len(argv) < 2 or argv[1] in ("-h", "--help", "help") or argv[1] not in COMMANDS:
        print(__doc__.strip())
        return 0 if len(argv) > 1 and argv[1] in ("-h", "--help", "help") else 2
    return COMMANDS[argv[1]](argv[2:])


if __name__ == "__main__":
    sys.exit(main(sys.argv))

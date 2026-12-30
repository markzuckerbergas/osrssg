"""modelgen: the project's code-only pipeline for low-poly models.

    cd tools
    python3 -m modelgen list
    python3 -m modelgen build tree
    python3 -m modelgen build all
    python3 -m modelgen validate ../assets/models/tree.glb

A model is one Python file in modelgen/models/. tools/README.md has the contract
between a model and the game.
"""

from . import palette, shapes, vec
from .mesh import DEFAULT_VARY, Face, MeshBuilder, MeshError, swap_side
from .model import BUDGETS, Model, ModelError, build_model, register, registry
from .rig import EASINGS, Clip, Pose, Rig, RigError, skinned_points

__all__ = [
    "BUDGETS",
    "Clip",
    "DEFAULT_VARY",
    "EASINGS",
    "Face",
    "MeshBuilder",
    "MeshError",
    "Model",
    "ModelError",
    "Pose",
    "Rig",
    "RigError",
    "build_model",
    "palette",
    "register",
    "registry",
    "shapes",
    "skinned_points",
    "swap_side",
    "vec",
]

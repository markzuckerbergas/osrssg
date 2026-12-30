# Model tools

Two tools keep models honest:

- `tools/gltf_tool.py` (Python 3, standard library only) inspects a `.glb` and builds the game-ready player model.
- `examples/model_viewer.rs` renders any `.glb` off-screen, posed by a named clip, and writes PNG frames. No window opens and it exits by itself.

## Before shipping: where the player mesh comes from

`assets/models/player.glb` is built from `assets/player.glb`, and it is the same mesh: same 463 triangles, same colours. That source file looks like an export from a commercial game client rather than a model made for this project (its mesh node is named like an exporter's dump, and every colour is an exact n/255 value). The project rule is own or properly licensed models only, so treat the current player model as a **temporary stand-in** until the owner has either confirmed the licence or replaced the mesh with an original one.

Nothing else depends on this mesh. The contract, the viewer and the clip generator work on any character rigged with Mixamo bone names, so swapping it is one rebuild.

## Model contract

Every character model the game loads should follow this. Gameplay code relies on it and on nothing else about the file.

| | |
|---|---|
| Format | binary glTF 2.0 (`.glb`), one scene, one root node |
| Units | 1.0 = one tile. Spawn the scene at scale 1.0 |
| Up / facing | +Y up, the character faces **+Z** (the glTF convention; `Quat::from_rotation_y(dir.x.atan2(dir.z))` turns it towards `dir`). Left side is +X |
| Origin | on the ground, directly below the hips, in the standing pose. In `Idle` and in the stance half of `Walk` the lowest foot vertex is within 1 mm of y = 0 on every key (up to 4 mm between keys) |
| Height | player: 1.70 from sole to top of head, standing straight. `Idle` breathes between 1.695 and 1.698 |
| Mesh | one primitive, one material. Flat colours live in `COLOR_0` (linear RGBA, multiplied into the white base colour by Bevy's `StandardMaterial`) |
| Skin | deform bones only, at most 4 influences per vertex |
| Clips | found by **name**, never by index: `Idle`, `Walk` (later `Mine`, `Chop`, `Attack`, `Die`, ...) |
| Loop rule | a looping clip starts at t = 0 and its last keyframe equals its first, value for value. Play it with `.repeat()` |
| Channels | every clip keys the rotation of every bone and the translation of the hips, so switching or blending clips never leaves a stale bone |
| Root motion | none. Clips animate in place; the hips never travel along Z. The game moves the unit |
| Rest pose | the node transforms are the original bind pose (a mid-stride stance for the player). It is not a game pose: always play a clip |

### Walk speed

`Walk` lasts **0.7 s** and covers a stride of **1.4 world units** per cycle (two steps of 0.7), so at playback speed 1.0 the feet match a unit moving at **2.0 units per second**. For any other movement speed:

```
playback_speed = movement_speed / (stride / duration) = movement_speed / 2.0
```

Right heel strike is at t = 0, left heel strike at t = 0.35. Each foot is on the ground for 55 % of the cycle.

### The contract inside the file

The same numbers are stored in the `extras` of the file's scene:

```json
{"contract":1,"height":1.7,"up":"+Y","forward":"+Z","units_per_tile":1.0,
 "clips":{"Idle":{"loop":true,"duration":3.2},
          "Walk":{"loop":true,"duration":0.7,"stride":1.4,"speed":2.0}}}
```

Bevy 0.20 exposes them as a `GltfSceneExtras` component (a JSON string in `.value`). It is **not** on the entity you spawn the scene on: it is on that entity's child, the scene's own root, which is named after the scene (`Player`). Find it through `Children`, or with a query on `GltfSceneExtras`. The viewer prints where it found it (`scene extras: on entity ...`), which is how this was checked.

### Wiring it into the game

- **Blend between clips.** Jumping from `Idle` to `Walk` moves some vertices by up to 0.5 units in one frame. Cross-fade over about 0.15 s. Every clip keys every bone, so blending is safe.
- **Drive `Walk` from the real speed.** Set the playback speed from the distance the unit actually covers per second (the formula above), not from a constant, so diagonal tile moves and slowdowns do not slide the feet.
- **Left and right are not mirror images.** The source rig has legs of different lengths and feet turned out by different angles. The tool evens out the leg lengths with a constant 3.4 degree pelvis roll; the rest goes away with a symmetric mesh.

## Commands

Run from the repository root.

```sh
# What is in a file (counts, clips, size, entities per spawned instance)
python3 tools/gltf_tool.py inspect assets/models/player.glb

# Rebuild the player model from the raw export
python3 tools/gltf_tool.py build-player assets/player.glb assets/models/player.glb

# List the clips in a model
cargo run --example model_viewer -- assets/models/player.glb --list

# Preview: 8 evenly spaced phases of Walk, side view and the game's isometric view,
# single frames plus one contact sheet per view
cargo run --example model_viewer -- assets/models/player.glb \
    --clip Walk --phases 8 --views side,iso --sheet --out /tmp/model_frames

# Judge the motion: every frame of one cycle at 30 fps, plus a page that plays them in a loop
cargo run --example model_viewer -- assets/models/player.glb \
    --clip Walk --fps 30 --views side,iso --out /tmp/model_frames
open /tmp/model_frames/player_Walk_side_flipbook.html

# Rest pose of any file (no --clip), here the raw export at the size of the rebuilt model
cargo run --example model_viewer -- assets/player.glb --scale 0.025808 --views side,front,iso --out /tmp/model_frames
```

Viewer options: `--clip NAME`, `--times a,b,c` or `--phases N` or `--fps F`, `--views side,iso,front,back,top`, `--out DIR`, `--prefix NAME`, `--size N`, `--scale S`, `--frame-height H`, `--sheet`, `--culling`, `--list`. Files are named `<prefix>_<clip|rest>_<view>_<index>.png`. The side view looks at the character's right side, so +Z (forward) points to the right of the picture. The ground tiles in the picture are 1 x 1 world units with their top at y = 0.

What the viewer does not do:

- It needs a GPU (it renders with the same Bevy renderer as the game) and produces stills. `--fps` with the flipbook page is the way to see motion.
- By default it turns frustum culling off so a model is always drawn. Pass `--culling` to keep the bounds the loader computed, which shows whether a model would be culled in the game.
- Every wait for the GPU times out after 5 s and the whole run after 60 s; either ends the program with an error.

## What `build-player` does

Input: `assets/player.glb`, the raw Blender export (330 primitives and materials, a 98-joint control rig, four clips that do not loop). Output: `assets/models/player.glb`.

1. Merges every primitive into one and writes each face's old material colour into `COLOR_0` (8-bit when that reproduces the source colours, otherwise 16-bit). One white material keeps the shared settings (double sided, metallic 0, roughness 1, no specular).
2. Keeps the 22 bones that carry vertex weight (plus any ancestors they need) and drops control bones, widget nodes and the second scene root. Local transforms are recomputed from world matrices, so a deform bone that hung under a dropped bone would keep its place.
3. Bakes scale and origin: vertex positions, joint translations and inverse bind matrices are transformed together, so the rest pose is the source rest pose, only scaled and moved.
4. Replaces the old clips with `Idle` and `Walk`, generated from the constants at the top of the `build-player` section.
5. Measures the walk it authored and prints a report. If a check fails it **writes nothing** and says what to change.

The output is deterministic on one machine (same bytes whatever the hash seed or working directory). Across operating systems or Python builds the last bits of `sin`/`cos` can differ, so do not compare bytes between machines in CI; compare `inspect` output or renders.

### The checks

All contact measurements are taken on the skinned foot vertices at the keys written to the file, not on the points the generator steers.

| Check | Limit | Player model today |
|---|---|---|
| Knee bend in the middle third of the stance (a crouch check) | 18 degrees | 16 (left), 14 (right) |
| A planted vertex slides against the ground, per key | 0.006 | 0.001 |
| The foot floats above or sinks below the ground while planted | 0.006 | 0.0005 |
| The foot drags along the ground after toe-off | 0.006 | 0 |

The report also gives the knee bend at heel strike, during loading, at toe-off and in swing, the hip height range, and the swing clearance.

### How the clips are made

Nothing assumes a bone's local axes. A pose is described as world-space rotations on top of each bone's rest orientation and converted to local rotations through the rest pose. Legs use two-bone IK towards ankle targets.

- **Feet.** The foot rolls without slipping: about the lowest heel vertex while the toes are up, about the toe joint while the heel rises, and over the tip of the toes just before it leaves. Its height comes from the lowest foot vertex at that angle, so the planted part sits on the ground.
- **Hips.** The hips ride a smooth wave, once per step, fitted from below to the height the legs can reach. That keeps the standing knee near straight. The trailing leg is made to keep some bend at toe-off, so the knee does not snap straight and back.
- **Standing.** The two legs differ in length; a constant pelvis roll evens them out so both knees are equally straight.

### Adding or changing a clip

1. Write a pose method on `Character` that takes a time in seconds and returns `(hips_position, deltas)`, like `idle_pose` and `walk_pose`. Use `leg_deltas` to keep feet planted.
2. Add one entry to the `clips` list in `_build_player` (name, duration, key rate, pose function, loop flag, extra contract fields). The contract in the file is built from that list.
3. Rebuild, then check it with the viewer from the side and iso views.

To change the walk, edit the `WALK_*` constants. `WALK_DURATION` sets the stride (`WALK_SPEED * WALK_DURATION`). A longer stride asks more of the legs: at 0.8 s (stride 1.6) this character still passes the checks, but it dips more on every step (the hips travel 6.7 cm up and down instead of 4.2, and the knee bends 33 degrees instead of 27 as the weight comes onto it). `TARGET_HEIGHT` is the other lever: the game used to show this character just under 2.0 tall (scale 0.03), and at 1.95 a 1.6 stride walks as well as the 1.4 stride does at 1.70.

### What `build-player` needs

A file with one skinned mesh, rigged with Mixamo bone names (`mixamorig:Hips`, `LeftUpLeg`, ...), facing +Z, in its bind pose, with flat-coloured untextured materials that differ only in base colour, and at most 4 bone influences per vertex. Anything else stops the build with a message. For a model authored in Blender with its own clips, skip `build-player`: export to the contract above and check it with `inspect` and the viewer.

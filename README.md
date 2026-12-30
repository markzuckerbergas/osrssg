# Old School RuneScape Strategy Game (OSRSSG)

A real-time strategy game that merges the immersive world of Old School RuneScape with the gameplay mechanics of strategy games like Age of Empires 2.

## 🎮 Game Features

- **Precise Unit Selection**: Left-click anywhere on a character (legs, torso, head) to select them
- **AoE2-Style Tile-Based Selection**: Drag to create a selection box that selects units based on their tile positions (inspired by Age of Empires 2)
  - Uses tile-based logic for precise, predictable selection
  - Consistent with the grid-based movement system
  - Perfect for OSRS-style tile interaction combined with RTS precision
- **Movement Commands**: Right-click to move selected units  
- **Enhanced Camera System**: Classic RTS-style view with multiple control options
  - **Arrow Keys**: Manual camera movement (left/right/up/down in world coordinates)
  - **Edge Scrolling**: Move camera by moving mouse to screen edges
  - **Camera Bounds**: Prevents camera from moving too far from action area
  - **Fixed Zoom**: Standard zoom level for optimal gameplay visibility
  - **Minimap**: Bottom-right overlay showing game area, player positions, and camera viewport (Press M to toggle)
- **Smooth Animations**: Walking and idle animations for units

## 🛠️ Technology Stack

- **Engine**: [Bevy Engine](https://bevy.org/) 0.20 (Rust game engine)
- **Graphics**: 3D rendering with isometric camera projection
- **Assets**: GLTF models with embedded animations

## 🚀 Quick Start

### Prerequisites

1. Install Rust 1.97.1 or newer (required by Bevy 0.20): [rustup.rs](https://rustup.rs/)
2. Clone this repository

### Running the Game

```bash
# For faster compilation during development
cargo run --features bevy/dynamic_linking

# Or just run normally
cargo run
```

Start the game through `cargo run`. A binary started directly from `target/` looks for `assets/` next to itself and logs errors; set `BEVY_ASSET_ROOT` to the repository folder in that case.

To check a change without playing, let the game take a picture of itself (native only):

```bash
cargo run -- --shot out.png   # runs 120 frames, saves a 1280x720 PNG, exits
```

`--shot` opens no window: the game renders into an image, so the picture does not depend on the display being on or unlocked. The exit code is 0 only if the file was written and is not blank. A file already at that path is deleted first.

### Controls

- **Arrow Keys**: Move camera around the map (left/right/up/down in world coordinates)
- **Mouse Edge Scrolling**: Move mouse to screen edges to scroll camera
- **Left Click**: Select a unit (click anywhere on the character model)
- **Left Click + Drag**: Create a selection box to select multiple units
- **Right Click**: Move selected unit(s) to clicked location
- **M Key**: Toggle minimap visibility

## 📁 Project Structure

One crate: a library with the game and a thin binary that configures Bevy.

```
src/
├── main.rs              # DefaultPlugins configuration, the two plugins, error handler
├── shot.rs              # the --shot option of the binary (native only)
├── lib.rs               # FrameSet, SimSet, SIM, sim_plugin(), view_plugin()
└── legacy/              # the original systems, being replaced piece by piece
    ├── mod.rs           # legacy::sim() and legacy::view(): every system registered in a chain
    ├── types.rs         # components, messages and resources the legacy systems share
    ├── setup.rs         # scene, camera, lights, units, obstacles
    ├── spawn_resources.rs
    ├── input.rs         # selection and orders
    ├── movement.rs
    ├── gathering.rs
    ├── camera.rs
    ├── animation.rs
    ├── minimap.rs
    └── ui.rs            # inventory panel
tests/smoke.rs           # headless: sim_plugin builds and runs
tests/legacy.rs          # headless: the whole game without a window; the chains and what they fix
examples/model_viewer.rs # off-screen model renderer (see tools/README.md)
tools/                   # model tools
web/
├── index.html           # loader page with the game canvas
├── build.sh             # builds the web bundle into web/pkg and web/assets
├── assets.txt           # the asset files the web bundle may contain
└── tools/               # local static server and headless-Chrome check
```

### Key Concepts

- `sim_plugin` holds everything a headless test needs; `view_plugin` holds everything that needs a window. `main.rs` adds both.
- Systems run in ordered sets. Per frame: `FrameSet::Input`, then the simulation (`SimSet::Orders`, `Plan`, `Move`, `Economy`, `Activity`), then `FrameSet::Camera` and `FrameSet::Present`. Inside a set, systems are registered as one explicit `.chain()`, so each sees the commands of the one before it.
- Errors: a system that hits a state that should be impossible returns an error. Debug builds and tests panic on it; release builds log it and keep running. A real panic stays a panic in every build.

## 🎯 For New Developers

### Understanding the Code

1. **Start with `lib.rs`**: the sets and the two plugins
2. **Then `legacy/mod.rs`**: which system runs in which set, and in what order
3. **Look at `legacy/setup.rs`**: how the scene is built
4. **Check `legacy/input.rs` and `legacy/movement.rs`**: how orders are given and carried out

### Key Learning Resources

- [Bevy Book](https://bevy-cheatbook.github.io/) - Comprehensive Bevy guide
- [ECS Pattern](https://bevy-cheatbook.github.io/programming/ecs.html) - Understanding Entity-Component-System
- [Rust Book](https://doc.rust-lang.org/book/) - Learning Rust programming

## 📝 Development

### Checks

Run these before every commit. CI (`.github/workflows/ci.yml`) runs the same commands on the newest stable Rust and also builds the web bundle. It runs for pull requests and for pushes to `main`, and can be started by hand for any branch from the Actions tab.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Fast Compilation

For faster development, use dynamic linking:
```bash
cargo run --features bevy/dynamic_linking
```

## 🌐 Web Build

### Prerequisites

```bash
# The wasm target (rust-toolchain.toml already asks rustup for it)
rustup target add wasm32-unknown-unknown

# wasm-bindgen CLI. Its version must equal the wasm-bindgen version in Cargo.lock;
# web/build.sh checks this and stops with the right install command if it does not.
cargo install wasm-bindgen-cli --version 0.2.131 --locked

# Optional: wasm-opt, part of binaryen. Used when it is on PATH; about 14% smaller .wasm.
brew install binaryen  # macOS
# or apt install binaryen  # Ubuntu
```

### Building

```bash
web/build.sh
```

The script builds with the `wasm-release` profile (size-optimised, `panic = "abort"`), runs `wasm-bindgen` and `wasm-opt -Oz`, writes the module and its JS glue to `web/pkg/`, copies the files listed in `web/assets.txt` to `web/assets/`, and prints the raw and gzip size of the `.wasm`. Both output folders are git-ignored. Native `cargo build --release` uses a separate profile that optimises for speed.

With cargo 1.101 or newer the script also passes `trim-paths = "all"`, which keeps the folder names of the build machine out of the `.wasm`. An older cargo builds without it and the script says so; do not publish that build.

### Running it locally

```bash
python3 web/tools/serve.py web 8080    # then open http://localhost:8080
```

`web/tools/serve.py` is a small static server that answers like GitHub Pages (gzip, `application/wasm`, short cache lifetime). Any static file server works.

To check the page without opening a browser window, `web/tools/cdp_run.mjs` (Node 22 or newer, no npm packages) loads it in headless Chrome, waits for the loader's boot report, keeps the page running for `SETTLE_MS` more (3 seconds unless set), and exits non-zero on a timeout or on any error in the console up to then:

```bash
SCREENSHOT=page.png SETTLE_MS=5000 node web/tools/cdp_run.mjs http://127.0.0.1:8080/
```

### Build size and speed

One row per stage of the rebuild, measured on the output of `web/build.sh` (`web/pkg/game_bg.wasm`, sizes in bytes). The benchmark columns are filled in once the benchmark exists.

| Stage | wasm raw | gzip -9 | gzip -5 (about what GitHub Pages transfers) | Native bench | Browser bench |
|---|---:|---:|---:|---|---|
| Before the rebuild (commit 3f8b3f5, old release profile, no `wasm-opt`; from an earlier size study) | 27,907,607 | 7,667,869 | 7,797,192 | - | - |
| 1 skeleton | 24,034,760 | 7,586,410 | 7,699,996 | - | - |

### Deployment

CI builds the web bundle and prints its size. It uploads and deploys nothing. The live demo is published by hand from the `web` branch.

## 🤝 Contributing

1. **Code Style**: Follow Rust conventions and add comments for complex logic
2. **Testing**: Run the checks above, then try your change with `cargo run`
3. **Documentation**: Update README if adding new features
4. **Modularity**: Keep systems focused on single responsibilities

## 🎯 Next Steps & TODOs

### Immediate Improvements
- [x] Multiple unit selection (AoE2-style tile-based drag selection box)
- [ ] Unit health and combat system
- [x] Resource gathering mechanics
- [ ] Building construction

### Camera Enhancements
- [x] Edge scrolling (move camera when mouse near screen edge)
- [x] Minimap for navigation
- [x] Camera bounds (prevent moving too far from action)

### Gameplay Features
- [ ] Different unit types (workers, soldiers, etc.)
- [ ] Fog of war
- [ ] AI opponents
- [ ] Save/load game state

## 📖 Web Demo

See the live demo: [https://markzuckerbergas.github.io/osrssg/](https://markzuckerbergas.github.io/osrssg/)

The web build source is available in the `web` branch.





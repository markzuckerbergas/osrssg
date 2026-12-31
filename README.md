# Old School RuneScape Strategy Game (OSRSSG)

A real-time strategy game that merges the immersive world of Old School RuneScape with the gameplay mechanics of strategy games like Age of Empires 2.

You control two characters, Emilio and José. Each has its own bag, health and skills; the house in the middle is the bank they share.

## 🎮 The game

- **Smith**: pick up the pickaxe, mine copper and tin, smelt them into bars in the furnace, and make a bronze sword at the anvil. With more practice, fetch iron and coal from far away and forge an iron sword, hatchet and pickaxe.
- **Cook**: pick up the hatchet, chop trees for logs, beat one of the cows behind the house for meat, and cook it over the logs at the fire. A meal restores health; a beginner burns some.
- **Tools**: trees need a hatchet, rocks need a pickaxe. The map starts with one of each, in bronze, and they can change hands through the bank. Iron ones gather more often; the best tool and weapon in the bag are used by themselves.
- **The land**: trees stand in woods, and ore lies in mining sites up in low hills. Copper and tin are close to the house. Coal (Mining 5) and iron (Mining 7) grow only in three fields far out, and a pack of wolves lives in each.
- **Nothing comes back**: a felled tree, an empty rock and a dead animal are gone for good, and the ground where they stood is open. There are three more herds of cows further out.
- **Skills**: Woodcutting, Mining, Smithing, Cooking, Attack, Strength and Defence, up to level 40. A higher level gathers more often, works faster, burns less and hits harder.
- **Combat**: a swing first rolls whether it lands (Attack against Defence) and then for how much (Strength and weapon). Cows hit back; wolves attack whoever comes close and give up when they are led too far from home. A gatherer that is attacked defends itself and then goes back to work. A character at 0 health wakes up in front of the house after ten seconds and keeps its bag.
- **Menu**: the game opens with a title menu. *How to play* shows seven short lessons, acted out by the game's own models. `Esc` pauses.
- **Saving**: the game saves itself every five seconds and when the menu opens: in the browser's local storage, or natively in `save.json` in the folder it was started from. *Continue* goes on from there. Orders are not saved, so everybody wakes up idle.
- **Voices**: Emilio and José answer when they are chosen or get an order, with a line for each kind of work once it is recorded (`tools/README.md`). The sound can be switched off in the menu.
- **Music**: quiet tunes with pauses between them, by Kevin MacLeod; see `assets/music/CREDITS.md`. It has a button of its own in the menu.
- **Sounds**: tools, fights, animals, the furnace and the fire, birds and wind. What happens far from the middle of the screen is quieter. They are real recordings in the public domain, listed in `assets/sounds/SOURCES.md`.
- **Exploring**: the map starts black. Characters and buildings see a few tiles around them, and what they have seen stays on the map. Where nobody looks at the moment it is grey: trees and rocks show as they were last seen, and animals are hidden.
- **Helpers**: a full gatherer walks to the bank and returns by itself, moves on when a tree or rock is used up, a station fetches its materials from the bank, and a badly hurt character eats a meal from the bag.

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

| | |
|---|---|
| Left-click, or drag a box | select (Shift adds) |
| Right-click | walk, gather, pick up, craft, attack or bank, depending on what is there |
| `1`, `2`, or a card on the left | select a character; again: look there |
| `A` / `S` | select both / stop |
| Arrow keys, middle-drag, minimap | move the camera |
| `Esc`, or the button under the goals | menu |
| `Space` / wheel / `M` | look at the selected character / zoom / hide the minimap |
| Bag: left / right-click | eat / put all of that kind into the bank |
| Bank: left / right-click | fetch one / as many as fit |
| Furnace and anvil: right-click | open the list of things to make; there, left / right-click makes one / as many as possible |

## 📁 Project Structure

```
src/
├── main.rs         # window, engine set-up, error handler
├── shot.rs         # --shot
├── bench.rs        # --bench and ?bench=
├── sim/            # the game without a window; knows nothing about view/
│   ├── mod.rs      # sim_plugin: the systems and their order, Feedback, Milestones
│   ├── defs.rs     # every number and name: items, nodes, recipes, buildings, units
│   ├── world.rs    # the map: what stands where; what is used up is cleared away
│   ├── terrain.rs  # the height of the ground
│   ├── grid.rs     # blocked cells, who holds which cell
│   ├── nav.rs      # path search, spreading a group over cells
│   ├── units.rs    # tile movement
│   ├── orders.rs   # IssueOrder and UnitOrder; errands
│   ├── work.rs     # gathering and crafting
│   ├── combat.rs   # hits, health, food
│   ├── items.rs    # bags, the bank, items on the ground
│   ├── skills.rs   # experience and levels
│   ├── save.rs    # a game as text and back
│   └── vision.rs   # what is seen now and what was ever seen
└── view/           # draws sim/ and turns clicks into orders
    ├── visuals.rs  # which model a thing has, animations, what is in the hand
    ├── pointer.rs  # mouse and keyboard
    ├── hud.rs, overlay.rs, minimap.rs
    ├── menu.rs    # title and pause menu; starting, loading, autosave
    ├── lessons.rs # "How to play": scenes as data, and their stage
    ├── storage.rs # local storage or file
    ├── mixer.rs   # ?mix: sliders for the volumes
    ├── voices.rs  # who says what, and when
    ├── music.rs   # which tune plays, and when
    ├── sounds.rs  # every other sound, and how loud it is
    ├── fog.rs      # black, grey and clear
    └── camera.rs, ground.rs
tests/game.rs       # the whole loop played headless, and random orders
tools/, examples/   # models from code, model viewer (tools/README.md)
web/                # loader page, build script, local server, headless-Chrome check
```

### Key Concepts

- The simulation runs 20 times a second, whatever the frame rate. It has no access to the mouse, the clock or the screen: a run depends only on the map seed and the orders, which is what makes the tests exact.
- Everything a unit is told goes through one `IssueOrder` message, and everything it is doing is one `UnitOrder`. A new order replaces the old one as a whole.
- A unit holds one tile and reserves the next before it steps. The view blends between ticks, so motion is smooth.
- The simulation reports with `Feedback` messages (hits, level-ups, refusals); the view shows them.
- Errors: a system that hits a state that should be impossible returns an error. Debug builds and tests panic on it; release builds log it and keep running.

### Adding things

- **An item**: a line in `ItemId` and its entry in `defs.rs`, a model, an icon, and both files in `web/assets.txt`.
- **A recipe or a station**: `RecipeId` and `BuildingKind` in `defs.rs`, a place in `BUILDINGS` in `world.rs`.
- **Voices**: one recording per character, cut by `tools/voices.py`; see `tools/README.md`.
- **A sound**: its recordings in `tools/sounds.py`, an `Effect` in `sounds.rs` and what sets it off there.
- **Volumes**: put `?mix` at the end of the page's address to try them out while playing. What you like goes into `def()` in `sounds.rs`, `MASTER` there and `VOLUME` in `voices.rs` and `music.rs`.
- **A lesson**: an entry in `lesson()` in `lessons.rs`: who is on the stage and what happens when.
- **Balance**: only `defs.rs`, and the formulas at the top of `combat.rs` and `skills.rs`.

The compiler points out every table a new entry is missing from, and tests check that its files exist.

## 🎯 For New Developers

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

`cargo run --release -- --bench 200`, or `?bench=200` at the end of the page's address, runs a larger map with 200 extra characters walking about, and logs a line that starts with `BENCH` after 14 seconds. To measure a browser beyond the display's refresh rate, start it without a frame limit:

```bash
CHROME_FLAGS='--disable-frame-rate-limit --disable-gpu-vsync' SETTLE_MS=14500 SHOW_LOGS=60 \
  node web/tools/cdp_run.mjs 'http://127.0.0.1:8080/?bench=200' | grep BENCH
```

Sizes in bytes, frame times in headless Chrome on an Apple M4 Pro (median / 95th percentile). A native run there stays at the display's 120 Hz with 200 units.

| Version | wasm raw | gzip -5 (about what GitHub Pages transfers) | 20 units | 200 units |
|---|---:|---:|---|---|
| Before the rebuild (3f8b3f5) | 27,907,607 | 7,797,192 | - | - |
| Skeleton (51ca7fc) | 24,034,760 | 7,699,996 | - | - |
| The game loop | 20,918,535 | 6,517,902 | 1.5 / 2.0 ms | 4.9 / 5.3 ms |
| Exploration and fog | 20,960,614 | 6,536,607 | 2.0 / 2.5 ms | 5.6 / 6.0 ms |
| Iron, coal and wolves | 21,002,281 | 6,550,174 | 2.1 / 2.7 ms | 5.6 / 6.2 ms |
| Menu, lessons and saving | 21,257,894 | 6,644,148 | 2.1 / 2.6 ms | 5.7 / 6.2 ms |
| Voices | 21,681,730 | 6,766,912 | not measured | not measured |
| Sounds (another 1.1 MB of clips; the benchmark itself is silent) | 21,757,485 | 6,795,950 | 2.2 / 2.8 ms | 5.6 / 6.0 ms |

### Deployment

CI builds the web bundle and prints its size. It uploads and deploys nothing. The live demo is published by hand from the `web` branch.

## 🤝 Contributing

1. **Code Style**: Follow Rust conventions and add comments for complex logic
2. **Testing**: Run the checks above, then try your change with `cargo run`
3. **Documentation**: Update README if adding new features
4. **Modularity**: Keep systems focused on single responsibilities

## 🎯 Ideas for later

- Building construction, more metals and armour
- More kinds of enemies, and better places to find
- Touch controls

## 📖 Web Demo

See the live demo: [https://markzuckerbergas.github.io/osrssg/](https://markzuckerbergas.github.io/osrssg/)

The web build source is available in the `web` branch.

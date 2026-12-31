# Model, voice and sound tools

- `tools/modelgen` (Python 3, standard library only) builds every model in `assets/models` from code. The same source always gives the same file.
- `tools/gltf_tool.py` inspects any `.glb`.
- `tools/voices.py` cuts one long voice recording into the clips the game plays; see below.
- `tools/sounds.py` builds the sound effects from public-domain recordings; see below.
- `tools/music.py` turns the original music files, put into `recordings/music`, into the ones the game plays, and writes their credits.
- `examples/model_viewer.rs` renders any `.glb` off-screen, posed by a named clip, and writes PNG frames.

```bash
cd tools
python3 -m modelgen list
python3 -m modelgen build tree        # or: build all. Writes to assets/models and validates
python3 -m modelgen validate ../assets/models/tree.glb
cd ..
cargo run --example model_viewer -- assets/models/character_a.glb --clip Walk --sheet
```

`crate`, `flower`, `grass_tuft` and the plain `character` can be built too, but the game does not load them. The icons in `assets/icons` are 64 x 64 renders of the models.

## Recording voices

Record one take per character, with about two seconds of silence between the lines, then run `python3 tools/voices.py recordings/jose.m4a jose` from the repository folder. It needs `ffmpeg`. The order of the lines:

| When | Variation 1 | Variation 2 |
|---|---|---|
| `select`: chosen | "Yes?" | "What is it?" |
| `move`: sent to walk | "Right away." | "On my way." |
| `work`: sent to work | "I'll get to it." | "Consider it done." |
| `fight`: sent to fight | "Let's go!" | "It's mine!" |
| `refuse`: cannot do it | "I can't do that." | "Not like this." |

The second take has a line for each kind of job and event. Cut it with `python3 tools/voices.py recordings/jose_jobs.m4a jose --lines jobs`. Until it exists the game says the more general line, and nothing for the last two.

| When | Variation 1 | Variation 2 |
|---|---|---|
| `chop`: sent to a tree | "Timber!" | "I'll fetch some wood." |
| `mine`: sent to a rock | "Off to the rocks." | "Let's dig." |
| `smelt`: sent to the furnace | "Heating it up." | "Time to melt some ore." |
| `forge`: sent to the anvil | "I'll hammer it out." | "To the anvil." |
| `cook`: sent to the fire | "I'll cook something." | "Smells good already." |
| `hunt`: sent after a cow | "Dinner time." | "Come here, cow." |
| `bank`: sent to the house | "Storing it." | "Back to the house." |
| `pickup`: sent to an item | "I'll take that." | "Got it." |
| `needtool`: the tool is missing | "I need a tool for that." | "Not with bare hands." |
| `bagfull`: no room | "My bag is full." | "I can't carry more." |
| `nothingleft`: the wood or site is used up | "There's nothing left here." | "All gone." |
| `attacked`: a wolf attacks | "Wolf!" | "I'm under attack!" |
| `levelup`: a skill went up | "I'm getting better at this." | "Now I've got it." |

`VOICES` in `src/view/voices.rs` says which voice each character has. Further variations (`select_3.ogg`) are used as soon as they are listed in `web/assets.txt`, which the script does.

## Sound effects

`python3 tools/sounds.py` builds everything in `assets/sounds` and needs `ffmpeg`; names after it build only those, for example `python3 tools/sounds.py moo pick`. `EFFECTS` and `LOOPS` in the script say which piece of which recording each sound is made of. The recordings are fetched into `recordings/sounds/`, which git ignores.

To use a recording of your own, save it there as a `.wav` with a new number as its name, add that number to `SOURCES` with who made it, and use it in `EFFECTS`. Only use what you recorded or what is in the public domain: `SOURCES.md` says that everything is. How loud a sound is in the game stands in `src/view/sounds.rs`.

## Using your own model

Nothing in the game knows how a model was made. To replace one, put a `.glb` with the same name into `assets/models`. To add one, name it in `model()` in `src/view/visuals.rs` and list the file in `web/assets.txt`. A missing file shows as a plain box and the game goes on. Only use models you made or have a licence for.

| | |
|---|---|
| Format | binary glTF 2.0, one scene |
| Units | 1.0 is one tile; a character is 1.7 tall |
| Axes | +Y up, facing **+Z** |
| Origin | on the ground, in the middle of the footprint |
| Clips | found by name. Characters: `Idle`, `Walk`, `Chop`, `Mine`, `Work`, `Punch`, `Slash`, `Eat`, `Hurt`, `Die`. Cow: `Idle`, `Walk`, `Attack`, `Hurt`, `Die`. A clip that is missing leaves the previous one playing |
| Loops | `Idle`, `Walk`, `Chop`, `Mine` and `Work` repeat, so their last pose must equal the first |
| Movement | clips stay in place; the game moves the unit. `Walk` covers 2 tiles per second for a character and a wolf and 1 for a cow (`CHARACTER_STRIDE`, `WOLF_STRIDE`, `COW_STRIDE`) |
| Hand | a node called `hand_r`. What the character holds (`*_held.glb`) becomes its child without any offset |

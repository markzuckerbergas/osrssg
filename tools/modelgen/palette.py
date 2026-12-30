"""The project's palette: named colours in sRGB (as hex), and the conversion to
the LINEAR values that go into COLOR_0.

Why linear: glTF defines COLOR_0 as linear RGB(A). Bevy multiplies it straight
into the (linear) base colour. Writing sRGB numbers there makes everything come
out dark and over-saturated. Author in sRGB (what a colour picker shows), store
linear. `linear()` does that and is the only path into the mesh.

The palette is the project's own: warm, slightly saturated, mid-value colours
that survive flat shading. Every material family has a dark / base / light step
so a model can separate planes by value without inventing colours. Add colours
here rather than typing hex values in model files; if a model really needs a
one-off, pass "#rrggbb" directly.
"""

PALETTE = {
    # --- foliage and ground -------------------------------------------------
    "leaf_deep": "#235230",
    "leaf_dark": "#2f6b34",
    "leaf": "#43913d",
    "leaf_light": "#6bb347",
    "leaf_sun": "#93c95a",
    "pine_dark": "#24564a",
    "pine": "#2f7359",
    "grass": "#6aa84f",
    "grass_dry": "#a8b560",
    "dirt": "#8a6642",
    "dirt_dark": "#6b4c33",
    "sand": "#dcc48a",
    # --- wood ---------------------------------------------------------------
    "bark_dark": "#4f3524",
    "bark": "#6e4a2f",
    "bark_light": "#8c6239",
    "wood_dark": "#8a5a2e",
    "wood": "#b07a3f",
    "wood_light": "#d19f5c",
    "wood_cut": "#e3c486",
    # --- stone and ore ------------------------------------------------------
    "stone_dark": "#5e5a58",
    "stone": "#8a8580",
    "stone_light": "#b3aca3",
    "slate": "#4a5463",
    "copper_ore": "#d9782f",
    "copper_ore_dark": "#a9531f",
    "tin_ore": "#c9d3d6",
    "tin_ore_dark": "#93a3a8",
    "coal": "#2e2b2f",
    "coal_light": "#423f49",
    "iron_ore": "#7f3428",
    "iron_ore_dark": "#54231f",
    "iron_ore_light": "#a35540",
    # --- metal --------------------------------------------------------------
    "bronze_dark": "#8f5a24",
    "bronze": "#c98a3a",
    "bronze_light": "#ecb65a",
    "iron_dark": "#4b4f58",
    "iron": "#7c8491",
    "iron_light": "#b4bcc6",
    "steel_edge": "#dfe6ea",
    "gold": "#f2c230",
    # --- buildings ----------------------------------------------------------
    "plaster": "#e8d9b5",
    "plaster_shadow": "#cdb98f",
    "timber": "#5c3d26",
    "roof": "#b5482f",
    "roof_dark": "#8c3424",
    "roof_light": "#d4633c",
    "thatch": "#d2b055",
    "brick": "#a8553a",
    "brick_dark": "#7f3d2b",
    "door": "#7a4a28",
    "window": "#6fb7c9",
    # --- fire ---------------------------------------------------------------
    "fire_core": "#ffe36b",
    "fire": "#ff9a2e",
    "ember": "#e2491f",
    "soot": "#3a3331",
    "ash": "#8f8a86",
    # --- people -------------------------------------------------------------
    "skin_light": "#f0c39a",
    "skin": "#d99e70",
    "skin_tan": "#b9794c",
    "skin_dark": "#7d4d30",
    "hair_black": "#2b2523",
    "hair_brown": "#5b3a22",
    "hair_blond": "#d9b25a",
    "hair_red": "#a8482a",
    "cloth_red": "#c24a3a",
    "cloth_blue": "#3f6fb5",
    "cloth_teal": "#2f8f8a",
    "cloth_green": "#4f8a45",
    "cloth_yellow": "#e0b23a",
    "cloth_purple": "#7a4fa0",
    "cloth_cream": "#ead9b8",
    "cloth_brown": "#7b5536",
    "cloth_dark": "#3b3a45",
    "leather": "#8f5d36",
    "leather_dark": "#5f3c24",
    "eye": "#231f20",
    # --- animals and food ---------------------------------------------------
    "hide_white": "#efe6d6",
    "hide_cream": "#d9c7a6",
    "hide_brown": "#7a4a2c",
    "hide_black": "#34302f",
    "nose_pink": "#e3a092",
    "horn": "#e6dcc0",
    "hoof": "#4a3b33",
    "wolf": "#5d626e",
    "wolf_dark": "#3b3f49",
    "wolf_light": "#b9bcc2",
    "wolf_eye": "#f0c43a",
    "meat_raw": "#cf4f54",
    "meat_fat": "#f0d9c8",
    "meat_cooked": "#8c4f2b",
    "meat_burnt": "#3d2a22",
    "bone": "#ece5d1",
    # --- utility ------------------------------------------------------------
    "white": "#f4f1ea",
    "black": "#1c1a1c",
    "water": "#3f8fc4",
    "water_light": "#7cc0de",
    "team_blue": "#2f6fd6",
    "team_red": "#d6402f",
    "magenta_debug": "#ff00ff",
}


def hex_to_srgb(text):
    """'#rrggbb' or '#rrggbbaa' -> (r, g, b, a) floats in 0..1, still sRGB."""
    h = text.lstrip("#")
    if len(h) not in (6, 8) or any(c not in "0123456789abcdefABCDEF" for c in h):
        raise ValueError(f"not a colour: {text!r} (use a palette name or #rrggbb)")
    values = [int(h[i : i + 2], 16) / 255.0 for i in range(0, len(h), 2)]
    if len(values) == 3:
        values.append(1.0)
    return tuple(values)


def srgb_to_linear_channel(c):
    """The sRGB electro-optical transfer function (IEC 61966-2-1), one channel."""
    c = min(max(c, 0.0), 1.0)
    if c <= 0.04045:
        return c / 12.92
    return ((c + 0.055) / 1.055) ** 2.4


def linear_to_srgb_channel(c):
    c = min(max(c, 0.0), 1.0)
    if c <= 0.0031308:
        return c * 12.92
    return 1.055 * (c ** (1.0 / 2.4)) - 0.055


def srgb(colour):
    """Anything that names a colour -> (r, g, b, a) in sRGB, 0..1.

    Accepts a palette name, '#rrggbb[aa]', or a 3/4-tuple of sRGB floats."""
    if isinstance(colour, str):
        if colour.startswith("#"):
            return hex_to_srgb(colour)
        if colour not in PALETTE:
            raise KeyError(f"unknown palette colour {colour!r}; see modelgen/palette.py or run `python3 -m modelgen palette`")
        return hex_to_srgb(PALETTE[colour])
    values = tuple(float(c) for c in colour)
    if len(values) == 3:
        values = values + (1.0,)
    if len(values) != 4:
        raise ValueError(f"not a colour: {colour!r}")
    return values


def linear(colour):
    """Anything that names a colour -> linear (r, g, b, a) for COLOR_0. Alpha is not gamma-encoded."""
    r, g, b, a = srgb(colour)
    return (srgb_to_linear_channel(r), srgb_to_linear_channel(g), srgb_to_linear_channel(b), a)


def to_hex(colour):
    r, g, b, _ = srgb(colour)
    return "#%02x%02x%02x" % tuple(int(round(min(max(c, 0.0), 1.0) * 255)) for c in (r, g, b))


def shade(colour, factor):
    """Lighter (factor > 1) or darker (factor < 1) version of a colour, in sRGB,
    so the step looks even to the eye. Returns an sRGB 4-tuple."""
    r, g, b, a = srgb(colour)
    return (min(r * factor, 1.0), min(g * factor, 1.0), min(b * factor, 1.0), a)


def mix(a, b, t):
    """Blend two colours in sRGB (t = 0 gives a, 1 gives b). Returns an sRGB 4-tuple."""
    ca, cb = srgb(a), srgb(b)
    return tuple(ca[i] + (cb[i] - ca[i]) * t for i in range(4))


def warm(colour, amount=0.05):
    """Nudges a colour towards warm (more red, less blue)."""
    r, g, b, a = srgb(colour)
    return (min(r * (1.0 + amount), 1.0), g, b * (1.0 - amount), a)

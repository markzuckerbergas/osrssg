"""A bronze bar: the ingot that comes out of the furnace.

A long ingot with sloping sides and a chamfered top, in four values of warm
golden brown: a dark foot, mid sloping sides, a lighter chamfer, a bright top.
"""

from modelgen import palette, register, shapes

from . import _itemkit as kit

LENGTH, WIDTH, HEIGHT = 0.64, 0.34, 0.19


def ingot():
    # A four-sided lathe is a box with any profile; squash makes it oblong.
    k = 0.7071  # corner radius of a square that is 1 across
    m = shapes.lathe(
        [(k, 0.0), (k * 0.93, HEIGHT * 0.25), (k * 0.80, HEIGHT * 0.72), (k * 0.66, HEIGHT)],
        n=4,
        flat_front=True,
        # a dark foot all round, so the bar keeps an edge on sand and dirt
        colours=["bronze_dark", palette.mix("bronze", "bronze_dark", 0.45), "bronze"],
        squash=(LENGTH, WIDTH),
        cap_bottom=False,
    )
    m.paint_facing("y", "bronze_light", min_dot=0.95)
    # the two ends are a step darker than the long sides
    m.paint("bronze_dark", lambda f: HEIGHT * 0.25 < f.centroid()[1] < HEIGHT * 0.6 and abs(f.normal()[0]) > 0.5)
    m.paint(palette.shade("bronze_dark", 0.82), lambda f: f.centroid()[1] < HEIGHT * 0.25)
    m.set_vary(0.04)
    return m


@register("bronze_bar", kind="item")
def build():
    return kit.resting(ingot(), "bronze ingot: smelted from copper ore and tin ore, smithed into a bronze sword", icon_view=(-38.0, 38.0), yaw=22.0)


@register("iron_bar", kind="item")
def build_iron():
    metal = {**kit.IRON, palette.mix("bronze", "bronze_dark", 0.45): "iron", palette.shade("bronze_dark", 0.82): "iron_dark"}
    return kit.resting(kit.recast(ingot(), metal), "iron ingot: smelted from iron ore and coal", icon_view=(-38.0, 38.0), yaw=22.0)

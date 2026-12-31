//! What is on the map and where it starts. Nothing grows back and no animal is replaced: what is
//! used up is gone.

use bevy::prelude::*;
use rand::{rngs::ChaCha8Rng, RngExt, SeedableRng};

use super::{
    defs::{BuildingKind, ItemId, ResourceKind, UnitKind, VisualId},
    grid::{cells_of, footprint_centre, gap, Grid},
    nav::{random_free_cell, NavGoal},
    orders::{IssueOrder, Order, UnitOrder},
    skills::Skills,
    terrain::{Hill, Terrain},
    units::{unit_bundle, Character, Footprint, PickBox},
    SimTick,
};

/// The only source of chance in the simulation.
#[derive(Resource)]
pub struct SimRng(pub ChaCha8Rng);

/// What to generate. The offsets of the fixed places are relative to the middle of the map.
#[derive(Resource, Clone, Debug)]
pub struct MapSpec {
    pub size: IVec2,
    pub seed: u64,
    pub trees: u32,
    pub rocks_per_kind: u32,
    /// In each herd: one beside the yard and three far from it.
    pub cows: u32,
    /// In each of the far ore fields.
    pub wolves: u32,
    /// Besides those that belong to the mining sites.
    pub hills: u32,
}

impl Default for MapSpec {
    fn default() -> Self {
        Self {
            size: IVec2::splat(96),
            seed: 7,
            trees: 240,
            rocks_per_kind: 12,
            cows: 6,
            wolves: 3,
            hills: 14,
        }
    }
}

/// Right beside the yard: a new player should see the cows without looking for them.
const PASTURE_MIN: IVec2 = IVec2::new(0, -10);
const PASTURE_SIZE: IVec2 = IVec2::new(8, 5);
/// Kept free of trees and rocks, so that the way between house and stations is always open.
const YARD_MIN: IVec2 = IVec2::new(-9, -5);
const YARD_SIZE: IVec2 = IVec2::new(18, 13);

/// The first wood and the first mining site, right behind the yard.
const HOME_WOOD: IVec2 = IVec2::new(-10, 11);
const HOME_MINE: IVec2 = IVec2::new(8, 13);
const HOME_HILL: IVec2 = IVec2::new(9, 15);
const HOME_HILL_RADIUS: f32 = 6.0;
/// How far the second site for copper and tin is from the middle, where the fields are at 34.
const SECOND_MINE: i32 = 19;
const SITE_RADIUS: i32 = 5;
const WOOD_RADIUS: std::ops::RangeInclusive<i32> = 4..=6;
/// One tree in so many stands by itself, outside of any wood.
const LONE_TREES: u32 = 12;
/// Iron and coal grow only in fields this far out: twelve directions, on a map 96 cells wide.
const FIELD_DIRECTIONS: [IVec2; 12] = [
    IVec2::new(34, 0),
    IVec2::new(29, 17),
    IVec2::new(17, 29),
    IVec2::new(0, 34),
    IVec2::new(-17, 29),
    IVec2::new(-29, 17),
    IVec2::new(-34, 0),
    IVec2::new(-29, -17),
    IVec2::new(-17, -29),
    IVec2::new(0, -34),
    IVec2::new(17, -29),
    IVec2::new(29, -17),
];
const FIELDS: usize = 3;
const FIELD_ROCKS_PER_KIND: u32 = 4;

const BUILDINGS: [(BuildingKind, IVec2); 4] = [
    (BuildingKind::House, IVec2::new(-2, -2)),
    (BuildingKind::Furnace, IVec2::new(-6, 0)),
    (BuildingKind::Anvil, IVec2::new(-6, 3)),
    (BuildingKind::Fire, IVec2::new(5, 0)),
];
const CHARACTERS: [IVec2; 2] = [IVec2::new(-2, 4), IVec2::new(1, 4)];
const TOOLS: [(ItemId, IVec2); 2] = [
    (ItemId::Hatchet, IVec2::new(-3, 6)),
    (ItemId::Pickaxe, IVec2::new(2, 6)),
];
/// The nearest of the first wood and of the first mining site.
const STARTER_NODES: [(ResourceKind, IVec2); 7] = [
    (ResourceKind::Tree, IVec2::new(-8, 9)),
    (ResourceKind::Tree, IVec2::new(-5, 10)),
    (ResourceKind::Tree, IVec2::new(-11, 7)),
    (ResourceKind::CopperRock, IVec2::new(5, 9)),
    (ResourceKind::TinRock, IVec2::new(8, 8)),
    (ResourceKind::CopperRock, IVec2::new(10, 11)),
    (ResourceKind::TinRock, IVec2::new(4, 12)),
];

/// A tree or a rock. What remains of an empty one is in the way until `gone_at`.
#[derive(Component, Clone, Copy, Debug)]
pub struct ResourceNode {
    pub kind: ResourceKind,
    pub remaining: u32,
    pub gone_at: u64,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Building {
    pub kind: BuildingKind,
}

/// The one building that is the bank.
#[derive(Component)]
pub struct House;

/// Marks an animal and the place it stays around.
#[derive(Component, Clone, Copy, Debug)]
pub struct Roam {
    pub home: IVec2,
    /// Index into [`Herds`].
    pub(super) herd: usize,
    next_at: u64,
}

/// Where animals of one kind live.
#[derive(Clone, Copy, Debug)]
pub struct Herd {
    pub kind: UnitKind,
    pub min: IVec2,
    pub size: IVec2,
}

#[derive(Resource, Clone, Debug)]
pub struct Herds(pub Vec<Herd>);

impl Footprint {
    pub fn beside(&self) -> NavGoal {
        NavGoal::Beside {
            min: self.min,
            size: self.size,
        }
    }
}

fn middle(grid: &Grid) -> IVec2 {
    grid.size() / 2
}

pub(super) fn spawn_buildings(commands: &mut Commands, grid: &mut Grid) {
    let c = middle(grid);
    for (kind, at) in BUILDINGS {
        let (min, size) = (c + at, kind.def().size);
        grid.block(min, size);
        let mut building = commands.spawn((
            Building { kind },
            kind.def().visual,
            PickBox(kind.def().pick_half),
            stands_on(min, size),
        ));
        if kind == BuildingKind::House {
            building.insert(House);
        }
    }
}

/// Squares of the map: first corner and size.
type Area = (IVec2, IVec2);

fn square(middle: IVec2, radius: i32) -> Area {
    (middle - radius, IVec2::splat(2 * radius + 1))
}

struct Planter<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    grid: &'a mut Grid,
    rng: &'a mut ChaCha8Rng,
    placed: Vec<IVec2>,
}

impl Planter<'_, '_, '_> {
    /// Never next to another one or to the edge: a gap of one cell on every side keeps the whole
    /// map connected.
    fn plant(&mut self, kind: ResourceKind, at: IVec2, keep_free: &[Area]) -> bool {
        let inside = at.min_element() >= 1 && (self.grid.size() - at).min_element() >= 2;
        let clear = inside
            && keep_free
                .iter()
                .all(|(min, size)| gap(at, *min, *size) != IVec2::ZERO)
            && self
                .placed
                .iter()
                .all(|p| (at - p).abs().max_element() >= 2);
        if clear {
            spawn_node(self.commands, self.grid, ResourceNode::full(kind), at);
            self.placed.push(at);
        }
        clear
    }

    /// Up to `count` in a round patch with a ragged edge. Returns how many found room.
    fn patch(
        &mut self,
        kind: ResourceKind,
        count: u32,
        middle: IVec2,
        radius: i32,
        keep_free: &[Area],
    ) -> u32 {
        let mut done = 0;
        for _ in 0..count * 24 {
            if done == count {
                break;
            }
            let mut any = || self.rng.random_range(-radius..=radius);
            let offset = IVec2::new(any(), any());
            let edge = radius as f32 * self.rng.random_range(0.75..1.1);
            if offset.as_vec2().length() <= edge && self.plant(kind, middle + offset, keep_free) {
                done += 1;
            }
        }
        done
    }

    /// The same for all of `count`: a site that is too small grows.
    fn site(
        &mut self,
        kinds: [ResourceKind; 2],
        count: u32,
        middle: IVec2,
        keep_free: &[Area],
        starters: impl Fn(ResourceKind) -> u32,
    ) {
        for kind in kinds {
            let mut left = count.saturating_sub(starters(kind));
            for radius in SITE_RADIUS - 2..SITE_RADIUS + 20 {
                left -= self.patch(kind, left, middle, radius, keep_free);
                if left == 0 {
                    break;
                }
            }
        }
    }
}

pub fn setup(mut commands: Commands, spec: Res<MapSpec>) {
    let mut grid = Grid::new(spec.size);
    let mut rng = ChaCha8Rng::seed_from_u64(spec.seed);
    let c = middle(&grid);

    spawn_buildings(&mut commands, &mut grid);

    // Wolves and iron in three directions; copper, tin and cattle in those between them.
    let step = FIELD_DIRECTIONS.len() / FIELDS;
    let first = rng.random_range(0..FIELD_DIRECTIONS.len());
    let direction = |i: usize| FIELD_DIRECTIONS[i % FIELD_DIRECTIONS.len()] * spec.size / 96;
    let fields: [IVec2; FIELDS] = std::array::from_fn(|i| c + direction(first + i * step));
    let between: [IVec2; FIELDS] =
        std::array::from_fn(|i| c + direction(first + i * step + step / 2));
    let second_mine = between
        .map(|at| c + (at - c) * SECOND_MINE / 34)
        .into_iter()
        .max_by_key(|at| {
            let from = |home: IVec2| (at - (c + home)).length_squared();
            from(HOME_MINE).min(from(HOME_WOOD))
        })
        .unwrap();
    let field_areas = fields.map(|at| square(at, SITE_RADIUS));
    let meadows = between.map(|at| (at - PASTURE_SIZE / 2, PASTURE_SIZE));
    let home = [(c + YARD_MIN, YARD_SIZE), (c + PASTURE_MIN, PASTURE_SIZE)];
    let open: Vec<Area> = home.iter().chain(&meadows).copied().collect();

    commands.insert_resource(raise_hills(&spec, &mut rng, &fields, second_mine, &home));

    let mut planter = Planter {
        commands: &mut commands,
        grid: &mut grid,
        rng: &mut rng,
        placed: Vec::new(),
    };
    for (kind, at) in STARTER_NODES {
        planter.plant(kind, c + at, &[]);
    }
    let starters = |kind| STARTER_NODES.iter().filter(|(k, _)| *k == kind).count() as u32;
    let iron = [ResourceKind::IronRock, ResourceKind::CoalRock];
    for at in fields {
        planter.site(iron, FIELD_ROCKS_PER_KIND, at, &open, |_| 0);
    }
    // Whoever looks for more copper by itself must not end up among wolves.
    let hunting = fields.map(|at| square(at, UnitKind::Wolf.def().leash));
    let safe: Vec<Area> = open.iter().chain(&hunting).copied().collect();
    let bronze = [ResourceKind::CopperRock, ResourceKind::TinRock];
    let half = spec.rocks_per_kind / 2;
    planter.site(bronze, half, c + HOME_MINE, &safe, starters);
    planter.site(
        bronze,
        spec.rocks_per_kind - half,
        second_mine,
        &safe,
        |_| 0,
    );

    // Woods keep to themselves, so that each place on the map is one thing.
    let tree = ResourceKind::Tree;
    let mines = [c + HOME_MINE, second_mine].map(|at| square(at, SITE_RADIUS + 1));
    let taken: Vec<Area> = open
        .iter()
        .chain(&field_areas)
        .chain(&mines)
        .copied()
        .collect();
    let lone = spec.trees / LONE_TREES;
    let mut left = (spec.trees - lone).saturating_sub(starters(tree));
    left -= planter.patch(tree, left.min(22), c + HOME_WOOD, SITE_RADIUS, &home);
    let mut woods = vec![(c + HOME_WOOD, SITE_RADIUS)];
    for _ in 0..2000 {
        if left == 0 {
            break;
        }
        let radius = planter.rng.random_range(WOOD_RADIUS);
        let at = random_cell(planter.rng, spec.size);
        let apart =
            |(other, r): &(IVec2, i32)| (at - other).as_vec2().length() >= (radius + r + 2) as f32;
        if woods.iter().all(apart)
            && taken
                .iter()
                .all(|(min, size)| gap(at, *min, *size).max_element() > radius - 2)
        {
            left -= planter.patch(tree, left.min(30), at, radius, &taken);
            woods.push((at, radius));
        }
    }
    let mut left = lone + left;
    for _ in 0..left * 64 {
        if left == 0 {
            break;
        }
        let at = random_cell(planter.rng, spec.size);
        left -= u32::from(planter.plant(tree, at, &taken));
    }

    for (item, at) in TOOLS {
        spawn_ground_item(&mut commands, item, 1, c + at);
    }
    for (index, at) in CHARACTERS.into_iter().enumerate() {
        let index = index as u8;
        spawn_unit(
            &mut commands,
            &mut grid,
            UnitKind::Character,
            VisualId::Character(index),
            c + at,
        )
        .insert((Character { index }, Skills::default()));
    }
    let herd = |kind, (min, size): Area| Herd { kind, min, size };
    let cows = [home[1]].into_iter().chain(meadows);
    let cows = cows.map(|area| (herd(UnitKind::Cow, area), spec.cows));
    let packs = field_areas.map(|area| (herd(UnitKind::Wolf, area), spec.wolves));
    let mut herds = Vec::new();
    for (index, (herd, count)) in cows.chain(packs).enumerate() {
        for _ in 0..count {
            if let Some(at) = random_free_cell(&grid, &mut rng, herd.min, herd.size) {
                spawn_animal(&mut commands, &mut grid, index, &herd, at);
            }
        }
        herds.push(herd);
    }

    commands.insert_resource(Herds(herds));
    commands.insert_resource(grid);
    commands.insert_resource(SimRng(rng));
}

fn random_cell(rng: &mut ChaCha8Rng, size: IVec2) -> IVec2 {
    IVec2::new(rng.random_range(0..size.x), rng.random_range(0..size.y))
}

/// Ore is found in hills; a few more hills are just there. Where one lives the ground is level.
fn raise_hills(
    spec: &MapSpec,
    rng: &mut ChaCha8Rng,
    fields: &[IVec2],
    second_mine: IVec2,
    level: &[Area],
) -> Terrain {
    let c = spec.size / 2;
    let mut hills = vec![Hill::random(
        rng,
        (c + HOME_HILL).as_vec2(),
        HOME_HILL_RADIUS,
    )];
    for at in fields.iter().chain([&second_mine]) {
        hills.push(Hill::random(rng, at.as_vec2(), 8.0));
    }
    for _ in 0..spec.hills * 8 {
        if hills.len() as u32 == spec.hills + 5 {
            break;
        }
        let radius = rng.random_range(5..=9);
        let at = random_cell(rng, spec.size);
        let inside = at.min_element() > radius && (spec.size - at).min_element() > radius;
        let away =
            |(min, size): &Area| gap(at, *min, *size).as_vec2().length() > (radius + 1) as f32;
        if inside && level.iter().all(away) {
            hills.push(Hill::random(rng, at.as_vec2(), radius as f32));
        }
    }
    Terrain::with_hills(spec.size, &hills)
}

fn stands_on(min: IVec2, size: IVec2) -> impl Bundle {
    let p = footprint_centre(min, size);
    (
        Footprint { min, size },
        Transform::from_xyz(p.x, 0.0, p.y),
        Visibility::default(),
    )
}

impl ResourceNode {
    pub fn full(kind: ResourceKind) -> Self {
        Self {
            kind,
            remaining: kind.def().amount,
            gone_at: 0,
        }
    }
}

pub(super) fn spawn_node(commands: &mut Commands, grid: &mut Grid, node: ResourceNode, at: IVec2) {
    let def = node.kind.def();
    grid.block(at, IVec2::ONE);
    commands.spawn((
        node,
        if node.remaining > 0 {
            def.visual
        } else {
            def.depleted
        },
        PickBox(def.pick_half),
        stands_on(at, IVec2::ONE),
    ));
}

pub fn spawn_ground_item(commands: &mut Commands, item: ItemId, count: u32, at: IVec2) {
    commands.spawn((
        super::items::GroundItem { item, count },
        VisualId::Item(item),
        PickBox(Vec3::new(0.45, 0.25, 0.45)),
        stands_on(at, IVec2::ONE),
    ));
}

pub fn spawn_unit<'a>(
    commands: &'a mut Commands,
    grid: &mut Grid,
    kind: UnitKind,
    visual: VisualId,
    at: IVec2,
) -> EntityCommands<'a> {
    let unit = commands.spawn(unit_bundle(kind, visual, at));
    let claimed = grid.claim(at, unit.id());
    debug_assert!(claimed, "a unit was spawned on a taken cell: {at}");
    unit
}

pub(super) fn spawn_animal<'a>(
    commands: &'a mut Commands,
    grid: &mut Grid,
    index: usize,
    herd: &Herd,
    at: IVec2,
) -> EntityCommands<'a> {
    let mut animal = spawn_unit(commands, grid, herd.kind, herd.kind.def().visual, at);
    animal.insert(Roam {
        home: herd.min + herd.size / 2,
        herd: index,
        next_at: 0,
    });
    animal
}

/// Shows what remains of an empty node, and some time later opens the ground it stood on.
pub fn clear_away(
    tick: Res<SimTick>,
    mut grid: ResMut<Grid>,
    mut nodes: Query<(Entity, &ResourceNode, &Footprint, &mut VisualId)>,
    mut commands: Commands,
) {
    for (e, node, at, mut visual) in &mut nodes {
        if node.remaining > 0 {
            continue;
        }
        visual.set_if_neq(node.kind.def().depleted);
        if tick.0 >= node.gone_at {
            grid.unblock(at.min, at.size);
            commands.entity(e).try_despawn();
        }
    }
}

/// Sends idle animals for a walk now and then, inside the place where they live.
pub fn roam(
    tick: Res<SimTick>,
    mut rng: ResMut<SimRng>,
    grid: Res<Grid>,
    herds: Res<Herds>,
    order: Res<super::units::SimOrder>,
    mut animals: Query<(&UnitOrder, &mut Roam)>,
    mut orders: MessageWriter<IssueOrder>,
) {
    for &e in &order.0 {
        let Ok((UnitOrder::Idle, mut roam)) = animals.get_mut(e) else {
            continue;
        };
        if tick.0 < roam.next_at {
            continue;
        }
        let first = roam.next_at == 0;
        roam.next_at = tick.0 + rng.0.random_range(80..=240);
        let herd = &herds.0[roam.herd];
        let to = herd.min
            + IVec2::new(
                rng.0.random_range(0..herd.size.x),
                rng.0.random_range(0..herd.size.y),
            );
        if !first && grid.is_free(to) {
            orders.write(IssueOrder {
                units: vec![e],
                order: Order::Move { to },
            });
        }
    }
}

/// The cells of the yard, for the view to paint as trodden ground.
pub fn yard(grid: &Grid) -> impl Iterator<Item = IVec2> {
    cells_of(middle(grid) + YARD_MIN, YARD_SIZE)
}

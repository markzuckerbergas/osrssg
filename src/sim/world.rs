//! What is on the map, where it starts, and what grows back.

use bevy::prelude::*;
use rand::{rngs::ChaCha8Rng, RngExt, SeedableRng};

use super::{
    defs::{BuildingKind, ItemId, ResourceKind, UnitKind, VisualId},
    grid::{cells_of, footprint_centre, gap, Grid},
    nav::{random_free_cell, NavGoal},
    orders::{IssueOrder, Order, UnitOrder},
    skills::Skills,
    units::{unit_bundle, Character, Footprint, PickBox},
    vision::Vision,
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
    pub cows: u32,
    /// In each of the far ore fields.
    pub wolves: u32,
}

impl Default for MapSpec {
    fn default() -> Self {
        Self {
            size: IVec2::splat(96),
            seed: 7,
            trees: 110,
            rocks_per_kind: 12,
            cows: 4,
            wolves: 3,
        }
    }
}

/// Right beside the yard: a new player should see the cows without looking for them.
const PASTURE_MIN: IVec2 = IVec2::new(0, -10);
const PASTURE_SIZE: IVec2 = IVec2::new(8, 5);
/// Kept free of trees and rocks, so that the way between house and stations is always open.
const YARD_MIN: IVec2 = IVec2::new(-9, -5);
const YARD_SIZE: IVec2 = IVec2::new(18, 13);

/// Copper and tin are never further from the middle than this.
const HOME_RADIUS: i32 = 24;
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
const FIELD_RADIUS: i32 = 5;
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
/// One of each close to the start; the rest is random.
const STARTER_NODES: [(ResourceKind, IVec2); 7] = [
    (ResourceKind::Tree, IVec2::new(-8, 9)),
    (ResourceKind::Tree, IVec2::new(-5, 10)),
    (ResourceKind::Tree, IVec2::new(-11, 7)),
    (ResourceKind::CopperRock, IVec2::new(5, 9)),
    (ResourceKind::TinRock, IVec2::new(8, 8)),
    (ResourceKind::CopperRock, IVec2::new(10, 11)),
    (ResourceKind::TinRock, IVec2::new(4, 12)),
];

/// A tree or a rock. Empty ones stay where they are, still in the way, until they grow back.
#[derive(Component, Clone, Copy, Debug)]
pub struct ResourceNode {
    pub kind: ResourceKind,
    pub remaining: u32,
    pub regrow_at: u64,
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

/// Animals of one kind that live in one place and are replaced when killed.
#[derive(Clone, Copy, Debug)]
pub struct Herd {
    pub kind: UnitKind,
    pub min: IVec2,
    pub size: IVec2,
    pub(super) count: u32,
    /// Ticks between two newcomers.
    pub(super) every: u64,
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

pub fn setup(mut commands: Commands, spec: Res<MapSpec>) {
    let mut grid = Grid::new(spec.size);
    let mut rng = ChaCha8Rng::seed_from_u64(spec.seed);
    let c = middle(&grid);

    spawn_buildings(&mut commands, &mut grid);

    let mut placed: Vec<IVec2> = Vec::new();
    for (kind, at) in STARTER_NODES {
        spawn_node(&mut commands, &mut grid, ResourceNode::full(kind), c + at);
        placed.push(c + at);
    }
    let square = |middle: IVec2, radius: i32| (middle - radius, IVec2::splat(2 * radius + 1));
    let first = rng.random_range(0..FIELD_DIRECTIONS.len());
    let fields: [(IVec2, IVec2); FIELDS] = std::array::from_fn(|i| {
        let step = FIELD_DIRECTIONS.len() / FIELDS;
        let direction = FIELD_DIRECTIONS[(first + i * step) % FIELD_DIRECTIONS.len()];
        square(c + direction * spec.size / 96, FIELD_RADIUS)
    });
    let fixed = [(c + YARD_MIN, YARD_SIZE), (c + PASTURE_MIN, PASTURE_SIZE)];
    let open: Vec<_> = fixed.iter().chain(&fields).copied().collect();
    // Whoever looks for more copper by itself must not end up among wolves.
    let hunting = fields.map(|(min, size)| square(min + size / 2, UnitKind::Wolf.def().leash));
    let safe: Vec<_> = fixed.iter().chain(&hunting).copied().collect();
    let starters = |kind| STARTER_NODES.iter().filter(|(k, _)| *k == kind).count() as u32;
    let home = square(c, HOME_RADIUS);
    let everywhere = (IVec2::ZERO, spec.size);

    let mut plan = Vec::new();
    for field in fields {
        for kind in [ResourceKind::IronRock, ResourceKind::CoalRock] {
            plan.push((kind, FIELD_ROCKS_PER_KIND, field, &fixed[..]));
        }
    }
    for kind in [ResourceKind::CopperRock, ResourceKind::TinRock] {
        plan.push((kind, spec.rocks_per_kind, home, &safe[..]));
    }
    plan.push((ResourceKind::Tree, spec.trees, everywhere, &open[..]));

    for (kind, wanted, (min, size), keep_free) in plan {
        let (min, max) = (min.max(IVec2::ONE), (min + size).min(spec.size - 1));
        let mut left = wanted.saturating_sub(starters(kind));
        for _ in 0..left * 64 {
            if left == 0 {
                break;
            }
            // Never next to another one or to the edge: a gap of one cell on every side keeps
            // the whole map connected.
            let at = IVec2::new(
                rng.random_range(min.x..max.x),
                rng.random_range(min.y..max.y),
            );
            let clear = keep_free
                .iter()
                .all(|(min, size)| gap(at, *min, *size) != IVec2::ZERO)
                && placed.iter().all(|p| (at - p).abs().max_element() >= 2);
            if clear {
                spawn_node(&mut commands, &mut grid, ResourceNode::full(kind), at);
                placed.push(at);
                left -= 1;
            }
        }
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
    let cows = Herd {
        kind: UnitKind::Cow,
        min: c + PASTURE_MIN,
        size: PASTURE_SIZE,
        count: spec.cows,
        every: 300,
    };
    let packs = fields.map(|(min, size)| Herd {
        kind: UnitKind::Wolf,
        min,
        size,
        count: spec.wolves,
        every: 1800,
    });
    let herds = Herds([cows].into_iter().chain(packs).collect());
    for (index, herd) in herds.0.iter().enumerate() {
        for _ in 0..herd.count {
            if let Some(at) = random_free_cell(&grid, &mut rng, herd.min, herd.size) {
                spawn_animal(&mut commands, &mut grid, index, herd, at);
            }
        }
    }

    commands.insert_resource(herds);
    commands.insert_resource(grid);
    commands.insert_resource(SimRng(rng));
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
    fn full(kind: ResourceKind) -> Self {
        Self {
            kind,
            remaining: kind.def().amount,
            regrow_at: 0,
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

/// Shows a node as empty when its last item is gone, and fills it again when its time comes.
pub fn regrow(tick: Res<SimTick>, mut nodes: Query<(&mut ResourceNode, &mut VisualId)>) {
    for (mut node, mut visual) in &mut nodes {
        if node.remaining > 0 {
            continue;
        }
        let def = node.kind.def();
        if tick.0 >= node.regrow_at {
            node.remaining = def.amount;
            *visual = def.visual;
        } else {
            visual.set_if_neq(def.depleted);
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

/// Now and then one new animal for each herd that is not complete. Dangerous ones never appear
/// before the player's eyes.
pub fn refill_herds(
    tick: Res<SimTick>,
    herds: Res<Herds>,
    animals: Query<&Roam>,
    vision: Res<Vision>,
    mut grid: ResMut<Grid>,
    mut rng: ResMut<SimRng>,
    mut commands: Commands,
) {
    for (index, herd) in herds.0.iter().enumerate() {
        if !tick.0.is_multiple_of(herd.every)
            || animals.iter().filter(|a| a.herd == index).count() as u32 >= herd.count
        {
            continue;
        }
        if let Some(at) = random_free_cell(&grid, &mut rng.0, herd.min, herd.size) {
            if herd.kind.def().aggro == 0 || !vision.is_visible(at) {
                spawn_animal(&mut commands, &mut grid, index, herd, at);
            }
        }
    }
}

/// The cells of the yard, for the view to paint as trodden ground.
pub fn yard(grid: &Grid) -> impl Iterator<Item = IVec2> {
    cells_of(middle(grid) + YARD_MIN, YARD_SIZE)
}

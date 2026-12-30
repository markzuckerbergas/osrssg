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
}

impl Default for MapSpec {
    fn default() -> Self {
        Self {
            size: IVec2::splat(48),
            seed: 7,
            trees: 26,
            rocks_per_kind: 8,
            cows: 4,
        }
    }
}

const PASTURE_MIN: IVec2 = IVec2::new(-6, -18);
const PASTURE_SIZE: IVec2 = IVec2::new(12, 9);
/// Kept free of trees and rocks, so that the way between house and stations is always open.
const YARD_MIN: IVec2 = IVec2::new(-9, -5);
const YARD_SIZE: IVec2 = IVec2::new(18, 13);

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
    next_at: u64,
}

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

pub fn setup(mut commands: Commands, spec: Res<MapSpec>) {
    let mut grid = Grid::new(spec.size);
    let mut rng = ChaCha8Rng::seed_from_u64(spec.seed);
    let c = middle(&grid);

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

    let mut placed: Vec<IVec2> = Vec::new();
    for (kind, at) in STARTER_NODES {
        spawn_node(&mut commands, &mut grid, kind, c + at);
        placed.push(c + at);
    }
    let starters = |kind| STARTER_NODES.iter().filter(|(k, _)| *k == kind).count() as u32;
    for (kind, wanted) in [
        (ResourceKind::Tree, spec.trees),
        (ResourceKind::CopperRock, spec.rocks_per_kind),
        (ResourceKind::TinRock, spec.rocks_per_kind),
    ] {
        let mut left = wanted.saturating_sub(starters(kind));
        for _ in 0..left * 64 {
            if left == 0 {
                break;
            }
            // Never next to another one or to the edge: a gap of one cell on every side keeps
            // the whole map connected.
            let at = IVec2::new(
                rng.random_range(1..spec.size.x - 1),
                rng.random_range(1..spec.size.y - 1),
            );
            let clear = gap(at, c + YARD_MIN, YARD_SIZE) != IVec2::ZERO
                && gap(at, c + PASTURE_MIN, PASTURE_SIZE) != IVec2::ZERO
                && placed.iter().all(|p| (at - p).abs().max_element() >= 2);
            if clear {
                spawn_node(&mut commands, &mut grid, kind, at);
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
    for _ in 0..spec.cows {
        spawn_cow(&mut commands, &mut grid, &mut rng);
    }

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

fn spawn_node(commands: &mut Commands, grid: &mut Grid, kind: ResourceKind, at: IVec2) {
    grid.block(at, IVec2::ONE);
    commands.spawn((
        ResourceNode {
            kind,
            remaining: kind.def().amount,
            regrow_at: 0,
        },
        kind.def().visual,
        PickBox(kind.def().pick_half),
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

fn spawn_cow(commands: &mut Commands, grid: &mut Grid, rng: &mut ChaCha8Rng) {
    let min = middle(grid) + PASTURE_MIN;
    if let Some(at) = random_free_cell(grid, rng, min, PASTURE_SIZE) {
        spawn_unit(commands, grid, UnitKind::Cow, VisualId::Cow, at).insert(Roam {
            home: min + PASTURE_SIZE / 2,
            next_at: 0,
        });
    }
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

/// Sends idle animals for a short walk now and then.
pub fn roam(
    tick: Res<SimTick>,
    mut rng: ResMut<SimRng>,
    grid: Res<Grid>,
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
        let d = IVec2::new(rng.0.random_range(-5..=5), rng.0.random_range(-3..=3));
        let to = roam.home + d;
        if !first && grid.is_free(to) {
            orders.write(IssueOrder {
                units: vec![e],
                order: Order::Move { to },
            });
        }
    }
}

pub const HERD_TICKS: u64 = 300;

/// Every `HERD_TICKS`, one new cow if any are missing.
pub fn refill_herd(
    tick: Res<SimTick>,
    spec: Res<MapSpec>,
    animals: Query<(), With<Roam>>,
    mut grid: ResMut<Grid>,
    mut rng: ResMut<SimRng>,
    mut commands: Commands,
) {
    if tick.0.is_multiple_of(HERD_TICKS) && (animals.iter().count() as u32) < spec.cows {
        spawn_cow(&mut commands, &mut grid, &mut rng.0);
    }
}

/// The cells of the yard, for the view to paint as trodden ground.
pub fn yard(grid: &Grid) -> impl Iterator<Item = IVec2> {
    cells_of(middle(grid) + YARD_MIN, YARD_SIZE)
}

//! The game without a window: map, units, orders, economy and combat, advanced in fixed ticks.
//! Nothing in here reads a clock, the mouse or a `Transform`, so a run depends only on the seed
//! and the orders.

pub mod combat;
pub mod defs;
pub mod grid;
pub mod items;
pub mod nav;
pub mod orders;
pub mod save;
pub mod skills;
pub mod terrain;
pub mod units;
pub mod vision;
pub mod work;
pub mod world;

use bevy::prelude::*;

use defs::{ItemId, RecipeId, ResourceKind, ToolKind};
use orders::UnitOrder;
use skills::Skill;
use units::{Activity, Held, Mover};

pub const SIM_HZ: f64 = 20.0;

/// The order of work inside one tick.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimSet {
    Orders,
    Move,
    Economy,
    Combat,
    Activity,
}

/// Nothing moves while this is set.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Paused(pub bool);

/// Ticks since the start.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct SimTick(pub u64);

/// What the player has achieved so far, for the hint line. Never goes back.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Milestones {
    owned: [bool; ItemId::ALL.len()],
    pub eaten: bool,
}

impl Milestones {
    pub fn note(&mut self, item: ItemId) {
        self.owned[item as usize] = true;
    }

    /// Whether a character has ever had one of these in the bag.
    pub fn had(&self, item: ItemId) -> bool {
        self.owned[item as usize]
    }
}

/// Why an order was not carried out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    NeedsTool(ToolKind),
    NeedsLevel(Skill, u32),
    NeedsInputs(RecipeId),
    BagFull,
    NotInBank,
    NotFood,
    StillChewing,
    NoWay,
    /// Every tree or rock of this kind that is known nearby is used up.
    NothingLeft(ResourceKind),
}

/// Everything that happens and that the player should see. The simulation never reads it.
#[derive(Message, Clone, Copy, PartialEq, Debug)]
pub enum Feedback {
    Swing {
        unit: Entity,
    },
    /// Zero is a miss.
    Hit {
        target: Entity,
        amount: u32,
    },
    Healed {
        unit: Entity,
        amount: u32,
    },
    Got {
        unit: Entity,
        item: ItemId,
    },
    /// Something from the ground is in the bag.
    PickedUp {
        unit: Entity,
    },
    /// Something went into or out of the bank.
    Banked {
        unit: Entity,
    },
    /// Nothing is left of this tree or rock.
    UsedUp {
        node: Entity,
    },
    LevelUp {
        unit: Entity,
        skill: Skill,
        level: u32,
    },
    Down {
        unit: Entity,
    },
    /// A wild animal has started to chase this character.
    Hunted {
        unit: Entity,
    },
    Refused {
        unit: Entity,
        why: Refusal,
    },
}

pub fn sim_plugin(app: &mut App) {
    app.insert_resource(Time::<Fixed>::from_hz(SIM_HZ))
        .init_resource::<world::MapSpec>()
        .init_resource::<Paused>()
        .init_resource::<SimTick>()
        .init_resource::<Milestones>()
        .init_resource::<items::Bank>()
        .init_resource::<nav::PathScratch>()
        .init_resource::<units::SimOrder>()
        .add_message::<orders::IssueOrder>()
        .add_message::<Feedback>()
        .configure_sets(
            FixedUpdate,
            (
                SimSet::Orders,
                SimSet::Move,
                SimSet::Economy,
                SimSet::Combat,
                SimSet::Activity,
            )
                .chain()
                .run_if(|paused: Res<Paused>| !paused.0),
        )
        .add_systems(Startup, (world::setup, vision::setup).chain())
        .add_systems(PostStartup, vision::look_around)
        .add_systems(
            FixedUpdate,
            (
                (
                    |mut tick: ResMut<SimTick>| tick.0 += 1,
                    units::order_units,
                    world::roam,
                    orders::apply_orders,
                )
                    .chain()
                    .in_set(SimSet::Orders),
                (units::plan_paths, units::step_units, vision::look_around)
                    .chain()
                    .in_set(SimSet::Move),
                (
                    orders::run_errands,
                    work::gather,
                    work::craft,
                    world::clear_away,
                )
                    .chain()
                    .in_set(SimSet::Economy),
                (combat::prowl, combat::fight)
                    .chain()
                    .in_set(SimSet::Combat),
                derive_activity.in_set(SimSet::Activity),
            ),
        );
}

/// Sums up for the view what each unit is doing and what it holds.
fn derive_activity(
    tick: Res<SimTick>,
    mut units: Query<(
        &UnitOrder,
        &Mover,
        &combat::Vitals,
        &items::Bag,
        &mut Activity,
        &mut Held,
    )>,
) {
    use orders::{CraftPhase, GatherPhase};
    for (order, mover, vitals, bag, mut activity, mut held) in &mut units {
        let mut in_hand = bag.weapon();
        let now = match *order {
            UnitOrder::Downed { .. } => Activity::Down,
            _ if mover.is_stepping() => Activity::Walk,
            UnitOrder::Attack { engaged: true, .. } => Activity::Fight,
            UnitOrder::Gather {
                kind,
                phase: GatherPhase::Swing { .. },
                ..
            } => {
                let tool = kind.def().tool;
                in_hand = bag.tool(tool).map(|(item, _)| item);
                match tool {
                    ToolKind::Hatchet => Activity::Chop,
                    ToolKind::Pickaxe => Activity::Mine,
                }
            }
            UnitOrder::Craft {
                phase: CraftPhase::Work { .. },
                ..
            } => Activity::Work,
            _ if vitals.is_eating(tick.0) => Activity::Eat,
            _ => Activity::Idle,
        };
        if matches!(now, Activity::Work | Activity::Eat | Activity::Down) {
            in_hand = None;
        }
        activity.set_if_neq(now);
        held.set_if_neq(Held(in_hand));
    }
}

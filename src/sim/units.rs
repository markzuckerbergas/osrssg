//! Units and how they move: each holds one cell, reserves the next one before stepping, and
//! glides between them.

use bevy::prelude::*;

use super::{
    defs::{ItemId, UnitKind, VisualId},
    grid::{cell_centre, Grid},
    nav::{find_path, NavGoal, PathResult, PathScratch},
};

const STEP_CARDINAL: u32 = 1000;
const STEP_DIAGONAL: u32 = 1414;
/// How long a unit waits for a cell held by a moving unit before it looks for a way round. Longer
/// than any step, so an ordinary queue never triggers it.
const PATIENCE: u32 = 32;
/// The same for a unit that is standing still.
const PATIENCE_STANDING: u32 = 2;
const MAX_REPATHS: u32 = 4;
const PATHS_PER_TICK: usize = 16;

/// The cell a unit holds. While it steps this is already the cell it is entering.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tile(pub IVec2);

/// Something that stands still: buildings, trees, rocks and items on the ground.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Footprint {
    pub min: IVec2,
    pub size: IVec2,
}

/// One of the player's characters.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Character {
    pub index: u8,
}

/// The volume the mouse can hit, standing on the ground at the entity's position.
#[derive(Component, Clone, Copy, Debug)]
pub struct PickBox(pub Vec3);

/// What a unit is doing, for the view.
#[derive(Component, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Activity {
    #[default]
    Idle,
    Walk,
    Chop,
    Mine,
    Work,
    Fight,
    Eat,
    Down,
}

impl Activity {
    pub fn text(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Walk => "Walking",
            Self::Chop => "Chopping",
            Self::Mine => "Mining",
            Self::Work => "Crafting",
            Self::Fight => "Fighting",
            Self::Eat => "Eating",
            Self::Down => "Knocked out",
        }
    }
}

/// What shows in a unit's hand.
#[derive(Component, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Held(pub Option<ItemId>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub from: IVec2,
    progress: u32,
}

#[derive(Component, Debug, Default)]
pub struct Mover {
    goal: Option<NavGoal>,
    /// Cells still to enter, the next one last.
    path: Vec<IVec2>,
    step: Option<Step>,
    /// Progress left over from the step that just ended, so that speed does not depend on it.
    carry: u32,
    speed: u32,
    needs_path: bool,
    /// The pending search treats this contested cell as a wall.
    avoid: Option<IVec2>,
    wait: u32,
    repaths: u32,
    failed: Option<NavGoal>,
    /// Ground position at the previous and at the current tick. The view blends the two.
    pub prev: Vec2,
    pub curr: Vec2,
    /// Where to look while standing.
    pub face: Option<Vec2>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
    Here,
    Walking,
    Failed,
}

impl Mover {
    pub fn new(speed: u32, at: IVec2) -> Self {
        Self {
            speed,
            prev: cell_centre(at),
            curr: cell_centre(at),
            ..default()
        }
    }

    /// Forgets the goal. A step in flight is always finished, so units stop on cell centres.
    pub fn halt(&mut self) {
        self.set_goal(None);
    }

    /// Stands on a cell from now on, without walking there.
    pub fn place(&mut self, at: IVec2) {
        self.halt();
        self.carry = 0;
        self.prev = cell_centre(at);
        self.curr = self.prev;
        self.face = None;
    }

    fn set_goal(&mut self, goal: Option<NavGoal>) {
        self.goal = goal;
        self.path.clear();
        self.needs_path = goal.is_some();
        self.avoid = None;
        self.wait = 0;
        self.repaths = 0;
        self.failed = None;
    }

    fn fail(&mut self) {
        let goal = self.goal;
        self.halt();
        self.failed = goal;
    }

    pub fn is_stepping(&self) -> bool {
        self.step.is_some()
    }

    fn is_standing(&self) -> bool {
        self.goal.is_none() && self.step.is_none()
    }

    /// The one way for an order to walk somewhere: call it every tick until it is not `Walking`.
    pub fn go(&mut self, tile: IVec2, goal: NavGoal) -> Reach {
        if self.step.is_none() && goal.is_met(tile) {
            if self.goal.is_some() || self.failed.is_some() {
                self.halt();
            }
            return Reach::Here;
        }
        if self.failed == Some(goal) {
            return Reach::Failed;
        }
        if self.goal != Some(goal) {
            self.set_goal(Some(goal));
        }
        Reach::Walking
    }
}

/// Units in the order the simulation visits them: sorted by cell. Query order changes whenever a
/// component is added to a unit, for example by selecting it, and must not decide any outcome.
#[derive(Resource, Default)]
pub struct SimOrder(pub Vec<Entity>);

pub fn order_units(
    units: Query<(Entity, &Tile)>,
    mut order: ResMut<SimOrder>,
    mut scratch: Local<Vec<(i32, i32, Entity)>>,
) {
    scratch.clear();
    scratch.extend(units.iter().map(|(e, t)| (t.0.y, t.0.x, e)));
    scratch.sort_unstable_by_key(|(y, x, _)| (*y, *x));
    order.0.clear();
    order.0.extend(scratch.iter().map(|(_, _, e)| *e));
}

pub fn plan_paths(
    order: Res<SimOrder>,
    grid: Res<Grid>,
    mut scratch: ResMut<PathScratch>,
    mut movers: Query<(&Tile, &mut Mover)>,
    mut standing: Local<Vec<bool>>,
    mut cursor: Local<usize>,
) {
    if !movers.iter().any(|(_, mover)| mover.needs_path) {
        return;
    }
    standing.clear();
    standing.resize(grid.cells(), false);
    for (tile, mover) in &movers {
        standing[grid.index(tile.0)] = mover.is_standing();
    }
    let n = order.0.len();
    let first = *cursor;
    let mut served = 0;
    for i in (0..n).map(|i| (first + i) % n) {
        let Ok((tile, mut mover)) = movers.get_mut(order.0[i]) else {
            continue;
        };
        if !mover.needs_path {
            continue;
        }
        if served == PATHS_PER_TICK {
            // The rest go first next tick.
            *cursor = i;
            return;
        }
        served += 1;
        let Some(goal) = mover.goal else { continue };
        let avoid = mover.avoid.take();
        let is_wall = |c: IVec2| standing[grid.index(c)] || avoid == Some(c);
        let result = find_path(&grid, &mut scratch, tile.0, goal, is_wall);
        mover.needs_path = false;
        match (result, avoid) {
            (PathResult::Reached(path), _) | (PathResult::Closest(path), None) => {
                mover.path = path;
            }
            // A detour that does not arrive is worse than waiting: keep the old path.
            (_, Some(_)) => {}
            (PathResult::None, None) => mover.fail(),
        }
    }
    *cursor = 0;
}

pub fn step_units(
    order: Res<SimOrder>,
    mut grid: ResMut<Grid>,
    mut units: Query<(&mut Tile, &mut Mover, &UnitKind)>,
) {
    for &unit in &order.0 {
        let Ok((tile, mut mover, _)) = units.get_mut(unit) else {
            continue;
        };
        if mover.prev != mover.curr {
            mover.prev = mover.curr;
        }
        if let Some(mut step) = mover.step {
            step.progress += mover.speed;
            let length = step_length(step.from, tile.0);
            if step.progress >= length {
                grid.release(step.from, unit);
                mover.carry = step.progress - length;
                mover.step = None;
            } else {
                mover.step = Some(step);
            }
        }
    }
    for &unit in &order.0 {
        start_step(unit, &mut grid, &mut units);
    }
    for &unit in &order.0 {
        let Ok((tile, mut mover, _)) = units.get_mut(unit) else {
            continue;
        };
        let to = cell_centre(tile.0);
        let curr = match mover.step {
            Some(step) => {
                let done = step.progress as f32 / step_length(step.from, tile.0) as f32;
                cell_centre(step.from).lerp(to, done)
            }
            None => to,
        };
        if mover.curr != curr {
            mover.curr = curr;
        }
    }
}

fn step_length(from: IVec2, to: IVec2) -> u32 {
    if (to - from).element_product() == 0 {
        STEP_CARDINAL
    } else {
        STEP_DIAGONAL
    }
}

fn start_step(
    unit: Entity,
    grid: &mut Grid,
    units: &mut Query<(&mut Tile, &mut Mover, &UnitKind)>,
) {
    let Ok((mut tile, mut mover, kind)) = units.get_mut(unit) else {
        return;
    };
    if mover.step.is_some() || mover.needs_path {
        return;
    }
    let Some(goal) = mover.goal else {
        if mover.carry != 0 {
            mover.carry = 0;
        }
        return;
    };
    let (here, kind) = (tile.0, *kind);
    let Some(&next) = mover.path.last() else {
        // Either arrived, or at the end of a path that only led as near as possible.
        mover.carry = 0;
        if goal.is_met(here) {
            mover.halt();
        } else {
            mover.fail();
        }
        return;
    };
    if !grid.can_step(here, next) {
        mover.path.clear();
        mover.needs_path = true;
        return;
    }
    if grid.claim(next, unit) {
        take_step(&mut tile, &mut mover, next);
        return;
    }

    mover.carry = 0;
    let other = grid.occupant(next).filter(|o| *o != unit);
    let (mut other_stands, mut swaps) = (true, false);
    if let Some((_, theirs, their_kind)) = other.and_then(|o| units.get(o).ok()) {
        other_stands = theirs.is_standing();
        swaps = kind == *their_kind
            && theirs.step.is_none()
            && !theirs.needs_path
            && theirs.path.last() == Some(&here);
    }
    if let (true, Some(other)) = (swaps, other) {
        // Two of the same side walking into each other change places.
        grid.swap_occupants(here, next);
        for (e, to) in [(unit, next), (other, here)] {
            if let Ok((mut tile, mut mover, _)) = units.get_mut(e) {
                take_step(&mut tile, &mut mover, to);
            }
        }
        return;
    }
    let Ok((_, mut mover, _)) = units.get_mut(unit) else {
        return;
    };
    mover.wait += 1;
    let patience = if other_stands {
        PATIENCE_STANDING
    } else {
        PATIENCE
    };
    if mover.wait >= patience {
        mover.wait = 0;
        mover.repaths += 1;
        if mover.repaths > MAX_REPATHS {
            mover.fail();
        } else {
            mover.avoid = Some(next);
            mover.needs_path = true;
        }
    }
}

fn take_step(tile: &mut Tile, mover: &mut Mover, to: IVec2) {
    mover.step = Some(Step {
        from: tile.0,
        progress: mover.carry,
    });
    tile.0 = to;
    mover.path.pop();
    mover.carry = 0;
    mover.wait = 0;
    mover.repaths = 0;
}

/// Everything a new unit needs. The caller has already claimed the cell.
pub fn unit_bundle(kind: UnitKind, visual: VisualId, at: IVec2) -> impl Bundle {
    let p = cell_centre(at);
    (
        kind,
        visual,
        Tile(at),
        Mover::new(kind.def().speed, at),
        PickBox(kind.def().pick_half),
        super::orders::UnitOrder::default(),
        super::items::Bag::default(),
        super::combat::Vitals::new(kind),
        Activity::default(),
        Held::default(),
        Transform::from_xyz(p.x, 0.0, p.y),
        Visibility::default(),
    )
}

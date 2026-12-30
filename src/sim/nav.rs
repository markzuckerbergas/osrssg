//! Path search on the grid.

use std::{cmp::Reverse, collections::BinaryHeap, collections::VecDeque};

use bevy::prelude::*;

use super::grid::{cells_of, gap, Grid, NEIGHBOURS};

const CARDINAL: u32 = 10;
const DIAGONAL: u32 = 14;
/// A search gives up after looking at this many cells and returns the nearest it found.
/// Enough for the whole map, so that a long way round is always found.
const MAX_EXPANSIONS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavGoal {
    /// Exactly this cell.
    Cell(IVec2),
    /// Any cell that shares a side with the footprint.
    Beside { min: IVec2, size: IVec2 },
    /// The cell itself or one that shares a side with it.
    OnOrBeside(IVec2),
}

impl NavGoal {
    pub fn is_met(self, c: IVec2) -> bool {
        match self {
            NavGoal::Cell(goal) => c == goal,
            NavGoal::Beside { min, size } => gap(c, min, size).element_sum() == 1,
            NavGoal::OnOrBeside(goal) => gap(c, goal, IVec2::ONE).element_sum() <= 1,
        }
    }

    /// Never more than the real cost, which is what makes the found path a shortest one.
    fn heuristic(self, c: IVec2) -> u32 {
        match self {
            NavGoal::Cell(goal) => octile(gap(c, goal, IVec2::ONE)),
            NavGoal::Beside { min, size } => octile(gap(c, min, size)).saturating_sub(CARDINAL),
            NavGoal::OnOrBeside(goal) => octile(gap(c, goal, IVec2::ONE)).saturating_sub(CARDINAL),
        }
    }
}

fn octile(d: IVec2) -> u32 {
    let (long, short) = (d.max_element() as u32, d.min_element() as u32);
    CARDINAL * (long - short) + DIAGONAL * short
}

/// Search memory, kept between searches so that a search allocates nothing.
#[derive(Resource, Default)]
pub struct PathScratch {
    /// Searches since the start, for the benchmark and the tests.
    pub searches: u64,
    generation: u32,
    stamp: Vec<u32>,
    cost: Vec<u32>,
    parent: Vec<u32>,
    open: BinaryHeap<Reverse<(u32, u32, u32)>>,
}

#[derive(Debug, PartialEq)]
pub enum PathResult {
    Reached(Vec<IVec2>),
    /// The goal cannot be reached; this leads to the reachable cell nearest to it.
    Closest(Vec<IVec2>),
    None,
}

/// A* over the eight neighbours. `is_wall` adds temporary walls such as standing units.
/// Paths are in reverse order (the next cell is last) and leave out the start.
pub fn find_path(
    grid: &Grid,
    scratch: &mut PathScratch,
    start: IVec2,
    goal: NavGoal,
    is_wall: impl Fn(IVec2) -> bool,
) -> PathResult {
    let s = scratch;
    s.searches += 1;
    s.stamp.resize(grid.cells(), 0);
    s.cost.resize(grid.cells(), 0);
    s.parent.resize(grid.cells(), 0);
    s.generation += 1;
    s.open.clear();

    let width = grid.size().x;
    let cell = |i: u32| IVec2::new(i as i32 % width, i as i32 / width);
    let start_index = grid.index(start) as u32;
    s.stamp[start_index as usize] = s.generation;
    s.cost[start_index as usize] = 0;
    s.parent[start_index as usize] = start_index;
    let start_h = goal.heuristic(start);
    s.open.push(Reverse((start_h, start_h, start_index)));

    let mut best = (start_h, start_index);
    let mut reached = None;
    let mut expansions = 0;
    while let Some(Reverse((f, h, index))) = s.open.pop() {
        let c = cell(index);
        let cost = s.cost[index as usize];
        if f > cost + h {
            continue; // an older, worse entry for this cell
        }
        if goal.is_met(c) {
            reached = Some(index);
            break;
        }
        if h < best.0 {
            best = (h, index);
        }
        expansions += 1;
        if expansions >= MAX_EXPANSIONS {
            break;
        }
        for (i, offset) in NEIGHBOURS.iter().enumerate() {
            let next = c + *offset;
            if !grid.can_step(c, next) || is_wall(next) {
                continue;
            }
            let next_cost = cost + if i < 4 { CARDINAL } else { DIAGONAL };
            let n = grid.index(next);
            if s.stamp[n] == s.generation && s.cost[n] <= next_cost {
                continue;
            }
            s.stamp[n] = s.generation;
            s.cost[n] = next_cost;
            s.parent[n] = index;
            let h = goal.heuristic(next);
            s.open.push(Reverse((next_cost + h, h, n as u32)));
        }
    }

    let trace = |mut index: u32| {
        let mut path = Vec::new();
        while index != start_index {
            path.push(cell(index));
            index = s.parent[index as usize];
        }
        path
    };
    match reached {
        Some(index) => PathResult::Reached(trace(index)),
        None if best.1 != start_index => PathResult::Closest(trace(best.1)),
        None => PathResult::None,
    }
}

/// One free cell per unit, spreading outwards from the clicked cell. The unit nearest to a cell
/// gets it. Units are left out only if the map has no room for them.
pub fn assign_destinations(
    grid: &Grid,
    clicked: IVec2,
    units: &[(Entity, IVec2)],
) -> Vec<(Entity, IVec2)> {
    let clicked = grid.clamp(clicked);
    let mut seen = vec![false; grid.cells()];
    let mut queue = VecDeque::from([clicked]);
    seen[grid.index(clicked)] = true;
    let mut left: Vec<_> = units.to_vec();
    let mut result = Vec::with_capacity(units.len());
    while let Some(c) = queue.pop_front() {
        let Some(nearest) = (0..left.len()).min_by_key(|&i| (left[i].1 - c).length_squared())
        else {
            break;
        };
        let ours = |e| units.iter().any(|(unit, _)| *unit == e);
        if grid.walkable(c) && grid.occupant(c).is_none_or(ours) {
            result.push((left.remove(nearest).0, c));
        }
        for offset in NEIGHBOURS {
            let next = c + offset;
            if grid.in_bounds(next) && !seen[grid.index(next)] {
                seen[grid.index(next)] = true;
                queue.push_back(next);
            }
        }
    }
    result
}

/// A free cell inside `area`, or none after a few tries.
pub fn random_free_cell(
    grid: &Grid,
    rng: &mut impl rand::Rng,
    min: IVec2,
    size: IVec2,
) -> Option<IVec2> {
    use rand::RngExt;
    (0..16)
        .map(|_| min + IVec2::new(rng.random_range(0..size.x), rng.random_range(0..size.y)))
        .find(|c| grid.is_free(*c))
        .or_else(|| cells_of(min, size).find(|c| grid.is_free(*c)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::ChaCha8Rng, RngExt, SeedableRng};

    fn path_cost(start: IVec2, path: &[IVec2]) -> u32 {
        let mut at = start;
        let mut cost = 0;
        for &next in path.iter().rev() {
            cost += octile((next - at).abs());
            at = next;
        }
        cost
    }

    /// Cheapest cost to any goal cell, by relaxing every edge until nothing changes.
    fn reference_cost(grid: &Grid, start: IVec2, goal: NavGoal) -> Option<u32> {
        let mut cost = vec![u32::MAX; grid.cells()];
        cost[grid.index(start)] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            for c in cells_of(IVec2::ZERO, grid.size()) {
                let from = cost[grid.index(c)];
                if from == u32::MAX {
                    continue;
                }
                for offset in NEIGHBOURS {
                    let next = c + offset;
                    if grid.can_step(c, next) {
                        let total = from + octile(offset.abs());
                        if total < cost[grid.index(next)] {
                            cost[grid.index(next)] = total;
                            changed = true;
                        }
                    }
                }
            }
        }
        cells_of(IVec2::ZERO, grid.size())
            .filter(|c| goal.is_met(*c))
            .map(|c| cost[grid.index(c)])
            .min()
            .filter(|c| *c != u32::MAX)
    }

    #[test]
    fn paths_are_shortest_and_legal_on_random_maps() {
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let mut scratch = PathScratch::default();
        for _ in 0..200 {
            let size = IVec2::splat(16);
            let mut grid = Grid::new(size);
            for c in cells_of(IVec2::ZERO, size) {
                if rng.random_range(0..100) < 28 {
                    grid.block(c, IVec2::ONE);
                }
            }
            let mut any = || IVec2::new(rng.random_range(0..16), rng.random_range(0..16));
            let (start, target) = (any(), any());
            for goal in [
                NavGoal::Cell(target),
                NavGoal::OnOrBeside(target),
                NavGoal::Beside {
                    min: target,
                    size: IVec2::ONE,
                },
            ] {
                let result = find_path(&grid, &mut scratch, start, goal, |_| false);
                let expected = reference_cost(&grid, start, goal);
                match &result {
                    PathResult::Reached(path) => {
                        assert_eq!(Some(path_cost(start, path)), expected);
                    }
                    _ => assert_eq!(expected, None),
                }
                if let PathResult::Reached(path) | PathResult::Closest(path) = &result {
                    let mut at = start;
                    for &next in path.iter().rev() {
                        assert!(grid.can_step(at, next));
                        at = next;
                    }
                }
            }
        }
    }

    #[test]
    fn a_group_gets_distinct_free_cells() {
        let mut grid = Grid::new(IVec2::splat(12));
        grid.block(IVec2::new(5, 5), IVec2::new(2, 2));
        let units: Vec<_> = (0..12)
            .map(|i| {
                (
                    Entity::from_raw_u32(i + 1).unwrap(),
                    IVec2::new(i as i32, 0),
                )
            })
            .collect();
        let slots = assign_destinations(&grid, IVec2::new(5, 5), &units);
        assert_eq!(slots.len(), 12);
        for (i, (_, a)) in slots.iter().enumerate() {
            assert!(grid.walkable(*a));
            assert!(slots[i + 1..].iter().all(|(_, b)| a != b));
        }
    }
}

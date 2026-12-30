//! What the player's characters and buildings see now, and what they have ever seen.

use bevy::prelude::*;

use super::{
    defs::UnitKind,
    grid::{cells_of, gap, Grid},
    units::{Footprint, Tile},
    world::Building,
};

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Vision {
    size: IVec2,
    explored: Vec<bool>,
    visible: Vec<bool>,
}

impl Vision {
    pub fn new(size: IVec2) -> Self {
        let cells = (size.x * size.y) as usize;
        Self {
            size,
            explored: vec![false; cells],
            visible: vec![false; cells],
        }
    }

    /// Lengths of alternating runs of unexplored and explored cells.
    pub fn explored_runs(&self) -> Vec<u32> {
        let mut runs = vec![0];
        let mut now = false;
        for &cell in &self.explored {
            if cell != now {
                now = cell;
                runs.push(0);
            }
            *runs.last_mut().unwrap() += 1;
        }
        runs
    }

    pub fn from_runs(size: IVec2, runs: &[u32]) -> Self {
        let cells = runs
            .iter()
            .enumerate()
            .flat_map(|(i, n)| std::iter::repeat_n(i % 2 == 1, *n as usize));
        Self {
            explored: cells.collect(),
            ..Self::new(size)
        }
    }

    fn index(&self, c: IVec2) -> Option<usize> {
        let inside = gap(c, IVec2::ZERO, self.size) == IVec2::ZERO;
        inside.then(|| (c.y * self.size.x + c.x) as usize)
    }

    /// In sight right now.
    pub fn is_visible(&self, c: IVec2) -> bool {
        self.index(c).is_some_and(|i| self.visible[i])
    }

    /// Seen at some time, now included.
    pub fn is_explored(&self, c: IVec2) -> bool {
        self.index(c).is_some_and(|i| self.explored[i])
    }

    pub fn sees_any(&self, at: &Footprint) -> bool {
        cells_of(at.min, at.size).any(|c| self.is_visible(c))
    }

    pub fn has_explored_any(&self, at: &Footprint) -> bool {
        cells_of(at.min, at.size).any(|c| self.is_explored(c))
    }

    /// Reveals everything within `sight` cells of the footprint.
    fn look_from(&mut self, min: IVec2, size: IVec2, sight: i32) {
        // A little more than the radius squared, which makes the rounder circle on a grid.
        let reach = sight * (sight + 1);
        for c in cells_of(min - sight, size + 2 * sight) {
            if gap(c, min, size).length_squared() <= reach {
                if let Some(i) = self.index(c) {
                    self.visible[i] = true;
                    self.explored[i] = true;
                }
            }
        }
    }
}

pub fn setup(mut commands: Commands, grid: Res<Grid>) {
    commands.insert_resource(Vision::new(grid.size()));
}

/// Looks around again, but only when somebody has moved, appeared or gone.
pub fn look_around(
    mut vision: ResMut<Vision>,
    moved: Query<(), Or<(Changed<Tile>, Added<Building>)>>,
    units: Query<(&Tile, &UnitKind)>,
    buildings: Query<(&Footprint, &Building)>,
) {
    if moved.is_empty() {
        return;
    }
    let mut next = vision.clone();
    next.visible.fill(false);
    for (tile, kind) in &units {
        if let Some(sight) = kind.def().sight {
            next.look_from(tile.0, IVec2::ONE, sight);
        }
    }
    for (at, building) in &buildings {
        next.look_from(at.min, at.size, building.kind.def().sight);
    }
    vision.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sight_is_round_and_stops_at_the_edge_of_the_map() {
        let mut vision = Vision::new(IVec2::splat(20));
        vision.look_from(IVec2::new(2, 10), IVec2::ONE, 5);
        assert!(vision.is_visible(IVec2::new(7, 10)));
        assert!(!vision.is_visible(IVec2::new(8, 10)));
        assert!(!vision.is_visible(IVec2::new(7, 15)), "a corner");
        assert!(vision.is_visible(IVec2::new(0, 10)));
        assert!(!vision.is_visible(IVec2::new(-1, 10)));
        assert!(!vision.is_explored(IVec2::new(19, 9)), "no wrap-around");
    }
}

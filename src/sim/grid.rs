//! The map: which cells are blocked and which unit holds which cell.
//!
//! Cell `(x, y)` covers world X `x..x+1` and world Z `y..y+1`; its centre is `cell + 0.5`.

use bevy::prelude::*;

/// Cardinal neighbours first, so equal-cost searches prefer straight lines.
pub const NEIGHBOURS: [IVec2; 8] = [
    IVec2::new(1, 0),
    IVec2::new(-1, 0),
    IVec2::new(0, 1),
    IVec2::new(0, -1),
    IVec2::new(1, 1),
    IVec2::new(1, -1),
    IVec2::new(-1, 1),
    IVec2::new(-1, -1),
];

#[derive(Resource, Clone, Debug)]
pub struct Grid {
    size: IVec2,
    blocked: Vec<bool>,
    occupant: Vec<Option<Entity>>,
}

impl Grid {
    pub fn new(size: IVec2) -> Self {
        let cells = (size.x * size.y) as usize;
        Self {
            size,
            blocked: vec![false; cells],
            occupant: vec![None; cells],
        }
    }

    pub fn size(&self) -> IVec2 {
        self.size
    }

    pub fn cells(&self) -> usize {
        self.blocked.len()
    }

    pub fn in_bounds(&self, c: IVec2) -> bool {
        c.x >= 0 && c.y >= 0 && c.x < self.size.x && c.y < self.size.y
    }

    /// Row-major index. The cell must be in bounds.
    pub fn index(&self, c: IVec2) -> usize {
        debug_assert!(self.in_bounds(c));
        (c.y * self.size.x + c.x) as usize
    }

    pub fn clamp(&self, c: IVec2) -> IVec2 {
        c.clamp(IVec2::ZERO, self.size - 1)
    }

    pub fn walkable(&self, c: IVec2) -> bool {
        self.in_bounds(c) && !self.blocked[self.index(c)]
    }

    pub fn occupant(&self, c: IVec2) -> Option<Entity> {
        self.in_bounds(c)
            .then(|| self.occupant[self.index(c)])
            .flatten()
    }

    /// Walkable and held by nobody.
    pub fn is_free(&self, c: IVec2) -> bool {
        self.walkable(c) && self.occupant(c).is_none()
    }

    pub fn block(&mut self, min: IVec2, size: IVec2) {
        for c in cells_of(min, size) {
            let i = self.index(c);
            self.blocked[i] = true;
        }
    }

    /// Opens cells again when what stood on them is gone.
    pub fn unblock(&mut self, min: IVec2, size: IVec2) {
        for c in cells_of(min, size) {
            let i = self.index(c);
            self.blocked[i] = false;
        }
    }

    /// Takes a free cell for `unit`. False if it is blocked or held by someone else.
    pub fn claim(&mut self, c: IVec2, unit: Entity) -> bool {
        if !self.walkable(c) || self.occupant(c).is_some_and(|o| o != unit) {
            return false;
        }
        let i = self.index(c);
        self.occupant[i] = Some(unit);
        true
    }

    /// Gives a cell back. Does nothing if another unit holds it, as after a swap.
    pub fn release(&mut self, c: IVec2, unit: Entity) {
        if self.occupant(c) == Some(unit) {
            let i = self.index(c);
            self.occupant[i] = None;
        }
    }

    pub fn swap_occupants(&mut self, a: IVec2, b: IVec2) {
        let (a, b) = (self.index(a), self.index(b));
        self.occupant.swap(a, b);
    }

    /// One step to a neighbouring cell. A diagonal needs both cells beside it open, so that no
    /// unit cuts the corner of an obstacle.
    pub fn can_step(&self, from: IVec2, to: IVec2) -> bool {
        self.walkable(to)
            && self.walkable(IVec2::new(from.x, to.y))
            && self.walkable(IVec2::new(to.x, from.y))
    }
}

pub fn cells_of(min: IVec2, size: IVec2) -> impl Iterator<Item = IVec2> {
    (0..size.y).flat_map(move |y| (0..size.x).map(move |x| min + IVec2::new(x, y)))
}

pub fn cell_centre(c: IVec2) -> Vec2 {
    c.as_vec2() + 0.5
}

pub fn footprint_centre(min: IVec2, size: IVec2) -> Vec2 {
    min.as_vec2() + size.as_vec2() / 2.0
}

pub fn world_to_cell(p: Vec2) -> IVec2 {
    p.floor().as_ivec2()
}

/// Distance in cells from `c` to a footprint, per axis. Zero on both axes means inside it.
pub fn gap(c: IVec2, min: IVec2, size: IVec2) -> IVec2 {
    let max = min + size - 1;
    (min - c).max(c - max).max(IVec2::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_round_trip() {
        for c in [IVec2::ZERO, IVec2::new(3, 7), IVec2::new(-2, 5)] {
            assert_eq!(world_to_cell(cell_centre(c)), c);
        }
        assert_eq!(world_to_cell(Vec2::new(-0.1, 0.0)), IVec2::new(-1, 0));
    }

    #[test]
    fn diagonal_past_a_blocked_corner_is_refused() {
        let mut grid = Grid::new(IVec2::splat(4));
        grid.block(IVec2::new(1, 0), IVec2::ONE);
        assert!(!grid.can_step(IVec2::ZERO, IVec2::ONE));
        assert!(grid.can_step(IVec2::ZERO, IVec2::new(0, 1)));
        assert!(!grid.can_step(IVec2::ZERO, IVec2::new(-1, 0)));
    }

    #[test]
    fn a_held_cell_cannot_be_claimed_or_released_by_another_unit() {
        let mut grid = Grid::new(IVec2::splat(4));
        let (a, b) = (
            Entity::from_raw_u32(1).unwrap(),
            Entity::from_raw_u32(2).unwrap(),
        );
        assert!(grid.claim(IVec2::ONE, a));
        assert!(!grid.claim(IVec2::ONE, b));
        grid.release(IVec2::ONE, b);
        assert_eq!(grid.occupant(IVec2::ONE), Some(a));
    }
}

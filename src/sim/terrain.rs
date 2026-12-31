//! The height of the ground. Hills are only for the eye: they block nobody and slow nobody down.

use bevy::prelude::*;
use rand::RngExt;

use super::grid::cells_of;

/// Heights are kept in steps of this many cells, which makes them small to save.
const STEP: f32 = 0.05;

/// A round hill. `height` over `radius` decides how steep it is.
#[derive(Clone, Copy, Debug)]
pub struct Hill {
    pub middle: Vec2,
    pub radius: f32,
    pub height: f32,
}

impl Hill {
    /// Steeper than this, and the camera could not see what stands behind it.
    const STEEPEST: f32 = 0.36;

    pub fn random(rng: &mut impl rand::Rng, middle: Vec2, radius: f32) -> Self {
        let steep = rng.random_range(0.75 * Self::STEEPEST..Self::STEEPEST);
        Self {
            middle,
            radius,
            height: radius * steep,
        }
    }

    fn at(&self, p: Vec2) -> f32 {
        let d = (p.distance(self.middle) / self.radius).min(1.0);
        self.height * 0.5 * (1.0 + (std::f32::consts::PI * d).cos())
    }
}

/// One height for every corner of a cell. Each cell is two triangles, parted from its first corner
/// to the opposite one; the mesh of the ground is built the same way.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Terrain {
    corners: IVec2,
    heights: Vec<u8>,
}

impl Terrain {
    pub fn flat(size: IVec2) -> Self {
        let corners = size + 1;
        Self {
            corners,
            heights: vec![0; (corners.x * corners.y) as usize],
        }
    }

    pub fn with_hills(size: IVec2, hills: &[Hill]) -> Self {
        let mut terrain = Self::flat(size);
        for (height, c) in terrain
            .heights
            .iter_mut()
            .zip(cells_of(IVec2::ZERO, size + 1))
        {
            let top = hills.iter().map(|h| h.at(c.as_vec2())).fold(0.0, f32::max);
            *height = (top / STEP).round() as u8;
        }
        terrain
    }

    /// Lengths of runs of equal heights.
    pub fn runs(&self) -> Vec<(u8, u32)> {
        let runs = self.heights.chunk_by(|a, b| a == b);
        runs.map(|run| (run[0], run.len() as u32)).collect()
    }

    /// None if the runs do not fit the map.
    pub fn from_runs(size: IVec2, runs: &[(u8, u32)]) -> Option<Self> {
        let mut terrain = Self::flat(size);
        let total: u64 = runs.iter().map(|(_, n)| u64::from(*n)).sum();
        if total != terrain.heights.len() as u64 {
            return None;
        }
        let heights = runs.iter();
        terrain.heights = heights
            .flat_map(|(h, n)| std::iter::repeat_n(*h, *n as usize))
            .collect();
        Some(terrain)
    }

    pub fn corner(&self, c: IVec2) -> f32 {
        let c = c.clamp(IVec2::ZERO, self.corners - 1);
        f32::from(self.heights[(c.y * self.corners.x + c.x) as usize]) * STEP
    }

    pub fn height(&self, p: Vec2) -> f32 {
        let p = p.clamp(Vec2::ZERO, (self.corners - 1).as_vec2());
        let c = p.floor().as_ivec2();
        let f = p - c.as_vec2();
        let (near, far) = (self.corner(c), self.corner(c + 1));
        if f.x <= f.y {
            let side = self.corner(c + IVec2::Y);
            near + (side - near) * f.y + (far - side) * f.x
        } else {
            let side = self.corner(c + IVec2::X);
            near + (side - near) * f.x + (far - side) * f.y
        }
    }

    /// Straight up from the ground, averaged over about a cell.
    pub fn normal(&self, p: Vec2) -> Vec3 {
        let slope = |d: Vec2| self.height(p - d) - self.height(p + d);
        Vec3::new(slope(Vec2::X * 0.5), 1.0, slope(Vec2::Y * 0.5)).normalize()
    }

    /// Where a ray that comes from above meets the ground.
    pub fn hit(&self, ray: Ray3d) -> Vec2 {
        let (from, dir) = (ray.origin, ray.direction.as_vec3());
        let at_height = |y: f32| from + dir * ((y - from.y) / dir.y);
        let top = f32::from(self.heights.iter().copied().max().unwrap_or(0)) * STEP;
        let mut above = top + STEP;
        while above > 0.0 {
            let below = (above - STEP).max(0.0);
            let p = at_height(below);
            if self.height(p.xz()) >= below {
                let (mut high, mut low) = (above, below);
                for _ in 0..6 {
                    let middle = (high + low) / 2.0;
                    if self.height(at_height(middle).xz()) >= middle {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                return at_height(low).xz();
            }
            above = below;
        }
        at_height(0.0).xz()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hilly() -> Terrain {
        let hill = |x, y, radius| Hill {
            middle: Vec2::new(x, y),
            radius,
            height: radius * Hill::STEEPEST,
        };
        Terrain::with_hills(
            IVec2::splat(40),
            &[hill(12.0, 14.0, 8.0), hill(24.0, 20.0, 9.0)],
        )
    }

    #[test]
    fn heights_survive_being_saved() {
        let terrain = hilly();
        let size = IVec2::splat(40);
        assert_eq!(Terrain::from_runs(size, &terrain.runs()), Some(terrain));
        assert_eq!(Terrain::from_runs(size, &[(0, 5)]), None);
        assert_eq!(Terrain::flat(size).runs().len(), 1);
    }

    #[test]
    fn a_ray_ends_on_the_ground_it_points_at() {
        let terrain = hilly();
        let dir = Dir3::new(Vec3::NEG_ONE).unwrap();
        for c in cells_of(IVec2::splat(2), IVec2::splat(34)) {
            let p = c.as_vec2() + 0.3;
            let target = Vec3::new(p.x, terrain.height(p), p.y);
            let hit = terrain.hit(Ray3d::new(target + Vec3::splat(20.0), dir));
            assert!(hit.distance(p) < 0.1, "{p} but {hit}");
        }
    }

    #[test]
    fn no_slope_hides_what_is_behind_it() {
        let terrain = hilly();
        for c in cells_of(IVec2::ZERO, IVec2::splat(39)) {
            let climb = (terrain.corner(c + 1) - terrain.corner(c)).abs();
            // The camera looks down by 1 for every step from corner to corner.
            assert!(climb < 0.9, "{climb}");
        }
    }
}

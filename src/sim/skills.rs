//! Experience and levels.

use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Skill {
    Woodcutting,
    Mining,
    Smithing,
    Cooking,
    Attack,
    Strength,
    Defence,
}

impl Skill {
    pub const ALL: [Self; 7] = [
        Self::Woodcutting,
        Self::Mining,
        Self::Smithing,
        Self::Cooking,
        Self::Attack,
        Self::Strength,
        Self::Defence,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Woodcutting => "Woodcutting",
            Self::Mining => "Mining",
            Self::Smithing => "Smithing",
            Self::Cooking => "Cooking",
            Self::Attack => "Attack",
            Self::Strength => "Strength",
            Self::Defence => "Defence",
        }
    }
}

pub const LEVEL_CAP: u32 = 40;

/// Total experience at which a level is reached: 0, 100, 250, 450, ... Each level costs 50 more
/// than the one before it.
pub const fn xp_for_level(level: u32) -> u32 {
    25 * (level - 1) * (level + 2)
}

pub fn level_for_xp(xp: u32) -> u32 {
    (1..=LEVEL_CAP)
        .rev()
        .find(|level| xp_for_level(*level) <= xp)
        .unwrap_or(1)
}

#[derive(Component, Default, Clone, Debug, PartialEq)]
pub struct Skills {
    xp: [u32; Skill::ALL.len()],
}

impl Skills {
    pub fn xp(&self, skill: Skill) -> u32 {
        self.xp[skill as usize]
    }

    pub fn level(&self, skill: Skill) -> u32 {
        level_for_xp(self.xp(skill))
    }

    /// Returns the new level if this raised it.
    pub fn add(&mut self, skill: Skill, xp: u32) -> Option<u32> {
        let before = self.level(skill);
        let total = &mut self.xp[skill as usize];
        *total = (*total + xp).min(xp_for_level(LEVEL_CAP));
        let after = self.level(skill);
        (after > before).then_some(after)
    }

    /// How far into the current level, from 0 to 1. Full at the cap.
    pub fn progress(&self, skill: Skill) -> f32 {
        let level = self.level(skill);
        if level == LEVEL_CAP {
            return 1.0;
        }
        let (from, to) = (xp_for_level(level), xp_for_level(level + 1));
        (self.xp(skill) - from) as f32 / (to - from) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_start_exactly_at_their_threshold() {
        assert_eq!(xp_for_level(1), 0);
        for level in 2..=LEVEL_CAP {
            assert_eq!(level_for_xp(xp_for_level(level)), level);
            assert_eq!(level_for_xp(xp_for_level(level) - 1), level - 1);
        }
    }

    #[test]
    fn add_reports_a_level_up_once_and_stops_at_the_cap() {
        let mut skills = Skills::default();
        assert_eq!(skills.add(Skill::Mining, 99), None);
        assert_eq!(skills.add(Skill::Mining, 1), Some(2));
        assert_eq!(skills.add(Skill::Mining, 1), None);
        assert_eq!(skills.level(Skill::Cooking), 1);
        skills.add(Skill::Mining, 1_000_000);
        assert_eq!(skills.level(Skill::Mining), LEVEL_CAP);
        assert_eq!(skills.progress(Skill::Mining), 1.0);
    }
}

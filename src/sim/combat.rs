//! Hitpoints, melee and food.
//!
//! A fighter swings on a fixed cadence. Each swing first rolls whether it lands, from the
//! attacker's accuracy against the target's defence, and then how hard, from 1 to a maximum that
//! grows with strength and the weapon.

use bevy::prelude::*;
use rand::RngExt;

use super::{
    defs::{ItemId, ItemUse, ResourceKind, UnitKind},
    grid::{cell_centre, Grid},
    items::Bag,
    nav::{assign_destinations, NavGoal},
    orders::{AfterFight, GatherPhase, UnitOrder},
    skills::{Skill, Skills},
    units::{Footprint, Mover, Reach, SimOrder, Tile},
    vision::Vision,
    work::award,
    world::{spawn_ground_item, House, Roam, SimRng},
    Feedback, Milestones, Refusal, SimTick,
};

const XP_PER_DAMAGE: u32 = 8;
/// For being swung at, hit or miss.
const XP_PER_SWING_TAKEN: u32 = 6;
const BITE_TICKS: u64 = 30;
/// How long a character that has caught up needs before its first blow. A walking cow stays on a
/// cell for 20 ticks, and is gone again after that.
const CHARACTER_WIND_UP: u64 = 2;
/// How far a hunter looks for the next animal.
const HUNT_RADIUS: i32 = 10;
/// How often wild animals look for somebody to attack.
const PROWL_TICKS: u64 = 10;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Vitals {
    pub hp: u32,
    pub max_hp: u32,
    next_swing: u64,
    next_bite: u64,
    next_regen: u64,
}

impl Vitals {
    pub fn new(kind: UnitKind) -> Self {
        let hp = kind.def().hp;
        Self {
            hp,
            max_hp: hp,
            next_swing: 0,
            next_bite: 0,
            next_regen: 0,
        }
    }

    pub fn is_eating(&self, tick: u64) -> bool {
        tick + BITE_TICKS / 2 < self.next_bite
    }
}

pub fn max_hp(defence: u32) -> u32 {
    18 + 2 * defence
}

/// Chance to land a swing, in thousandths.
pub fn hit_chance(accuracy: u32, defence: u32) -> u32 {
    (500 + 40 * (accuracy as i32 - defence as i32)).clamp(100, 950) as u32
}

pub fn max_hit(strength: u32, power: u32) -> u32 {
    2 + (strength + power) / 3
}

/// Accuracy, defence and maximum hit of a unit as it stands.
pub fn stats(kind: UnitKind, skills: Option<&Skills>, bag: &Bag) -> (u32, u32, u32) {
    let def = kind.def();
    let level = |skill, base| skills.map_or(base, |s| s.level(skill));
    let (accuracy, power) = match bag.weapon().map(|w| w.def().usage) {
        Some(ItemUse::Weapon { accuracy, power }) => (accuracy as u32, power),
        _ => (0, 0),
    };
    (
        level(Skill::Attack, def.attack) + accuracy,
        level(Skill::Defence, def.defence),
        max_hit(level(Skill::Strength, def.strength), power),
    )
}

/// One bite. Returns the hitpoints healed.
pub fn eat(
    item: ItemId,
    bag: &mut Bag,
    vitals: &mut Vitals,
    tick: u64,
    milestones: &mut Milestones,
) -> Result<u32, Refusal> {
    let heal = item.heal().ok_or(Refusal::NotFood)?;
    if tick < vitals.next_bite {
        return Err(Refusal::StillChewing);
    }
    if bag.remove(item, 1) == 0 {
        return Err(Refusal::NotFood);
    }
    let before = vitals.hp;
    vitals.hp = (vitals.hp + heal).min(vitals.max_hp);
    vitals.next_bite = tick + BITE_TICKS;
    if item == ItemId::CookedMeat {
        milestones.eaten = true;
    }
    Ok(vitals.hp - before)
}

/// Wild animals go for the nearest character that comes close to them and to their home.
pub fn prowl(
    order: Res<SimOrder>,
    tick: Res<SimTick>,
    mut units: Query<(&Tile, &UnitKind, &mut UnitOrder, &mut Mover, Option<&Roam>)>,
    mut feedback: MessageWriter<Feedback>,
    mut prey: Local<Vec<(Entity, IVec2)>>,
) {
    if !tick.0.is_multiple_of(PROWL_TICKS) {
        return;
    }
    prey.clear();
    prey.extend(order.0.iter().filter_map(|&e| {
        let (tile, kind, current, ..) = units.get(e).ok()?;
        let awake = !matches!(current, UnitOrder::Downed { .. });
        (*kind == UnitKind::Character && awake).then_some((e, tile.0))
    }));
    for &unit in &order.0 {
        let Ok((tile, kind, mut current, mut mover, Some(roam))) = units.get_mut(unit) else {
            continue;
        };
        let def = kind.def();
        if def.aggro == 0 || !matches!(*current, UnitOrder::Idle | UnitOrder::Move { .. }) {
            continue;
        }
        let within = |a: IVec2, b: IVec2, d| (a - b).abs().max_element() <= d;
        let nearest = prey
            .iter()
            .filter(|(_, at)| within(*at, tile.0, def.aggro) && within(*at, roam.home, def.leash))
            .min_by_key(|(_, at)| (*at - tile.0).length_squared());
        if let Some(&(target, last_cell)) = nearest {
            *current = UnitOrder::Attack {
                target,
                last_cell,
                engaged: false,
                after: AfterFight::Rest,
            };
            mover.halt();
            feedback.write(Feedback::Hunted { unit: target });
        }
    }
}

type Fighter<'a> = (
    &'a mut Tile,
    &'a UnitKind,
    &'a mut UnitOrder,
    &'a mut Mover,
    &'a mut Vitals,
    &'a mut Bag,
    Option<&'a mut Skills>,
    Option<&'a Roam>,
);

#[allow(clippy::too_many_arguments)]
pub fn fight(
    order: Res<SimOrder>,
    tick: Res<SimTick>,
    mut grid: ResMut<Grid>,
    mut rng: ResMut<SimRng>,
    mut units: Query<Fighter>,
    vision: Res<Vision>,
    house: Single<&Footprint, With<House>>,
    mut milestones: ResMut<Milestones>,
    mut feedback: MessageWriter<Feedback>,
    mut commands: Commands,
) {
    let tick = tick.0;
    for &unit in &order.0 {
        let Ok((mut tile, kind, mut current, mut mover, mut vitals, mut bag, skills, roam)) =
            units.get_mut(unit)
        else {
            continue;
        };
        let (here, kind, def) = (tile.0, *kind, kind.def());

        if let UnitOrder::Downed { until } = *current {
            if tick >= until && !mover.is_stepping() {
                if kind == UnitKind::Character {
                    vitals.hp = vitals.max_hp / 2;
                    *current = UnitOrder::Idle;
                    // It wakes up in front of the house, not where the danger still is.
                    let door = house.min + IVec2::new(house.size.x / 2, house.size.y);
                    if let Some(&(_, to)) =
                        assign_destinations(&grid, door, &[(unit, here)]).first()
                    {
                        grid.release(here, unit);
                        grid.claim(to, unit);
                        tile.0 = to;
                        mover.place(to);
                    }
                } else {
                    grid.release(here, unit);
                    commands.entity(unit).try_despawn();
                }
            }
            continue;
        }
        if vitals.hp < vitals.max_hp && tick >= vitals.next_regen {
            if vitals.next_regen > 0 {
                vitals.hp += 1;
            }
            vitals.next_regen = if vitals.hp < vitals.max_hp {
                tick + def.regen_ticks
            } else {
                0
            };
        }
        if vitals.hp * 2 <= vitals.max_hp && bag.has(ItemId::CookedMeat) {
            let meal = eat(
                ItemId::CookedMeat,
                &mut bag,
                &mut vitals,
                tick,
                &mut milestones,
            );
            if let Ok(amount) = meal {
                feedback.write(Feedback::Healed { unit, amount });
            }
        }

        let UnitOrder::Attack {
            target,
            last_cell,
            engaged,
            after,
        } = *current
        else {
            continue;
        };
        let (accuracy, _, hardest) = stats(kind, skills.as_deref(), &bag);
        let bag_full = bag.free() == 0;
        // One that is being hit stands its ground, wherever it is.
        let home = roam.map(|roam| roam.home);
        let strayed =
            !engaged && home.is_some_and(|home| (here - home).abs().max_element() > def.leash);

        let their_cell = units.get(target).ok().and_then(|(tile, _, order, ..)| {
            (!matches!(order, UnitOrder::Downed { .. })).then_some(tile.0)
        });
        let Some(their_cell) = their_cell.filter(|_| !strayed) else {
            // Won, or lost sight of it.
            let next = match after {
                AfterFight::Hunt(prey) if !bag_full => nearest_prey(
                    &order, &units, &vision, prey, last_cell,
                )
                .map(|(target, last_cell)| UnitOrder::Attack {
                    target,
                    last_cell,
                    engaged: false,
                    after,
                }),
                AfterFight::Gather { node, kind, near } => Some(back_to_work(node, kind, near)),
                _ => home.and_then(|home| {
                    let free = assign_destinations(&grid, home, &[(unit, here)]);
                    free.first().map(|(_, to)| UnitOrder::Move { to: *to })
                }),
            };
            let Ok((_, _, mut current, mut mover, ..)) = units.get_mut(unit) else {
                continue;
            };
            mover.halt();
            *current = next.unwrap_or_default();
            if matches!(after, AfterFight::Hunt(_)) && bag_full {
                feedback.write(Feedback::Refused {
                    unit,
                    why: Refusal::BagFull,
                });
            }
            continue;
        };

        let goal = NavGoal::Beside {
            min: their_cell,
            size: IVec2::ONE,
        };
        {
            let Ok((_, _, mut current, mut mover, mut vitals, ..)) = units.get_mut(unit) else {
                continue;
            };
            let reach = mover.go(here, goal);
            if reach == Reach::Failed {
                mover.halt();
                *current = match after {
                    AfterFight::Gather { node, kind, near } => back_to_work(node, kind, near),
                    _ => UnitOrder::Idle,
                };
                if matches!(after, AfterFight::Hunt(_)) {
                    feedback.write(Feedback::Refused {
                        unit,
                        why: Refusal::NoWay,
                    });
                }
                continue;
            }
            let here_now = reach == Reach::Here;
            if here_now {
                mover.face = Some(cell_centre(their_cell));
            }
            if (their_cell, here_now) != (last_cell, engaged) {
                *current = UnitOrder::Attack {
                    target,
                    last_cell: their_cell,
                    engaged: here_now,
                    after,
                };
            }
            if here_now && !engaged {
                let wind_up = if kind == UnitKind::Character {
                    CHARACTER_WIND_UP
                } else {
                    def.cadence / 4
                };
                vitals.next_swing = vitals.next_swing.max(tick + wind_up);
            }
            if !here_now || tick < vitals.next_swing {
                continue;
            }
            vitals.next_swing = tick + def.cadence;
        }

        feedback.write(Feedback::Swing { unit });
        let Ok([attacker, defender]) = units.get_many_mut([unit, target]) else {
            continue;
        };
        let (_, _, _, _, _, mut bag, skills, _) = attacker;
        let (
            _,
            their_kind,
            mut their_order,
            mut their_mover,
            mut their_vitals,
            their_bag,
            their_skills,
            _,
        ) = defender;
        let (_, defence, _) = stats(*their_kind, their_skills.as_deref(), &their_bag);
        let damage = if rng.0.random_range(0..1000) < hit_chance(accuracy, defence) {
            rng.0.random_range(1..=hardest).min(their_vitals.hp)
        } else {
            0
        };
        their_vitals.hp -= damage;
        feedback.write(Feedback::Hit {
            target,
            amount: damage,
        });
        if let Some(mut skills) = skills {
            if damage > 0 {
                let xp = XP_PER_DAMAGE * damage;
                award(&mut skills, Skill::Attack, xp, unit, &mut feedback);
                award(&mut skills, Skill::Strength, xp, unit, &mut feedback);
            }
        }
        if let Some(mut skills) = their_skills {
            award(
                &mut skills,
                Skill::Defence,
                XP_PER_SWING_TAKEN,
                target,
                &mut feedback,
            );
            let max = max_hp(skills.level(Skill::Defence));
            if max > their_vitals.max_hp {
                their_vitals.hp += max - their_vitals.max_hp;
                their_vitals.max_hp = max;
            }
        }

        if their_vitals.hp == 0 {
            *their_order = UnitOrder::Downed {
                until: tick + their_kind.def().down_ticks,
            };
            their_mover.halt();
            feedback.write(Feedback::Down { unit: target });
            for &(item, n) in their_kind.def().loot {
                let mut left = n;
                while left > 0 && bag.add(item) {
                    milestones.note(item);
                    left -= 1;
                }
                if left > 0 {
                    spawn_ground_item(&mut commands, item, left, their_cell);
                }
            }
        } else {
            // Animals always fight back. Characters do so when resting or gathering; on any
            // other errand the player knows better.
            let after = match (*their_kind, &*their_order) {
                (_, UnitOrder::Attack { .. }) => None,
                (
                    UnitKind::Character,
                    UnitOrder::Gather {
                        node, kind, near, ..
                    },
                ) => Some(AfterFight::Gather {
                    node: *node,
                    kind: *kind,
                    near: *near,
                }),
                (UnitKind::Character, UnitOrder::Idle) => Some(AfterFight::Rest),
                (UnitKind::Character, _) => None,
                _ => Some(AfterFight::Rest),
            };
            if let Some(after) = after {
                *their_order = UnitOrder::Attack {
                    target: unit,
                    last_cell: here,
                    engaged: true,
                    after,
                };
                their_mover.halt();
                let ready = tick + their_kind.def().cadence / 4;
                their_vitals.next_swing = their_vitals.next_swing.max(ready);
            }
        }
    }
}

fn back_to_work(node: Entity, kind: ResourceKind, near: IVec2) -> UnitOrder {
    UnitOrder::Gather {
        node,
        kind,
        near,
        phase: GatherPhase::Node,
    }
}

fn nearest_prey(
    order: &SimOrder,
    units: &Query<Fighter>,
    vision: &Vision,
    prey: UnitKind,
    from: IVec2,
) -> Option<(Entity, IVec2)> {
    order
        .0
        .iter()
        .filter_map(|&e| {
            let (tile, kind, order, ..) = units.get(e).ok()?;
            let d = (tile.0 - from).abs();
            (*kind == prey
                && vision.is_visible(tile.0)
                && !matches!(order, UnitOrder::Downed { .. })
                && d.max_element() <= HUNT_RADIUS)
                .then_some((d.length_squared(), e, tile.0))
        })
        .min_by_key(|(d, ..)| *d)
        .map(|(_, e, cell)| (e, cell))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_stats_never_hurt() {
        for a in 1..50 {
            for d in 1..50 {
                assert!(hit_chance(a + 1, d) >= hit_chance(a, d));
                assert!(hit_chance(a, d + 1) <= hit_chance(a, d));
                assert!((100..=950).contains(&hit_chance(a, d)));
            }
            assert!(max_hit(a + 1, 0) >= max_hit(a, 0));
        }
        assert!(max_hit(1, 9) > 2 * max_hit(1, 0));
    }

    #[test]
    fn eating_heals_up_to_the_maximum_and_takes_time() {
        let mut milestones = Milestones::default();
        let mut bag = Bag::default();
        bag.add(ItemId::CookedMeat);
        bag.add(ItemId::CookedMeat);
        let mut vitals = Vitals::new(UnitKind::Character);
        vitals.hp = 17;
        let mut bite = |tick| {
            eat(
                ItemId::CookedMeat,
                &mut bag,
                &mut vitals,
                tick,
                &mut milestones,
            )
        };
        assert_eq!(bite(100), Ok(3));
        assert_eq!(bite(101), Err(Refusal::StillChewing));
        assert_eq!(bite(130), Ok(0));
        assert_eq!(bite(200), Err(Refusal::NotFood));
        assert!(milestones.eaten);
    }
}

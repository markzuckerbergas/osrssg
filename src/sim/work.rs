//! Gathering from trees and rocks, and making things at the stations.

use bevy::prelude::*;
use rand::RngExt;

use super::{
    defs::{RecipeId, ResourceKind},
    grid::{footprint_centre, gap},
    items::{sets, Bag, Bank},
    orders::{CraftPhase, GatherPhase, UnitOrder},
    skills::{Skill, Skills},
    units::{Footprint, Mover, Reach, SimOrder, Tile},
    vision::Vision,
    world::{House, ResourceNode, SimRng},
    Feedback, Milestones, Refusal, SimTick,
};

/// How far a gatherer looks for the next tree or rock of the same kind, in explored land.
const RETARGET_RADIUS: i32 = 12;
/// How often one that waits for regrowth looks around.
const WAIT_TICKS: u64 = 20;

/// Gives experience and reports a level-up.
pub fn award(
    skills: &mut Skills,
    skill: Skill,
    xp: u32,
    unit: Entity,
    feedback: &mut MessageWriter<Feedback>,
) {
    if let Some(level) = skills.add(skill, xp) {
        feedback.write(Feedback::LevelUp { unit, skill, level });
    }
}

fn nearest_node(
    nodes: &Query<(&mut ResourceNode, &Footprint)>,
    ids: &Query<Entity, With<ResourceNode>>,
    vision: &Vision,
    kind: ResourceKind,
    from: IVec2,
    except: Option<Entity>,
) -> Option<Entity> {
    ids.iter()
        .filter(|e| Some(*e) != except)
        .filter_map(|e| {
            let (node, at) = nodes.get(e).ok()?;
            let d = gap(from, at.min, at.size);
            (node.kind == kind
                && node.remaining > 0
                && vision.has_explored_any(at)
                && d.max_element() <= RETARGET_RADIUS)
                .then_some((d.length_squared(), at.min.y, at.min.x, e))
        })
        .min_by_key(|(d, y, x, _)| (*d, *y, *x))
        .map(|(.., e)| e)
}

pub fn gather(
    order: Res<SimOrder>,
    tick: Res<SimTick>,
    mut rng: ResMut<SimRng>,
    mut units: Query<(&Tile, &mut UnitOrder, &mut Mover, &mut Bag, &mut Skills)>,
    mut nodes: Query<(&mut ResourceNode, &Footprint)>,
    ids: Query<Entity, With<ResourceNode>>,
    vision: Res<Vision>,
    house: Single<&Footprint, With<House>>,
    mut bank: ResMut<Bank>,
    mut milestones: ResMut<Milestones>,
    mut feedback: MessageWriter<Feedback>,
) {
    for &unit in &order.0 {
        let Ok((tile, mut current, mut mover, mut bag, mut skills)) = units.get_mut(unit) else {
            continue;
        };
        let UnitOrder::Gather {
            node: id,
            kind,
            phase,
        } = *current
        else {
            continue;
        };
        let Ok((node, at)) = nodes.get(id) else {
            *current = UnitOrder::Idle;
            continue;
        };
        let live = node.remaining > 0;
        let (at, def) = (*at, kind.def());
        macro_rules! stop {
            ($why:expr) => {{
                *current = UnitOrder::Idle;
                mover.halt();
                feedback.write(Feedback::Refused { unit, why: $why });
                continue;
            }};
        }

        let Some((_, bonus)) = bag.tool(def.tool) else {
            stop!(Refusal::NeedsTool(def.tool));
        };
        let mut target = id;
        let next = match phase {
            GatherPhase::Bank => match mover.go(tile.0, house.beside()) {
                Reach::Walking => continue,
                Reach::Failed => stop!(Refusal::NoWay),
                Reach::Here => {
                    if bank.store_all(&mut bag) == 0 {
                        // Only kept items: without this it would walk back and forth for ever.
                        stop!(Refusal::BagFull);
                    }
                    feedback.write(Feedback::Banked { unit });
                    GatherPhase::Node
                }
            },
            _ if bag.free() == 0 => GatherPhase::Bank,
            GatherPhase::Node => {
                if !live && tick.0.is_multiple_of(WAIT_TICKS) {
                    if let Some(other) = nearest_node(&nodes, &ids, &vision, kind, at.min, None) {
                        target = other;
                    }
                }
                if target == id {
                    match mover.go(tile.0, at.beside()) {
                        Reach::Here if live => {
                            mover.face = Some(footprint_centre(at.min, at.size));
                            GatherPhase::Swing { ticks: 0 }
                        }
                        // Beside a stump: wait here for it to grow back.
                        Reach::Here | Reach::Walking => continue,
                        Reach::Failed => {
                            match nearest_node(&nodes, &ids, &vision, kind, tile.0, Some(id)) {
                                Some(other) => {
                                    target = other;
                                    GatherPhase::Node
                                }
                                None => stop!(Refusal::NoWay),
                            }
                        }
                    }
                } else {
                    GatherPhase::Node
                }
            }
            GatherPhase::Swing { .. } if !live => {
                target = nearest_node(&nodes, &ids, &vision, kind, at.min, None).unwrap_or(id);
                GatherPhase::Node
            }
            GatherPhase::Swing { ticks } if ticks + 1 < def.swing_ticks => {
                GatherPhase::Swing { ticks: ticks + 1 }
            }
            GatherPhase::Swing { .. } => {
                let chance = def.chance(skills.level(def.skill)) + bonus;
                if rng.0.random_range(0..1000) < chance {
                    if let Ok((mut node, _)) = nodes.get_mut(id) {
                        bag.add(def.yields);
                        milestones.note(def.yields);
                        node.remaining -= 1;
                        if node.remaining == 0 {
                            node.regrow_at = tick.0 + def.regrow_ticks;
                            feedback.write(Feedback::UsedUp { node: id });
                        }
                    }
                    award(&mut skills, def.skill, def.xp, unit, &mut feedback);
                    feedback.write(Feedback::Got {
                        unit,
                        item: def.yields,
                    });
                }
                GatherPhase::Swing { ticks: 0 }
            }
        };
        *current = UnitOrder::Gather {
            node: target,
            kind,
            phase: next,
        };
    }
}

pub fn craft(
    order: Res<SimOrder>,
    tick: Res<SimTick>,
    mut rng: ResMut<SimRng>,
    mut units: Query<(&Tile, &mut UnitOrder, &mut Mover, &mut Bag, &mut Skills)>,
    places: Query<&Footprint>,
    house: Single<&Footprint, With<House>>,
    mut bank: ResMut<Bank>,
    mut milestones: ResMut<Milestones>,
    mut feedback: MessageWriter<Feedback>,
) {
    for &unit in &order.0 {
        let Ok((tile, mut current, mut mover, mut bag, mut skills)) = units.get_mut(unit) else {
            continue;
        };
        let UnitOrder::Craft {
            station,
            recipe,
            mut left,
            phase,
        } = *current
        else {
            continue;
        };
        let Ok(at) = places.get(station) else {
            *current = UnitOrder::Idle;
            continue;
        };
        let def = recipe.def();
        let goal = if phase == CraftPhase::Bank {
            house.beside()
        } else {
            at.beside()
        };
        let reach = mover.go(tile.0, goal);
        // Ok(None) ends the job quietly.
        let next: Result<Option<CraftPhase>, Refusal> = match (reach, phase) {
            (Reach::Walking, _) => continue,
            (Reach::Failed, _) => Err(Refusal::NoWay),
            (Reach::Here, CraftPhase::Bank) => {
                if bank.exchange_for(&mut bag, def.inputs, left) > 0 {
                    feedback.write(Feedback::Banked { unit });
                    Ok(Some(CraftPhase::Station))
                } else if bag.free() < def.slots() {
                    Err(Refusal::BagFull)
                } else {
                    Err(Refusal::NeedsInputs(recipe))
                }
            }
            (Reach::Here, CraftPhase::Station) => {
                mover.face = Some(footprint_centre(at.min, at.size));
                Ok(next_batch(recipe, left, &bag, &bank, &skills, tick.0))
            }
            (Reach::Here, CraftPhase::Work { done_at }) if tick.0 < done_at => continue,
            (Reach::Here, CraftPhase::Work { .. }) => {
                // The inputs leave the bag only now, so an interrupted job costs no material.
                if sets(def.inputs, |i| bag.count(i)) > 0 {
                    for (item, n) in def.inputs {
                        bag.remove(*item, *n);
                    }
                    let level = skills.level(def.skill);
                    let spoiled = def
                        .spoil
                        .as_ref()
                        .filter(|s| rng.0.random_range(0..1000) < s.chance(level));
                    let (item, xp) = match spoiled {
                        Some(spoil) => (spoil.item, spoil.xp),
                        None => (def.output, def.xp),
                    };
                    bag.add(item);
                    milestones.note(item);
                    award(&mut skills, def.skill, xp, unit, &mut feedback);
                    feedback.write(Feedback::Got { unit, item });
                    if left != u32::MAX {
                        left -= 1;
                    }
                }
                Ok(next_batch(recipe, left, &bag, &bank, &skills, tick.0))
            }
        };
        match next {
            Ok(Some(phase)) => {
                *current = UnitOrder::Craft {
                    station,
                    recipe,
                    left,
                    phase,
                };
            }
            Ok(None) => *current = UnitOrder::Idle,
            Err(why) => {
                *current = UnitOrder::Idle;
                mover.halt();
                feedback.write(Feedback::Refused { unit, why });
            }
        }
    }
}

/// Go on with what is in the bag, else fetch more, else stop.
fn next_batch(
    recipe: RecipeId,
    left: u32,
    bag: &Bag,
    bank: &Bank,
    skills: &Skills,
    tick: u64,
) -> Option<CraftPhase> {
    let def = recipe.def();
    if left == 0 {
        None
    } else if sets(def.inputs, |i| bag.count(i)) > 0 {
        Some(CraftPhase::Work {
            done_at: tick + u64::from(def.ticks_at(skills.level(def.skill))),
        })
    } else if sets(def.inputs, |i| bag.count(i) + bank.count(i)) > 0 {
        Some(CraftPhase::Bank)
    } else {
        None
    }
}

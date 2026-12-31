//! Orders: the message every command goes through, and the one component that holds what a unit
//! is doing. A new order replaces the old one as a whole, so nothing of it can linger.

use bevy::prelude::*;

use super::{
    combat::{eat, Vitals},
    defs::{ItemId, RecipeId, ResourceKind, UnitKind},
    grid::Grid,
    items::{sets, Bag, Bank, GroundItem},
    nav::{assign_destinations, NavGoal},
    skills::Skills,
    units::{Footprint, Mover, Reach, Tile},
    world::{Building, House, ResourceNode},
    Feedback, Milestones, Refusal, SimTick,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Stop,
    Move {
        to: IVec2,
    },
    /// A right-click on a thing. What it means follows from what the thing is.
    Interact {
        target: Entity,
    },
    /// Make up to `count` of one thing at a station that can make several.
    Craft {
        station: Entity,
        recipe: RecipeId,
        count: u32,
    },
    /// Put all of this item into the bank.
    Store {
        item: ItemId,
    },
    /// Fetch up to `count` of this item from the bank.
    Take {
        item: ItemId,
        count: u32,
    },
    /// Happens at once; the unit keeps doing what it was doing.
    Eat {
        item: ItemId,
    },
}

/// Written by the mouse, the keyboard, tests and the benchmark alike.
#[derive(Message, Clone, Debug)]
pub struct IssueOrder {
    pub units: Vec<Entity>,
    pub order: Order,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GatherPhase {
    Node,
    Swing { ticks: u32 },
    Bank,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BankJob {
    StoreAll,
    Store(ItemId),
    Take(ItemId, u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CraftPhase {
    Bank,
    Station,
    Work { done_at: u64 },
}

/// What a fighter does when its target is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AfterFight {
    Rest,
    /// Look for the next one of the same kind.
    Hunt(UnitKind),
    /// It was attacked at work: go back to it.
    Gather {
        node: Entity,
        kind: ResourceKind,
        near: IVec2,
    },
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq)]
pub enum UnitOrder {
    #[default]
    Idle,
    Move {
        to: IVec2,
    },
    Gather {
        node: Entity,
        kind: ResourceKind,
        /// Where it works. The next tree or rock is looked for around here.
        near: IVec2,
        phase: GatherPhase,
    },
    Bank {
        job: BankJob,
    },
    PickUp {
        item: Entity,
    },
    Craft {
        station: Entity,
        recipe: RecipeId,
        /// How many still to make. `u32::MAX` goes on while there is material.
        left: u32,
        phase: CraftPhase,
    },
    Attack {
        target: Entity,
        /// Where the target last stood, to look for the next one from there.
        last_cell: IVec2,
        engaged: bool,
        after: AfterFight,
    },
    Downed {
        until: u64,
    },
}

#[allow(clippy::too_many_arguments)]
pub fn apply_orders(
    mut messages: MessageReader<IssueOrder>,
    tick: Res<SimTick>,
    grid: Res<Grid>,
    bank: Res<Bank>,
    mut milestones: ResMut<Milestones>,
    mut feedback: MessageWriter<Feedback>,
    mut units: Query<(
        &Tile,
        &UnitKind,
        &mut UnitOrder,
        &mut Mover,
        &mut Bag,
        &mut Vitals,
        Option<&Skills>,
    )>,
    nodes: Query<(&ResourceNode, &Footprint)>,
    items: Query<&GroundItem>,
    buildings: Query<&Building>,
) {
    for IssueOrder {
        units: group,
        order,
    } in messages.read()
    {
        let awake: Vec<(Entity, IVec2)> = group
            .iter()
            .filter_map(|&e| {
                let (tile, _, order, ..) = units.get(e).ok()?;
                (!matches!(order, UnitOrder::Downed { .. })).then_some((e, tile.0))
            })
            .collect();

        if let Order::Move { to } = *order {
            for (unit, to) in assign_destinations(&grid, to, &awake) {
                if let Ok((_, _, mut current, mut mover, ..)) = units.get_mut(unit) {
                    *current = UnitOrder::Move { to };
                    mover.halt();
                }
            }
            continue;
        }

        for (unit, _) in awake {
            let target = match *order {
                Order::Interact { target } if target != unit => Some(target),
                Order::Interact { .. } => continue,
                _ => None,
            };
            // Another unit: a cow is attacked, a friend is walked to.
            let other = target
                .and_then(|t| units.get(t).ok())
                .map(|(tile, kind, ..)| (tile.0, *kind));
            let Ok((_, kind, mut current, mut mover, mut bag, mut vitals, skills)) =
                units.get_mut(unit)
            else {
                continue;
            };
            let skilled = |skill, level| {
                if skills.is_some_and(|s| s.level(skill) >= level) {
                    Ok(())
                } else {
                    Err(Refusal::NeedsLevel(skill, level))
                }
            };
            let start = |station, recipe: RecipeId, left| {
                let def = recipe.def();
                skilled(def.skill, def.min_level)?;
                let phase = if sets(def.inputs, |i| bag.count(i)) > 0 {
                    CraftPhase::Station
                } else if sets(def.inputs, |i| bag.count(i) + bank.count(i)) > 0 {
                    CraftPhase::Bank
                } else {
                    return Err(Refusal::NeedsInputs(recipe));
                };
                Ok(UnitOrder::Craft {
                    station,
                    recipe,
                    left,
                    phase,
                })
            };
            let next = match (*order, target, other) {
                (Order::Stop, ..) => Ok(UnitOrder::Idle),
                (
                    Order::Craft {
                        station,
                        recipe,
                        count,
                    },
                    ..,
                ) => match buildings.get(station) {
                    Ok(b) if count > 0 && b.kind.def().recipes.contains(&recipe) => {
                        start(station, recipe, count)
                    }
                    _ => continue,
                },
                (Order::Store { item }, ..) => Ok(UnitOrder::Bank {
                    job: BankJob::Store(item),
                }),
                (Order::Take { item, .. }, ..) if bank.count(item) == 0 => Err(Refusal::NotInBank),
                (Order::Take { item, count }, ..) => Ok(UnitOrder::Bank {
                    job: BankJob::Take(item, count),
                }),
                (Order::Eat { item }, ..) => {
                    match eat(item, &mut bag, &mut vitals, tick.0, &mut milestones) {
                        Ok(healed) => {
                            feedback.write(Feedback::Healed {
                                unit,
                                amount: healed,
                            });
                        }
                        Err(why) => {
                            feedback.write(Feedback::Refused { unit, why });
                        }
                    }
                    continue;
                }
                (_, Some(target), Some((cell, their_kind))) if their_kind != *kind => {
                    Ok(UnitOrder::Attack {
                        target,
                        last_cell: cell,
                        engaged: false,
                        after: AfterFight::Hunt(their_kind),
                    })
                }
                (_, Some(_), Some((cell, _))) => {
                    match assign_destinations(&grid, cell, &[(unit, cell)]).first() {
                        Some((_, to)) => Ok(UnitOrder::Move { to: *to }),
                        None => continue,
                    }
                }
                (_, Some(target), None) => {
                    if let Ok((node, at)) = nodes.get(target) {
                        let def = node.kind.def();
                        if bag.tool(def.tool).is_none() {
                            Err(Refusal::NeedsTool(def.tool))
                        } else {
                            skilled(def.skill, def.min_level).map(|()| UnitOrder::Gather {
                                node: target,
                                kind: node.kind,
                                near: at.min,
                                phase: GatherPhase::Node,
                            })
                        }
                    } else if items.contains(target) {
                        if bag.free() > 0 {
                            Ok(UnitOrder::PickUp { item: target })
                        } else {
                            Err(Refusal::BagFull)
                        }
                    } else if let Ok(building) = buildings.get(target) {
                        // The house stores; a station makes the first thing it can.
                        let recipes = building.kind.def().recipes;
                        let mut tries = recipes.iter().map(|r| start(target, *r, u32::MAX));
                        match tries.next() {
                            None => Ok(UnitOrder::Bank {
                                job: BankJob::StoreAll,
                            }),
                            Some(Ok(first)) => Ok(first),
                            Some(Err(why)) => tries.find_map(Result::ok).ok_or(why),
                        }
                    } else {
                        continue; // gone since the click
                    }
                }
                _ => continue,
            };
            match next {
                // Clicking again on what the unit is already doing must not restart it.
                Ok(next) if same_job(&current, &next) => add_to_job(&mut current, &next),
                Ok(next) => {
                    *current = next;
                    mover.halt();
                }
                Err(why) => {
                    feedback.write(Feedback::Refused { unit, why });
                }
            }
        }
    }
}

fn same_job(a: &UnitOrder, b: &UnitOrder) -> bool {
    use UnitOrder::*;
    match (a, b) {
        (Gather { node: a, .. }, Gather { node: b, .. }) => a == b,
        (
            Craft {
                station: a,
                recipe: x,
                ..
            },
            Craft {
                station: b,
                recipe: y,
                ..
            },
        ) => (a, x) == (b, y),
        (Attack { target: a, .. }, Attack { target: b, .. }) => a == b,
        _ => false,
    }
}

/// Three clicks on "make one" make three.
fn add_to_job(current: &mut UnitOrder, next: &UnitOrder) {
    if let (UnitOrder::Craft { left, .. }, UnitOrder::Craft { left: more, .. }) = (current, next) {
        *left = left.saturating_add(*more);
    }
}

/// Plain moves, bank errands and picking things up.
pub fn run_errands(
    order: Res<super::units::SimOrder>,
    mut units: Query<(&Tile, &mut UnitOrder, &mut Mover, &mut Bag)>,
    house: Single<&Footprint, With<House>>,
    mut items: Query<(&mut GroundItem, &Footprint)>,
    mut bank: ResMut<Bank>,
    mut milestones: ResMut<Milestones>,
    mut feedback: MessageWriter<Feedback>,
    mut commands: Commands,
) {
    for &unit in &order.0 {
        let Ok((tile, mut current, mut mover, mut bag)) = units.get_mut(unit) else {
            continue;
        };
        let refusal = match *current {
            UnitOrder::Move { to } => match mover.go(tile.0, NavGoal::Cell(to)) {
                Reach::Walking => continue,
                Reach::Here => None,
                Reach::Failed => Some(Refusal::NoWay),
            },
            UnitOrder::Bank { job } => match mover.go(tile.0, house.beside()) {
                Reach::Walking => continue,
                Reach::Failed => Some(Refusal::NoWay),
                Reach::Here => match job {
                    BankJob::StoreAll => {
                        if bank.store_all(&mut bag) > 0 {
                            feedback.write(Feedback::Banked { unit });
                        }
                        None
                    }
                    BankJob::Store(item) => {
                        if bank.store(&mut bag, item, u32::MAX) > 0 {
                            feedback.write(Feedback::Banked { unit });
                        }
                        None
                    }
                    BankJob::Take(..) if bag.free() == 0 => Some(Refusal::BagFull),
                    BankJob::Take(item, n) => {
                        let taken = bank.take(&mut bag, item, n);
                        if taken > 0 {
                            feedback.write(Feedback::Banked { unit });
                        }
                        (taken == 0).then_some(Refusal::NotInBank)
                    }
                },
            },
            UnitOrder::PickUp { item } => match items.get_mut(item) {
                Ok((mut pile, at)) if pile.count > 0 => {
                    match mover.go(tile.0, NavGoal::OnOrBeside(at.min)) {
                        Reach::Walking => continue,
                        Reach::Failed => Some(Refusal::NoWay),
                        Reach::Here => {
                            if bag.free() > 0 {
                                feedback.write(Feedback::PickedUp { unit });
                            }
                            while pile.count > 0 && bag.add(pile.item) {
                                pile.count -= 1;
                                milestones.note(pile.item);
                            }
                            if pile.count == 0 {
                                commands.entity(item).try_despawn();
                                None
                            } else {
                                Some(Refusal::BagFull)
                            }
                        }
                    }
                }
                _ => None, // someone else was faster
            },
            _ => continue,
        };
        *current = UnitOrder::Idle;
        mover.halt();
        if let Some(why) = refusal {
            feedback.write(Feedback::Refused { unit, why });
        }
    }
}

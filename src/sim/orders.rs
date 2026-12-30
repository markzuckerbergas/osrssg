//! Orders: the message every command goes through, and the one component that holds what a unit
//! is doing. A new order replaces the old one as a whole, so nothing of it can linger.

use bevy::prelude::*;

use super::{
    combat::{eat, Vitals},
    defs::{BuildingKind, ItemId, RecipeId, ResourceKind, UnitKind},
    grid::Grid,
    items::{sets, Bag, Bank, GroundItem},
    nav::{assign_destinations, NavGoal},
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
        phase: CraftPhase,
    },
    Attack {
        target: Entity,
        /// Where the target last stood, to look for the next one from there.
        last_cell: IVec2,
        engaged: bool,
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
    )>,
    nodes: Query<&ResourceNode>,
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
            let Ok((_, kind, mut current, mut mover, mut bag, mut vitals)) = units.get_mut(unit)
            else {
                continue;
            };
            let next = match (*order, target, other) {
                (Order::Stop, ..) => Ok(UnitOrder::Idle),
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
                    })
                }
                (_, Some(_), Some((cell, _))) => {
                    match assign_destinations(&grid, cell, &[(unit, cell)]).first() {
                        Some((_, to)) => Ok(UnitOrder::Move { to: *to }),
                        None => continue,
                    }
                }
                (_, Some(target), None) => {
                    if let Ok(node) = nodes.get(target) {
                        let tool = node.kind.def().tool;
                        if bag.has(tool) {
                            Ok(UnitOrder::Gather {
                                node: target,
                                kind: node.kind,
                                phase: GatherPhase::Node,
                            })
                        } else {
                            Err(Refusal::NeedsTool(tool))
                        }
                    } else if items.contains(target) {
                        if bag.free() > 0 {
                            Ok(UnitOrder::PickUp { item: target })
                        } else {
                            Err(Refusal::BagFull)
                        }
                    } else if let Ok(building) = buildings.get(target) {
                        building_order(target, building.kind, &bag, &bank)
                    } else {
                        continue; // gone since the click
                    }
                }
                _ => continue,
            };
            match next {
                // Clicking again on what the unit is already doing must not restart it.
                Ok(next) if same_job(&current, &next) => {}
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

fn building_order(
    target: Entity,
    kind: BuildingKind,
    bag: &Bag,
    bank: &Bank,
) -> Result<UnitOrder, Refusal> {
    let Some(recipe) = kind.def().recipe else {
        return Ok(UnitOrder::Bank {
            job: BankJob::StoreAll,
        });
    };
    let inputs = recipe.def().inputs;
    let phase = if sets(inputs, |i| bag.count(i)) > 0 {
        CraftPhase::Station
    } else if sets(inputs, |i| bag.count(i) + bank.count(i)) > 0 {
        CraftPhase::Bank
    } else {
        return Err(Refusal::NeedsInputs(recipe));
    };
    Ok(UnitOrder::Craft {
        station: target,
        recipe,
        phase,
    })
}

fn same_job(a: &UnitOrder, b: &UnitOrder) -> bool {
    use UnitOrder::*;
    match (a, b) {
        (Gather { node: a, .. }, Gather { node: b, .. }) => a == b,
        (Craft { station: a, .. }, Craft { station: b, .. }) => a == b,
        (Attack { target: a, .. }, Attack { target: b, .. }) => a == b,
        _ => false,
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
                        bank.store_all(&mut bag);
                        None
                    }
                    BankJob::Store(item) => {
                        bank.store(&mut bag, item, u32::MAX);
                        None
                    }
                    BankJob::Take(..) if bag.free() == 0 => Some(Refusal::BagFull),
                    BankJob::Take(item, n) => {
                        let taken = bank.take(&mut bag, item, n);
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

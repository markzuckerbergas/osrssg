//! The game played headless, through the same messages the mouse writes.

use std::collections::HashMap;

use bevy::{prelude::*, time::TimeUpdateStrategy};
use osrssg::sim::{
    combat::Vitals,
    defs::{BuildingKind, ItemId, RecipeId, ResourceKind, ToolKind, UnitKind},
    grid::{self, cell_centre, Grid},
    items::{Bag, Bank, GroundItem},
    orders::{AfterFight, IssueOrder, Order, UnitOrder},
    save, sim_plugin,
    skills::{xp_for_level, Skill, Skills},
    terrain::Terrain,
    units::{Character, Footprint, Mover, Tile},
    vision::Vision,
    world::{yard, Building, Herds, MapSpec, ResourceNode, Roam},
    Feedback, Milestones, Refusal,
};
use rand::{rngs::ChaCha8Rng, RngExt, SeedableRng};

struct Game {
    app: App,
    heard: Vec<Feedback>,
}

impl Game {
    fn new(seed: u64) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, sim_plugin))
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
            .insert_resource(MapSpec { seed, ..default() });
        app.update();
        Self {
            app,
            heard: Vec::new(),
        }
    }

    fn world(&mut self) -> &mut World {
        self.app.world_mut()
    }

    fn tick(&mut self) {
        self.app.update();
        let mut heard = Vec::new();
        self.world()
            .resource_mut::<Messages<Feedback>>()
            .drain()
            .for_each(|m| heard.push(m));
        self.heard.extend(heard);
    }

    /// Ticks until the condition holds and returns how many ticks that took.
    fn until(&mut self, what: &str, limit: u32, mut done: impl FnMut(&mut Self) -> bool) -> u32 {
        for n in 0..limit {
            if done(self) {
                return n;
            }
            self.tick();
        }
        panic!("not within {limit} ticks: {what}");
    }

    fn character(&mut self, index: u8) -> Entity {
        self.find::<Character>(|c| c.index == index).unwrap()
    }

    fn find<C: Component>(&mut self, is: impl Fn(&C) -> bool) -> Option<Entity> {
        let world = self.world();
        let mut q = world.query::<(Entity, &C)>();
        q.iter(world).find(|(_, c)| is(c)).map(|(e, _)| e)
    }

    /// The live node of a kind nearest to a unit.
    fn node(&mut self, kind: ResourceKind, unit: Entity) -> Entity {
        let from = self.get::<Tile>(unit).0;
        let world = self.world();
        let mut q = world.query::<(Entity, &ResourceNode, &Footprint)>();
        q.iter(world)
            .filter(|(_, n, _)| n.kind == kind && n.remaining > 0)
            .min_by_key(|(_, _, at)| (at.min - from).length_squared())
            .unwrap()
            .0
    }

    fn building(&mut self, kind: BuildingKind) -> Entity {
        self.find::<Building>(|b| b.kind == kind).unwrap()
    }

    fn ground(&mut self, item: ItemId) -> Option<Entity> {
        self.find::<GroundItem>(|g| g.item == item)
    }

    fn cow(&mut self) -> Entity {
        self.find::<UnitKind>(|k| *k == UnitKind::Cow).unwrap()
    }

    fn get<C: Component + Clone>(&mut self, e: Entity) -> C {
        self.world().get::<C>(e).unwrap().clone()
    }

    fn order(&mut self, unit: Entity, order: Order) {
        self.world().write_message(IssueOrder {
            units: vec![unit],
            order,
        });
    }

    fn click(&mut self, unit: Entity, target: Entity) {
        self.order(unit, Order::Interact { target });
    }

    fn give(&mut self, unit: Entity, item: ItemId, n: u32) {
        for _ in 0..n {
            assert!(self.world().get_mut::<Bag>(unit).unwrap().add(item));
        }
    }

    /// The one pickaxe of the map, without the walk to it.
    fn give_pickaxe(&mut self, unit: Entity) {
        let lying = self.ground(ItemId::Pickaxe).unwrap();
        self.world().despawn(lying);
        self.give(unit, ItemId::Pickaxe, 1);
    }

    fn train(&mut self, unit: Entity, skill: Skill, level: u32) {
        let mut skills = self.world().get_mut::<Skills>(unit).unwrap();
        let missing = xp_for_level(level) - skills.xp(skill);
        skills.add(skill, missing);
    }

    /// Puts a unit somewhere else, without the walk.
    fn put(&mut self, unit: Entity, at: IVec2) {
        let from = self.get::<Tile>(unit).0;
        let mut grid = self.world().resource_mut::<Grid>();
        assert!(grid.claim(at, unit), "{at} is taken");
        grid.release(from, unit);
        let mut e = self.world().entity_mut(unit);
        e.get_mut::<Tile>().unwrap().0 = at;
        e.get_mut::<Mover>().unwrap().place(at);
    }

    /// A free cell `d` cells from the middle of the first wolf field, on the side of the house.
    fn near_wolves(&mut self, d: i32) -> IVec2 {
        let herds = self.world().resource::<Herds>().0.clone();
        let field = herds.iter().find(|h| h.kind == UnitKind::Wolf).unwrap();
        let middle = field.min + field.size / 2;
        let grid = self.world().resource::<Grid>();
        let home = (grid.size() / 2 - middle).as_vec2().normalize();
        let wanted = middle + (home * d as f32).as_ivec2();
        (0..5)
            .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| IVec2::new(x, y))))
            .map(|o| wanted + o)
            .find(|c| grid.is_free(*c))
            .unwrap()
    }

    fn count(&mut self, unit: Entity, item: ItemId) -> u32 {
        self.get::<Bag>(unit).count(item)
    }

    fn banked(&mut self, item: ItemId) -> u32 {
        self.world().resource::<Bank>().count(item)
    }

    fn is_idle(&mut self, unit: Entity) -> bool {
        self.get::<UnitOrder>(unit) == UnitOrder::Idle
    }

    fn refused(&self, unit: Entity) -> Option<Refusal> {
        self.heard.iter().rev().find_map(|f| match f {
            Feedback::Refused { unit: u, why } if *u == unit => Some(*why),
            _ => None,
        })
    }

    /// Every item of a kind, wherever it is.
    fn everywhere(&mut self, item: ItemId) -> u32 {
        let banked = self.banked(item);
        let world = self.world();
        let bags: u32 = world
            .query::<&Bag>()
            .iter(world)
            .map(|b| b.count(item))
            .sum();
        let ground: u32 = world
            .query::<&GroundItem>()
            .iter(world)
            .filter(|g| g.item == item)
            .map(|g| g.count)
            .sum();
        banked + bags + ground
    }

    /// What must be true after every tick, whatever was ordered.
    fn check(&mut self) {
        let grid = self.world().resource::<Grid>().clone();
        let world = self.world();
        let mut holders: HashMap<IVec2, Entity> = HashMap::new();
        let mut held = 0;
        for (unit, tile, mover) in world.query::<(Entity, &Tile, &Mover)>().iter(world) {
            assert!(grid.walkable(tile.0), "a unit stands in an obstacle");
            assert_eq!(grid.occupant(tile.0), Some(unit), "a unit lost its cell");
            assert_eq!(holders.insert(tile.0, unit), None, "two units on one cell");
            if !mover.is_stepping() {
                assert_eq!(mover.curr, cell_centre(tile.0));
            }
            assert!(mover.prev.distance(mover.curr) < 0.2, "a unit jumped");
            held += 1 + usize::from(mover.is_stepping());
        }
        let occupied = (0..grid.size().y)
            .flat_map(|y| (0..grid.size().x).map(move |x| IVec2::new(x, y)))
            .filter(|c| grid.occupant(*c).is_some())
            .count();
        assert!(occupied <= held, "a cell is held by nobody");
        for (vitals, _) in world.query::<(&Vitals, &UnitKind)>().iter(world) {
            assert!(vitals.hp <= vitals.max_hp);
        }
        for tool in [ItemId::Hatchet, ItemId::Pickaxe] {
            assert_eq!(self.everywhere(tool), 1, "{tool:?} was lost or copied");
        }
    }
}

/// The whole loop with nothing but right-clicks: both tools, both ores, a bar, a sword, logs,
/// a cow, a cooked meal, and eating it.
#[test]
fn the_whole_loop_can_be_played() {
    for seed in [7, 1] {
        let mut g = Game::new(seed);
        let (cook, smith) = (g.character(0), g.character(1));
        let (hatchet, pickaxe) = (
            g.ground(ItemId::Hatchet).unwrap(),
            g.ground(ItemId::Pickaxe).unwrap(),
        );
        g.click(cook, hatchet);
        g.click(smith, pickaxe);
        g.until("tools picked up", 200, |g| {
            g.count(cook, ItemId::Hatchet) == 1 && g.count(smith, ItemId::Pickaxe) == 1
        });

        // Both work at the same time.
        let tree = g.node(ResourceKind::Tree, cook);
        g.click(cook, tree);
        let copper = g.node(ResourceKind::CopperRock, smith);
        g.click(smith, copper);
        g.until("copper", 3000, |g| g.count(smith, ItemId::CopperOre) >= 2);
        let tin = g.node(ResourceKind::TinRock, smith);
        g.click(smith, tin);
        g.until("tin and logs", 4000, |g| {
            g.count(smith, ItemId::TinOre) >= 2 && g.count(cook, ItemId::Logs) >= 6
        });

        let furnace = g.building(BuildingKind::Furnace);
        g.click(smith, furnace);
        let cow = g.cow();
        g.click(cook, cow);
        g.until("bars", 1000, |g| g.count(smith, ItemId::BronzeBar) >= 2);
        let anvil = g.building(BuildingKind::Anvil);
        g.click(smith, anvil);
        let ticks = g.until("sword", 1000, |g| g.count(smith, ItemId::BronzeSword) >= 1);
        assert!(ticks > 100);

        // Help with the sword until there is meat, then cook until a meal succeeds.
        let mut meals = 0;
        g.until("a cooked meal", 20_000, |g| {
            if g.count(cook, ItemId::CookedMeat) > 0 {
                return true;
            }
            meals += 1;
            if meals % 40 == 1 {
                let raw = g.count(cook, ItemId::RawMeat);
                if raw >= 2 && !matches!(g.get(cook), UnitOrder::Craft { .. }) {
                    let fire = g.building(BuildingKind::Fire);
                    g.click(cook, fire);
                } else if raw == 0 && g.is_idle(cook) {
                    let cow = g.cow();
                    g.click(cook, cow);
                }
            }
            false
        });
        g.until("eaten", 2000, |g| {
            g.order(
                cook,
                Order::Eat {
                    item: ItemId::CookedMeat,
                },
            );
            g.tick();
            g.world().resource::<Milestones>().eaten
        });

        let skills: Skills = g.get(smith);
        for skill in [Skill::Mining, Skill::Smithing] {
            assert!(skills.level(skill) >= 2, "{skill:?}");
        }
        let skills: Skills = g.get(cook);
        for skill in [
            Skill::Woodcutting,
            Skill::Attack,
            Skill::Strength,
            Skill::Cooking,
        ] {
            assert!(skills.xp(skill) > 0, "{skill:?}");
        }
        g.check();
    }
}

#[test]
fn trees_need_the_hatchet_and_rocks_the_pickaxe() {
    let mut g = Game::new(7);
    let a = g.character(0);
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    for (kind, tool) in [
        (ResourceKind::Tree, ToolKind::Hatchet),
        (ResourceKind::CopperRock, ToolKind::Pickaxe),
        (ResourceKind::TinRock, ToolKind::Pickaxe),
    ] {
        let node = g.node(kind, a);
        g.click(a, node);
        g.tick();
        g.tick();
        assert_eq!(g.refused(a), Some(Refusal::NeedsTool(tool)));
        assert!(g.is_idle(a));
    }
    g.click(a, hatchet);
    g.until("hatchet", 200, |g| g.count(a, ItemId::Hatchet) == 1);
    let rock = g.node(ResourceKind::CopperRock, a);
    g.click(a, rock);
    g.tick();
    g.tick();
    assert_eq!(g.refused(a), Some(Refusal::NeedsTool(ToolKind::Pickaxe)));
    let tree = g.node(ResourceKind::Tree, a);
    g.click(a, tree);
    g.until("logs", 2000, |g| g.count(a, ItemId::Logs) > 0);
}

#[test]
fn a_full_gatherer_banks_and_goes_back_to_work() {
    let mut g = Game::new(7);
    let a = g.character(0);
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    g.click(a, hatchet);
    g.until("hatchet", 200, |g| g.count(a, ItemId::Hatchet) == 1);
    g.give(a, ItemId::Logs, 17);
    let tree = g.node(ResourceKind::Tree, a);
    g.click(a, tree);
    g.until("banked", 5000, |g| g.banked(ItemId::Logs) >= 19);
    assert_eq!(g.count(a, ItemId::Hatchet), 1, "the tool stays in the bag");
    g.until("back at work", 3000, |g| g.count(a, ItemId::Logs) >= 3);
}

#[test]
fn a_move_order_ends_gathering_for_good() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::Logs, 1);
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    g.click(a, hatchet);
    g.until("hatchet", 200, |g| g.count(a, ItemId::Hatchet) == 1);
    let tree = g.node(ResourceKind::Tree, a);
    g.click(a, tree);
    g.until("chopping", 2000, |g| g.count(a, ItemId::Logs) > 1);
    let to = IVec2::new(48, 56);
    g.order(a, Order::Move { to });
    g.until("arrived", 1000, |g| {
        g.is_idle(a) && g.get::<Tile>(a).0 == to
    });
    let logs = g.count(a, ItemId::Logs);
    for _ in 0..400 {
        g.tick();
    }
    assert_eq!(g.get::<Tile>(a).0, to);
    assert_eq!(g.count(a, ItemId::Logs), logs);
}

#[test]
fn a_felled_tree_is_gone_for_good_and_opens_the_way() {
    let mut g = Game::new(7);
    let a = g.character(0);
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    g.click(a, hatchet);
    g.until("hatchet", 200, |g| g.count(a, ItemId::Hatchet) == 1);
    let tree = g.node(ResourceKind::Tree, a);
    let at = g.get::<Footprint>(tree).min;
    g.click(a, tree);
    g.until("empty", 4000, |g| {
        g.get::<ResourceNode>(tree).remaining == 0
    });
    let amount = ResourceKind::Tree.def().amount;
    assert_eq!(g.count(a, ItemId::Logs), amount);
    assert!(!g.world().resource::<Grid>().walkable(at), "a stump");
    g.until("next tree", 3000, |g| g.count(a, ItemId::Logs) > amount);
    g.until("the stump is gone", 400, |g| {
        g.world().get_entity(tree).is_err()
    });
    assert!(g.world().resource::<Grid>().walkable(at));
    for _ in 0..3000 {
        g.tick();
    }
    let world = g.world();
    let mut q = world.query::<(&ResourceNode, &Footprint)>();
    assert!(q.iter(world).all(|(_, f)| f.min != at), "it grew back");
}

/// The last tree falls while its cutter is at the bank or on the way back.
#[test]
fn a_gatherer_stops_when_nothing_is_left() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::IronHatchet, 1);
    let tree = g.node(ResourceKind::Tree, a);
    let world = g.world();
    let others: Vec<Entity> = world
        .query::<(Entity, &ResourceNode)>()
        .iter(world)
        .filter(|(e, n)| n.kind == ResourceKind::Tree && *e != tree)
        .map(|(e, _)| e)
        .collect();
    others.into_iter().for_each(|e| {
        g.world().despawn(e);
    });
    g.world().get_mut::<ResourceNode>(tree).unwrap().remaining = 3;
    g.click(a, tree);
    g.until("done", 4000, |g| {
        g.is_idle(a) && g.count(a, ItemId::Logs) == 3
    });
    let nothing = Some(Refusal::NothingLeft(ResourceKind::Tree));
    assert_eq!(g.refused(a), nothing);
    g.check();
}

#[test]
fn what_can_be_heard_is_reported() {
    let mut g = Game::new(3);
    let a = g.character(0);
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    g.click(a, hatchet);
    g.until("the hatchet is taken", 600, |g| {
        g.count(a, ItemId::Hatchet) == 1
    });
    let heard = |g: &Game, is: fn(&Feedback) -> bool| g.heard.iter().filter(|f| is(f)).count();
    assert_eq!(heard(&g, |f| matches!(f, Feedback::PickedUp { .. })), 1);

    let tree = g.node(ResourceKind::Tree, a);
    g.world().get_mut::<ResourceNode>(tree).unwrap().remaining = 1;
    g.click(a, tree);
    g.until("the tree falls", 3000, |g| {
        g.get::<ResourceNode>(tree).remaining == 0
    });
    let fell = |f: &&Feedback| matches!(f, Feedback::UsedUp { node } if *node == tree);
    assert_eq!(g.heard.iter().filter(fell).count(), 1);

    let logs = Order::Store { item: ItemId::Logs };
    g.order(a, logs);
    g.until("the logs are stored", 1000, |g| {
        g.count(a, ItemId::Logs) == 0
    });
    let banked: fn(&Feedback) -> bool = |f| matches!(f, Feedback::Banked { .. });
    assert_eq!(heard(&g, banked), 1);
    // Without anything to store the chest stays closed.
    g.order(a, logs);
    g.until("back from the bank", 1000, |g| g.is_idle(a));
    assert_eq!(heard(&g, banked), 1);
}

#[test]
fn a_station_fetches_its_materials_from_the_bank() {
    let mut g = Game::new(7);
    let a = g.character(0);
    let furnace = g.building(BuildingKind::Furnace);
    g.click(a, furnace);
    g.tick();
    g.tick();
    assert!(matches!(g.refused(a), Some(Refusal::NeedsInputs(_))));

    g.give(a, ItemId::CopperOre, 3);
    g.give(a, ItemId::TinOre, 3);
    let house = g.building(BuildingKind::House);
    g.click(a, house);
    g.until("stored", 500, |g| g.banked(ItemId::TinOre) == 3);
    g.click(a, furnace);
    g.until("three bars", 2000, |g| g.count(a, ItemId::BronzeBar) == 3);
    g.until("done", 10, |g| g.is_idle(a));
    assert_eq!(g.everywhere(ItemId::CopperOre), 0);
}

#[test]
fn an_interrupted_job_costs_no_material() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::BronzeBar, 2);
    let anvil = g.building(BuildingKind::Anvil);
    g.click(a, anvil);
    g.until("working", 500, |g| {
        matches!(
            g.get(a),
            UnitOrder::Craft {
                phase: osrssg::sim::orders::CraftPhase::Work { .. },
                ..
            }
        )
    });
    g.order(a, Order::Stop);
    for _ in 0..200 {
        g.tick();
    }
    assert_eq!(g.count(a, ItemId::BronzeBar), 2);
    assert_eq!(g.count(a, ItemId::BronzeSword), 0);
}

#[test]
fn a_tool_can_change_hands_through_the_bank() {
    let mut g = Game::new(7);
    let (a, b) = (g.character(0), g.character(1));
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    g.click(a, hatchet);
    g.until("hatchet", 200, |g| g.count(a, ItemId::Hatchet) == 1);
    let item = ItemId::Hatchet;
    g.order(a, Order::Store { item });
    g.until("stored", 500, |g| g.banked(item) == 1);
    g.order(b, Order::Take { item, count: 1 });
    g.until("taken", 500, |g| g.count(b, item) == 1);
    g.check();
}

#[test]
fn the_sword_wins_fights_faster_than_fists() {
    let mut seconds = [0.0; 2];
    for (armed, total) in seconds.iter_mut().enumerate() {
        for seed in 0..30 {
            let mut g = Game::new(seed);
            let a = g.character(0);
            g.give(a, ItemId::CookedMeat, 5);
            if armed == 1 {
                g.give(a, ItemId::BronzeSword, 1);
            }
            let cow = g.cow();
            g.click(a, cow);
            g.until("engaged", 2000, |g| {
                matches!(g.get(a), UnitOrder::Attack { engaged: true, .. })
            });
            let ticks = g.until("cow down", 6000, |g| g.count(a, ItemId::RawMeat) >= 2);
            *total += ticks as f32 / 20.0 / 30.0;
        }
    }
    println!(
        "seconds per cow: fists {:.1}, sword {:.1}",
        seconds[0], seconds[1]
    );
    assert!(seconds[1] < seconds[0] * 0.6, "{seconds:?}");
    assert!((8.0..35.0).contains(&seconds[0]), "{seconds:?}");
}

#[test]
fn a_knocked_out_character_gets_up_with_its_bag() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::BronzeBar, 3);
    g.world().get_mut::<Vitals>(a).unwrap().hp = 1;
    let cow = g.cow();
    g.click(a, cow);
    g.until("down", 5000, |g| {
        // Keep it at the brink: resting on the way would heal it.
        if g.get::<Vitals>(a).hp > 1 {
            g.world().get_mut::<Vitals>(a).unwrap().hp = 1;
        }
        matches!(g.get(a), UnitOrder::Downed { .. })
    });
    g.order(a, Order::Move { to: IVec2::ZERO });
    g.tick();
    assert!(matches!(g.get(a), UnitOrder::Downed { .. }), "orders wait");
    g.until("up", 260, |g| g.is_idle(a));
    let vitals: Vitals = g.get(a);
    assert_eq!(vitals.hp, vitals.max_hp / 2);
    let house = g.building(BuildingKind::House);
    let house: Footprint = g.get(house);
    let d = grid::gap(g.get::<Tile>(a).0, house.min, house.size);
    assert!(d.max_element() <= 2, "it wakes up at the house");
    assert_eq!(g.count(a, ItemId::BronzeBar), 3);
}

#[test]
fn a_killed_cow_is_not_replaced() {
    let mut g = Game::new(7);
    let cow = g.cow();
    let herd = |g: &mut Game| {
        let world = g.world();
        world.query::<&Roam>().iter(world).count()
    };
    let before = herd(&mut g);
    let a = g.character(0);
    g.give(a, ItemId::BronzeSword, 1);
    g.click(a, cow);
    g.until("one gone", 3000, |g| herd(g) < before);
    let to = IVec2::new(48, 54);
    g.order(a, Order::Move { to });
    for _ in 0..4000 {
        g.tick();
    }
    assert!(herd(&mut g) < before);
}

/// A cow that never stands still used to get away without a scratch: whoever followed it began
/// to raise the arm anew at each of its steps.
#[test]
fn a_walking_cow_is_hit_as_soon_as_it_is_caught() {
    for seed in 0..10 {
        let mut g = Game::new(seed);
        let (a, cow) = (g.character(0), g.cow());
        let home = g.get::<Roam>(cow).home;
        g.click(a, cow);
        let mut corner = 0;
        let mut near = 0;
        g.until("the first blow", 700, |g| {
            // Round and round the pasture, without a pause.
            if g.is_idle(cow) {
                corner = (corner + 1) % 4;
                let to = home
                    + [
                        IVec2::new(3, 2),
                        IVec2::new(-3, 2),
                        -IVec2::new(3, 2),
                        IVec2::new(3, -2),
                    ][corner];
                g.order(cow, Order::Move { to });
            }
            let d = g.get::<Tile>(a).0 - g.get::<Tile>(cow).0;
            near += u32::from(d.abs().element_sum() <= 1);
            g.heard
                .iter()
                .any(|f| matches!(f, Feedback::Swing { unit } if *unit == a))
        });
        assert!(
            near < 40,
            "seed {seed}: {near} ticks beside it without a blow"
        );
    }
}

#[test]
fn trees_stand_in_woods_and_rocks_in_mining_sites() {
    for seed in 0..20 {
        let mut g = Game::new(seed);
        let world = g.world();
        let nodes: Vec<(ResourceKind, IVec2)> = world
            .query::<(&ResourceNode, &Footprint)>()
            .iter(world)
            .map(|(n, at)| (n.kind, at.min))
            .collect();
        let is_tree = |k: ResourceKind| k == ResourceKind::Tree;
        let company = |(kind, at): &(ResourceKind, IVec2)| {
            let near = |(k, p): &&(ResourceKind, IVec2)| {
                is_tree(*k) == is_tree(*kind) && (p - at).abs().max_element() <= 4
            };
            nodes.iter().filter(near).count() - 1
        };
        let trees: Vec<_> = nodes.iter().filter(|n| is_tree(n.0)).collect();
        assert!(trees.len() >= 220, "seed {seed}: {} trees", trees.len());
        let grouped = trees.iter().filter(|n| company(n) >= 4).count();
        assert!(
            grouped * 100 >= trees.len() * 80,
            "seed {seed}: {grouped} of {} trees in woods",
            trees.len()
        );
        for rock in nodes.iter().filter(|n| !is_tree(n.0)) {
            assert!(company(rock) >= 2, "seed {seed}: a lonely {rock:?}");
        }
    }
}

#[test]
fn there_are_hills_but_the_yard_is_level() {
    for seed in 0..20 {
        let mut g = Game::new(seed);
        let terrain = g.world().resource::<Terrain>().clone();
        let grid = g.world().resource::<Grid>().clone();
        for c in yard(&grid) {
            assert_eq!(terrain.height(cell_centre(c)), 0.0, "seed {seed}: {c}");
        }
        let cells = grid::cells_of(IVec2::ZERO, grid.size());
        let up = cells
            .filter(|c| terrain.height(cell_centre(*c)) > 0.5)
            .count();
        assert!(
            (400..4000).contains(&up),
            "seed {seed}: {up} cells up a hill"
        );
    }
}

/// Everything a new player has to reach can be reached.
#[test]
fn every_tree_and_rock_can_be_reached() {
    for seed in 0..10 {
        let mut g = Game::new(seed);
        let a = g.character(0);
        let grid = g.world().resource::<Grid>().clone();
        let start = g.get::<Tile>(a).0;
        let mut seen = std::collections::HashSet::from([start]);
        let mut queue = vec![start];
        while let Some(c) = queue.pop() {
            for next in grid::NEIGHBOURS.map(|n| c + n) {
                if grid.can_step(c, next) && seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        let world = g.world();
        for (n, at) in world.query::<(&ResourceNode, &Footprint)>().iter(world) {
            let beside = [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y].map(|d| at.min + d);
            assert!(
                beside.iter().any(|c| seen.contains(c)),
                "seed {seed}: {n:?} {at:?}"
            );
        }
    }
}

#[test]
fn two_characters_walking_into_each_other_pass() {
    let mut g = Game::new(7);
    let (a, b) = (g.character(0), g.character(1));
    let (at_a, at_b) = (g.get::<Tile>(a).0, g.get::<Tile>(b).0);
    g.order(a, Order::Move { to: at_b });
    g.order(b, Order::Move { to: at_a });
    // The first order finds the cell taken and settles beside it; repeat now that both walk.
    g.tick();
    g.order(
        a,
        Order::Move {
            to: at_b + IVec2::X,
        },
    );
    g.order(
        b,
        Order::Move {
            to: at_a - IVec2::X,
        },
    );
    g.until("both there", 400, |g| {
        g.check();
        g.get::<Tile>(a).0 == at_b + IVec2::X && g.get::<Tile>(b).0 == at_a - IVec2::X
    });
}

#[test]
fn an_order_outside_the_map_ends_at_its_edge() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.order(
        a,
        Order::Move {
            to: IVec2::new(-20, 190),
        },
    );
    g.until("at the corner", 2500, |g| {
        g.get::<Tile>(a).0 == IVec2::new(0, 95)
    });
}

#[test]
fn land_is_black_until_seen_and_grey_when_left() {
    let mut g = Game::new(7);
    let a = g.character(0);
    let far = IVec2::new(28, 64);
    let house = IVec2::new(48, 48);
    let look = |g: &mut Game, c| {
        let vision = g.world().resource::<Vision>();
        (vision.is_explored(c), vision.is_visible(c))
    };
    assert_eq!(look(&mut g, house), (true, true));
    assert_eq!(look(&mut g, far), (false, false));
    let home = g.get::<Tile>(a).0;
    g.order(a, Order::Move { to: far });
    g.until("there", 1500, |g| g.get::<Tile>(a).0 == far);
    g.tick();
    assert_eq!(look(&mut g, far), (true, true));
    g.order(a, Order::Move { to: home });
    g.until("back", 1500, |g| g.get::<Tile>(a).0 == home);
    g.tick();
    assert_eq!(look(&mut g, far), (true, false));
    assert_eq!(look(&mut g, house), (true, true), "buildings see too");
}

#[test]
fn a_gatherer_does_not_know_about_trees_nobody_has_seen() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::Pickaxe, 1);
    let hidden: Vec<Entity> = {
        let vision = g.world().resource::<Vision>().clone();
        let world = g.world();
        let mut q = world.query::<(Entity, &Footprint, &ResourceNode)>();
        let nodes = q.iter(world);
        nodes
            .filter(|(_, at, _)| !vision.has_explored_any(at))
            .map(|(e, ..)| e)
            .collect()
    };
    assert!(hidden.len() > 10, "most of the map starts unseen");
    let rock = g.node(ResourceKind::CopperRock, a);
    g.click(a, rock);
    for _ in 0..3000 {
        g.tick();
        if let UnitOrder::Gather { node, .. } = g.get(a) {
            let at = g.get::<Footprint>(node);
            let vision = g.world().resource::<Vision>();
            assert!(vision.has_explored_any(&at));
        }
    }
}

#[test]
fn iron_and_coal_lie_far_from_home_and_every_field_has_wolves() {
    for seed in 0..20 {
        let mut g = Game::new(seed);
        let world = g.world();
        let middle = world.resource::<Grid>().size() / 2;
        let herds = world.resource::<Herds>().0.clone();
        let mut counts: HashMap<ResourceKind, u32> = HashMap::new();
        let mut q = world.query::<(&ResourceNode, &Footprint)>();
        for (node, at) in q.iter(world) {
            *counts.entry(node.kind).or_default() += 1;
            let d = (at.min - middle).abs().max_element();
            match node.kind {
                ResourceKind::IronRock | ResourceKind::CoalRock => assert!(d >= 24, "{d}"),
                ResourceKind::CopperRock | ResourceKind::TinRock => {
                    assert!(d <= 24, "{d}");
                    for h in herds.iter().filter(|h| h.kind == UnitKind::Wolf) {
                        let d = (at.min - (h.min + h.size / 2)).abs().max_element();
                        assert!(d > UnitKind::Wolf.def().leash, "seed {seed}: among wolves");
                    }
                }
                ResourceKind::Tree => {}
            }
        }
        assert_eq!(counts[&ResourceKind::IronRock], 12, "seed {seed}");
        assert_eq!(counts[&ResourceKind::CoalRock], 12, "seed {seed}");
        assert_eq!(counts[&ResourceKind::CopperRock], 12, "seed {seed}");
        let mut q = world.query::<(&UnitKind, &Tile)>();
        let wolves = q.iter(world).filter(|(k, _)| **k == UnitKind::Wolf);
        assert_eq!(wolves.count(), 9);
        assert_eq!(herds.len(), 7, "four of cows, three of wolves");
    }
}

#[test]
fn iron_needs_skill_to_mine_and_to_forge() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::Pickaxe, 1);
    let rock = g.node(ResourceKind::IronRock, a);
    g.click(a, rock);
    g.tick();
    g.tick();
    let why = Some(Refusal::NeedsLevel(Skill::Mining, 7));
    assert_eq!(g.refused(a), why);
    g.train(a, Skill::Mining, 7);
    g.click(a, rock);
    g.tick();
    g.tick();
    assert!(matches!(g.get(a), UnitOrder::Gather { .. }));

    g.give(a, ItemId::IronBar, 3);
    let station = g.building(BuildingKind::Anvil);
    let order = Order::Craft {
        station,
        recipe: RecipeId::IronSword,
        count: 1,
    };
    g.order(a, order);
    g.tick();
    g.tick();
    let why = Some(Refusal::NeedsLevel(Skill::Smithing, 7));
    assert_eq!(g.refused(a), why);
    g.train(a, Skill::Smithing, 7);
    g.order(a, order);
    g.until("iron sword", 1500, |g| g.count(a, ItemId::IronSword) == 1);
    assert_eq!(g.get::<Bag>(a).weapon(), Some(ItemId::IronSword));
}

/// From the field to the sword: mine far away, bank, smelt and forge.
#[test]
fn iron_can_be_fetched_and_forged() {
    let mut g = Game::new(7);
    let a = g.character(0);
    for (skill, level) in [
        (Skill::Mining, 12),
        (Skill::Smithing, 7),
        (Skill::Attack, 12),
        (Skill::Strength, 12),
        (Skill::Defence, 12),
    ] {
        g.train(a, skill, level);
    }
    g.give_pickaxe(a);
    g.give(a, ItemId::BronzeSword, 1);
    g.give(a, ItemId::CookedMeat, 8);
    for (kind, item) in [
        (ResourceKind::IronRock, ItemId::IronOre),
        (ResourceKind::CoalRock, ItemId::Coal),
    ] {
        g.until("ore", 12_000, |g| {
            if g.is_idle(a) {
                let rock = g.node(kind, a);
                g.click(a, rock);
            }
            g.count(a, item) >= 3
        });
        let house = g.building(BuildingKind::House);
        g.click(a, house);
        g.until("banked", 3000, |g| g.banked(item) >= 3);
    }
    let furnace = g.building(BuildingKind::Furnace);
    g.click(a, furnace);
    g.until("bars", 3000, |g| g.count(a, ItemId::IronBar) >= 3);
    let station = g.building(BuildingKind::Anvil);
    g.order(
        a,
        Order::Craft {
            station,
            recipe: RecipeId::IronSword,
            count: 1,
        },
    );
    g.until("iron sword", 1500, |g| g.count(a, ItemId::IronSword) == 1);
    g.check();
}

#[test]
fn a_station_makes_as_many_as_ordered() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.give(a, ItemId::BronzeBar, 12);
    let station = g.building(BuildingKind::Anvil);
    let house = g.building(BuildingKind::House);
    g.click(a, house);
    g.until("stored", 500, |g| g.banked(ItemId::BronzeBar) == 12);
    let one = Order::Craft {
        station,
        recipe: RecipeId::BronzeSword,
        count: 1,
    };
    g.order(a, one);
    g.until("fetched", 500, |g| g.count(a, ItemId::BronzeBar) > 0);
    assert_eq!(g.count(a, ItemId::BronzeBar), 2, "no more than it needs");
    g.order(a, one);
    g.order(a, one);
    g.until("done", 3000, |g| g.is_idle(a));
    assert_eq!(g.count(a, ItemId::BronzeSword), 3);
    assert_eq!(g.everywhere(ItemId::BronzeBar), 6);
}

#[test]
fn wolves_attack_whoever_comes_close_and_give_up_far_from_home() {
    let mut g = Game::new(7);
    let (a, b) = (g.character(0), g.character(1));
    g.world().get_mut::<Vitals>(a).unwrap().hp = 20;
    let at = g.near_wolves(5);
    g.put(a, at);
    let chased = |g: &mut Game, whom| {
        let world = g.world();
        let mut q = world.query::<(&UnitKind, &UnitOrder)>();
        q.iter(world)
            .filter(|(k, o)| {
                **k == UnitKind::Wolf
                    && matches!(o, UnitOrder::Attack { target, .. } if *target == whom)
            })
            .count()
    };
    g.until("noticed", 400, |g| chased(g, a) > 0);
    assert!(g
        .heard
        .iter()
        .any(|f| matches!(f, Feedback::Hunted { unit } if *unit == a)));
    let home = g.get::<Tile>(b).0 + IVec2::new(0, 2);
    g.order(a, Order::Move { to: home });
    g.until("home", 1500, |g| g.get::<Tile>(a).0 == home);
    assert!(g.get::<Vitals>(a).hp > 0, "one can run from a wolf");
    g.until("given up", 400, |g| chased(g, a) == 0);
    g.until("back in the field", 1500, |g| {
        let world = g.world();
        let mut q = world.query::<(&UnitKind, &Tile, &Roam)>();
        q.iter(world)
            .filter(|(k, ..)| **k == UnitKind::Wolf)
            .all(|(_, t, r)| (t.0 - r.home).abs().max_element() <= 8)
    });
    g.check();
}

#[test]
fn an_attacked_gatherer_fights_and_goes_back_to_work() {
    let mut g = Game::new(7);
    let a = g.character(0);
    for skill in [
        Skill::Mining,
        Skill::Attack,
        Skill::Strength,
        Skill::Defence,
    ] {
        g.train(a, skill, 25);
    }
    g.give_pickaxe(a);
    g.give(a, ItemId::IronSword, 1);
    let at = g.near_wolves(3);
    g.put(a, at);
    let rock = g.node(ResourceKind::CoalRock, a);
    g.click(a, rock);
    g.until("defends itself", 2000, |g| {
        matches!(
            g.get(a),
            UnitOrder::Attack {
                after: AfterFight::Gather { .. },
                ..
            }
        )
    });
    g.until("works again", 3000, |g| {
        matches!(g.get(a), UnitOrder::Gather { .. })
    });
    g.until("coal", 3000, |g| g.count(a, ItemId::Coal) > 0);
    g.check();
}

fn random_order(rng: &mut ChaCha8Rng, g: &mut Game) -> Order {
    let targets: Vec<Entity> = {
        let world = g.world();
        let mut q = world.query_filtered::<Entity, Or<(With<Footprint>, With<Tile>)>>();
        let mut all: Vec<_> = q.iter(world).collect();
        all.sort(); // the order of a query is not part of the game
        all
    };
    let item = ItemId::ALL[rng.random_range(0..ItemId::ALL.len())];
    match rng.random_range(0..13) {
        12 => Order::Craft {
            station: targets[rng.random_range(0..targets.len())],
            recipe: RecipeId::ALL[rng.random_range(0..RecipeId::ALL.len())],
            count: rng.random_range(0..4),
        },
        0 => Order::Stop,
        1 | 2 => Order::Move {
            to: IVec2::new(rng.random_range(-3..100), rng.random_range(-3..100)),
        },
        3 => Order::Store { item },
        4 => Order::Take {
            item,
            count: rng.random_range(1..25),
        },
        5 => Order::Eat { item },
        _ => Order::Interact {
            target: targets[rng.random_range(0..targets.len())],
        },
    }
}

/// Where everything ended up.
type Outcome = ([(Tile, Bag, Skills); 2], Bank);

/// Ten minutes of nonsense orders. Nothing may be lost, stuck in a wall, or panic.
fn play_nonsense(seed: u64, disturb: bool) -> Outcome {
    #[derive(Component)]
    struct Marker;
    let mut g = Game::new(seed);
    let mut rng = ChaCha8Rng::seed_from_u64(seed + 100);
    let crew = [g.character(0), g.character(1)];
    for tick in 0..12_000u32 {
        if rng.random_range(0..60) == 0 {
            let unit = crew[rng.random_range(0..2)];
            let order = random_order(&mut rng, &mut g);
            g.order(unit, order);
        }
        if disturb && tick % 7 == 0 {
            let unit = crew[(tick % 2) as usize];
            if tick % 3 == 0 {
                g.world().entity_mut(unit).insert(Marker);
            } else {
                g.world().entity_mut(unit).remove::<Marker>();
            }
        }
        g.tick();
        g.check();
    }
    let bank = g.world().resource::<Bank>().clone();
    let crew = crew.map(|c| (g.get::<Tile>(c), g.get::<Bag>(c), g.get::<Skills>(c)));
    (crew, bank)
}

#[test]
fn nonsense_orders_break_nothing_1() {
    play_nonsense(1, false);
}

#[test]
fn nonsense_orders_break_nothing_2() {
    play_nonsense(2, false);
}

#[test]
fn nonsense_orders_break_nothing_3() {
    play_nonsense(3, false);
}

/// Components coming and going on a unit, as when it is selected, change the order in which
/// queries visit units. That must not change what happens.
#[test]
fn the_same_orders_always_end_the_same() {
    let plain = std::thread::spawn(|| play_nonsense(9, false));
    assert_eq!(play_nonsense(9, true), plain.join().unwrap());
}

#[test]
fn cows_are_in_sight_from_the_start_and_stay_there() {
    for seed in 0..5 {
        let mut g = Game::new(seed);
        for _ in 0..3 {
            let world = g.world();
            let vision = world.resource::<Vision>().clone();
            let mut q = world.query::<(&UnitKind, &Tile)>();
            let cows = q.iter(world).filter(|(k, _)| **k == UnitKind::Cow);
            let seen = cows.filter(|(_, t)| vision.is_visible(t.0)).count();
            assert!(seen >= 3, "seed {seed}: only {seen} cows in sight");
            for _ in 0..400 {
                g.tick();
            }
        }
    }
}

#[test]
fn a_saved_game_goes_on_where_it_stopped() {
    let mut g = Game::new(7);
    let (a, b) = (g.character(0), g.character(1));
    let hatchet = g.ground(ItemId::Hatchet).unwrap();
    g.click(a, hatchet);
    g.until("hatchet", 200, |g| g.count(a, ItemId::Hatchet) == 1);
    let tree = g.node(ResourceKind::Tree, a);
    g.click(a, tree);
    g.until("empty", 3000, |g| {
        g.get::<ResourceNode>(tree).remaining == 0
    });
    g.give(b, ItemId::BronzeBar, 4);
    let item = ItemId::BronzeBar;
    g.order(b, Order::Store { item });
    g.until("stored", 800, |g| g.banked(item) == 4);
    g.train(b, Skill::Defence, 5);
    // Saved in the middle of a step, with a job at hand.
    let far = IVec2::new(30, 60);
    g.order(b, Order::Move { to: far });
    for _ in 0..101 {
        g.tick();
    }
    let text = save::write(g.world());
    assert_eq!(save::write(g.world()), text, "saving changes nothing");

    let mut h = Game::new(3);
    let saved = save::parse(&text).unwrap();
    save::load(h.world(), saved);
    assert_eq!(save::write(h.world()), text);
    h.check();
    let (a2, b2) = (h.character(0), h.character(1));
    assert_eq!(h.get::<Bag>(a2), g.get::<Bag>(a));
    assert_eq!(h.get::<Skills>(a2), g.get::<Skills>(a));
    assert_eq!(h.get::<Vitals>(b2).max_hp, 28);
    assert_eq!(h.banked(item), 4);
    let at = h.get::<Tile>(a2).0;
    assert!(h.world().resource::<Vision>().is_visible(at));
    let tree = h.node(ResourceKind::Tree, a2);
    let logs = h.count(a2, ItemId::Logs);
    h.click(a2, tree);
    h.until("chops on", 3000, |h| h.count(a2, ItemId::Logs) > logs);
    for _ in 0..500 {
        h.tick();
        h.check();
    }
}

#[test]
fn someone_knocked_out_when_the_game_was_saved_still_gets_up() {
    let mut g = Game::new(7);
    let a = g.character(0);
    g.world().get_mut::<Vitals>(a).unwrap().hp = 0;
    let text = save::write(g.world());
    let saved = save::parse(&text).unwrap();
    save::load(g.world(), saved);
    let a = g.character(0);
    assert!(matches!(g.get(a), UnitOrder::Downed { .. }));
    g.until("up", 260, |g| g.is_idle(a));
    assert!(g.get::<Vitals>(a).hp > 0);
}

/// From before there were hills, and when things still grew back.
#[test]
fn an_older_save_can_still_be_played() {
    let mut g = Game::new(7);
    let text = save::write(g.world());
    let (before, rest) = text.split_once("\"heights\":").unwrap();
    let (_, after) = rest.split_once("\"herds\":").unwrap();
    let old = format!("{before}\"herds\":{after}").replace(
        "{\"kind\":\"Cow\",",
        "{\"count\":4,\"every\":300,\"kind\":\"Cow\",",
    );
    assert!(old.contains("every") && !old.contains("heights"));
    save::load(g.world(), save::parse(&old).unwrap());
    let terrain = g.world().resource::<Terrain>().clone();
    assert_eq!(terrain, Terrain::flat(IVec2::splat(96)));
    for _ in 0..200 {
        g.tick();
        g.check();
    }
}

#[test]
fn damaged_saves_are_refused() {
    let mut g = Game::new(7);
    let text = save::write(g.world());
    assert!(save::parse("").is_err());
    assert!(save::parse(&text[..text.len() / 2]).is_err());
    for (from, to) in [
        ("\"version\":1", "\"version\":99"),
        ("\"size\":[96,96]", "\"size\":[96,97]"),
        ("\"size\":[96,96]", "\"size\":[2000000,2000000]"),
        ("\"index\":1", "\"index\":0"),
        ("\"herd\":0", "\"herd\":77"),
        ("Hatchet", "Halberd"),
    ] {
        assert!(text.contains(from), "{from}");
        assert!(save::parse(&text.replacen(from, to, 1)).is_err(), "{to}");
    }
}

#[test]
fn a_new_game_is_the_same_as_the_first() {
    let mut g = Game::new(7);
    let first = save::write(g.world());
    let a = g.character(0);
    g.order(
        a,
        Order::Move {
            to: IVec2::new(30, 60),
        },
    );
    for _ in 0..300 {
        g.tick();
    }
    assert_ne!(save::write(g.world()), first);
    save::new_game(g.world());
    let again = save::write(g.world());
    // The first one was saved a tick or two after its start.
    let without_tick = |s: &str| s.split("\"eaten\"").nth(1).unwrap().to_string();
    assert_eq!(without_tick(&again), without_tick(&first));
}

//! A game as text and back. Things are saved by name and place, so that a later version with more
//! items or another map generator can still read it. Orders are not saved: everybody wakes up idle.

use bevy::prelude::*;
use rand::{rngs::ChaCha8Rng, SeedableRng};
use serde::{Deserialize, Serialize};

use super::{
    combat::{max_hp, Vitals},
    defs::{ItemId, ResourceKind, UnitKind, VisualId, CHARACTER_NAMES},
    grid::Grid,
    items::{Bag, Bank, GroundItem, BAG_SLOTS},
    nav::assign_destinations,
    orders::{IssueOrder, UnitOrder},
    skills::{Skill, Skills},
    terrain::Terrain,
    units::{Character, Footprint, SimOrder, Tile},
    vision::{self, Vision},
    world::{self, Herd, Herds, MapSpec, ResourceNode, Roam, SimRng},
    Feedback, Milestones, SimTick,
};

const VERSION: u32 = 1;
/// Larger than any map this game makes; keeps a damaged file from asking for all the memory.
const MAX_SIDE: i32 = 512;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SaveGame {
    version: u32,
    size: [i32; 2],
    seed: u64,
    tick: u64,
    eaten: bool,
    owned: Vec<ItemId>,
    bank: Vec<(ItemId, u32)>,
    /// Lengths of alternating runs of unexplored and explored cells.
    explored: Vec<u32>,
    /// Runs of equal ground heights. Games from before there were hills have none and are flat.
    #[serde(default)]
    heights: Vec<(u8, u32)>,
    herds: Vec<HerdSave>,
    nodes: Vec<NodeSave>,
    ground: Vec<(ItemId, u32, [i32; 2])>,
    crew: Vec<CrewSave>,
    animals: Vec<AnimalSave>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct HerdSave {
    kind: UnitKind,
    min: [i32; 2],
    size: [i32; 2],
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct NodeSave {
    kind: ResourceKind,
    at: [i32; 2],
    remaining: u32,
    /// Under its old name: things once grew back.
    #[serde(rename = "regrow_at")]
    gone_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct CrewSave {
    index: u8,
    at: [i32; 2],
    hp: u32,
    bag: Vec<Option<ItemId>>,
    xp: Vec<(Skill, u32)>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AnimalSave {
    herd: usize,
    at: [i32; 2],
    hp: u32,
}

/// Reads a saved game without starting it. Everything the game relies on is checked here.
pub fn parse(text: &str) -> Result<SaveGame, String> {
    let save: SaveGame = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let size = IVec2::from(save.size);
    let inside = |at: [i32; 2]| at[0] >= 0 && at[1] >= 0 && at[0] < size.x && at[1] < size.y;
    let check = |ok: bool, what: &str| if ok { Ok(()) } else { Err(what.to_string()) };
    check(save.version == VERSION, "made by another version")?;
    check(
        size.min_element() >= 48 && size.max_element() <= MAX_SIDE,
        "impossible map size",
    )?;
    let cells: u64 = save.explored.iter().map(|n| u64::from(*n)).sum();
    check(cells == (size.x * size.y) as u64, "explored land")?;
    check(
        save.heights.is_empty() || Terrain::from_runs(size, &save.heights).is_some(),
        "hills",
    )?;
    let indices: Vec<u8> = save.crew.iter().map(|c| c.index).collect();
    let everybody: Vec<u8> = (0..CHARACTER_NAMES.len() as u8).collect();
    check(indices == everybody, "characters")?;
    check(
        save.crew
            .iter()
            .all(|c| inside(c.at) && c.bag.len() == BAG_SLOTS),
        "a character",
    )?;
    check(
        save.herds.iter().all(|h| {
            let last = [h.min[0] + h.size[0] - 1, h.min[1] + h.size[1] - 1];
            h.size[0] > 0 && h.size[1] > 0 && inside(h.min) && inside(last)
        }),
        "a herd",
    )?;
    check(
        save.animals
            .iter()
            .all(|a| inside(a.at) && a.herd < save.herds.len()),
        "an animal",
    )?;
    check(save.nodes.iter().all(|n| inside(n.at)), "a tree or rock")?;
    check(save.ground.iter().all(|g| inside(g.2)), "an item")?;
    Ok(save)
}

/// The running game as text. Changes nothing.
pub fn write(world: &mut World) -> String {
    let mut nodes: Vec<NodeSave> = world
        .query::<(&ResourceNode, &Footprint)>()
        .iter(world)
        .map(|(n, at)| NodeSave {
            kind: n.kind,
            at: at.min.into(),
            remaining: n.remaining,
            gone_at: n.gone_at,
        })
        .collect();
    nodes.sort_by_key(|n| n.at);
    let mut ground: Vec<_> = world
        .query::<(&GroundItem, &Footprint)>()
        .iter(world)
        .filter(|(g, _)| g.count > 0)
        .map(|(g, at)| (g.item, g.count, <[i32; 2]>::from(at.min)))
        .collect();
    ground.sort_by_key(|g| (g.2, g.0 as usize));
    let mut crew: Vec<CrewSave> = world
        .query::<(&Character, &Tile, &Vitals, &Bag, &Skills)>()
        .iter(world)
        .map(|(c, tile, vitals, bag, skills)| CrewSave {
            index: c.index,
            at: tile.0.into(),
            hp: vitals.hp,
            bag: (0..BAG_SLOTS).map(|i| bag.slot(i)).collect(),
            xp: Skill::ALL.map(|s| (s, skills.xp(s))).to_vec(),
        })
        .collect();
    // The benchmark has more characters; only the two real ones have a face and a name.
    crew.sort_by_key(|c| c.index);
    let mut animals: Vec<AnimalSave> = world
        .query::<(&Roam, &Tile, &Vitals)>()
        .iter(world)
        .filter(|(.., vitals)| vitals.hp > 0)
        .map(|(roam, tile, vitals)| AnimalSave {
            herd: roam.herd,
            at: tile.0.into(),
            hp: vitals.hp,
        })
        .collect();
    animals.sort_by_key(|a| a.at);

    let milestones = world.resource::<Milestones>();
    let bank = world.resource::<Bank>();
    let herds = world.resource::<Herds>();
    let save = SaveGame {
        version: VERSION,
        size: world.resource::<Grid>().size().into(),
        seed: world.resource::<MapSpec>().seed,
        tick: world.resource::<SimTick>().0,
        eaten: milestones.eaten,
        owned: ItemId::ALL
            .into_iter()
            .filter(|i| milestones.had(*i))
            .collect(),
        bank: ItemId::ALL
            .into_iter()
            .map(|i| (i, bank.count(i)))
            .filter(|(_, n)| *n > 0)
            .collect(),
        explored: world.resource::<Vision>().explored_runs(),
        heights: world.resource::<Terrain>().runs(),
        herds: herds
            .0
            .iter()
            .map(|h| HerdSave {
                kind: h.kind,
                min: h.min.into(),
                size: h.size.into(),
            })
            .collect(),
        nodes,
        ground,
        crew,
        animals,
    };
    serde_json::to_string(&save).expect("plain data always becomes text")
}

/// Replaces the running game by a fresh one.
pub fn new_game(world: &mut World) {
    clear(world);
    world.run_system_cached(world::setup).unwrap();
    world.run_system_cached(vision::setup).unwrap();
    world.run_system_cached(vision::look_around).unwrap();
}

/// Replaces the running game by a saved one.
pub fn load(world: &mut World, save: SaveGame) {
    clear(world);
    world.run_system_cached_with(restore, save).unwrap();
    world.run_system_cached(vision::look_around).unwrap();
}

fn clear(world: &mut World) {
    let old: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<Footprint>, With<Tile>)>>()
        .iter(world)
        .collect();
    for e in old {
        world.despawn(e);
    }
    world.insert_resource(SimTick::default());
    world.insert_resource(Milestones::default());
    world.insert_resource(Bank::default());
    world.insert_resource(SimOrder::default());
    world.resource_mut::<Messages<IssueOrder>>().clear();
    world.resource_mut::<Messages<Feedback>>().clear();
}

fn restore(In(save): In<SaveGame>, mut commands: Commands, mut spec: ResMut<MapSpec>) {
    let size = IVec2::from(save.size);
    spec.size = size;
    spec.seed = save.seed;
    let mut grid = Grid::new(size);
    let terrain = Terrain::from_runs(size, &save.heights);
    commands.insert_resource(terrain.unwrap_or_else(|| Terrain::flat(size)));
    world::spawn_buildings(&mut commands, &mut grid);
    for n in &save.nodes {
        let at = IVec2::from(n.at);
        if grid.is_free(at) {
            let node = ResourceNode {
                kind: n.kind,
                remaining: n.remaining.min(n.kind.def().amount),
                gone_at: n.gone_at,
            };
            world::spawn_node(&mut commands, &mut grid, node, at);
        }
    }
    for (item, count, at) in &save.ground {
        world::spawn_ground_item(&mut commands, *item, *count, IVec2::from(*at));
    }

    // Whoever stands where something else is now steps aside.
    let place = |grid: &Grid, at: [i32; 2]| {
        let asks = [(Entity::PLACEHOLDER, IVec2::from(at))];
        assign_destinations(grid, IVec2::from(at), &asks)
            .first()
            .map(|(_, to)| *to)
    };
    for c in &save.crew {
        let Some(at) = place(&grid, c.at) else {
            continue;
        };
        let mut bag = Bag::default();
        for (i, item) in c.bag.iter().enumerate() {
            bag.set_slot(i, *item);
        }
        let mut skills = Skills::default();
        for (skill, xp) in &c.xp {
            skills.add(*skill, *xp);
        }
        let mut vitals = Vitals::new(UnitKind::Character);
        vitals.max_hp = max_hp(skills.level(Skill::Defence));
        vitals.hp = c.hp.min(vitals.max_hp);
        let order = if vitals.hp == 0 {
            UnitOrder::Downed {
                until: save.tick + UnitKind::Character.def().down_ticks,
            }
        } else {
            UnitOrder::Idle
        };
        world::spawn_unit(
            &mut commands,
            &mut grid,
            UnitKind::Character,
            VisualId::Character(c.index),
            at,
        )
        .insert((Character { index: c.index }, skills, bag, vitals, order));
    }
    let herds: Vec<Herd> = save
        .herds
        .iter()
        .map(|h| Herd {
            kind: h.kind,
            min: h.min.into(),
            size: h.size.into(),
        })
        .collect();
    for a in &save.animals {
        let herd = &herds[a.herd];
        if let Some(at) = place(&grid, a.at) {
            let mut vitals = Vitals::new(herd.kind);
            vitals.hp = a.hp.clamp(1, vitals.max_hp);
            world::spawn_animal(&mut commands, &mut grid, a.herd, herd, at).insert(vitals);
        }
    }

    let mut milestones = Milestones {
        eaten: save.eaten,
        ..default()
    };
    save.owned.iter().for_each(|i| milestones.note(*i));
    let mut bank = Bank::default();
    save.bank.iter().for_each(|(i, n)| bank.put(*i, *n));
    commands.insert_resource(Vision::from_runs(size, &save.explored));
    commands.insert_resource(SimTick(save.tick));
    commands.insert_resource(SimRng(ChaCha8Rng::seed_from_u64(
        save.seed ^ save.tick.rotate_left(32),
    )));
    commands.insert_resource(milestones);
    commands.insert_resource(bank);
    commands.insert_resource(Herds(herds));
    commands.insert_resource(grid);
}
